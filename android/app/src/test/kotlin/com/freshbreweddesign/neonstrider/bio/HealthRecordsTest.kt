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
import com.freshbreweddesign.neonstrider.haven.ActiveSpan
import com.freshbreweddesign.neonstrider.haven.HeartPoint
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.haven.WalkPart
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant
import java.time.ZoneId
import kotlin.reflect.KClass

/**
 * Health Connect stand-in: one record per clientRecordId, replaced only by a
 * higher clientRecordVersion, as Health Connect keeps them.
 */
class FakeHealthStore(private val extras: Set<HealthExtra> = emptySet()) : HealthStore {
    override suspend fun extrasAllowed() = extras

    val records = mutableMapOf<String, Record>()
    var writes = 0

    override suspend fun upsert(records: List<Record>) {
        records.forEach { r ->
            val id = r.metadata.clientRecordId!!
            val old = this.records[id]
            if (old == null || r.metadata.clientRecordVersion > old.metadata.clientRecordVersion) {
                this.records[id] = r
                writes++
            }
        }
    }

    override suspend fun delete(type: KClass<out Record>, clientIds: List<String>) {
        clientIds.forEach { id -> if (records[id]?.let { type.isInstance(it) } == true) records.remove(id) }
    }

    /** Other apps' sessions (a watch's), beside our own records. */
    val others = mutableListOf<SessionSpan>()

    /** Set to make reading fail, as Health Connect does with the app off screen. */
    var readFails = false

    override suspend fun sessions(from: Instant, to: Instant): List<SessionSpan> {
        if (readFails) throw SecurityException("background read")
        val ours = records.values.filterIsInstance<ExerciseSessionRecord>().map {
            SessionSpan(it.startTime, it.endTime, it.exerciseType, ours = true, clientId = it.metadata.clientRecordId)
        }
        return (ours + others).filter { it.end > from && it.start < to }
    }
}

class HealthRecordsTest {
    private val zone = ZoneId.of("Europe/London")

    @Test
    fun aWalkBecomesItsFiveRecords() {
        val walk = SampleHaven.healthWalk()
        val records = HealthRecords.build(walk, zone)
        assertEquals(
            listOf(
                ExerciseSessionRecord::class,
                DistanceRecord::class,
                StepsRecord::class,
                TotalCaloriesBurnedRecord::class,
                HeartRateRecord::class,
            ),
            records.map { it::class },
        )
        val session = records[0] as ExerciseSessionRecord
        assertEquals(ExerciseSessionRecord.EXERCISE_TYPE_WALKING, session.exerciseType)
        assertEquals("NEON STRIDER // 2.41 KM UPLINK", session.title)
        assertEquals(2_410.0, (records[1] as DistanceRecord).distance.inMeters, 0.001)
        assertEquals(3_120L, (records[2] as StepsRecord).count)
        assertEquals(142.0, (records[3] as TotalCaloriesBurnedRecord).energy.inKilocalories, 0.001)
        assertEquals(60, (records[4] as HeartRateRecord).samples.size)
    }

    @Test
    fun everyRecordIdComesFromTheCloudIdAndTheVersionFromTheCloud() {
        val records = HealthRecords.build(SampleHaven.healthWalk("c1", version = 77), zone)
        assertEquals(
            listOf(
                "neon-strider:c1:session",
                "neon-strider:c1:distance",
                "neon-strider:c1:steps",
                "neon-strider:c1:calories",
                "neon-strider:c1:heart:0",
            ),
            records.map { it.metadata.clientRecordId },
        )
        // The cloud's version plus the records' format, so a format change replaces walks already sent.
        assertTrue(records.all { it.metadata.clientRecordVersion == 77L + HealthRecords.RECORD_FORMAT })
        // A delete names every id a walk may have.
        val ids = HealthRecords.idsByType("c1").values.flatten()
        assertTrue(ids.containsAll(records.map { it.metadata.clientRecordId!! }))
        assertEquals(HealthRecords.MAX_HEART_PARTS, HealthRecords.idsByType("c1").getValue(HeartRateRecord::class).size)
    }

