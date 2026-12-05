package com.freshbreweddesign.neonstrider.strava

import com.freshbreweddesign.neonstrider.haven.MockHavenGateway
import com.freshbreweddesign.neonstrider.haven.StravaMark
import com.freshbreweddesign.neonstrider.ui.screens.HistoryWords
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MockStravaTest {
    @Test
    fun theMockConnectsAndSendsTheWaitingWalkOnce() {
        val g = MockStravaGateway()
        assertNotNull(g.connectUrl().refusal)
        g.setLabs(true)
        assertEquals("Save your Strava API app's client ID and secret first.", g.connectUrl().refusal)
        assertNull(g.saveApp("12345", "secret"))
        val opened = g.connectUrl()
        assertNotNull(opened.url)
        assertTrue(g.state().authorizing)
        assertNull(g.finishConnect(opened.url!!))
        assertTrue(g.state().connected)
        g.setAutoSync(true)
        assertEquals(1, g.state().waiting)
        assertNull(g.upload(false))
        assertEquals(0, g.state().waiting)
        assertEquals("Uploaded 1.16 km to Strava.", g.state().result)
        assertNull(g.upload(true))
        assertEquals("No phone walk waits for Strava.", g.state().result)
    }

    @Test
    fun historyReadsTheSampleWalkAsOnStravaAfterTheUpload() {
        val uploads = MockStravaUploads()
        val haven = MockHavenGateway(uploads)
        haven.setLabs(true)
        haven.signInGoogle("t")
        haven.sync()
        fun mark() = haven.walks().first { it.cloudId == "w5" }.strava
        assertEquals("Waits for Strava.", HistoryWords.strava(mark()))
        val g = MockStravaGateway(uploads)
        g.setLabs(true)
        g.saveApp("12345", "secret")
        g.finishConnect(g.connectUrl().url!!)
        g.setAutoSync(true)
        assertNull(g.upload(true))
        assertEquals("On Strava.", HistoryWords.strava(mark()))
        assertEquals(StravaMark.UPLOADED, haven.walks().first { it.cloudId == "w4" }.strava)
        assertEquals(StravaMark.NONE, haven.walks().first { it.cloudId == "w3" }.strava)
    }
}
