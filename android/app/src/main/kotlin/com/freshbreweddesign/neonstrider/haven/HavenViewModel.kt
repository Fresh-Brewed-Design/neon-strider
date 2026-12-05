package com.freshbreweddesign.neonstrider.haven

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import com.freshbreweddesign.neonstrider.bio.BioFeedSender
import com.freshbreweddesign.neonstrider.bio.HealthAvailability
import com.freshbreweddesign.neonstrider.bio.HealthPermissions
import com.freshbreweddesign.neonstrider.bio.HealthPort
import com.freshbreweddesign.neonstrider.bio.SameWalk
import com.freshbreweddesign.neonstrider.bio.SameWalkCheckFailed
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
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.ZoneId

/** What the System and History tabs show of DATA_HAVEN and BIO_FEED. */
data class HavenUi(
    val haven: HavenState = HavenState.OFF,
    val walks: List<WalkEntry> = emptyList(),
    val totals: HavenTotals = HavenTotals(),
    /** A sign-in or a sync is waiting on the network. */
    val busy: Boolean = false,
    /** A refusal or a problem under the account's buttons. */
    val accountNote: String? = null,
    /** Null until checked. */
    val health: HealthAvailability? = null,
    val healthGranted: Boolean = false,
    /** A problem under BIO_FEED's switch. */
    val healthNote: String? = null,
    /** SEND HISTORY's progress or result, under its button. */
    val sendNote: String? = null,
    val sending: Boolean = false,
)

/**
 * DATA_HAVEN and BIO_FEED for the screens. Network calls run on [io]; the
 * account, the pull and the walks are neon-core's. While the app is on
 * screen and signed in it syncs every [SYNC_EVERY_MS]; after a pass that
 * brought walks, BIO_FEED sends them to Health Connect.
 */
