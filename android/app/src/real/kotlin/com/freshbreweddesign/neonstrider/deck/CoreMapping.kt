package com.freshbreweddesign.neonstrider.deck

import com.freshbreweddesign.neonstrider.core.CoreSnapshot
import com.freshbreweddesign.neonstrider.core.DeckCommand
import com.freshbreweddesign.neonstrider.core.DeckStatus
import com.freshbreweddesign.neonstrider.core.ProgramSummary
import com.freshbreweddesign.neonstrider.core.ProgramView

/** neon-core's snapshot in the app's own types (DeckGateway.kt). */
fun CoreSnapshot.toApp(): DeckSnapshot = DeckSnapshot(
    link = LinkState(connected = link.connected, awaitingFirstFrame = link.awaitingFirstFrame),
    belt = BeltState(
        status = deck.status.toApp(),
        speedKmh = deck.speedKmh,
        inclineLevel = deck.inclineLevel.toInt(),
        inclinePct = deck.inclinePct,
        holdAutoStart = deck.holdAutoStart,
        startRefusal = deck.startRefusal,
    ),
    walk = WalkState(
        active = session.active,
        durationS = session.durationS,
        distanceM = session.distanceM,
        steps = session.steps,
    ),
    program = program?.toApp(),
    heartBpm = heartRate.bpm?.toInt(),
    programMessage = programMessage,
)

fun DeckStatus.toApp(): BeltStatus = when (this) {
    DeckStatus.STOPPED -> BeltStatus.STOPPED
    DeckStatus.STARTING -> BeltStatus.STARTING
    DeckStatus.RUNNING -> BeltStatus.RUNNING
    DeckStatus.PAUSED -> BeltStatus.PAUSED
    DeckStatus.STOPPING -> BeltStatus.STOPPING
}

fun ProgramView.toApp(): ProgramState = ProgramState(
    id = id.toInt(),
    name = name,
    stepIndex = stepIndex.toInt(),
    stepCount = stepCount.toInt(),
    secondsRemaining = secondsRemaining?.toInt(),
    paused = paused,
    waiting = waiting,
    resting = resting,
    speedKmh = speedKmh,
    inclinePct = inclinePct,
)

fun ProgramSummary.toApp(): ProgramEntry = ProgramEntry(id = id.toInt(), name = name)

/** A press in neon-core's words. Ids and levels are never negative; a bad one is clamped to 0. */
fun DeckPress.toCore(): DeckCommand = when (this) {
    DeckPress.Start -> DeckCommand.Start
    DeckPress.Pause -> DeckCommand.Pause
    DeckPress.Stop -> DeckCommand.Stop
    DeckPress.ToggleStart -> DeckCommand.ToggleStart
    is DeckPress.NudgeSpeed -> DeckCommand.NudgeSpeed(up)
    is DeckPress.NudgeIncline -> DeckCommand.NudgeIncline(up)
    is DeckPress.SetSpeed -> DeckCommand.SetSpeed(kmh)
    // The core clamps the level to the deck's top level itself.
    is DeckPress.SetInclineLevel -> DeckCommand.SetInclineLevel(level.coerceIn(0, UByte.MAX_VALUE.toInt()).toUByte())
    is DeckPress.ProgramRun -> DeckCommand.ProgramRun(id.coerceAtLeast(0).toUInt(), minutes?.coerceAtLeast(0)?.toUInt())
    DeckPress.ProgramPause -> DeckCommand.ProgramPause
    DeckPress.ProgramResume -> DeckCommand.ProgramResume
    DeckPress.ProgramSkip -> DeckCommand.ProgramSkip
    DeckPress.ProgramEnd -> DeckCommand.ProgramEnd
}
