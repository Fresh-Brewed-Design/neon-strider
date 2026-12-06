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

    /** One program as saved, for the editor; null when there is none with [id]. */
    fun program(id: Int): ProgramPlan?

    /** Save a program from the editor (id 0 makes a new one), with the engine's checks. */
    fun saveProgram(plan: ProgramPlan): SaveResult

    /** DELETE a program (a running one ends first). Null when done, else why not in words. */
    fun deleteProgram(id: Int): String?

    /** FIT_TO_DECK, once confirmed. Null when done, else why not in words. */
    fun fitToDeck(id: Int): String?

    /** What the editor needs: the speed range, STRIDE_FIT, the maximum heart rate, ZONE_TILT. */
    fun editorLimits(): EditorLimits

    /** The ZONE_TILT Labs switch. Null when saved, else why not in words. */
    fun setZoneTilt(on: Boolean): String?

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

    /**
     * SET on HEART_LINK's MAX_HR: the maximum heart rate zones are a share of,
     * 120 to 230 bpm, synced to the PC. Null when kept, else why not in words.
     */
    fun heartSetMax(bpm: Int): String?

    /**
     * RECORD or STOP on Diagnostics' traffic recorder: every packet to and
     * from the treadmill into a file in the app's folder. Null when done,
     * else why not in words.
     */
    fun trafficRecord(on: Boolean): String?

    /** FORGET on DECK_PROFILE. Null when done, else why not in words. */
    fun deckProfileForget(): String?

    /** A press on GROUND_TRUTH's card. Null when taken, else why not in words. */
    fun calibrate(press: CalPress): String?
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
    /** The step's kind with its count, as the engine labels it ("INTERVAL 3/5"); null without one. */
    val kindLabel: String? = null,
    /** 1-based. */
    val cycle: Int = 1,
    /** Repeats every few minutes: PASS sits out a cycle. */
    val repeats: Boolean = false,
    /** Seconds until the whole run ends; null when it repeats or a step has no end. */
    val programSecondsRemaining: Int? = null,
    /** The step's heart zone or cool-down target, in the engine's words. */
    val heart: ProgramHeart? = null,
    /** PASS's note ("CYCLE 2 PASSED") while its rest lasts. */
    val passLabel: String? = null,
)

/** A running step's heart zone or cool-down pulse target, as the desktop's PULSE_RATE shows it. */
data class ProgramHeart(val label: String, val message: String, val lowBpm: Int, val highBpm: Int)

data class DeckSnapshot(
    val link: LinkState,
    val belt: BeltState,
    val walk: WalkState,
    val program: ProgramState?,
    /** The program's last message (a rest ending soon, a wait for GO). */
    val programMessage: String?,
    /** HEART_LINK: the heart rate sensor's link and its reading. */
    val heart: HeartLink = HeartLink.OFF,
    /** Bumped on each change to the program list: read [DeckGateway.programs] again. */
    val programsVersion: Int = 0,
    /** ZONE_TILT, a Labs switch: heart zones may trim incline too. */
    val zoneTilt: Boolean = false,
    /** GROUND_TRUTH: the calibration card, in the engine's words. */
    val calibration: Calibration = Calibration.NONE,
    /** Diagnostics: DECK_PROFILE and the traffic recorder. */
    val diagnostics: Diagnostics = Diagnostics.NONE,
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
    /** The maximum heart rate, set here or synced from the PC; null until set on either. */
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
    /** FIT_TO_DECK's offer, for an unedited seed with a step above STRIDE_FIT. */
    val fitToDeck: FitToDeckOffer? = null,
)

/** FIT_TO_DECK's words, the engine's: the card's line, the confirm's lines and the line once done. */
data class FitToDeckOffer(val summary: String, val message: String, val hint: String, val done: String)

/** What a step is for (neon-core's `StepKind`): only a name, shown as its code. */
enum class StepKind(val code: String) {
    WARM_UP("WARM_UP"),
    WALK("WALK"),
    INTERVAL("INTERVAL"),
    REST("REST"),
    COOL_DOWN("COOL_DOWN"),
}

/** What a heart zone trims while ZONE_TILT is on. */
enum class ZoneTrim { SPEED, INCLINE, BOTH }

/** A heart rate zone as % of the maximum heart rate; [trim] null trims speed. */
data class HeartZone(val lowPct: Float, val highPct: Float, val trim: ZoneTrim? = null)

/** One program step as the engine stores it (neon-core's `ProgramStep`). */
data class PlanStep(
    /** Null runs until ended: only the last step. */
    val minutes: Float?,
    val speedKmh: Float,
    val inclinePct: Float,
    val zone: HeartZone? = null,
    val kind: StepKind? = null,
    /** A COOL_DOWN step walks on until the pulse is under this % of max. */
    val pulseEndPct: Float? = null,
)

/** A program as the engine stores it (neon-core's `Program`); id 0 is a new one. */
data class ProgramPlan(
    val id: Int,
    val name: String,
    val steps: List<PlanStep>,
    val repeatEveryMinutes: Float? = null,
    val note: String? = null,
)

/** A save's result: the program's id, or the engine's refusal in words ("Step 2: ..."). */
sealed interface SaveResult {
    data class Saved(val id: Int) : SaveResult
    data class Refused(val reason: String) : SaveResult
}

/** What the program editor needs from the engine. */
data class EditorLimits(
    val minSpeedKmh: Float,
    val maxSpeedKmh: Float,
    val strideFitKmh: Float?,
    val maxHeartRateBpm: Int,
    val zoneTilt: Boolean,
    val maxSteps: Int,
    val maxNameChars: Int,
    val pulseMinPct: Float,
    val pulseMaxPct: Float,
    val pulseDefaultPct: Float,
) {
    companion object {
        /** The desktop's defaults, before the engine answers (previews). */
        val DEFAULT = EditorLimits(
            minSpeedKmh = 0.5f,
            maxSpeedKmh = 6.0f,
            strideFitKmh = null,
            maxHeartRateBpm = 190,
            zoneTilt = false,
            maxSteps = 20,
            maxNameChars = 40,
            pulseMinPct = 50f,
            pulseMaxPct = 76f,
            pulseDefaultPct = 60f,
        )
    }
}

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

    /** PASS: sit out one cycle of a repeating program. */
    data object ProgramPass : DeckPress
}
