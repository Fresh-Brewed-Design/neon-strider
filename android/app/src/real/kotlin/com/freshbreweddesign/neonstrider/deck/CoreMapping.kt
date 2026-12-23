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
import com.freshbreweddesign.neonstrider.core.ProgramEditorView
import com.freshbreweddesign.neonstrider.core.ProgramHeart as CoreProgramHeart
import com.freshbreweddesign.neonstrider.core.PulseEnd
import com.freshbreweddesign.neonstrider.core.RadioState
import com.freshbreweddesign.neonstrider.core.FitToDeckOffer as CoreFitToDeckOffer
import com.freshbreweddesign.neonstrider.core.HeartZone as CoreHeartZone
import com.freshbreweddesign.neonstrider.core.Program as CoreProgram
import com.freshbreweddesign.neonstrider.core.ProgramStep as CoreProgramStep
import com.freshbreweddesign.neonstrider.core.StepKind as CoreStepKind
import com.freshbreweddesign.neonstrider.core.ZoneReach as CoreZoneReach
import com.freshbreweddesign.neonstrider.core.ZoneTrim as CoreZoneTrim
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
    programsVersion = programsVersion.toInt(),
    calibration = calibration.toApp(),
    diagnostics = Diagnostics(deckProfile.toApp(), traffic.toApp()),
)

/** HEART_LINK in the app's own types. */
fun HeartLinkView.toApp(): HeartLink = HeartLink(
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
    kindLabel = kindLabel,
    cycle = cycle.toInt(),
    repeats = repeats,
    programSecondsRemaining = programSecondsRemaining?.toInt(),
    heart = heart?.toApp(),
    passLabel = passLabel,
)

fun CoreProgramHeart.toApp(): ProgramHeart =
    ProgramHeart(label = label, message = message, lowBpm = lowBpm.toInt(), highBpm = highBpm.toInt())

fun ProgramSummary.toApp(): ProgramEntry = ProgramEntry(
    id = id.toInt(),
    name = name,
    detail = detail,
    note = note,
    lastRun = lastRun,
    fitToDeck = fitToDeck?.toApp(),
)

fun CoreFitToDeckOffer.toApp(): FitToDeckOffer =
    FitToDeckOffer(summary = summary, message = message, hint = hint, done = done)

/** A program from the engine, for the editor. */
fun CoreProgram.toApp(): ProgramPlan = ProgramPlan(
    id = id.toInt(),
    name = name,
    steps = steps.map { it.toApp() },
    repeatEveryMinutes = repeatEveryMinutes,
    note = note,
)

fun CoreProgramStep.toApp(): PlanStep = PlanStep(
    minutes = durationMinutes,
    speedKmh = speedKmh,
    inclinePct = inclinePct,
    zone = zone?.let { HeartZone(it.lowPct, it.highPct, it.trim?.toApp(), it.reach?.toApp()) },
    kind = kind?.toApp(),
    pulseEndPct = pulseEnd?.belowPct,
)

fun CoreStepKind.toApp(): StepKind = when (this) {
    CoreStepKind.WARM_UP -> StepKind.WARM_UP
    CoreStepKind.WALK -> StepKind.WALK
    CoreStepKind.INTERVAL -> StepKind.INTERVAL
    CoreStepKind.REST -> StepKind.REST
    CoreStepKind.COOL_DOWN -> StepKind.COOL_DOWN
}

fun CoreZoneReach.toApp(): ZoneReach = when (this) {
    CoreZoneReach.NEAR -> ZoneReach.NEAR
    CoreZoneReach.FULL -> ZoneReach.FULL
}

fun CoreZoneTrim.toApp(): ZoneTrim = when (this) {
    CoreZoneTrim.SPEED -> ZoneTrim.SPEED
    CoreZoneTrim.INCLINE -> ZoneTrim.INCLINE
    CoreZoneTrim.BOTH -> ZoneTrim.BOTH
}

/** A program from the editor in the engine's words. A bad id is clamped to 0, a new program. */
fun ProgramPlan.toCore(): CoreProgram = CoreProgram(
    id = id.coerceAtLeast(0).toUInt(),
    name = name,
    steps = steps.map { it.toCore() },
    repeatEveryMinutes = repeatEveryMinutes,
    note = note,
)

fun PlanStep.toCore(): CoreProgramStep = CoreProgramStep(
    durationMinutes = minutes,
    speedKmh = speedKmh,
    inclinePct = inclinePct,
    zone = zone?.let { CoreHeartZone(it.lowPct, it.highPct, it.trim?.toCore(), it.reach?.toCore()) },
    kind = kind?.toCore(),
    pulseEnd = pulseEndPct?.let { PulseEnd(it) },
)

fun StepKind.toCore(): CoreStepKind = when (this) {
    StepKind.WARM_UP -> CoreStepKind.WARM_UP
    StepKind.WALK -> CoreStepKind.WALK
    StepKind.INTERVAL -> CoreStepKind.INTERVAL
    StepKind.REST -> CoreStepKind.REST
    StepKind.COOL_DOWN -> CoreStepKind.COOL_DOWN
}

fun ZoneReach.toCore(): CoreZoneReach = when (this) {
    ZoneReach.NEAR -> CoreZoneReach.NEAR
    ZoneReach.FULL -> CoreZoneReach.FULL
}

fun ZoneTrim.toCore(): CoreZoneTrim = when (this) {
    ZoneTrim.SPEED -> CoreZoneTrim.SPEED
    ZoneTrim.INCLINE -> CoreZoneTrim.INCLINE
    ZoneTrim.BOTH -> CoreZoneTrim.BOTH
}

fun ProgramEditorView.toApp(): EditorLimits = EditorLimits(
    minSpeedKmh = minSpeedKmh,
    maxSpeedKmh = maxSpeedKmh,
    strideFitKmh = strideFitKmh,
    maxHeartRateBpm = maxHeartRateBpm.toInt(),
    maxSteps = maxSteps.toInt(),
    maxNameChars = maxNameChars.toInt(),
    pulseMinPct = pulseMinPct,
    pulseMaxPct = pulseMaxPct,
    pulseDefaultPct = pulseDefaultPct,
)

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
    DeckPress.ProgramPass -> DeckCommand.ProgramPass
}

/** The phone link in the app's own types. */
fun PhoneLinkView.toApp(): PhoneLink = PhoneLink(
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
