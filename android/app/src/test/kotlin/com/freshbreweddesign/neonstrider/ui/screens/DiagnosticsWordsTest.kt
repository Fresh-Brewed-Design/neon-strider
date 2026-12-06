package com.freshbreweddesign.neonstrider.ui.screens

import com.freshbreweddesign.neonstrider.deck.DeckProfileUi
import com.freshbreweddesign.neonstrider.deck.SampleDiagnostics
import com.freshbreweddesign.neonstrider.deck.TrafficUi
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class DiagnosticsWordsTest {
    @Test
    fun aLearnedProfileReadsAsSentences() {
        assertEquals(
            listOf(
                "18 speeds learned, 0.6 to 4.0 km/h.",
                "Skips 1.5 km/h.",
                "6 incline levels learned, top level 12.",
                "Skips level 7.",
            ),
            profileLines(SampleDiagnostics.learned.deckProfile),
        )
    }

    @Test
    fun anEmptyProfileSaysWhatFillsIt() {
        assertTrue(profileLines(DeckProfileUi.NONE).single().startsWith("Nothing learned yet."))
    }

    @Test
    fun theRecorderSaysWhereTheFileIs() {
        assertTrue(trafficLines(TrafficUi.NONE).single().startsWith("Off."))
        val lines = trafficLines(SampleDiagnostics.recording.traffic)
        assertEquals("Recording: 812 packets, 95 KB, 1:04.", lines[0])
        assertEquals("traffic-2026-12-06_09-14-02.jsonl", lines[1])
    }
}
