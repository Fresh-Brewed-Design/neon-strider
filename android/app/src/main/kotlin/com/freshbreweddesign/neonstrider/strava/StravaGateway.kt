package com.freshbreweddesign.neonstrider.strava

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The door between the UI and Strava on the phone (#582). The `real`
 * flavor implements it over neon-core's `Strava` (UniFFI): the sign-in,
 * the token set in the Keystore and the upload pass are Rust's. The `mock`
 * flavor fakes it, so the screens run with no native library.
 *
 * Calls that wait on the network ([finishConnect], [disconnect], [upload])
 * block: call them off the main thread.
 */
interface StravaGateway {
    /** The flavor fakes Strava: CONNECT signs in at once, with no browser. */
    val fake: Boolean

    fun state(): StravaState

    /** STRAVA's Labs switch. Null when saved, else why not in words. */
    fun setLabs(on: Boolean): String?

    /** The phone's auto-sync. Null when saved, else why not in words. */
    fun setAutoSync(on: Boolean): String?

    /** SAVE APP: the user's own Strava API app. Null when saved, else why not in words. */
    fun saveApp(clientId: String, clientSecret: String): String?

    /** CONNECT: Strava's sign-in page to open, or why not in words. */
    fun connectUrl(): Opened

    fun cancelConnect()

    /** Strava's redirect to the app. Null when connected, else why not in words. */
    fun finishConnect(redirect: String): String?

    fun disconnect()

    /** One pass; [manual] is UPLOAD NOW. Null when it went through, else why not in words. */
    fun upload(manual: Boolean): String?

    /** A walk ended: one pass once its merge window has passed, even with the app closed. */
    fun scheduleAfterWalk(mergeMinutes: Int)
}

/** CONNECT's answer: the page to open, or a refusal. */
data class Opened(val url: String?, val refusal: String?)

/** Strava on the phone as neon-core words it (`StravaView`). */
data class StravaState(
    val labsOn: Boolean = false,
    val autoSync: Boolean = false,
    val clientId: String? = null,
    val hasApp: Boolean = false,
    val connected: Boolean = false,
    val athlete: String? = null,
    val authorizing: Boolean = false,
    val busy: String? = null,
    val result: String? = null,
    val error: String? = null,
    val retry: String? = null,
    val waiting: Int = 0,
    val mergeMinutes: Int = 10,
)

/**
 * Strava's redirect, handed from the activity Android opens for
 * `neonstrider://localhost/strava` to the screen that waits for it.
 */
object StravaRedirects {
    private val pending = MutableStateFlow<String?>(null)
    val next: StateFlow<String?> = pending.asStateFlow()

    fun post(uri: String) {
        pending.value = uri
    }

    /** The redirect, once: null after the first take. */
    fun take(): String? = pending.value.also { pending.value = null }
}
