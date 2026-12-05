package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.BeltStatus
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Test

class NotificationWordsTest {
    private val linked = SampleSnapshots.Links.linked

    private fun withLink(s: DeckSnapshot) = s.copy(link = s.link.copy(phone = linked))

    /** Every press that could start or resume the belt. */
    private val starts = setOf(
        DeckPress.Start,
        DeckPress.ToggleStart,
        DeckPress.ProgramResume,
        DeckPress.ProgramSkip,
    )

    @Test
    fun aWalkShowsItsTimeDistanceAndSpeed() {
        val s = withLink(SampleSnapshots.walking)
        assertEquals("LINKED // FS-ARES", NotificationWords.title(s))
        assertEquals("TIME 23:41 // DIST 1.38 km // SPEED 3.5 km/h", NotificationWords.text(s))
        assertEquals(
            listOf(NotificationAction("STASIS", DeckPress.Pause), NotificationAction("DUMP", DeckPress.Stop)),
            NotificationWords.actions(s),
        )
    }

    @Test
    fun aWalkingProgramOffersHoldNextAndEnd() {
        val s = withLink(SampleSnapshots.programRunning)
        assertEquals(listOf("HOLD", "NEXT", "END"), NotificationWords.actions(s).map { it.word })
        assertEquals("BRISK // STEP 2/3 3:12 left // SPEED 5.0 km/h", NotificationWords.text(s))
    }

    @Test
    fun aProgramWaitingOffersGoAsTheMainButtonDoes() {
        val s = withLink(SampleSnapshots.programWaiting)
        val actions = NotificationWords.actions(s)
        assertEquals(listOf("GO", "NEXT", "END"), actions.map { it.word })
        assertEquals(LiveWords.mainButton(s).press, actions.first().press)
    }

    @Test
    fun aManualWalkNeverOffersAStart() {
        val states = listOf(
            SampleSnapshots.offline,
            SampleSnapshots.idle,
            SampleSnapshots.walking,
            SampleSnapshots.walking.copy(belt = SampleSnapshots.walking.belt.copy(status = BeltStatus.PAUSED)),
        ).map(::withLink)
        for (s in states) {
            assertFalse(NotificationWords.actions(s).any { it.press in starts || it.press is DeckPress.SetSpeed })
        }
        // A paused belt offers DUMP only, never RE-JACK.
        val paused = states.last()
        assertEquals(listOf("DUMP"), NotificationWords.actions(paused).map { it.word })
    }

    @Test
    fun aRunningProgramsOnlyStartIsGoAndOnlyWhileItWaits() {
        val s = withLink(SampleSnapshots.programRunning)
        assertFalse(NotificationWords.actions(s).any { it.word == "GO" })
    }

    @Test
    fun offlineShowsTheLinkAndItsProblem() {
        val s = SampleSnapshots.offline.copy(
            link = SampleSnapshots.offline.link.copy(phone = SampleSnapshots.Links.relinkBusy),
        )
        assertEquals("RELINK 30S // treadmill offline", NotificationWords.title(s))
        assertEquals("Your treadmill did not take the link.", NotificationWords.text(s))
        assertEquals(emptyList<NotificationAction>(), NotificationWords.actions(s))
        assertNull(NotificationWords.text(withLink(SampleSnapshots.idle)))
    }
}
