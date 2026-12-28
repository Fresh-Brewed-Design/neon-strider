package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.BeltStatus
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.PhoneLinkPhase
import com.freshbreweddesign.neonstrider.deck.ProgramState

/** A button's codename, its plain line, and the press it sends. */
data class PressWords(val word: String, val plain: String, val press: DeckPress)

/** A codename with its plain line (null when the desktop shows none). */
data class Label(val word: String, val plain: String?)

/**
 * The Live screen's words, ported from the desktop's `hud/status.ts` and the
 * program card's lines so both apps use the same codenames for the same state.
 */
object LiveWords {
    /**
     * The link chip: LINKED, NO SIGNAL or NO_CARRIER. While HARDWARE_LINK is at
     * work, neon-core's phone link words (SCANNING, LINKING 1/3, RELINK 15S, BT OFF too).
     */
    fun link(s: DeckSnapshot): Label = when {
        s.link.phone.phase != PhoneLinkPhase.IDLE -> Label(s.link.phone.word, s.link.phone.plain)
        !s.link.connected -> Label("NO_CARRIER", "treadmill offline")
        s.link.awaitingFirstFrame -> Label("NO SIGNAL", "no data from your treadmill")
        else -> Label("LINKED", null)
    }

    /** The belt's state word while linked (the desktop header's `DECK_WORDS`). */
    fun status(status: BeltStatus): String = when (status) {
        BeltStatus.RUNNING -> "RUNNING"
        BeltStatus.STARTING -> "SPIN-UP"
        BeltStatus.PAUSED -> "STASIS"
        BeltStatus.STOPPING -> "SPIN-DOWN"
        BeltStatus.STOPPED -> "STANDBY"
    }

    /**
     * A program walks a moving belt: the main button is its HOLD, the one
     * pause on the screen (the desktop's `holdsProgram`).
     */
    fun holdsProgram(s: DeckSnapshot): Boolean {
        val p = s.program ?: return false
        return s.belt.status.moving && !p.resting && !p.paused
    }

    /**
     * The main button (the desktop's `engageLabel`, `engageSub` and
     * `engageCommand`). Every start in it is the user's press: ToggleStart
     * starts or resumes only because the user pressed it.
     */
    fun mainButton(s: DeckSnapshot): PressWords {
        val p = s.program
        return when {
            holdsProgram(s) -> PressWords("HOLD", "pause program", DeckPress.ProgramPause)
            s.belt.status.moving -> PressWords("STASIS", "pause belt", DeckPress.ToggleStart)
            p != null && p.paused && !p.resting ->
                PressWords("GO", if (p.waiting) "start belt" else "resume program", DeckPress.ToggleStart)
            p != null && p.resting -> PressWords("GO", "start cycle", DeckPress.ToggleStart)
            s.belt.status == BeltStatus.PAUSED -> PressWords("RE-JACK", "resume belt", DeckPress.ToggleStart)
            else -> PressWords("ENGAGE", "start belt", DeckPress.ToggleStart)
        }
    }

    /** DUMP: stop the belt and end the walk. */
    val dump = PressWords("DUMP", "end walk", DeckPress.Stop)

    /** The line under the link chip while no treadmill is linked. */
    fun offline(s: DeckSnapshot): String? = when {
        s.link.connected -> null
        else -> s.link.phone.problem.firstOrNull() ?: "Link a treadmill under System, HARDWARE_LINK."
    }

    /** DUMP has something to stop. */
    fun canDump(s: DeckSnapshot): Boolean =
        s.link.connected && s.belt.status != BeltStatus.STOPPED && s.belt.status != BeltStatus.STOPPING

    /** The program card's buttons (HOLD and GO sit on the main button). */
    val next = PressWords("NEXT", "skip step", DeckPress.ProgramSkip)

    /** NEXT with its plain line for the step under way: past the last step there is none to skip to, so it ends the program. */
    fun next(p: ProgramState): PressWords =
        if (!p.repeats && !p.resting && p.stepIndex + 1 >= p.stepCount) next.copy(plain = "finish program") else next

    val end = PressWords("END", "end program", DeckPress.ProgramEnd)

    /** PASS, on a repeating program: sit out one cycle. */
    val pass = PressWords("PASS", "skip cycle", DeckPress.ProgramPass)

    /**
     * The program's step: the engine's kind label ("INTERVAL 3/5"), else
     * "STEP 2/3" (STEP alone when it is the only one, as on the desktop), or CYCLE_REST between cycles.
     */
    fun step(p: ProgramState): String = when {
        p.resting -> "CYCLE_REST"
        p.kindLabel != null -> p.kindLabel
        p.stepCount <= 1 -> "STEP"
        else -> "STEP ${p.stepIndex + 1}/${p.stepCount}"
    }

    /**
     * The progress line: "step 2 of 5", with the cycle on a repeating program.
     * A one-step program has no place to tell, so only its cycle, or null.
     */
    fun progress(p: ProgramState): String? = listOfNotNull(
        "step ${p.stepIndex + 1} of ${p.stepCount}".takeIf { p.stepCount > 1 },
        "cycle ${p.cycle}".takeIf { p.repeats },
    ).joinToString(" · ").ifEmpty { null }

    /**
     * The whole run's time left ("program ends in 24:10"), or null when it
     * repeats, has an open step, or is one step long: [timeLeft] says it then.
     */
    fun runLeft(p: ProgramState): String? =
        p.programSecondsRemaining?.takeIf { p.stepCount > 1 }?.let { "program ends in ${Format.clock(it.toLong())}" }

    /** The step's heart zone or pulse target: the engine's label and its bpm. */
    fun heart(p: ProgramState): String? = p.heart?.let { h ->
        if (h.lowBpm == h.highBpm) "${h.label} · ${h.lowBpm} bpm" else "${h.label} · ${h.lowBpm} to ${h.highBpm} bpm"
    }

    /** Time left in the step ("3:12 left"), or null for an open-ended step. */
    fun timeLeft(p: ProgramState): String? = p.secondsRemaining?.let { "${Format.clock(it.toLong())} left" }
}
