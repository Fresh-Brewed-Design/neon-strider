package com.freshbreweddesign.neonstrider.deck

import kotlinx.coroutines.flow.StateFlow

/**
 * The one door between the UI and the treadmill engine. The `real` flavor
 * implements it over neon-core's UniFFI bindings (`CoreDeckGateway`); the
 * `mock` flavor over fake snapshots in Kotlin (`MockDeckGateway`), so the
 * screens run with no native library. Each flavor's `createDeckGateway()`
 * picks its own.
 *
 * The types here are the app's own copy of the core's snapshot, so the
 * screens, the previews and the mock never touch the generated bindings.
 */
interface DeckGateway : AutoCloseable {
    /** What to show now. */
    val snapshot: StateFlow<DeckSnapshot>

    /** Which engine answers, for System. */
    val engine: EngineKind

    /** The programs the user can run. */
    fun programs(): List<ProgramEntry>

    /** A user's press. Null when the engine took it, else its reason in words. */
    fun press(press: DeckPress): String?

    /**
     * Whether the phone link needs Android's Bluetooth permissions. The mock
     * links nothing, so it needs none.
     */
    val needsRadioPermissions: Boolean

    /** The HARDWARE_LINK Labs switch. Null when saved, else why not in words. */
    fun setPhoneLinkLab(on: Boolean): String?

    /** Whether the radio can be used: permissions and Bluetooth, from the activity and the service. */
    fun setRadio(radio: Radio)

    /** The app is on screen or not: retries stay fast while it is. */
    fun setForeground(visible: Boolean)

    /** SCAN. Null when a scan begins, else why not in words. */
    fun scan(): String?

    /** CONNECT on a listed treadmill. Null when the link begins, else why not in words. */
    fun connect(id: String): String?

    /** FORGET: let the remembered treadmill go. Null when done, else why not in words. */
    fun forget(): String?

    /** The screen-awake setting while the belt runs. Null when saved, else why not in words. */
    fun setKeepAwake(on: Boolean): String?

    /** The HEART_LINK Labs switch. Null when saved, else why not in words. */
    fun setHeartLab(on: Boolean): String?

    /** SCAN for heart rate sensors. Null when a scan begins, else why not in words. */
    fun heartScan(): String?

    /** PICK on a listed heart rate sensor. Null when picked, else why not in words. */
    fun heartPick(id: String): String?

    /** FORGET the heart rate sensor. Null when done, else why not in words. */
    fun heartForget(): String?
}

/** Whether the phone's radio can be used, as neon-core's `RadioState`. */
enum class Radio { READY, NO_PERMISSION, BLUETOOTH_OFF, NO_ADAPTER }

enum class EngineKind { MOCK, CORE }

/** What the deck reports, in the engine's words. */
enum class BeltStatus {
    STOPPED,
    STARTING,
    RUNNING,
    PAUSED,
    STOPPING,
    ;

    /** The desktop's `isMoving`: starting or running. */
    val moving: Boolean get() = this == STARTING || this == RUNNING
}

data class LinkState(
    val connected: Boolean,
    /** Linked, but no status frame yet. */
    val awaitingFirstFrame: Boolean,
    /** The phone's own Bluetooth link (HARDWARE_LINK, a Labs switch). */
    val phone: PhoneLink = PhoneLink.OFF,
)

/** Where the phone link stands: neon-core's `PhoneLinkPhase`. */
enum class PhoneLinkPhase {
    OFF,
    NO_PERMISSION,
    BLUETOOTH_OFF,
    NO_ADAPTER,
    IDLE,
    SCANNING,
    LINKING,
    NO_SIGNAL,
    LINKED,
    RELINK,
}

/** A treadmill a scan heard, or the remembered one. */
data class FoundDeck(val id: String, val name: String, val rssi: Int)

/**
 * The phone link as neon-core words it (`PhoneLinkView`): the codename and
 * its plain line, the last problem one sentence a line, the scan list and
 * the remembered treadmill.
 */
data class PhoneLink(
    val labsOn: Boolean,
    val phase: PhoneLinkPhase,
    val word: String,
    val plain: String?,
    val problem: List<String>,
    val remembered: FoundDeck?,
    val found: List<FoundDeck>,
    /** The treadmill being linked or linked. */
    val activeId: String?,
    /** A scan or a connect try is under way. */
    val busy: Boolean,
    /** Something is linked, under way or waiting to reconnect: the foreground service runs. */
    val keepAlive: Boolean = false,
) {
    companion object {
        /** The Labs switch off: the phone links nothing. */
        val OFF = PhoneLink(
            labsOn = false,
            phase = PhoneLinkPhase.OFF,
            word = "NO_CARRIER",
            plain = "treadmill offline",
            problem = emptyList(),
            remembered = null,
            found = emptyList(),
            activeId = null,
            busy = false,
        )
    }
}

