package com.freshbreweddesign.neonstrider.bio

import androidx.health.connect.client.records.DistanceRecord
import androidx.health.connect.client.records.ExerciseSessionRecord
import androidx.health.connect.client.records.HeartRateRecord
import androidx.health.connect.client.records.Record
import androidx.health.connect.client.records.StepsRecord
import androidx.health.connect.client.records.TotalCaloriesBurnedRecord
import androidx.health.connect.client.records.metadata.Device
import androidx.health.connect.client.records.metadata.Metadata
import androidx.health.connect.client.units.Energy
import androidx.health.connect.client.units.Length
import com.freshbreweddesign.neonstrider.haven.HealthWalk
import java.time.Instant
import java.time.ZoneId
import kotlin.reflect.KClass

/**
 * The Health Connect records of one walk (BIO_FEED, #557), with no device:
 * a pure function of the walk and the time zone, so the JVM tests build them.
 *
 * Every record's clientRecordId is `neon-strider:<cloud_id>:<kind>` and its
 * clientRecordVersion the walk's `updatedAtMs` in the cloud. Health Connect
 * keeps one record per clientRecordId, so sending a walk again replaces its
 * records when the walk changed and adds nothing when it did not.
 *
 * No elevation: the deck's grade is not metres climbed.
 */
object HealthRecords {
    private const val PREFIX = "neon-strider"

    /**
     * One heart rate record holds at most an hour of readings (3,600 at one a
     * second): its parcel stays near 100 KB, well under Android's 1 MB limit
     * for one call to Health Connect.
     */
    const val HEART_PART_MS = 3_600_000L

    /** A walk is under a day (the Firestore rules), so 24 hourly parts at most. */
    const val MAX_HEART_PARTS = 24

    enum class Kind(val tag: String) {
        SESSION("session"),
        DISTANCE("distance"),
        STEPS("steps"),
        CALORIES("calories"),
        HEART("heart"),
    }

    fun clientId(cloudId: String, kind: Kind, part: Int = 0): String =
        if (kind == Kind.HEART) "$PREFIX:$cloudId:${kind.tag}:$part" else "$PREFIX:$cloudId:${kind.tag}"

    /** Every clientRecordId a walk may have, by record type: what a delete removes. */
    fun idsByType(cloudId: String): Map<KClass<out Record>, List<String>> = mapOf(
        ExerciseSessionRecord::class to listOf(clientId(cloudId, Kind.SESSION)),
        DistanceRecord::class to listOf(clientId(cloudId, Kind.DISTANCE)),
        StepsRecord::class to listOf(clientId(cloudId, Kind.STEPS)),
        TotalCaloriesBurnedRecord::class to listOf(clientId(cloudId, Kind.CALORIES)),
        HeartRateRecord::class to (0 until MAX_HEART_PARTS).map { clientId(cloudId, Kind.HEART, it) },
    )

    /**
     * The walk's records: the walking session titled from the Strava title
     * template, then distance, steps, METABOLIC_BURN as total calories and
     * heart rate, each only when the walk has some. Empty when the walk has
     * no time between its start and end.
     */
    fun build(walk: HealthWalk, zone: ZoneId): List<Record> {
        if (walk.endMs <= walk.startMs) return emptyList()
        val start = Instant.ofEpochMilli(walk.startMs)
        val end = Instant.ofEpochMilli(walk.endMs)
        val startZone = zone.rules.getOffset(start)
        val endZone = zone.rules.getOffset(end)
        fun meta(kind: Kind, part: Int = 0) =
            Metadata.activelyRecorded(Device(type = Device.TYPE_UNKNOWN), clientId(walk.cloudId, kind, part), walk.version)

        val records = mutableListOf<Record>(
            ExerciseSessionRecord(
                startTime = start,
                startZoneOffset = startZone,
                endTime = end,
                endZoneOffset = endZone,
                metadata = meta(Kind.SESSION),
                exerciseType = ExerciseSessionRecord.EXERCISE_TYPE_WALKING,
                title = walk.title,
            ),
        )
        // Health Connect's own ranges: up to 1,000 km and 1,000,000 steps or kcal.
        if (walk.distanceM > 0 && walk.distanceM <= 1_000_000) {
            records += DistanceRecord(start, startZone, end, endZone, Length.meters(walk.distanceM), meta(Kind.DISTANCE))
        }
        if (walk.steps in 1..1_000_000) {
            records += StepsRecord(start, startZone, end, endZone, walk.steps, meta(Kind.STEPS))
        }
        if (walk.calories > 0 && walk.calories <= 1_000_000) {
            records += TotalCaloriesBurnedRecord(
                start,
                startZone,
                end,
                endZone,
                Energy.kilocalories(walk.calories),
                meta(Kind.CALORIES),
            )
        }
        // Health Connect takes 1 to 300 bpm.
        val readings = walk.heart.filter { it.bpm in 1..300 && it.atMs >= walk.startMs && it.atMs < walk.endMs }
        readings.groupBy { ((it.atMs - walk.startMs) / HEART_PART_MS).toInt() }
            .filterKeys { it < MAX_HEART_PARTS }
            .forEach { (part, points) ->
                val partStart = Instant.ofEpochMilli(walk.startMs + part * HEART_PART_MS)
                val partEnd = Instant.ofEpochMilli(minOf(walk.endMs, walk.startMs + (part + 1) * HEART_PART_MS))
                records += HeartRateRecord(
                    startTime = partStart,
                    startZoneOffset = zone.rules.getOffset(partStart),
                    endTime = partEnd,
                    endZoneOffset = zone.rules.getOffset(partEnd),
                    samples = points.map { HeartRateRecord.Sample(Instant.ofEpochMilli(it.atMs), it.bpm) },
                    metadata = meta(Kind.HEART, part),
                )
            }
        return records
    }
}
