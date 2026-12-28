package com.freshbreweddesign.neonstrider.haven

import com.freshbreweddesign.neonstrider.ui.screens.HistoryWords
import org.junit.Assert.assertEquals
import org.junit.Test

class HistoryWordsTest {
    @Test
    fun aWalkReadsAsOneSentence() {
        assertEquals("2.41 km in 32:10, 3120 steps.", HistoryWords.walk(SampleHaven.walks.first { it.cloudId == "w4" }))
        assertEquals("Recorded on Desk PC.", HistoryWords.device("Desk PC"))
        assertEquals("Recorded on another device.", HistoryWords.device(""))
        assertEquals("Recorded on the phone.", HistoryWords.device("", here = true))
    }

    @Test
    fun beltServiceReadsAsAWholePercent() {
        assertEquals("73", HistoryWords.beltShare(SampleHaven.belt.progress))
        assertEquals("104", HistoryWords.beltShare(SampleHaven.beltDue.progress))
        assertEquals("0", HistoryWords.beltShare(0f))
    }

    @Test
    fun beltServiceGoesOverTheWalksOnlyWithSomethingToSay() {
        assertEquals(false, HistoryWords.beltOverWalks(SampleHaven.belt, null))
        assertEquals(true, HistoryWords.beltOverWalks(SampleHaven.beltDue, null))
        assertEquals(true, HistoryWords.beltOverWalks(SampleHaven.belt.copy(waiting = true), null))
        assertEquals(true, HistoryWords.beltOverWalks(SampleHaven.belt, "Could not save."))
    }

    @Test
    fun historySaysWhetherHealthConnectHasTheWalks() {
        val on = HavenUi(haven = SampleHaven.signedIn, totals = SampleHaven.totals)
        fun waiting(n: Int) = on.copy(haven = on.haven.copy(bioFeedWaiting = n))
        assertEquals("Today's walks are in Health Connect.", HistoryWords.health(on))
        assertEquals("1 walk waits for Health Connect.", HistoryWords.health(waiting(1)))
        assertEquals("3 walks wait for Health Connect.", HistoryWords.health(waiting(3)))
        // A problem comes first: it is why they wait.
        assertEquals("Health Connect needs an update.", HistoryWords.health(waiting(3).copy(healthNote = "Health Connect needs an update.")))
        // Nothing to say: no walk today, or BIO_FEED off.
        assertEquals(null, HistoryWords.health(on.copy(totals = HavenTotals())))
        assertEquals(null, HistoryWords.health(waiting(3).copy(haven = on.haven.copy(bioFeedOn = false, bioFeedWaiting = 3))))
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
        assertEquals("Sent 3 walks to Health Connect. 1 was already there from another app.", HavenWords.sent(3, 1))
        assertEquals("Sent no walks. 2 were already there from another app.", HavenWords.sent(0, 2))
    }

    @Test
    fun phoneWalksWaitingToUploadAreCounted() {
        assertEquals(null, HavenWords.uploads(0))
        assertEquals("1 phone walk waits to upload.", HavenWords.uploads(1))
        assertEquals("3 phone walks wait to upload.", HavenWords.uploads(3))
    }
}
