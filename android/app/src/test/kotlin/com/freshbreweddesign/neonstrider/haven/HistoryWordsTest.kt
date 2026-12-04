package com.freshbreweddesign.neonstrider.haven

import com.freshbreweddesign.neonstrider.ui.screens.HistoryWords
import org.junit.Assert.assertEquals
import org.junit.Test

class HistoryWordsTest {
    @Test
    fun aWalkReadsAsOneSentence() {
        assertEquals("2.41 km in 32:10, 3120 steps.", HistoryWords.walk(SampleHaven.walks[0]))
        assertEquals("Recorded on Desk PC.", HistoryWords.device("Desk PC"))
        assertEquals("Recorded on another device.", HistoryWords.device(""))
    }

    @Test
    fun theWeekCountsItsWalks() {
        assertEquals("11.84 km in 2:37:10 over 4 walks.", HistoryWords.week(SampleHaven.totals))
        assertEquals("1.00 km in 10:00 over 1 walk.", HistoryWords.week(HavenTotals(weekM = 1000.0, weekS = 600, weekWalks = 1)))
    }

    @Test
    fun sendHistoryCountsAsItGoes() {
        assertEquals("Sending walk 3 of 40.", HavenWords.sending(3, 40))
        assertEquals("Sent 1 walk to Health Connect.", HavenWords.sent(1))
        assertEquals("No walks between the picked dates.", HavenWords.sent(0))
    }
}
