package com.freshbreweddesign.neonstrider.deck

import com.freshbreweddesign.neonstrider.core.CoreSnapshot
import com.freshbreweddesign.neonstrider.core.DeckCommand
import com.freshbreweddesign.neonstrider.core.DeckStatus
import com.freshbreweddesign.neonstrider.core.HeartLinkView
import com.freshbreweddesign.neonstrider.core.HeartRateSensor
import com.freshbreweddesign.neonstrider.core.HeartStatus
import com.freshbreweddesign.neonstrider.core.PhoneLinkView
import com.freshbreweddesign.neonstrider.core.ProgramSummary
import com.freshbreweddesign.neonstrider.core.ProgramView
import com.freshbreweddesign.neonstrider.core.RadioState
import com.freshbreweddesign.neonstrider.core.FoundDeck as CoreFoundDeck
import com.freshbreweddesign.neonstrider.core.PhoneLinkPhase as CorePhase

/** neon-core's snapshot in the app's own types (DeckGateway.kt). */
fun CoreSnapshot.toApp(): DeckSnapshot = DeckSnapshot(
    link = LinkState(
        connected = link.connected,
        awaitingFirstFrame = link.awaitingFirstFrame,
        phone = link.phone.toApp(),
    ),
    belt = BeltState(
        status = deck.status.toApp(),
        speedKmh = deck.speedKmh,
        inclineLevel = deck.inclineLevel.toInt(),
        inclinePct = deck.inclinePct,
        holdAutoStart = deck.holdAutoStart,
        startRefusal = deck.startRefusal,
        keepAwake = deck.keepAwake,
        keepScreenOn = deck.keepScreenOn,
    ),
    walk = WalkState(
        active = session.active,
        durationS = session.durationS,
        distanceM = session.distanceM,
        steps = session.steps,
        savedWalks = session.savedWalks.toInt(),
        climbM = session.climbM,
        calories = session.calories,
        cadenceSpm = session.cadenceSpm?.toInt(),
    ),
    program = program?.toApp(),
    programMessage = programMessage,
    heart = heartRate.toApp(),
)

/** HEART_LINK in the app's own types. */
fun HeartLinkView.toApp(): HeartLink = HeartLink(
    labsOn = labsOn,
    phase = status.toApp(),
    word = word,
    message = message,
    sensor = sensor?.toApp(),
    found = found.map { it.toApp() },
    problem = problem,
    busy = busy,
    scanning = scanning,
    bpm = bpm?.toInt(),
    maxBpm = maxBpm?.toInt(),
)

fun HeartRateSensor.toApp(): HeartSensor = HeartSensor(id = id, name = name)

fun HeartStatus.toApp(): HeartPhase = when (this) {
    HeartStatus.OFF -> HeartPhase.OFF
    HeartStatus.SEARCHING -> HeartPhase.SEARCHING
    HeartStatus.WAITING -> HeartPhase.WAITING
    HeartStatus.CONNECTED -> HeartPhase.CONNECTED
    HeartStatus.ERROR -> HeartPhase.ERROR
}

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

fun ProgramSummary.toApp(): ProgramEntry =
    ProgramEntry(id = id.toInt(), name = name, detail = detail, note = note, lastRun = lastRun)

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

/** The phone link in the app's own types. */
fun PhoneLinkView.toApp(): PhoneLink = PhoneLink(
    labsOn = labsOn,
    phase = phase.toApp(),
    word = word,
    plain = plain,
    problem = problem,
    remembered = remembered?.toApp(),
    found = found.map { it.toApp() },
    activeId = activeId,
    busy = busy,
    keepAlive = keepAlive,
)

fun CoreFoundDeck.toApp(): FoundDeck = FoundDeck(id = id, name = name, rssi = rssi)

fun CorePhase.toApp(): PhoneLinkPhase = when (this) {
    CorePhase.OFF -> PhoneLinkPhase.OFF
    CorePhase.NO_PERMISSION -> PhoneLinkPhase.NO_PERMISSION
    CorePhase.BLUETOOTH_OFF -> PhoneLinkPhase.BLUETOOTH_OFF
    CorePhase.NO_ADAPTER -> PhoneLinkPhase.NO_ADAPTER
    CorePhase.IDLE -> PhoneLinkPhase.IDLE
    CorePhase.SCANNING -> PhoneLinkPhase.SCANNING
    CorePhase.LINKING -> PhoneLinkPhase.LINKING
    CorePhase.NO_SIGNAL -> PhoneLinkPhase.NO_SIGNAL
    CorePhase.LINKED -> PhoneLinkPhase.LINKED
    CorePhase.RELINK -> PhoneLinkPhase.RELINK
}

/** The radio in neon-core's words. */
fun Radio.toCore(): RadioState = when (this) {
    Radio.READY -> RadioState.READY
    Radio.NO_PERMISSION -> RadioState.NO_PERMISSION
    Radio.BLUETOOTH_OFF -> RadioState.BLUETOOTH_OFF
    Radio.NO_ADAPTER -> RadioState.NO_ADAPTER
}
