package com.freshbreweddesign.neonstrider.bio

import androidx.health.connect.client.records.ExerciseSessionRecord
import com.freshbreweddesign.neonstrider.haven.HealthWalk
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import kotlinx.coroutines.test.runTest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.Instant
import java.time.ZoneId

class SameWalkTest {
    private val zone = ZoneId.of("Europe/London")
    private val t0 = Instant.parse("2026-12-05T10:00:00Z")

    private fun min(m: Long): Instant = t0.plusSeconds(m * 60)

    /** The sample walk [hours] later, its heart rate readings with it. */
    private fun HealthWalk.later(id: String, hours: Long): HealthWalk {
        val ms = hours * 3_600_000
        return copy(cloudId = id, startMs = startMs + ms, endMs = endMs + ms, heart = heart.map { it.copy(atMs = it.atMs + ms) })
    }

    private fun watch(from: Long, to: Long, type: Int = ExerciseSessionRecord.EXERCISE_TYPE_RUNNING_TREADMILL) =
        SessionSpan(min(from), min(to), type, ours = false)

    @Test
    fun aWatchSessionCoveringHalfTheWalkIsTheSameWalk() {
        // Our walk: minutes 0 to 40.
        assertNotNull(SameWalk.recordedElsewhere(min(0), min(40), listOf(watch(-20, 25))))
        assertNotNull(SameWalk.recordedElsewhere(min(0), min(40), listOf(watch(20, 90))))
        assertNull(SameWalk.recordedElsewhere(min(0), min(40), listOf(watch(21, 90))))
        assertNull(SameWalk.recordedElsewhere(min(0), min(40), listOf(watch(50, 90))))
        assertEquals(1.0, SameWalk.coveredShare(watch(-5, 45), min(0), min(40)), 0.0)
        assertEquals(0.0, SameWalk.coveredShare(watch(-5, 45), min(10), min(10)), 0.0)
    }

    @Test
    fun onlyOnFootSessionsFromAnotherAppCount() {
        val types = listOf(
            ExerciseSessionRecord.EXERCISE_TYPE_WALKING,
            ExerciseSessionRecord.EXERCISE_TYPE_RUNNING,
            ExerciseSessionRecord.EXERCISE_TYPE_RUNNING_TREADMILL,
            ExerciseSessionRecord.EXERCISE_TYPE_HIKING,
            ExerciseSessionRecord.EXERCISE_TYPE_OTHER_WORKOUT,
        )
        types.forEach { assertNotNull("$it", SameWalk.recordedElsewhere(min(0), min(40), listOf(watch(0, 40, it)))) }
        assertNull(SameWalk.recordedElsewhere(min(0), min(40), listOf(watch(0, 40, ExerciseSessionRecord.EXERCISE_TYPE_BIKING))))
        // Our own session is never "another app".
        val ours = SessionSpan(min(0), min(40), ExerciseSessionRecord.EXERCISE_TYPE_WALKING, ours = true)
        assertNull(SameWalk.recordedElsewhere(min(0), min(40), listOf(ours)))
    }

    @Test
    fun theCloudIdComesOnlyFromAWalkSessionId() {
        assertEquals("abc", SameWalk.cloudId("neon-strider:abc:session"))
        assertNull(SameWalk.cloudId("neon-strider:abc:distance"))
        assertNull(SameWalk.cloudId("garmin:abc:session"))
        assertNull(SameWalk.cloudId("neon-strider::session"))
        assertNull(SameWalk.cloudId(null))
    }

    @Test
    fun aWalkTheWatchAlreadySentIsLeftToIt() = runTest {
        val store = FakeHealthStore()
        val walk = SampleHaven.healthWalk("c1")
        val start = Instant.ofEpochMilli(walk.startMs)
        // The watch started 3 minutes before the belt and stopped with it.
        store.others += SessionSpan(start.minusSeconds(180), Instant.ofEpochMilli(walk.endMs), ExerciseSessionRecord.EXERCISE_TYPE_RUNNING_TREADMILL, ours = false)
        val sender = BioFeedSender(store, zone)
        assertFalse(sender.send(walk))
        assertTrue(store.records.isEmpty())
        // Another walk that day, with no watch, goes as before.
        val later = walk.later("c2", 4)
        assertTrue(sender.send(later))
        assertEquals(5, store.records.size)
    }

    @Test
    fun aWatchThatSyncsLaterTakesTheWalkBackFromBioFeed() = runTest {
        val store = FakeHealthStore()
        val sender = BioFeedSender(store, zone)
        val walk = SampleHaven.healthWalk("c1")
        val other = walk.later("c2", 3)
        assertTrue(sender.send(walk))
        assertTrue(sender.send(other))
        assertEquals(10, store.records.size)
        val now = Instant.ofEpochMilli(other.endMs).plusSeconds(3_600)
        // Nothing from a watch yet: nothing taken back.
        assertEquals(0, sender.takeBack(now.minus(SameWalk.LOOK_BACK), now))
        // The watch's copy of the first walk arrives.
        store.others += SessionSpan(Instant.ofEpochMilli(walk.startMs), Instant.ofEpochMilli(walk.endMs), ExerciseSessionRecord.EXERCISE_TYPE_WALKING, ours = false)
        assertEquals(1, sender.takeBack(now.minus(SameWalk.LOOK_BACK), now))
        assertTrue(store.records.keys.none { it.contains(":c1:") })
        assertEquals(5, store.records.size)
        // Sending it again (an edit on the PC) still leaves it to the watch.
        assertFalse(sender.send(walk.copy(version = 20)))
        assertTrue(store.records.keys.none { it.contains(":c1:") })
    }

    @Test
    fun aFailedReadSendsNothing() = runTest {
        val store = FakeHealthStore().apply { readFails = true }
        val sender = BioFeedSender(store, zone)
        assertThrows(SameWalkCheckFailed::class.java) { kotlinx.coroutines.runBlocking { sender.send(SampleHaven.healthWalk()) } }
        assertTrue(store.records.isEmpty())
    }
}
