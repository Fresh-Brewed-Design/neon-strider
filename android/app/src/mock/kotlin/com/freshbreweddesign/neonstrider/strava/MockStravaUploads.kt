package com.freshbreweddesign.neonstrider.strava

import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.haven.StravaMark
import com.freshbreweddesign.neonstrider.haven.WalkEntry

/**
 * Which sample walks the mock Strava has taken, shared by the mock Strava
 * gateway (which sends them) and the mock DATA_HAVEN gateway (whose History
 * shows them as on Strava). Each pair of gateways gets its own copy; the
 * factories hand the app's gateways one shared copy.
 */
class MockStravaUploads {
    private val sent = mutableSetOf<String>()

    /** The mock's upload: every sample walk that waits goes to Strava. */
    fun sendWaiting() {
        sent += SampleHaven.walks.filter { it.strava == StravaMark.WAITING }.map { it.cloudId }
    }

    /** [walks] with the sent ones marked as on Strava. */
    fun mark(walks: List<WalkEntry>): List<WalkEntry> =
        walks.map { if (it.cloudId in sent) it.copy(strava = StravaMark.UPLOADED) else it }

    companion object {
        /** The one copy the running mock app's gateways share. */
        val app = MockStravaUploads()
    }
}