data class BeltState(
    val status: BeltStatus,
    /** Calibrated km/h. */
    val speedKmh: Float,
    val inclineLevel: Int,
    /** The incline as a calibrated grade, %. */
    val inclinePct: Float,
    /** A new link holds the automatic start until a press or a moving belt. */
    val holdAutoStart: Boolean,
    /** Why a start can't go out now, in the engine's words. */
    val startRefusal: String?,
    /** The screen-awake setting (on by default). */
    val keepAwake: Boolean = true,
    /** The app keeps the screen on now: the setting is on and the belt runs. */
    val keepScreenOn: Boolean = false,
)

data class WalkState(
    val active: Boolean,
    val durationS: Long,
    val distanceM: Double,
    val steps: Double,
    /** Walks saved at their end since the app started: History reloads and DATA_HAVEN syncs when it changes. */
    val savedWalks: Int = 0,
    /** ALTITUDE_GAIN: metres climbed this walk. */
    val climbM: Double = 0.0,
    /** METABOLIC_BURN: kcal this walk. */
    val calories: Double = 0.0,
    /** GAIT_TEMPO: the deck's steps per minute, null while it gives none. */
    val cadenceSpm: Int? = null,
)

data class ProgramState(
    val id: Int,
    val name: String,
    /** Zero-based. */
    val stepIndex: Int,
    val stepCount: Int,
    val secondsRemaining: Int?,
    val paused: Boolean,
    /** Paused until GO: its next step would start a still belt. */
    val waiting: Boolean,
    /** Between cycles of a repeating program. */
    val resting: Boolean,
    val speedKmh: Float,
    val inclinePct: Float,
)

data class DeckSnapshot(
    val link: LinkState,
    val belt: BeltState,
    val walk: WalkState,
    val program: ProgramState?,
    /** The program's last message (a rest ending soon, a wait for GO). */
    val programMessage: String?,
    /** HEART_LINK: the heart rate sensor's link and its reading. */
    val heart: HeartLink = HeartLink.OFF,
) {
    /** PULSE_RATE now; null with no fresh reading. */
    val heartBpm: Int? get() = heart.bpm
}

/** Where HEART_LINK stands: neon-core's `HeartStatus`. */
enum class HeartPhase { OFF, SEARCHING, WAITING, CONNECTED, ERROR }

/** A heart rate sensor a scan heard, or the picked one. */
data class HeartSensor(val id: String, val name: String)

/**
 * HEART_LINK as neon-core words it (`HeartLinkView`): the status codename and
 * its sentence, the picked sensor, the scan list and the reading.
 */
data class HeartLink(
    val labsOn: Boolean,
    val phase: HeartPhase,
    val word: String,
    /** The status in plain words, one sentence a line. */
    val message: List<String>,
    val sensor: HeartSensor?,
    val found: List<HeartSensor>,
    /** What the last scan met, one short sentence a line. */
    val problem: List<String>,
    /** A scan or a connect try is under way. */
    val busy: Boolean,
    /** The scan for sensors is asked for or running. */
    val scanning: Boolean,
    /** Beats per minute now; null with no fresh reading. */
    val bpm: Int?,
    /** The maximum heart rate the PC syncs; null until set there. */
    val maxBpm: Int?,
) {
    companion object {
        /** The Labs switch off: nothing is read. */
        val OFF = HeartLink(
            labsOn = false,
            phase = HeartPhase.OFF,
            word = "NO_CARRIER",
            message = listOf("Scan for a heart rate sensor and pick your watch to show heart rate."),
            sensor = null,
            found = emptyList(),
            problem = emptyList(),
            busy = false,
            scanning = false,
            bpm = null,
            maxBpm = null,
        )
    }
}

data class ProgramEntry(
    val id: Int,
    val name: String,
    /** neon-core's line under the name, the desktop's: "10 min · 4.0 km/h · 5.0% · ≈0.7 km". */
    val detail: String = "",
    /** Why the program is built this way, for the seeded programs. */
    val note: String? = null,
    /** The program run last: the desktop's LAST_RUN tag. */
    val lastRun: Boolean = false,
)

/** A press that drives the belt or a program: neon-core's `DeckCommand`. */
sealed interface DeckPress {
    data object Start : DeckPress
    data object Pause : DeckPress
    data object Stop : DeckPress

    /** The main start control: start, or pause a moving belt. */
    data object ToggleStart : DeckPress
    data class NudgeSpeed(val up: Boolean) : DeckPress
    data class NudgeIncline(val up: Boolean) : DeckPress
    data class SetSpeed(val kmh: Float) : DeckPress
    data class SetInclineLevel(val level: Int) : DeckPress

    /** Run a program, fitted to [minutes] when given. */
    data class ProgramRun(val id: Int, val minutes: Int? = null) : DeckPress
    data object ProgramPause : DeckPress

    /** GO: resume a paused or waiting program. */
    data object ProgramResume : DeckPress
    data object ProgramSkip : DeckPress
    data object ProgramEnd : DeckPress
}