class HavenViewModel(
    private val gateway: HavenGateway,
    private val health: HealthPort,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(HavenUi())
    val ui: StateFlow<HavenUi> = state.asStateFlow()

    val fake: Boolean get() = gateway.fake
    val googleClientId: String? get() = gateway.googleClientId

    /** One BIO_FEED round at a time: a sync's sends, or SEND HISTORY. */
    private val feeding = Mutex()
    private var ticking: Job? = null

    init {
        viewModelScope.launch { reload(walks = true) }
    }

    private suspend fun reload(walks: Boolean) {
        val haven = withContext(io) { gateway.state() }
        val list = if (walks) withContext(io) { gateway.walks() } else state.value.walks
        val totals = withContext(io) { gateway.totals() }
        state.update { it.copy(haven = haven, walks = list, totals = totals) }
    }

    /** Run [call] off the main thread; its refusal shows under the account's buttons. */
    private fun account(call: () -> String?, thenSync: Boolean = false) {
        viewModelScope.launch {
            state.update { it.copy(busy = true, accountNote = null) }
            val note = withContext(io) { call() }
            state.update { it.copy(busy = false, accountNote = note) }
            reload(walks = true)
            if (note == null && thenSync) syncNow()
        }
    }

    fun setLabs(on: Boolean) = account({ gateway.setLabs(on) }, thenSync = on)

    fun signInGoogle(idToken: String) = account({ gateway.signInGoogle(idToken) }, thenSync = true)

    fun signInPassword(email: String, password: String) =
        account({ gateway.signInPassword(email, password) }, thenSync = true)

    fun scanned(payload: String) = account({ gateway.useScannedProject(payload) })

    fun useBuiltIn() = account({ gateway.useBuiltIn() })

    fun signOut() = account({
        gateway.signOut()
        null
    })

    /** A problem from Android (Credential Manager, the scanner), shown like a refusal. */
    fun note(sentence: String) = state.update { it.copy(accountNote = sentence) }

    /** SYNC, the timer, a sign-in: one pass (the phone's walks up, then the pull), then BIO_FEED. */
    fun syncNow() {
        viewModelScope.launch { pass() }
    }

    /**
     * A walk on the phone was saved (#559): History shows it, and while
     * signed in a pass sends it at once. Signed out it waits in neon-core's
     * outbox for the next pass.
     */
    fun walkSaved() {
        viewModelScope.launch {
            reload(walks = true)
            when {
                state.value.haven.account == Account.SIGNED_IN -> pass()
                state.value.haven.bioFeedOn -> feed()
            }
        }
    }

    private suspend fun pass() {
        state.update { it.copy(busy = true) }
        val note = withContext(io) { gateway.sync() }
        state.update { it.copy(busy = false) }
        reload(walks = true)
        if (note == null && state.value.haven.bioFeedOn) feed()
    }

    /** The app on screen or not: syncs every [SYNC_EVERY_MS] while it is. */
    fun setForeground(visible: Boolean) {
        ticking?.cancel()
        ticking = null
        if (!visible) return
        ticking = viewModelScope.launch {
            while (isActive) {
                if (state.value.haven.account == Account.SIGNED_IN) pass() else reload(walks = false)
                delay(SYNC_EVERY_MS)
            }
        }
        checkHealth()
    }

    // ---- BIO_FEED ----

    fun setBioFeed(on: Boolean) {
        viewModelScope.launch {
            val note = withContext(io) { gateway.setBioFeed(on) }
            state.update { it.copy(healthNote = note) }
            reload(walks = false)
            checkHealth()
        }
    }

    /** Health Connect's availability and the permissions held. */
    fun checkHealth() {
        viewModelScope.launch {
            val availability = health.availability()
            val granted = availability == HealthAvailability.AVAILABLE &&
                runCatching { health.granted().containsAll(HealthPermissions.NEEDED) }.getOrDefault(false)
            state.update {
                it.copy(health = availability, healthGranted = granted, healthNote = healthProblem(availability, granted, it.healthNote))
            }
        }
    }

    /** Android answered the permission request. */
    fun permissionsAnswered(granted: Set<String>) {
        state.update { it.copy(healthGranted = granted.containsAll(HealthPermissions.NEEDED)) }
        checkHealth()
        if (state.value.haven.bioFeedOn) viewModelScope.launch { feed() }
    }

    /** The mock's ALLOW: its fake Health Connect grants at once. */
    fun grantFake() {
        health.grantAll()
        permissionsAnswered(HealthPermissions.NEEDED)
    }

    /** True when Health Connect can take records now; else the reason shows under BIO_FEED. */
    private suspend fun healthReady(): Boolean {
        val availability = health.availability()
        val granted = availability == HealthAvailability.AVAILABLE &&
            runCatching { health.granted().containsAll(HealthPermissions.NEEDED) }.getOrDefault(false)
        state.update { it.copy(health = availability, healthGranted = granted) }
        val problem = healthProblem(availability, granted, null)
        if (problem != null) state.update { it.copy(healthNote = problem) }
        return problem == null
    }

    /** Send what waits: new and changed walks, and deletes. */
    private suspend fun feed() {
        feeding.withLock {
            if (!healthReady()) return
            val sender = BioFeedSender(health.store(), ZoneId.systemDefault())
            try {
                while (true) {
                    val work = withContext(io) { gateway.bioFeedWork(BATCH) }
                    if (work.send.isEmpty() && work.delete.isEmpty()) break
                    work.send.forEach { walk ->
                        // A walk another app (a watch) already sent is left to it: done all the same.
                        sender.send(walk)
                        withContext(io) { gateway.bioFeedDone(listOf(walk.cloudId), emptyList()) }
                    }
                    work.delete.forEach { id ->
                        sender.delete(id)
                        withContext(io) { gateway.bioFeedDone(emptyList(), listOf(id)) }
                    }
                }
                // A watch that synced after BIO_FEED sent the same walk: take ours back.
                val now = Instant.now()
                sender.takeBack(now.minus(SameWalk.LOOK_BACK), now)
                state.update { it.copy(healthNote = null) }
            } catch (e: SameWalkCheckFailed) {
                state.update { it.copy(healthNote = CHECK_FAILED) }
            } catch (e: Exception) {
                // The message may name a record; the line stays one plain sentence.
                state.update { it.copy(healthNote = SEND_FAILED) }
            }
            reload(walks = false)
        }
    }

    /** SEND HISTORY: every walk that started from [fromMs] up to [toMs], with progress. */
    fun sendHistory(fromMs: Long, toMs: Long) {
        viewModelScope.launch {
            feeding.withLock {
                state.update { it.copy(sending = true, sendNote = null) }
                if (!healthReady()) {
                    state.update { it.copy(sending = false) }
                    return@withLock
                }
                val ids = withContext(io) { gateway.bioFeedRange(fromMs, toMs) }
                val sender = BioFeedSender(health.store(), ZoneId.systemDefault())
                var sent = 0
                var elsewhere = 0
                val note = try {
                    ids.forEachIndexed { i, id ->
                        state.update { it.copy(sendNote = HavenWords.sending(i + 1, ids.size)) }
                        withContext(io) { gateway.bioFeedWalk(id) }?.let { walk ->
                            if (sender.send(walk)) sent++ else elsewhere++
                            withContext(io) { gateway.bioFeedDone(listOf(id), emptyList()) }
                        }
                    }
                    HavenWords.sent(sent, elsewhere)
                } catch (e: SameWalkCheckFailed) {
                    CHECK_FAILED
                } catch (e: Exception) {
                    SEND_FAILED
                }
                state.update { it.copy(sending = false, sendNote = note) }
                reload(walks = false)
            }
        }
    }

    private fun healthProblem(availability: HealthAvailability, granted: Boolean, keep: String?): String? =
        when {
            !state.value.haven.bioFeedOn -> null
            availability == HealthAvailability.NOT_INSTALLED -> "Health Connect is not installed."
            availability == HealthAvailability.UPDATE_NEEDED -> "Health Connect needs an update."
            availability == HealthAvailability.NOT_SUPPORTED -> "Health Connect does not run on the phone."
            !granted -> "Allow Health Connect to take walks and read workouts."
            else -> keep?.takeIf { it == SEND_FAILED || it == CHECK_FAILED }
        }

    override fun onCleared() {
        ticking?.cancel()
    }

    companion object {
        /**
         * The desktop's sync interval: another device's walk shows within 5
         * minutes, and a day on screen stays far under the phone's share of
         * the free reads (neon-core's `pocket_haven::READS_PER_DAY`).
         */
        const val SYNC_EVERY_MS = 5 * 60 * 1000L

        /** Walks fetched from neon-core per round, so a long queue never sits in memory at once. */
        const val BATCH = 50

        const val SEND_FAILED = "Health Connect did not take a walk, so sending stopped."

        /** Reading other apps' workouts failed (Health Connect refuses it with the app off screen). */
        const val CHECK_FAILED = "Health Connect could not be checked for the same walk from your watch, so sending waits."
    }
}

/** DATA_HAVEN's and BIO_FEED's sentences that count. */
object HavenWords {
    /** The phone's walks waiting to upload, or null when none waits. */
    fun uploads(n: Int) = when {
        n <= 0 -> null
        n == 1 -> "1 phone walk waits to upload."
        else -> "$n phone walks wait to upload."
    }

    fun sending(n: Int, of: Int) = "Sending walk $n of $of."

    /** SEND HISTORY's result: [n] walks sent, [elsewhere] left to the app that already sent them. */
    fun sent(n: Int, elsewhere: Int = 0): String {
        val sent = when {
            n == 0 && elsewhere == 0 -> return "No walks between the picked dates."
            n == 0 -> "Sent no walks."
            n == 1 -> "Sent 1 walk to Health Connect."
            else -> "Sent $n walks to Health Connect."
        }
        return when (elsewhere) {
            0 -> sent
            1 -> "$sent 1 was already there from another app."
            else -> "$sent $elsewhere were already there from another app."
        }
    }
}
