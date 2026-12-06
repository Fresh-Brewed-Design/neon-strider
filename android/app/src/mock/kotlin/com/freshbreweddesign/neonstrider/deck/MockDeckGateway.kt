package com.freshbreweddesign.neonstrider.deck

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import com.freshbreweddesign.neonstrider.ui.ProgramDrafts

/**
 * A stand-in for neon-core with the same interface, so the whole UI runs with
 * no native library and no treadmill (Compose previews, AI Studio, a phone
 * with no deck). Presses move the fake state the way the engine would, in
 * broad strokes; belt-safety and calibration live only in neon-core.
 *
 * The phone link is fake too: SCAN hears [SampleSnapshots.foundDecks] at
 * once, CONNECT links, FORGET lets go, all in neon-core's words, so the
 * connect screen runs in previews and tools with no Bluetooth.
 *
 * HEART_LINK is fake as well (#581): SCAN hears [SampleSnapshots.foundSensors],
 * USE links one, and its reading drifts each second while [ticking].
 *
 * A walk runs as on the phone (#559): with [ticking] its time, distance and
 * steps count each second while the belt moves ([advance]), DUMP saves it
 * (`savedWalks` counts up), and the screen stays on while the belt runs
 * unless the screen-awake setting is off.
 *
 * Programs (#560) are edited in memory from [SampleSnapshots.plans] and run
 * against the fake deck: each step's minutes run down while the belt moves,
 * the belt takes each step's speed, a 0 km/h step holds it still and the
 * walking step after it waits for GO, as neon-core runs them. A repeating
 * program rests after each cycle with the belt put back as it was before the
 * cycle, and the next cycle waits for GO on a still belt (#610).
 */
/** Taps that measure the mock's tap run. */
private const val MEASURED_AFTER = 8

class MockDeckGateway(start: DeckSnapshot = SampleSnapshots.walking, ticking: Boolean = false) : DeckGateway {
    private val state = MutableStateFlow(start)
    override val snapshot: StateFlow<DeckSnapshot> = state.asStateFlow()
    override val engine = EngineKind.MOCK

    private val clock = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    init {
        if (ticking) {
            clock.launch {
                while (isActive) {
                    delay(1000)
                    advance(1)
                }
            }
        }
    }

    /** [seconds] of walking: the walk counts on while the belt moves, and a program step's time runs down. */
    fun advance(seconds: Long) {
        pulse(seconds)
        tickProgram(seconds)
        val s = state.value
        if (!s.link.connected || !s.belt.status.moving || !s.walk.active) return
        val walk = s.walk.copy(
            durationS = s.walk.durationS + seconds,
            distanceM = s.walk.distanceM + s.belt.speedKmh / 3.6 * seconds,
            steps = s.walk.steps + STEPS_PER_SECOND * seconds,
        )
        state.value = s.copy(walk = walk)
    }

    /**
     * The program's clock: a step's minutes run while the belt moves, or while a 0 km/h step holds it.
     * A rest between cycles runs on the wall clock, whatever the belt does.
     */
    private fun tickProgram(seconds: Long) {
        val s = state.value
        val p = s.program ?: return
        val plan = running ?: return
        if (p.paused || !s.link.connected) return
        if (p.resting) {
            val left = p.secondsRemaining ?: 0
            state.value = if (left > seconds) {
                s.copy(program = p.copy(secondsRemaining = (left - seconds).toInt()))
            } else {
                nextCycle(s, plan, p.cycle, pressed = false)
            }
            return
        }
        val step = plan.steps.getOrNull(p.stepIndex) ?: return
        val holding = step.speedKmh == 0f
        if (!holding && !s.belt.status.moving) return
        val left = p.secondsRemaining ?: return
        if (left > seconds) {
            state.value = s.copy(program = p.copy(secondsRemaining = (left - seconds).toInt()), heart = s.heart)
            return
        }
        state.value = enterStep(s, plan, p.stepIndex + 1, pressed = false)
    }

    private val plans = SampleSnapshots.plans.toMutableList()
    private var nextId = (plans.maxOfOrNull { it.id } ?: 0) + 1
    private var lastRun: Int? = 1

    /** The copy that runs: an edit reaches the next run, as in neon-core. */
    private var running: ProgramPlan? = null

    /** The belt from before the running cycle, which its rest puts back. */
    private var previous: BeltState? = null

    override fun programs(): List<ProgramEntry> = plans.map { p ->
        val seeded = SampleSnapshots.programs.firstOrNull { it.id == p.id && SampleSnapshots.plans.contains(p) }
        ProgramEntry(
            id = p.id,
            name = p.name,
            detail = seeded?.detail ?: describe(p),
            note = p.note,
            lastRun = p.id == lastRun,
        )
    }

