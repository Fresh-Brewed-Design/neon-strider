package com.freshbreweddesign.neonstrider.bio

import androidx.health.connect.client.records.ActivityIntensityRecord
import androidx.health.connect.client.records.DistanceRecord
import androidx.health.connect.client.records.ElevationGainedRecord
import androidx.health.connect.client.records.ExerciseSegment
import androidx.health.connect.client.records.ExerciseSessionRecord
import androidx.health.connect.client.records.HeartRateRecord
import androidx.health.connect.client.records.Record
import androidx.health.connect.client.records.SpeedRecord
import androidx.health.connect.client.records.StepsRecord
import androidx.health.connect.client.records.TotalCaloriesBurnedRecord
import androidx.health.connect.client.records.metadata.Device
import androidx.health.connect.client.records.metadata.Metadata
import androidx.health.connect.client.units.Energy
import androidx.health.connect.client.units.Length
import androidx.health.connect.client.units.Velocity
import com.freshbreweddesign.neonstrider.haven.HealthWalk
import java.time.Instant
import java.time.ZoneId
import kotlin.reflect.KClass

/**
 * The Health Connect records of one walk (BIO_FEED, #557), with no device:
 * a pure function of the walk and the time zone, so the JVM tests build them.
 *
 * Every record's clientRecordId is `neon-strider:<cloud_id>:<kind>` and its
 * clientRecordVersion the walk's `updatedAtMs` in the cloud plus
 * [RECORD_FORMAT]. Health Connect keeps one record per clientRecordId, so
 * sending a walk again replaces its records when the walk or the records'
 * format changed and adds nothing when neither did.
 *
 * The session stays a walk (Health Connect has no treadmill walking type, and
 * a treadmill run would be wrong), with the belt-still stretches as pause
 * segments and the programs it ran in its notes. The grade reaches Health
 * Connect two ways: elevation gained, ALTITUDE_GAIN's metres climbed for each
 * climbing stretch, and activity intensity, each moderate (3+ METs) or
 * vigorous (6+) stretch from speed and incline by the ACSM equation. With the
 * belt's speed series beside them, an app such as Cadence can work out the
 * effort of every minute.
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

    /** Intensity stretches kept per walk: one every other minute for 8 hours. */
    const val MAX_ACTIVE_PARTS = 240

    /** Speed readings: an hour a record, as heart rate. */
    const val SPEED_PART_MS = HEART_PART_MS
    const val MAX_SPEED_PARTS = MAX_HEART_PARTS

    /** Climbing stretches kept per walk, as intensity. */
    const val MAX_CLIMB_PARTS = MAX_ACTIVE_PARTS

    /**
     * Added to every record's version. Raised when the records of an
     * unchanged walk gain something (1: the session's notes and segments), so
     * SEND HISTORY replaces the walks already sent.
     */
    const val RECORD_FORMAT = 1L

    enum class Kind(val tag: String, val parted: Boolean = false) {
        SESSION("session"),
        DISTANCE("distance"),
        STEPS("steps"),
        CALORIES("calories"),
        HEART("heart", parted = true),
        ACTIVE("active", parted = true),
        SPEED("speed", parted = true),
        CLIMB("climb", parted = true),
    }

    fun clientId(cloudId: String, kind: Kind, part: Int = 0): String =
        if (kind.parted) "$PREFIX:$cloudId:${kind.tag}:$part" else "$PREFIX:$cloudId:${kind.tag}"

    /**
     * Every clientRecordId a walk may have, by record type: what a delete
     * removes. The optional kinds only where they can be written (and so
     * deleted).
     */
    fun idsByType(cloudId: String, extras: Set<HealthExtra> = emptySet()): Map<KClass<out Record>, List<String>> =
        summaryIds(cloudId, extras) + detailIds(cloudId, extras)

    /**
     * The records that stand for the walk itself (the session, its totals,
     * heart rate and intensity): what goes when another app (a watch) has the
     * walk, so nothing counts twice.
     */
    fun summaryIds(cloudId: String, extras: Set<HealthExtra> = emptySet()): Map<KClass<out Record>, List<String>> = buildMap {
        putAll(baseIds(cloudId))
        if (HealthExtra.INTENSITY in extras) {
            put(ActivityIntensityRecord::class, (0 until MAX_ACTIVE_PARTS).map { clientId(cloudId, Kind.ACTIVE, it) })
        }
    }

    /** The belt's own detail, speed and climb, which no watch on a treadmill records. */
    private fun detailIds(cloudId: String, extras: Set<HealthExtra>): Map<KClass<out Record>, List<String>> = buildMap {
        if (HealthExtra.SPEED in extras) {
            put(SpeedRecord::class, (0 until MAX_SPEED_PARTS).map { clientId(cloudId, Kind.SPEED, it) })
        }
        if (HealthExtra.ELEVATION in extras) {
            put(ElevationGainedRecord::class, (0 until MAX_CLIMB_PARTS).map { clientId(cloudId, Kind.CLIMB, it) })
        }
    }

    private fun baseIds(cloudId: String): Map<KClass<out Record>, List<String>> = mapOf(
        ExerciseSessionRecord::class to listOf(clientId(cloudId, Kind.SESSION)),
        DistanceRecord::class to listOf(clientId(cloudId, Kind.DISTANCE)),
        StepsRecord::class to listOf(clientId(cloudId, Kind.STEPS)),
        TotalCaloriesBurnedRecord::class to listOf(clientId(cloudId, Kind.CALORIES)),
        HeartRateRecord::class to (0 until MAX_HEART_PARTS).map { clientId(cloudId, Kind.HEART, it) },
    )

    private fun metaOf(walk: HealthWalk, kind: Kind, part: Int = 0) = Metadata.activelyRecorded(
        Device(type = Device.TYPE_UNKNOWN),
        clientId(walk.cloudId, kind, part),
        walk.version + RECORD_FORMAT,
    )

    /**
     * The walk's records: the walking session titled from the Strava title
     * template, with its notes and walking and pause segments, then distance,
     * steps, METABOLIC_BURN as total calories and heart rate, each only when
     * the walk has some, then the [extras] Health Connect takes here: its
     * moderate and vigorous stretches, and [details]. Empty when the walk has
     * no time between its start and end.
     */
    fun build(walk: HealthWalk, zone: ZoneId, extras: Set<HealthExtra> = emptySet()): List<Record> {
        if (walk.endMs <= walk.startMs) return emptyList()
        val start = Instant.ofEpochMilli(walk.startMs)
        val end = Instant.ofEpochMilli(walk.endMs)
        val startZone = zone.rules.getOffset(start)
        val endZone = zone.rules.getOffset(end)
        fun meta(kind: Kind, part: Int = 0) = metaOf(walk, kind, part)

        val records = mutableListOf<Record>(
            ExerciseSessionRecord(
                startTime = start,
                startZoneOffset = startZone,
                endTime = end,
                endZoneOffset = endZone,
                metadata = meta(Kind.SESSION),
                exerciseType = ExerciseSessionRecord.EXERCISE_TYPE_WALKING,
                title = walk.title,
                notes = walk.notes.ifBlank { null },
                segments = segments(walk),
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
        if (HealthExtra.INTENSITY in extras) {
            walk.active
                .filter { it.startMs >= walk.startMs && it.endMs <= walk.endMs && it.endMs > it.startMs }
                .take(MAX_ACTIVE_PARTS)
                .forEachIndexed { part, span ->
                    val from = Instant.ofEpochMilli(span.startMs)
                    val to = Instant.ofEpochMilli(span.endMs)
                    records += ActivityIntensityRecord(
                        startTime = from,
                        startZoneOffset = zone.rules.getOffset(from),
                        endTime = to,
                        endZoneOffset = zone.rules.getOffset(to),
                        metadata = meta(Kind.ACTIVE, part),
                        activityIntensityType = if (span.vigorous) {
                            ActivityIntensityRecord.ACTIVITY_INTENSITY_TYPE_VIGOROUS
                        } else {
                            ActivityIntensityRecord.ACTIVITY_INTENSITY_TYPE_MODERATE
                        },
                    )
                }
        }
        return records + details(walk, zone, extras)
    }

    /**
     * Walking and pause segments, inside the walk and in order: Health
     * Connect refuses one outside its session or overlapping another.
     */
    private fun segments(walk: HealthWalk): List<ExerciseSegment> {
        var after = walk.startMs
        return walk.parts
            .filter { it.startMs >= walk.startMs && it.endMs <= walk.endMs && it.endMs > it.startMs }
            .sortedBy { it.startMs }
            .filter { part -> (part.startMs >= after).also { if (it) after = part.endMs } }
            .map {
                ExerciseSegment(
                    startTime = Instant.ofEpochMilli(it.startMs),
                    endTime = Instant.ofEpochMilli(it.endMs),
                    segmentType = if (it.paused) {
                        ExerciseSegment.EXERCISE_SEGMENT_TYPE_PAUSE
                    } else {
                        ExerciseSegment.EXERCISE_SEGMENT_TYPE_WALKING
                    },
                )
            }
    }

    /**
     * The belt's own detail where Health Connect takes it: its speed series
     * (hourly records) and the metres each climbing stretch rose. These go in
     * even when a watch has the walk, since a watch on a treadmill records
     * neither.
     */
    fun details(walk: HealthWalk, zone: ZoneId, extras: Set<HealthExtra>): List<Record> {
        if (walk.endMs <= walk.startMs) return emptyList()
        val records = mutableListOf<Record>()
        if (HealthExtra.SPEED in extras) {
            // Health Connect takes 0 to 1,000,000 m/s.
            walk.speed
                .filter { it.atMs >= walk.startMs && it.atMs < walk.endMs && it.kmh >= 0.0 && it.kmh < 1_000.0 }
                .groupBy { ((it.atMs - walk.startMs) / SPEED_PART_MS).toInt() }
                .filterKeys { it < MAX_SPEED_PARTS }
                .forEach { (part, points) ->
                    val partStart = Instant.ofEpochMilli(walk.startMs + part * SPEED_PART_MS)
                    val partEnd = Instant.ofEpochMilli(minOf(walk.endMs, walk.startMs + (part + 1) * SPEED_PART_MS))
                    records += SpeedRecord(
                        startTime = partStart,
                        startZoneOffset = zone.rules.getOffset(partStart),
                        endTime = partEnd,
                        endZoneOffset = zone.rules.getOffset(partEnd),
                        samples = points.map { SpeedRecord.Sample(Instant.ofEpochMilli(it.atMs), Velocity.kilometersPerHour(it.kmh)) },
                        metadata = metaOf(walk, Kind.SPEED, part),
                    )
                }
        }
        if (HealthExtra.ELEVATION in extras) {
            // Health Connect takes up to 1,000,000 m.
            walk.climbs
                .filter { it.startMs >= walk.startMs && it.endMs <= walk.endMs && it.endMs > it.startMs }
                .filter { it.metres > 0.0 && it.metres <= 1_000_000.0 }
                .take(MAX_CLIMB_PARTS)
                .forEachIndexed { part, span ->
                    val from = Instant.ofEpochMilli(span.startMs)
                    val to = Instant.ofEpochMilli(span.endMs)
                    records += ElevationGainedRecord(
                        startTime = from,
                        startZoneOffset = zone.rules.getOffset(from),
                        endTime = to,
                        endZoneOffset = zone.rules.getOffset(to),
                        elevation = Length.meters(span.metres),
                        metadata = metaOf(walk, Kind.CLIMB, part),
                    )
                }
        }
        return records
    }
}
