package com.freshbreweddesign.neonstrider.deck

/**
 * GROUND_TRUTH on the phone (#561): the app's copy of neon-core's
 * `CalibrationView` (`pocket_calibration.rs`). Rust words every line and
 * picks the buttons each moment offers, so the screen only draws them.
 */
data class Calibration(
    /** A treadmill is known, so a belt loop and points are kept for it. */
    val treadmill: Boolean,
    /** The treadmill is linked, so RUN can set the belt. */
    val linked: Boolean,
    val beltCm: Float?,
    val minBeltCm: Float,
    val maxBeltCm: Float,
    /** The guided walk's top speed: from the deck's slowest to its top. */
    val slowKmh: Float,
    val maxKmh: Float,
    /** What the card asks for now. */
    val lines: List<String>,
    /** "What's the fastest you'll walk?" is offered. */
    val guideOffered: Boolean,
    val points: List<CalPoint>,
    val learnedNote: String?,
    val freshLines: List<String>,
    val freshButtons: List<CalButton>,
    val guide: CalGuide?,
    val run: CalRun?,
    /** The TAP target and the volume-down key take a tap now. */
    val listening: Boolean,
) {
    companion object {
        /** No treadmill yet. */
        val NONE = Calibration(
            treadmill = false,
            linked = false,
            beltCm = null,
            minBeltCm = 50f,
            maxBeltCm = 1000f,
            slowKmh = 0.5f,
            maxKmh = 6f,
            lines = listOf("Link your treadmill to calibrate it. Its belt loop and points are kept for it."),
            guideOffered = false,
            points = emptyList(),
            learnedNote = null,
            freshLines = emptyList(),
            freshButtons = emptyList(),
            guide = null,
            run = null,
            listening = false,
        )
    }
}

/** A press on GROUND_TRUTH's card: neon-core's `CalibrationPress`. */
sealed interface CalPress {
    data class SetBelt(val cm: Float) : CalPress
    data class GuideStart(val topKmh: Float) : CalPress
    data object GuideRun : CalPress
    data object GuideSkip : CalPress
    data object GuideEnd : CalPress
    data class RunAt(val kmh: Float) : CalPress
    data object Tap : CalPress
    data object TapAgain : CalPress
    data object Undo : CalPress
    data object RunClose : CalPress
    data object StepsStart : CalPress
    data object StepsSkip : CalPress
    data object StepsUndo : CalPress
    data object StartFresh : CalPress
    data object Restore : CalPress
    data object KeepNew : CalPress
}

/** A codename over its value. */
data class CalReading(val label: String, val value: String)

/** A button the card offers now: its codename, its plain line, and whether it is the way on. */
data class CalButton(val press: CalPress, val label: String, val plain: String, val primary: Boolean)

/** One saved point; [runLabel] (RUN or ADD RUN) while a run can start there. */
data class CalPoint(val kmh: Float, val readings: List<CalReading>, val lines: List<String>, val runLabel: String?)

enum class ChipMark { NEXT, PENDING, SAVED, SKIPPED }

data class GuideChip(val label: String, val mark: ChipMark)

/** The guided walk. */
data class CalGuide(
    val title: String,
    val chips: List<GuideChip>,
    val note: String?,
    val checks: List<String>,
    val summary: List<String>,
    val hint: String?,
    val buttons: List<CalButton>,
)

/** GAIT_SYNC on a measured run. */
data class CalSteps(
    val readings: List<CalReading>,
    val progress: Float,
    val lines: List<String>,
    val note: String?,
    val buttons: List<CalButton>,
)

/** A tap run. */
data class CalRun(
    /** SPIN_UP, TAPPING or MEASURED. */
    val word: String,
    val readings: List<CalReading>,
    val progress: Float,
    val lines: List<String>,
    val note: String?,
    val buttons: List<CalButton>,
    val steps: CalSteps?,
    val stepsOffer: String?,
)