    override fun program(id: Int): ProgramPlan? = plans.firstOrNull { it.id == id }

    override fun saveProgram(plan: ProgramPlan): SaveResult {
        if (plan.name.isBlank()) return SaveResult.Refused("Enter a name.")
        plan.steps.forEachIndexed { i, step ->
            val v = step.speedKmh
            if (v != 0f && (v < MIN_KMH - 0.005f || v > MAX_KMH)) {
                return SaveResult.Refused("Step ${i + 1}: speed must be 0 or $MIN_KMH to $MAX_KMH km/h")
            }
        }
        val saved = if (plan.id == 0) plan.copy(id = nextId++, note = null) else plan.copy(note = null)
        val at = plans.indexOfFirst { it.id == saved.id }
        if (at >= 0) plans[at] = saved else plans += saved
        bumpPrograms()
        return SaveResult.Saved(saved.id)
    }

    override fun deleteProgram(id: Int): String? {
        if (plans.none { it.id == id }) return "Program not found"
        if (state.value.program?.id == id) press(DeckPress.ProgramEnd)
        plans.removeAll { it.id == id }
        if (lastRun == id) lastRun = null
        bumpPrograms()
        return null
    }

    override fun fitToDeck(id: Int): String? = "FIT_TO_DECK needs STRIDE_FIT, which the sample deck has none of."

    override fun editorLimits(): EditorLimits =
        EditorLimits.DEFAULT.copy(minSpeedKmh = MIN_KMH, maxSpeedKmh = MAX_KMH, zoneTilt = state.value.zoneTilt)

    override fun setZoneTilt(on: Boolean): String? {
        state.value = state.value.copy(zoneTilt = on)
        return null
    }

    private fun bumpPrograms() {
        val s = state.value
        state.value = s.copy(programsVersion = s.programsVersion + 1)
    }