    @Test
    fun whatAWalkLacksMakesNoRecord() {
        val bare = SampleHaven.healthWalk().copy(steps = 0, calories = 0.0, distanceM = 0.0, heart = emptyList())
        assertEquals(listOf(ExerciseSessionRecord::class), HealthRecords.build(bare, zone).map { it::class })
        val timeless = bare.copy(endMs = bare.startMs)
        assertTrue(HealthRecords.build(timeless, zone).isEmpty())
    }

    @Test
    fun heartRateSplitsIntoHourlyRecordsAndDropsReadingsOutsideTheWalk() {
        val w = SampleHaven.healthWalk()
        val long = w.copy(
            endMs = w.startMs + 2 * HealthRecords.HEART_PART_MS + 60_000,
            heart = listOf(
                HeartPoint(w.startMs - 1_000, 100),
                HeartPoint(w.startMs, 101),
                HeartPoint(w.startMs + HealthRecords.HEART_PART_MS, 102),
                HeartPoint(w.startMs + 2 * HealthRecords.HEART_PART_MS + 1_000, 103),
                HeartPoint(w.startMs + 2 * HealthRecords.HEART_PART_MS + 2_000, 0),
            ),
        )
        val hearts = HealthRecords.build(long, zone).filterIsInstance<HeartRateRecord>()
        assertEquals(listOf(101L, 102L, 103L), hearts.map { it.samples.single().beatsPerMinute })
        assertEquals(
            listOf("neon-strider:w4:heart:0", "neon-strider:w4:heart:1", "neon-strider:w4:heart:2"),
            hearts.map { it.metadata.clientRecordId },
        )
    }

    @Test
    fun sendingAgainAddsNothingAndAnEditReplacesTheWalk() = runTest {
        val store = FakeHealthStore()
        val sender = BioFeedSender(store, zone)
        val walk = SampleHaven.healthWalk("c1", version = 10)
        sender.send(walk)
        assertEquals(5, store.records.size)
        // SEND HISTORY twice: the same walk, the same version.
        sender.send(walk)
        assertEquals(5, store.records.size)
        assertEquals(5, store.writes)
        // Edited on the PC: a higher version replaces every record in place.
        sender.send(walk.copy(version = 20, distanceM = 2_500.0, title = "EDITED"))
        assertEquals(5, store.records.size)
        val distance = store.records.getValue("neon-strider:c1:distance") as DistanceRecord
        assertEquals(2_500.0, distance.distance.inMeters, 0.001)
        assertEquals("EDITED", (store.records.getValue("neon-strider:c1:session") as ExerciseSessionRecord).title)
        // Deleted in History: every record goes, another walk's stay.
        sender.send(SampleHaven.healthWalk("c2"))
        sender.delete("c1")
        assertTrue(store.records.keys.none { it.contains(":c1:") })
        assertEquals(5, store.records.size)
    }

    @Test
    fun intensityStretchesGoInOnlyWhereHealthConnectTakesThem() = runTest {
        val walk = SampleHaven.healthWalk("c1")
        assertTrue(HealthRecords.build(walk, zone).none { it is ActivityIntensityRecord })
        val active = HealthRecords.build(walk, zone, setOf(HealthExtra.INTENSITY)).filterIsInstance<ActivityIntensityRecord>()
        assertEquals(
            listOf(ActivityIntensityRecord.ACTIVITY_INTENSITY_TYPE_MODERATE, ActivityIntensityRecord.ACTIVITY_INTENSITY_TYPE_VIGOROUS),
            active.map { it.activityIntensityType },
        )
        assertEquals(listOf("neon-strider:c1:active:0", "neon-strider:c1:active:1"), active.map { it.metadata.clientRecordId })
        assertEquals(walk.startMs + 60_000, active[0].startTime.toEpochMilli())
        // A stretch outside the walk is never sent.
        val stray = walk.copy(active = walk.active + ActiveSpan(walk.endMs, walk.endMs + 60_000, vigorous = true))
        assertEquals(2, HealthRecords.build(stray, zone, setOf(HealthExtra.INTENSITY)).count { it is ActivityIntensityRecord })

        val store = FakeHealthStore(setOf(HealthExtra.INTENSITY))
        val sender = BioFeedSender(store, zone)
        sender.send(walk)
        assertEquals(7, store.records.size)
        sender.delete("c1")
        assertTrue(store.records.isEmpty())
    }

