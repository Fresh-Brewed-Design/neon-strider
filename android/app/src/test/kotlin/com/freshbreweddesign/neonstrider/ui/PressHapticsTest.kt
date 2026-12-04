package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

class PressHapticsTest {
    @Test
    fun only_the_belt_and_program_presses_tap() {
        for (word in PressHaptics.WORDS) assertNotNull(word, PressHaptics.of(word))
        for (word in listOf("HOLD", "RE-JACK", "DUMP", "NEXT", "SCAN", "CONNECT", "FORGET", "SYNC")) {
            assertNull(word, PressHaptics.of(word))
        }
    }

    @Test
    fun the_live_main_button_words_match() {
        assertEquals("ENGAGE", LiveWords.mainButton(SampleSnapshots.idle).word)
        assertNotNull(PressHaptics.of(LiveWords.mainButton(SampleSnapshots.idle).word))
        assertEquals("STASIS", LiveWords.mainButton(SampleSnapshots.walking).word)
        assertNotNull(PressHaptics.of(LiveWords.mainButton(SampleSnapshots.walking).word))
        assertNotNull(PressHaptics.of(LiveWords.end.word))
    }
}
