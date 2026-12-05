package com.freshbreweddesign.neonstrider.strava

import android.content.Context

/**
 * Strava faked in Kotlin: CONNECT signs in at once as a sample athlete, and
 * a pass sends the one phone walk the sample History shows waiting, and
 * [MockStravaUploads] marks it on Strava there.
 */
class MockStravaGateway(private val uploads: MockStravaUploads = MockStravaUploads()) : StravaGateway {
    private var s = StravaState()

    override val fake = true

    override fun state(): StravaState = s

    override fun setLabs(on: Boolean): String? {
        s = s.copy(labsOn = on, authorizing = false)
        return null
    }

    override fun setAutoSync(on: Boolean): String? {
        s = s.copy(autoSync = on, waiting = if (on) 1 else 0, error = null, retry = null)
        return null
    }

    override fun saveApp(clientId: String, clientSecret: String): String? {
        if (clientId.isBlank() || clientSecret.isBlank()) return "Enter both the client ID and the client secret."
        s = s.copy(clientId = clientId.trim(), hasApp = true)
        return null
    }

    override fun connectUrl(): Opened {
        if (!s.labsOn) return Opened(null, "Switch STRAVA on in Labs first.")
        if (!s.hasApp) return Opened(null, "Save your Strava API app's client ID and secret first.")
        s = s.copy(authorizing = true)
        return Opened("mock", null)
    }

    override fun cancelConnect() {
        s = s.copy(authorizing = false)
    }

    override fun finishConnect(redirect: String): String? {
        s = s.copy(authorizing = false, connected = true, athlete = "Ada Walker", result = "Connected to Strava as Ada Walker.")
        return null
    }

    override fun disconnect() {
        s = s.copy(connected = false, athlete = null, result = "Disconnected from Strava.", error = null, retry = null)
    }

    override fun upload(manual: Boolean): String? {
        if (!s.labsOn || !s.autoSync || !s.connected) {
            return if (manual) "Switch Strava auto-sync on first." else null
        }
        if (s.waiting == 0) {
            if (manual) s = s.copy(result = "No phone walk waits for Strava.")
            return null
        }
        uploads.sendWaiting()
        s = s.copy(waiting = 0, result = "Uploaded 1.16 km to Strava.", error = null, retry = null)
        return null
    }

    override fun scheduleAfterWalk(mergeMinutes: Int) = Unit
}

fun createStravaGateway(context: Context? = null): StravaGateway = MockStravaGateway(MockStravaUploads.app)
