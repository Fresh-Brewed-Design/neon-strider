package com.freshbreweddesign.neonstrider.strava

import com.freshbreweddesign.neonstrider.haven.StravaMark
import com.freshbreweddesign.neonstrider.ui.screens.HistoryWords
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class StravaWordsTest {
    private val connected = StravaState(labsOn = true, autoSync = true, hasApp = true, connected = true)

    @Test
    fun onlyTheThreeSwitchesTogetherUpload() {
        assertTrue(StravaWords.syncs(connected))
        assertFalse(StravaWords.syncs(connected.copy(labsOn = false)))
        assertFalse(StravaWords.syncs(connected.copy(autoSync = false)))
        assertFalse(StravaWords.syncs(connected.copy(connected = false)))
    }

    @Test
    fun theAccountLineSaysWhatComesNext() {
        assertEquals("Save your Strava API app first.", StravaWords.account(StravaState()))
        assertEquals("Strava is not connected.", StravaWords.account(StravaState(hasApp = true)))
        assertEquals("Waiting for Strava's sign-in.", StravaWords.account(StravaState(hasApp = true, authorizing = true)))
        assertEquals("Connected as Ada Walker.", StravaWords.account(connected.copy(athlete = "Ada Walker")))
        assertEquals("Connected to Strava.", StravaWords.account(connected))
    }

    @Test
    fun countsReadAsSentences() {
        assertNull(StravaWords.waiting(0))
        assertEquals("1 phone walk waits for Strava.", StravaWords.waiting(1))
        assertEquals("3 phone walks wait for Strava.", StravaWords.waiting(3))
        assertEquals("A walk goes 10 min after it ends.", StravaWords.after(10))
        assertEquals("A walk goes 1 min after it ends.", StravaWords.after(1))
    }

    @Test
    fun longerMessagesTakeOneLineASentence() {
        assertEquals(
            listOf("Can't reach Strava.", "Check your internet connection."),
            StravaWords.lines("Can't reach Strava. Check your internet connection."),
        )
        assertEquals(listOf("Uploaded 2.41 km to Strava."), StravaWords.lines("Uploaded 2.41 km to Strava."))
    }

    @Test
    fun historySaysEachWalksStravaState() {
        assertEquals("On Strava.", HistoryWords.strava(StravaMark.UPLOADED))
        assertEquals("Waits for Strava.", HistoryWords.strava(StravaMark.WAITING))
        assertNull(HistoryWords.strava(StravaMark.NONE))
    }

    @Test
    fun aRedirectIsTakenOnce() {
        StravaRedirects.post("neonstrider://localhost/strava?state=s&code=c")
        assertEquals("neonstrider://localhost/strava?state=s&code=c", StravaRedirects.take())
        assertNull(StravaRedirects.take())
    }
}
