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
}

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
)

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
)

data class WalkState(
    val active: Boolean,
    val durationS: Long,
    val distanceM: Double,
    val steps: Double,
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
    val heartBpm: Int?,
    /** The program's last message (a rest ending soon, a wait for GO). */
    val programMessage: String?,
)

data class ProgramEntry(val id: Int, val name: String)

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