/** GROUND_TRUTH's sample states, for the previews and the mock. */
object SampleCalibration {
    private val point30 = CalPoint(
        kmh = 3.0f,
        readings = listOf(
            CalReading("SPEED", "3.0 km/h"),
            CalReading("STRIDE", "68.4 cm"),
            CalReading("FACTOR", "0.954x"),
            CalReading("RUNS", "2"),
        ),
        lines = emptyList(),
        runLabel = "ADD RUN",
    )

    /** A linked treadmill with a belt loop and one point, nothing open. */
    val ready = Calibration.NONE.copy(
        treadmill = true,
        linked = true,
        beltCm = 300f,
        slowKmh = 0.6f,
        maxKmh = 6.0f,
        lines = listOf(
            "GROUND_TRUTH times your belt to make distance true.",
            "What's the fastest you'll walk? The walk times your slowest speed and that one, then checks between them.",
        ),
        guideOffered = true,
        points = listOf(point30),
        freshLines = listOf(
            "START FRESH sets your saved points aside for a new walk.",
            "Nothing is deleted. You can bring your points back later.",
        ),
        freshButtons = listOf(CalButton(CalPress.StartFresh, "START FRESH", "set points aside", false)),
    )

    /** No belt loop yet. */
    val noBelt = Calibration.NONE.copy(
        treadmill = true,
        linked = true,
        lines = listOf(
            "Measure your belt loop: the belt's whole length, around both rollers.",
            "Put a mark on the belt, such as tape, to tap as it passes.",
        ),
    )

    private val walk = CalGuide(
        title = "WALK 0.6 TO 5.0 km/h",
        chips = listOf(GuideChip("0.6", ChipMark.SAVED), GuideChip("5.0", ChipMark.NEXT), GuideChip("2.8", ChipMark.PENDING)),
        note = null,
        checks = listOf("0.6 to 5.0 km/h: the check at 2.8 km/h waits for RUN."),
        summary = emptyList(),
        hint = null,
        buttons = listOf(CalButton(CalPress.GuideEnd, "END WALK", "end the walk", false)),
    )

    /** The guided walk tapping at 5.0 km/h. */
    val tapping = ready.copy(
        lines = emptyList(),
        guideOffered = false,
        freshLines = emptyList(),
        freshButtons = emptyList(),
        points = listOf(point30.copy(runLabel = null)),
        guide = walk,
        run = CalRun(
            word = "TAPPING",
            readings = listOf(
                CalReading("SHOWN", "5.0 km/h"),
                CalReading("REAL", "4.81 km/h"),
                CalReading("PASSES", "5"),
                CalReading("TIME", "0:09.4"),
            ),
            progress = 0.5f,
            lines = listOf(
                "Keep tapping each time the mark passes. The run ends by itself once the times agree.",
                "TAP, or volume down, takes a pass.",
                "4 of 8 agreeing times between passes.",
                "Your treadmill shows 5.0 km/h. Your belt measures 4.81 km/h.",
                "NEXT moves on and leaves your belt going.",
            ),
            note = null,
            buttons = listOf(CalButton(CalPress.RunClose, "NEXT", "skip this speed", false)),
            steps = null,
            stepsOffer = null,
        ),
        listening = true,
    )

    /** A run measured and saved, GAIT_SYNC offered. */
    val measured = tapping.copy(
        run = CalRun(
            word = "MEASURED",
            readings = listOf(
                CalReading("REAL", "4.81 km/h"),
                CalReading("SHOWN", "5.00 km/h"),
                CalReading("FACTOR", "0.962x"),
                CalReading("PASSES", "11"),
            ),
            progress = 1f,
            lines = listOf("At 5.0 km/h your belt runs 3.8% slower than your treadmill shows. Saved."),
            note = null,
            buttons = listOf(
                CalButton(CalPress.StepsStart, "TAP STEPS", "time footsteps", true),
                CalButton(CalPress.Undo, "UNDO", "take back point", false),
                CalButton(CalPress.TapAgain, "TAP AGAIN", "restart the taps", false),
            ),
            steps = null,
            stepsOffer = "GAIT_SYNC: tap each footstep, left and right, to measure your stride at 5.0 km/h.",
        ),
        listening = false,
    )
}
