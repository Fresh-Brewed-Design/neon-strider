package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.BeltStatus
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class TileWordsTest {
    private fun withLink(s: DeckSnapshot) = s.copy(link = s.link.copy(phone = SampleSnapshots.Links.linked))

    @Test
    fun withNoDeckTheTileSaysOffline() {
        assertEquals(TileView("NO_CARRIER", "treadmill offline", active = false, press = null), TileWords.tile(null))
    }

    @Test
    fun linkedAndStillItNamesTheTreadmillAndOpensLive() {
        assertEquals(TileView("LINKED", "FS-ARES", active = true, press = null), TileWords.tile(withLink(SampleSnapshots.idle)))
    }

    @Test
    fun duringAWalkItShowsTheKmAndPauses() {
        assertEquals(
            TileView("LINKED", "1.38 km", active = true, press = DeckPress.Pause),
            TileWords.tile(withLink(SampleSnapshots.walking)),
        )
        assertEquals(DeckPress.ProgramPause, TileWords.tile(withLink(SampleSnapshots.programRunning)).press)
    }

    @Test
    fun itNeverStartsTheBelt() {
        val paused = SampleSnapshots.walking.copy(belt = SampleSnapshots.walking.belt.copy(status = BeltStatus.PAUSED))
        for (s in listOf(paused, SampleSnapshots.programWaiting, SampleSnapshots.idle, SampleSnapshots.offline)) {
            assertNull(TileWords.tile(withLink(s)).press)
        }
        val all = listOf(SampleSnapshots.walking, SampleSnapshots.programRunning, paused, SampleSnapshots.programWaiting)
        assertTrue(all.mapNotNull { TileWords.tile(withLink(it)).press }.all { it == DeckPress.Pause || it == DeckPress.ProgramPause })
    }
}
