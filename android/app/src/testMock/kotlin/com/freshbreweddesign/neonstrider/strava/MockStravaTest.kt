package com.freshbreweddesign.neonstrider.strava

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
}
