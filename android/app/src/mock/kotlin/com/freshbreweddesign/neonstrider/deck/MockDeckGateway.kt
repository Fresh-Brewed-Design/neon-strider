package com.freshbreweddesign.neonstrider.deck

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * A stand-in for neon-core with the same interface, so the whole UI runs with
 * no native library and no treadmill (Compose previews, AI Studio, a phone
 * with no deck). Presses move the fake state the way the engine would, in
 * broad strokes; belt-safety and calibration live only in neon-core.
 */
class MockDeckGateway(start: DeckSnapshot = SampleSnapshots.walking) : DeckGateway {
    private val state = MutableStateFlow(start)
    override val snapshot: StateFlow<DeckSnapshot> = state.asStateFlow()
    override val engine = EngineKind.MOCK

    override fun programs(): List<ProgramEntry> = SampleSnapshots.programs

    override fun press(press: DeckPress): String? {
        val s = state.value
        // As with the real engine, only END goes through with no link.
        if (!s.link.connected && press != DeckPress.ProgramEnd) return OFFLINE
        val next = when (press) {
            DeckPress.Start -> start(s)
            DeckPress.Pause -> pause(s)
            DeckPress.ToggleStart -> if (s.belt.status.moving) pause(s) else start(s)
            DeckPress.Stop -> s.copy(
                belt = s.belt.copy(status = BeltStatus.STOPPED, speedKmh = 0f),
                walk = s.walk.copy(active = false),
                program = null,
                programMessage = null,
            )
            is DeckPress.NudgeSpeed -> setSpeed(s, s.belt.speedKmh + if (press.up) SPEED_STEP else -SPEED_STEP)
                ?: return SPEED_REFUSED
            is DeckPress.SetSpeed -> setSpeed(s, press.kmh) ?: return SPEED_REFUSED
            is DeckPress.NudgeIncline -> setIncline(s, s.belt.inclineLevel + if (press.up) 1 else -1)
            is DeckPress.SetInclineLevel -> setIncline(s, press.level)
            is DeckPress.ProgramRun -> runProgram(s, press.id) ?: return "Unknown program."
            DeckPress.ProgramPause -> s.program?.let { p ->
                s.copy(belt = s.belt.copy(status = BeltStatus.PAUSED), program = p.copy(paused = true))
            } ?: return NO_PROGRAM
            DeckPress.ProgramResume -> if (s.program == null) return NO_PROGRAM else start(s)
            DeckPress.ProgramSkip -> s.program?.let { p ->
                if (p.stepIndex + 1 >= p.stepCount) {
                    s.copy(program = null, programMessage = null)
                } else {
                    s.copy(program = p.copy(stepIndex = p.stepIndex + 1, secondsRemaining = STEP_SECONDS))
                }
            } ?: return NO_PROGRAM
            DeckPress.ProgramEnd -> s.copy(program = null, programMessage = null)
        }
        state.value = next
        return null
    }

    override fun close() = Unit

    /** A start (the user's press): the belt moves, the walk runs, a paused program goes on. */
    private fun start(s: DeckSnapshot): DeckSnapshot {
        val program = s.program?.copy(paused = false, waiting = false, resting = false)
        val speed = program?.speedKmh ?: s.belt.speedKmh.takeIf { it > 0f } ?: START_KMH
        return s.copy(
            belt = s.belt.copy(status = BeltStatus.RUNNING, speedKmh = speed, holdAutoStart = false),
            walk = s.walk.copy(active = true),
            program = program,
            programMessage = null,
        )
    }

    private fun pause(s: DeckSnapshot): DeckSnapshot =
        if (s.belt.status.moving) s.copy(belt = s.belt.copy(status = BeltStatus.PAUSED)) else s

    private fun setSpeed(s: DeckSnapshot, kmh: Float): DeckSnapshot? {
        if (!kmh.isFinite() || kmh < MIN_KMH - 1e-3f || kmh > MAX_KMH + 1e-3f) return null
        return s.copy(belt = s.belt.copy(speedKmh = kmh))
    }

    private fun setIncline(s: DeckSnapshot, level: Int): DeckSnapshot {
        val clamped = level.coerceIn(0, MAX_LEVEL)
        return s.copy(belt = s.belt.copy(inclineLevel = clamped, inclinePct = clamped.toFloat()))
    }

    private fun runProgram(s: DeckSnapshot, id: Int): DeckSnapshot? {
        val entry = programs().firstOrNull { it.id == id } ?: return null
        val program = ProgramState(
            id = entry.id,
            name = entry.name,
            stepIndex = 0,
            stepCount = 3,
            secondsRemaining = STEP_SECONDS,
            paused = false,
            waiting = false,
            resting = false,
            speedKmh = START_KMH,
            inclinePct = 0f,
        )
        // Running a program is the press for its first step.
        return start(s.copy(program = program))
    }

    private companion object {
        /** The desktop's speed nudge, km/h. */
        const val SPEED_STEP = 0.1f

        /** A typical walking-pad range, km/h: the mock has no deck profile to learn it from. */
        const val MIN_KMH = 0.5f
        const val MAX_KMH = 6.0f

        /** The speed a still belt starts at, km/h. */
        const val START_KMH = 3.5f

        /** The top incline level of the sample deck. */
        const val MAX_LEVEL = 12

        /** Each fake program step's length. */
        const val STEP_SECONDS = 300

        const val OFFLINE = "Treadmill offline."
        const val NO_PROGRAM = "No program is running."
        const val SPEED_REFUSED = "Speed out of range for the sample deck."
    }
}