    override fun press(press: DeckPress): String? {
        val s = state.value
        // As with the real engine, only END goes through with no link.
        if (!s.link.connected && press != DeckPress.ProgramEnd) return OFFLINE
        val next = when (press) {
            DeckPress.Start -> start(s)
            DeckPress.Pause -> pause(s)
            // On a still belt the main start ends a rest: SKIP REST.
            DeckPress.ToggleStart -> if (s.belt.status.moving) pause(s) else skipRest(s) ?: start(s)
            DeckPress.Stop -> s.copy(
                belt = s.belt.copy(status = BeltStatus.STOPPED, speedKmh = 0f),
                // The walk saves at its end, as neon-core saves it to the phone's database.
                walk = s.walk.copy(active = false, savedWalks = s.walk.savedWalks + if (s.walk.active) 1 else 0),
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
            DeckPress.ProgramResume -> if (s.program == null) return NO_PROGRAM else skipRest(s) ?: start(s)
            DeckPress.ProgramSkip -> {
                val p = s.program ?: return NO_PROGRAM
                val plan = running
                when {
                    plan != null && p.resting -> skipRest(s) ?: s
                    // NEXT is a press: it may start the belt.
                    plan != null -> enterStep(s, plan, p.stepIndex + 1, pressed = true)
                    // A sample snapshot's program, with no steps behind it.
                    p.stepIndex + 1 >= p.stepCount -> s.copy(program = null, programMessage = null)
                    else -> s.copy(program = p.copy(stepIndex = p.stepIndex + 1, secondsRemaining = SAMPLE_STEP_SECONDS))
                }
            }
            DeckPress.ProgramPass -> return "PASS sits out a cycle of a repeating program."
            DeckPress.ProgramEnd -> {
                running = null
                s.copy(program = null, programMessage = null)
            }
        }
        state.value = screen(next)
        return null
    }

    override fun setKeepAwake(on: Boolean): String? {
        val s = state.value
        state.value = screen(s.copy(belt = s.belt.copy(keepAwake = on)))
        return null
    }

    /** The screen stays on while a linked belt moves and the setting is on, as neon-core decides. */
    private fun screen(s: DeckSnapshot): DeckSnapshot =
        s.copy(belt = s.belt.copy(keepScreenOn = s.belt.keepAwake && s.link.connected && s.belt.status.moving))

    override fun close() = clock.cancel()

    override fun setHeartLab(on: Boolean): String? {
        val heart = state.value.heart
        setHeart(
            when {
                !on -> HeartLink.OFF.copy(sensor = heart.sensor)
                heart.sensor != null -> hearts.reading(RESTING_BPM).copy(sensor = heart.sensor, found = heart.found)
                else -> hearts.idle
            },
        )
        return null
    }

    override fun heartScan(): String? {
        val heart = state.value.heart
        if (!heart.labsOn) return HEART_OFF
        setHeart(heart.copy(found = SampleSnapshots.foundSensors, problem = emptyList()))
        return null
    }

    override fun heartPick(id: String): String? {
        val heart = state.value.heart
        if (!heart.labsOn) return HEART_OFF
        val sensor = heart.found.firstOrNull { it.id == id } ?: return "Scan again to find that sensor."
        setHeart(hearts.reading(RESTING_BPM).copy(sensor = sensor, found = heart.found))
        return null
    }

    override fun heartForget(): String? {
        setHeart(hearts.idle.copy(found = state.value.heart.found))
        return null
    }

    override fun trafficRecord(on: Boolean): String? {
        val d = state.value.diagnostics
        val traffic = if (on) SampleDiagnostics.recording.traffic.copy(packets = 0, bytes = 0, elapsedS = 0) else d.traffic.copy(recording = false)
        state.value = state.value.copy(diagnostics = d.copy(traffic = traffic))
        return null
    }

    override fun deckProfileForget(): String? {
        val d = state.value.diagnostics
        if (!d.deckProfile.linked) return "Link your treadmill first."
        state.value = state.value.copy(diagnostics = d.copy(deckProfile = DeckProfileUi.NONE.copy(linked = true)))
        return null
    }

    override fun heartSetMax(bpm: Int): String? {
        if (bpm !in MAX_HR_RANGE) return "Pick a maximum heart rate from 120 to 230 bpm."
        setHeart(state.value.heart.copy(maxBpm = bpm))
        return null
    }

    /** Taps the mock's tap run has taken. */
    private var taps = 0

    /**
     * GROUND_TRUTH with no treadmill: the sample states in turn. A belt loop
     * saves, the walk opens tapping, eight taps measure, and closing goes back
     * to the list. Nothing here moves the fake belt.
     */
    override fun calibrate(press: CalPress): String? {
        val cal = state.value.calibration
        if (!cal.treadmill) return "Link your treadmill first."
        val ready = SampleCalibration.ready
        val next = when (press) {
            is CalPress.SetBelt -> {
                if (press.cm !in cal.minBeltCm..cal.maxBeltCm) {
                    return "Belt length must be ${cal.minBeltCm.toInt()} to ${cal.maxBeltCm.toInt()} cm."
                }
                ready.copy(beltCm = press.cm)
            }
            is CalPress.GuideStart, CalPress.GuideRun, is CalPress.RunAt -> {
                taps = 0
                SampleCalibration.tapping
            }
            CalPress.Tap -> {
                if (!cal.listening) return "Press RUN on a speed first."
                taps += 1
                if (taps >= MEASURED_AFTER) SampleCalibration.measured else cal
            }
            CalPress.StartFresh -> ready.copy(
                points = emptyList(),
                freshLines = listOf(
                    "POINTS_ASIDE: 1 old point kept.",
                    "RESTORE brings the old points back. KEEP NEW deletes them.",
                ),
                freshButtons = listOf(
                    CalButton(CalPress.Restore, "RESTORE", "bring points back", false),
                    CalButton(CalPress.KeepNew, "KEEP NEW", "delete old points", false),
                ),
            )
            CalPress.KeepNew -> ready.copy(points = emptyList(), freshLines = emptyList(), freshButtons = emptyList())
            else -> ready
        }
        state.value = state.value.copy(calibration = next)
        return null
    }

    /** The fake watch's pulse: it climbs while the belt moves and eases back while it is still. */
    private fun pulse(seconds: Long) {
        val s = state.value
        val bpm = s.heart.bpm ?: return
        val target = if (s.belt.status.moving) WALKING_BPM else RESTING_BPM
        val step = (target - bpm).coerceIn(-seconds.toInt(), seconds.toInt())
        if (step != 0) setHeart(s.heart.copy(bpm = bpm + step))
    }

    private val hearts = SampleSnapshots.Hearts

    private fun setHeart(heart: HeartLink) {
        state.value = state.value.copy(heart = heart)
    }

    override val needsRadioPermissions = false

    private val links = SampleSnapshots.Links

    override fun setPhoneLinkLab(on: Boolean): String? {
        val s = state.value
        val remembered = s.link.phone.remembered
        state.value = s.copy(
            link = s.link.copy(
                phone = when {
                    !on -> PhoneLink.OFF.copy(remembered = remembered)
                    remembered != null -> links.linked.copy(remembered = remembered, activeId = remembered.id)
                    else -> links.idle
                },
            ),
        )
        return null
    }

    override fun setRadio(radio: Radio) {
        val phone = state.value.link.phone
        if (!phone.labsOn) return
        val next = when (radio) {
            Radio.READY -> return
            Radio.BLUETOOTH_OFF -> links.bluetoothOff
            Radio.NO_PERMISSION -> links.noPermission
            Radio.NO_ADAPTER -> links.noPermission.copy(
                phase = PhoneLinkPhase.NO_ADAPTER,
                plain = "no Bluetooth on phone",
                problem = listOf("No Bluetooth adapter found on your phone."),
            )
        }
        setPhone(next.copy(remembered = phone.remembered))
    }

    override fun setForeground(visible: Boolean) = Unit

    override fun scan(): String? {
        val phone = state.value.link.phone
        if (!phone.labsOn) return LABS_OFF
        setPhone(phone.copy(found = SampleSnapshots.foundDecks, problem = emptyList()))
        return null
    }

    override fun connect(id: String): String? {
        val phone = state.value.link.phone
        if (!phone.labsOn) return LABS_OFF
        val deck = (phone.found + listOfNotNull(phone.remembered)).firstOrNull { it.id == id }
            ?: return "Scan again to find that treadmill."
        setPhone(links.linked.copy(remembered = deck, activeId = deck.id, found = phone.found))
        return null
    }

    override fun forget(): String? {
        setPhone(links.idle.copy(found = state.value.link.phone.found))
        return null
    }

    private fun setPhone(phone: PhoneLink) {
        val s = state.value
        state.value = s.copy(link = s.link.copy(phone = phone))
    }

    /** A start (the user's press): the belt moves, the walk runs, a paused program goes on. */
    private fun start(s: DeckSnapshot): DeckSnapshot {
        val program = s.program?.copy(paused = false, waiting = false, resting = false)
        val speed = program?.speedKmh ?: s.belt.speedKmh.takeIf { it > 0f } ?: START_KMH
        // A start after a saved walk is a new walk.
        val walk = if (s.walk.active) s.walk else WalkState(true, 0, 0.0, 0.0, s.walk.savedWalks)
        return s.copy(
            belt = s.belt.copy(status = BeltStatus.RUNNING, speedKmh = speed, holdAutoStart = false),
            walk = walk,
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
        val plan = plans.firstOrNull { it.id == id } ?: return null
        running = plan
        previous = s.belt
        lastRun = id
        bumpPrograms()
        // Running a program is the press for its first step.
        return enterStep(state.value.copy(program = null), plan, 0, pressed = true)
    }

    /**
     * Step [index] of [plan] begins, in [cycle]. Past the last step a
     * repeating program rests and any other ends with the belt going on. A
     * 0 km/h step holds the belt still; a walking step after a still belt
     * waits for GO ([waitMessage]) unless the user [pressed] for it.
     */
    private fun enterStep(
        s: DeckSnapshot,
        plan: ProgramPlan,
        index: Int,
        pressed: Boolean,
        cycle: Int = s.program?.cycle ?: 1,
        waitMessage: String = "STILL STEP DONE // PRESS GO",
    ): DeckSnapshot {
        val step = plan.steps.getOrNull(index)
        if (step == null) {
            if (plan.repeatEveryMinutes != null) return rest(s, plan, cycle)
            running = null
            previous = null
            return s.copy(program = null, programMessage = null)
        }
        val program = ProgramState(
            id = plan.id,
            name = plan.name,
            stepIndex = index,
            stepCount = plan.steps.size,
            secondsRemaining = step.minutes?.let { (it * 60).toInt() },
            paused = false,
            waiting = false,
            resting = false,
            speedKmh = step.speedKmh,
            inclinePct = step.inclinePct,
            kindLabel = kindLabel(plan, index),
            cycle = cycle,
            repeats = plan.repeatEveryMinutes != null,
            programSecondsRemaining = plan.steps.drop(index).sumOf { (it.minutes ?: return@sumOf Double.NaN).toDouble() }
                .takeIf { !it.isNaN() && plan.repeatEveryMinutes == null }?.let { (it * 60).toInt() },
            heart = step.zone?.let { ProgramHeart("ZONE // WAIT", "Heart rate is settling before the zone trims.", bpm(it.lowPct), bpm(it.highPct)) },
        )
        val level = step.inclinePct.toInt().coerceIn(0, MAX_LEVEL)
        if (step.speedKmh == 0f) {
            val belt = if (s.belt.status.moving) s.belt.copy(status = BeltStatus.PAUSED) else s.belt
            return screen(s.copy(belt = belt.copy(inclineLevel = level, inclinePct = level.toFloat()), program = program, programMessage = null))
        }
        if (!pressed && !s.belt.status.moving) {
            // neon-core's `ProgramWait::HoldComplete`: the belt never starts by itself.
            return s.copy(program = program.copy(paused = true, waiting = true), programMessage = waitMessage)
        }
        val moved = s.copy(
            belt = s.belt.copy(speedKmh = step.speedKmh, inclineLevel = level, inclinePct = level.toFloat()),
            program = program,
            programMessage = null,
        )
        return if (s.belt.status.moving) moved else start(moved)
    }

    /**
     * [cycle] of a repeating program is over: it rests until the next cycle is
     * due (the repeat less the steps' minutes), with the belt put back as it
     * was before the cycle; a belt that was still then pauses, and a still
     * belt stays still.
     */
    private fun rest(s: DeckSnapshot, plan: ProgramPlan, cycle: Int): DeckSnapshot {
        val walked = plan.steps.sumOf { (it.minutes ?: 0f).toDouble() }
        val restS = (((plan.repeatEveryMinutes ?: 0f) - walked) * 60).toInt().coerceAtLeast(0)
        val first = plan.steps.first()
        val before = previous
        val belt = when {
            !s.belt.status.moving -> s.belt
            before == null || !before.status.moving -> s.belt.copy(status = BeltStatus.PAUSED)
            else -> s.belt.copy(speedKmh = before.speedKmh, inclineLevel = before.inclineLevel, inclinePct = before.inclinePct)
        }
        val program = ProgramState(
            id = plan.id,
            name = plan.name,
            stepIndex = 0,
            stepCount = plan.steps.size,
            secondsRemaining = restS,
            paused = false,
            waiting = false,
            resting = true,
            speedKmh = first.speedKmh,
            inclinePct = first.inclinePct,
            cycle = cycle,
            repeats = true,
        )
        return screen(s.copy(belt = belt, program = program, programMessage = null))
    }

    /** A press during a rest: the next cycle starts now. Null when no program rests. */
    private fun skipRest(s: DeckSnapshot): DeckSnapshot? {
        val p = s.program ?: return null
        val plan = running ?: return null
        return if (p.resting) nextCycle(s, plan, p.cycle, pressed = true) else null
    }

    /** The rest after [cycle] is over (or a press ended it): the next cycle's first step. */
    private fun nextCycle(s: DeckSnapshot, plan: ProgramPlan, cycle: Int, pressed: Boolean): DeckSnapshot {
        previous = s.belt
        return enterStep(s, plan, 0, pressed, cycle = cycle + 1, waitMessage = "REST COMPLETE // PRESS GO")
    }

    private fun bpm(pct: Float): Int = (pct / 100f * (state.value.heart.maxBpm ?: 190)).toInt()

    /** The engine's label: the kind's code, with its count when the program has several. */
    private fun kindLabel(plan: ProgramPlan, index: Int): String? {
        val kind = plan.steps[index].kind ?: return null
        val same = plan.steps.withIndex().filter { it.value.kind == kind }
        if (same.size == 1) return kind.code
        return "${kind.code} ${same.indexOfFirst { it.index == index } + 1}/${same.size}"
    }

    /** The mock's line under a program it made: its length and steps. */
    private fun describe(p: ProgramPlan): String {
        val minutes = p.steps.mapNotNull { it.minutes }.sum()
        val steps = if (p.steps.size == 1) "1\u00a0step" else "${p.steps.size}\u00a0steps"
        return "${ProgramDrafts.number(minutes)}\u00a0min · $steps"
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

        /** About 108 steps a minute, a steady walk. */
        const val STEPS_PER_SECOND = 1.8

        /** A sample snapshot's program step, which has no plan behind it. */
        const val SAMPLE_STEP_SECONDS = 300

        /** The fake watch's pulse at rest and on a steady walk, bpm. */
        const val RESTING_BPM = 72
        const val WALKING_BPM = 112

        const val OFFLINE = "Treadmill offline."
        const val HEART_OFF = "Turn on HEART_LINK in LABS first."

        /** neon-core's `heart_rate::valid_max`. */
        val MAX_HR_RANGE = 120..230
        const val LABS_OFF = "Turn on HARDWARE_LINK in LABS first."
        const val NO_PROGRAM = "No program is running."
        const val SPEED_REFUSED = "Speed out of range for the sample deck."
    }
}
