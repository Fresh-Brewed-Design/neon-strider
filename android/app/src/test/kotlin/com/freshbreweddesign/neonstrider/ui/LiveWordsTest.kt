package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.BeltStatus
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.LinkState
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class LiveWordsTest {
    @Test
    fun linkWordsMatchTheDesktop() {
        assertEquals(Label("NO_CARRIER", "treadmill offline"), LiveWords.link(SampleSnapshots.offline))
        assertEquals(Label("LINKED", null), LiveWords.link(SampleSnapshots.idle))
        val quiet = SampleSnapshots.idle.copy(link = LinkState(connected = true, awaitingFirstFrame = true))
        assertEquals("NO SIGNAL", LiveWords.link(quiet).word)
    }

    @Test
    fun aStillBeltOffersEngage() {
        val words = LiveWords.mainButton(SampleSnapshots.idle)
        assertEquals("ENGAGE", words.word)
        assertEquals(DeckPress.ToggleStart, words.press)
    }

    @Test
    fun aMovingBeltOffersStasisAndAPausedOneReJack() {
        assertEquals("STASIS", LiveWords.mainButton(SampleSnapshots.walking).word)
        val paused = SampleSnapshots.walking.copy(belt = SampleSnapshots.walking.belt.copy(status = BeltStatus.PAUSED))
        assertEquals("RE-JACK", LiveWords.mainButton(paused).word)
    }

    @Test
    fun aWalkingProgramHoldsAndAWaitingOneGoes() {
        val hold = LiveWords.mainButton(SampleSnapshots.programRunning)
        assertEquals("HOLD", hold.word)
        assertEquals(DeckPress.ProgramPause, hold.press)

        val go = LiveWords.mainButton(SampleSnapshots.programWaiting)
        assertEquals("GO", go.word)
        assertEquals("start belt", go.plain)
    }

    @Test
    fun aRestOnAStillBeltOffersTheNextCycle() {
        val s = SampleSnapshots.programWaiting.let {
            it.copy(
                belt = it.belt.copy(status = BeltStatus.STOPPED),
                program = it.program?.copy(paused = false, waiting = false, resting = true),
            )
        }
        assertEquals(PressWords("GO", "start cycle", DeckPress.ToggleStart), LiveWords.mainButton(s))
        assertEquals("CYCLE_REST", LiveWords.step(s.program!!))
    }

    @Test
    fun dumpNeedsALinkAndABeltToStop() {
        assertTrue(LiveWords.canDump(SampleSnapshots.walking))
        assertFalse(LiveWords.canDump(SampleSnapshots.idle))
        assertFalse(LiveWords.canDump(SampleSnapshots.offline))
    }

    @Test
    fun stepLines() {
        val p = SampleSnapshots.programRunning.program!!
        assertEquals("STEP 2/3", LiveWords.step(p))
        assertEquals("3:12 left", LiveWords.timeLeft(p))
        assertNull(LiveWords.timeLeft(p.copy(secondsRemaining = null)))
    }

    @Test
    fun withHardwareLinkOnTheLinkSpeaksNeonCoresWords() {
        val busy = SampleSnapshots.offline.copy(
            link = SampleSnapshots.offline.link.copy(phone = SampleSnapshots.Links.relinkBusy),
        )
        assertEquals(Label("RELINK 30S", "treadmill offline"), LiveWords.link(busy))
        assertEquals("Your treadmill did not take the link.", LiveWords.offline(busy))
        assertEquals("Turn on HARDWARE_LINK under System, LABS.", LiveWords.offline(SampleSnapshots.offline))
        assertEquals(null, LiveWords.offline(SampleSnapshots.idle))
    }
}
