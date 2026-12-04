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
 */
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
        val s = state.value
        if (!s.link.connected || !s.belt.status.moving || !s.walk.active) return
        val walk = s.walk.copy(
            durationS = s.walk.durationS + seconds,
            distanceM = s.walk.distanceM + s.belt.speedKmh / 3.6 * seconds,
            steps = s.walk.steps + STEPS_PER_SECOND * seconds,
        )
        val program = s.program?.let { p ->
            p.copy(secondsRemaining = p.secondsRemaining?.let { (it - seconds.toInt()).coerceAtLeast(0) })
        }
        state.value = s.copy(walk = walk, program = program)
    }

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

        /** About 108 steps a minute, a steady walk. */
        const val STEPS_PER_SECOND = 1.8

        /** Each fake program step's length. */
        const val STEP_SECONDS = 300

        /** The fake watch's pulse at rest and on a steady walk, bpm. */
        const val RESTING_BPM = 72
        const val WALKING_BPM = 112

        const val OFFLINE = "Treadmill offline."
        const val HEART_OFF = "Turn on HEART_LINK in LABS first."
        const val LABS_OFF = "Turn on HARDWARE_LINK in LABS first."
        const val NO_PROGRAM = "No program is running."
        const val SPEED_REFUSED = "Speed out of range for the sample deck."
    }
}
