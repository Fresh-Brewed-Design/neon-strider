package com.freshbreweddesign.neonstrider.strava

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** What the STRAVA panel shows. */
data class StravaUi(
    val state: StravaState = StravaState(),
    /** A connect or an upload waits on Strava. */
    val working: Boolean = false,
    /** A refusal under the buttons that sent it. */
    val note: String? = null,
)

/**
 * Strava on the phone for the screens. Network calls run on [io]; the
 * sign-in and the uploads are neon-core's. While the app is on screen a
 * pass runs every [PASS_EVERY_MS] (the desktop's minute), so a walk goes
 * once its merge window has passed; with the app closed the gateway's
 * scheduled work does the same. [onUploaded] runs after a pass sent a walk
 * (History and DATA_HAVEN take its Strava id).
 */
class StravaViewModel(
    private val gateway: StravaGateway,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(StravaUi())
    val ui: StateFlow<StravaUi> = state.asStateFlow()

    val fake: Boolean get() = gateway.fake

    var onUploaded: () -> Unit = {}

    private var ticking: Job? = null

    init {
        viewModelScope.launch { reload() }
    }

    private suspend fun reload() {
        val s = withContext(io) { gateway.state() }
        state.update { it.copy(state = s) }
    }

    /** Run [call] off the main thread; its refusal shows under the panel's buttons. */
    private fun act(call: () -> String?, after: suspend () -> Unit = {}) {
        viewModelScope.launch {
            state.update { it.copy(working = true, note = null) }
            val note = withContext(io) { call() }
            state.update { it.copy(working = false, note = note) }
            reload()
            if (note == null) after()
        }
    }

    fun setLabs(on: Boolean) = act({ gateway.setLabs(on) })

    fun setAutoSync(on: Boolean) = act({ gateway.setAutoSync(on) }, after = { if (on) pass(manual = false) })

    fun saveApp(clientId: String, clientSecret: String) = act({ gateway.saveApp(clientId, clientSecret) })

    /** CONNECT: [open] shows Strava's sign-in page; the mock signs in at once. */
    fun connect(open: (String) -> Unit) {
        viewModelScope.launch {
            state.update { it.copy(note = null) }
            val opened = withContext(io) { gateway.connectUrl() }
            reload()
            when {
                opened.refusal != null -> state.update { it.copy(note = opened.refusal) }
                gateway.fake -> redirect(opened.url.orEmpty())
                opened.url != null -> open(opened.url)
            }
        }
    }

    /** Android could not open Strava's page. */
    fun openFailed() {
        gateway.cancelConnect()
        state.update { it.copy(note = "The phone has no browser to open Strava.") }
        viewModelScope.launch { reload() }
    }

    fun cancelConnect() {
        gateway.cancelConnect()
        viewModelScope.launch { reload() }
    }

    /** Strava sent the phone back to the app. */
    fun redirect(uri: String) = act({ gateway.finishConnect(uri) })

    fun disconnect() = act({
        gateway.disconnect()
        null
    })

    /** UPLOAD NOW. */
    fun uploadNow() {
        viewModelScope.launch { pass(manual = true) }
    }

    /** A walk on the phone was saved: it goes once its merge window has passed. */
    fun walkSaved() {
        viewModelScope.launch {
            reload()
            val s = state.value.state
            if (StravaWords.syncs(s)) gateway.scheduleAfterWalk(s.mergeMinutes)
        }
    }

    private suspend fun pass(manual: Boolean) {
        if (!manual && !StravaWords.syncs(state.value.state)) return
        state.update { it.copy(working = true, note = null) }
        val before = state.value.state.waiting
        val note = withContext(io) { gateway.upload(manual) }
        state.update { it.copy(working = false, note = if (manual) note else null) }
        reload()
        if (note == null && state.value.state.waiting < before) onUploaded()
    }

    /** The app on screen or not: a pass every [PASS_EVERY_MS] while it is. */
    fun setForeground(visible: Boolean) {
        ticking?.cancel()
        ticking = null
        if (!visible) return
        // Back from Strava's page: the redirect may already be waiting.
        StravaRedirects.take()?.let { redirect(it) }
        ticking = viewModelScope.launch {
            while (isActive) {
                reload()
                pass(manual = false)
                delay(PASS_EVERY_MS)
            }
        }
    }

    override fun onCleared() {
        ticking?.cancel()
    }

    companion object {
        /**
         * The desktop worker's minute. A pass with nothing due reads the
         * phone's database only, so it costs no network.
         */
        const val PASS_EVERY_MS = 60 * 1000L
    }
}

/** The STRAVA panel's sentences that count, and when the phone uploads. */
object StravaWords {
    /** Auto-sync will send walks: STRAVA on, auto-sync on, connected. */
    fun syncs(s: StravaState): Boolean = s.labsOn && s.autoSync && s.connected

    /** The account line. */
    fun account(s: StravaState): String = when {
        !s.hasApp -> "Save your Strava API app first."
        s.authorizing -> "Waiting for Strava's sign-in."
        !s.connected -> "Strava is not connected."
        s.athlete != null -> "Connected as ${s.athlete}."
        else -> "Connected to Strava."
    }

    /** Phone walks waiting, or null when none waits. */
    fun waiting(n: Int): String? = when {
        n <= 0 -> null
        n == 1 -> "1 phone walk waits for Strava."
        else -> "$n phone walks wait for Strava."
    }

    /** One sentence a line: Strava's longer messages split at each full stop. */
    fun lines(text: String): List<String> =
        text.split(Regex("""(?<=[.!?])\s+""")).map { it.trim() }.filter { it.isNotEmpty() }

    /** When a walk goes after it ends. */
    fun after(minutes: Int): String =
        if (minutes == 1) "A walk goes 1 min after it ends." else "A walk goes $minutes min after it ends."
}
