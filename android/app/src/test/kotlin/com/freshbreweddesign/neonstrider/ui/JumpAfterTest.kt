package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.DeckPress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class JumpAfterTest {
    @Test
    fun runOpensLiveOnceTheEngineTookIt() {
        assertEquals(WidgetJump(Tab.LIVE, null, 7), jumpAfter(DeckPress.ProgramRun(1), taken = true, seq = 7))
    }

    @Test
    fun aRefusedRunStaysWhereItsReasonShows() {
        assertNull(jumpAfter(DeckPress.ProgramRun(1), taken = false, seq = 7))
    }

    @Test
    fun otherPressesKeepTheTab() {
        for (press in listOf(DeckPress.ToggleStart, DeckPress.Stop, DeckPress.ProgramSkip, DeckPress.ProgramEnd)) {
            assertNull(jumpAfter(press, taken = true, seq = 7))
        }
    }
}