    @Test
    fun theSessionStaysAWalkWithItsNotesAndPauses() {
        val walk = SampleHaven.healthWalk()
        val session = HealthRecords.build(walk, zone).filterIsInstance<ExerciseSessionRecord>().single()
        assertEquals(ExerciseSessionRecord.EXERCISE_TYPE_WALKING, session.exerciseType)
        assertEquals("Treadmill walk recorded by Neon Strider. Program: VO2 max.", session.notes)
        assertEquals(
            listOf(ExerciseSegment.EXERCISE_SEGMENT_TYPE_WALKING, ExerciseSegment.EXERCISE_SEGMENT_TYPE_PAUSE),
            session.segments.map { it.segmentType },
        )
        // A part outside the walk, or overlapping the one before, is left out.
        val odd = walk.copy(
            parts = walk.parts + WalkPart(walk.endMs - 10_000, walk.endMs + 10_000, paused = true) +
                WalkPart(walk.startMs + 1_000, walk.startMs + 2_000, paused = true),
            notes = "",
        )
        val oddSession = HealthRecords.build(odd, zone).filterIsInstance<ExerciseSessionRecord>().single()
        assertEquals(2, oddSession.segments.size)
        assertEquals(null, oddSession.notes)
    }

    @Test
    fun speedAndClimbGoInOnlyWhereHealthConnectTakesThem() = runTest {
        val walk = SampleHaven.healthWalk("c1")
        assertTrue(HealthRecords.build(walk, zone).none { it is SpeedRecord || it is ElevationGainedRecord })
        val extras = setOf(HealthExtra.SPEED, HealthExtra.ELEVATION)
        val records = HealthRecords.build(walk, zone, extras)
        val speed = records.filterIsInstance<SpeedRecord>().single()
        assertEquals("neon-strider:c1:speed:0", speed.metadata.clientRecordId)
        assertEquals(60, speed.samples.size)
        assertEquals(4.5, speed.samples.first().speed.inKilometersPerHour, 0.001)
        val climb = records.filterIsInstance<ElevationGainedRecord>().single()
        assertEquals("neon-strider:c1:climb:0", climb.metadata.clientRecordId)
        assertEquals(6.5, climb.elevation.inMeters, 0.001)

        val store = FakeHealthStore(extras)
        val sender = BioFeedSender(store, zone)
        sender.send(walk)
        assertEquals(7, store.records.size)
        sender.delete("c1")
        assertTrue(store.records.isEmpty())
    }

    @Test
    fun aWatchsWalkKeepsTheBeltsSpeedAndClimbBesideIt() = runTest {
        val walk = SampleHaven.healthWalk("c1")
        val store = FakeHealthStore(setOf(HealthExtra.SPEED, HealthExtra.ELEVATION, HealthExtra.INTENSITY))
        store.others += SessionSpan(
            Instant.ofEpochMilli(walk.startMs),
            Instant.ofEpochMilli(walk.endMs),
            ExerciseSessionRecord.EXERCISE_TYPE_RUNNING_TREADMILL,
            ours = false,
            clientId = null,
        )
        val sender = BioFeedSender(store, zone)
        assertEquals(false, sender.send(walk))
        assertEquals(setOf("neon-strider:c1:speed:0", "neon-strider:c1:climb:0"), store.records.keys)
    }

    @Test
    fun aTakeBackKeepsTheSpeedAndClimb() = runTest {
        val walk = SampleHaven.healthWalk("c1")
        val store = FakeHealthStore(setOf(HealthExtra.SPEED, HealthExtra.ELEVATION))
        val sender = BioFeedSender(store, zone)
        assertTrue(sender.send(walk))
        store.others += SessionSpan(
            Instant.ofEpochMilli(walk.startMs),
            Instant.ofEpochMilli(walk.endMs),
            ExerciseSessionRecord.EXERCISE_TYPE_RUNNING_TREADMILL,
            ours = false,
            clientId = null,
        )
        val from = Instant.ofEpochMilli(walk.startMs).minus(SameWalk.LOOK_BACK)
        assertEquals(1, sender.takeBack(from, Instant.ofEpochMilli(walk.endMs).plusSeconds(60)))
        assertEquals(setOf("neon-strider:c1:speed:0", "neon-strider:c1:climb:0"), store.records.keys)
    }
}
