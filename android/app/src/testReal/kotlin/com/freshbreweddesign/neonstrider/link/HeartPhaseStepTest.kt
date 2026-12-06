package com.freshbreweddesign.neonstrider.link

import com.freshbreweddesign.neonstrider.core.LinkFailure
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** HEART_LINK's transport steps: their time limits and what a drop or a timeout reports. */
class HeartPhaseStepTest {
    @Test
    fun theFindLastsAsLongAsNeonCoreAsked() {
        assertEquals(5_000L, HeartPhaseStep.limitMs(HeartPhaseStep.FINDING, 5_000L))
        assertEquals(GattTransport.CONNECT_LIMIT_MS, HeartPhaseStep.limitMs(HeartPhaseStep.CONNECTING, 5_000L))
        assertNull(HeartPhaseStep.limitMs(HeartPhaseStep.LINKED, 5_000L))
        assertNull(HeartPhaseStep.limitMs(HeartPhaseStep.IDLE, 5_000L))
    }

    @Test
    fun aWatchNeverSeenOrNeverTakingTheLinkIsNotBroadcasting() {
        assertEquals(LinkFailure.NOT_FOUND, HeartPhaseStep.failureOnTimeout(HeartPhaseStep.FINDING))
        assertEquals(LinkFailure.BUSY, HeartPhaseStep.failureOnTimeout(HeartPhaseStep.CONNECTING))
        assertEquals(LinkFailure.TIMEOUT, HeartPhaseStep.failureOnTimeout(HeartPhaseStep.DISCOVERING))
    }

    @Test
    fun aLinkedSensorGoingAwayIsNoFailure() {
        assertNull(HeartPhaseStep.failureOnDrop(HeartPhaseStep.LINKED))
        assertEquals(LinkFailure.BUSY, HeartPhaseStep.failureOnDrop(HeartPhaseStep.CONNECTING))
        assertEquals(LinkFailure.TIMEOUT, HeartPhaseStep.failureOnDrop(HeartPhaseStep.SUBSCRIBING))
    }

    @Test
    fun aSensorThatTurnsTheLinkAwayIsBondedNextTime() {
        assertTrue(HeartPhaseStep.turnedAway(HeartPhaseStep.CONNECTING, LinkFailure.BUSY))
        assertTrue(HeartPhaseStep.turnedAway(HeartPhaseStep.SUBSCRIBING, LinkFailure.OTHER))
        assertFalse(HeartPhaseStep.turnedAway(HeartPhaseStep.FINDING, LinkFailure.NOT_FOUND))
        assertFalse(HeartPhaseStep.turnedAway(HeartPhaseStep.DISCOVERING, LinkFailure.NO_SERVICE))
    }
}
