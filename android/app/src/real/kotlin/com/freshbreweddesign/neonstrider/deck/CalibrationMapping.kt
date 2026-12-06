package com.freshbreweddesign.neonstrider.deck

import com.freshbreweddesign.neonstrider.core.CalButton as CoreCalButton
import com.freshbreweddesign.neonstrider.core.CalGuideCard
import com.freshbreweddesign.neonstrider.core.CalPointRow
import com.freshbreweddesign.neonstrider.core.CalReading as CoreCalReading
import com.freshbreweddesign.neonstrider.core.CalRunCard
import com.freshbreweddesign.neonstrider.core.CalStepsCard
import com.freshbreweddesign.neonstrider.core.CalibrationPress
import com.freshbreweddesign.neonstrider.core.CalibrationView
import com.freshbreweddesign.neonstrider.core.ChipMark as CoreChipMark
import com.freshbreweddesign.neonstrider.core.GuideChip as CoreGuideChip

/** GROUND_TRUTH's card in the app's own types (Calibration.kt). */
fun CalibrationView.toApp(): Calibration = Calibration(
    treadmill = treadmill,
    linked = linked,
    beltCm = beltCm,
    minBeltCm = minBeltCm,
    maxBeltCm = maxBeltCm,
    slowKmh = slowKmh,
    maxKmh = maxKmh,
    lines = lines,
    guideOffered = guideOffered,
    points = points.map { it.toApp() },
    learnedNote = learnedNote,
    freshLines = freshLines,
    freshButtons = freshButtons.map { it.toApp() },
    guide = guide?.toApp(),
    run = run?.toApp(),
    listening = listening,
)

fun CoreCalReading.toApp(): CalReading = CalReading(label, value)

fun CoreCalButton.toApp(): CalButton = CalButton(press.toApp(), label, plain, primary)

fun CalPointRow.toApp(): CalPoint = CalPoint(kmh, readings.map { it.toApp() }, lines, runLabel)

fun CoreGuideChip.toApp(): GuideChip = GuideChip(
    label,
    when (mark) {
        CoreChipMark.NEXT -> ChipMark.NEXT
        CoreChipMark.PENDING -> ChipMark.PENDING
        CoreChipMark.SAVED -> ChipMark.SAVED
        CoreChipMark.SKIPPED -> ChipMark.SKIPPED
    },
)

fun CalGuideCard.toApp(): CalGuide = CalGuide(
    title = title,
    chips = chips.map { it.toApp() },
    note = note,
    checks = checks,
    summary = summary,
    hint = hint,
    buttons = buttons.map { it.toApp() },
)

fun CalStepsCard.toApp(): CalSteps = CalSteps(readings.map { it.toApp() }, progress, lines, note, buttons.map { it.toApp() })

fun CalRunCard.toApp(): CalRun = CalRun(
    word = word,
    readings = readings.map { it.toApp() },
    progress = progress,
    lines = lines,
    note = note,
    buttons = buttons.map { it.toApp() },
    steps = steps?.toApp(),
    stepsOffer = stepsOffer,
)

fun CalibrationPress.toApp(): CalPress = when (this) {
    is CalibrationPress.SetBelt -> CalPress.SetBelt(cm)
    is CalibrationPress.GuideStart -> CalPress.GuideStart(topKmh)
    CalibrationPress.GuideRun -> CalPress.GuideRun
    CalibrationPress.GuideSkip -> CalPress.GuideSkip
    CalibrationPress.GuideEnd -> CalPress.GuideEnd
    is CalibrationPress.RunAt -> CalPress.RunAt(kmh)
    CalibrationPress.Tap -> CalPress.Tap
    CalibrationPress.TapAgain -> CalPress.TapAgain
    CalibrationPress.Undo -> CalPress.Undo
    CalibrationPress.RunClose -> CalPress.RunClose
    CalibrationPress.StepsStart -> CalPress.StepsStart
    CalibrationPress.StepsSkip -> CalPress.StepsSkip
    CalibrationPress.StepsUndo -> CalPress.StepsUndo
    CalibrationPress.StartFresh -> CalPress.StartFresh
    CalibrationPress.Restore -> CalPress.Restore
    CalibrationPress.KeepNew -> CalPress.KeepNew
}

fun CalPress.toCore(): CalibrationPress = when (this) {
    is CalPress.SetBelt -> CalibrationPress.SetBelt(cm)
    is CalPress.GuideStart -> CalibrationPress.GuideStart(topKmh)
    CalPress.GuideRun -> CalibrationPress.GuideRun
    CalPress.GuideSkip -> CalibrationPress.GuideSkip
    CalPress.GuideEnd -> CalibrationPress.GuideEnd
    is CalPress.RunAt -> CalibrationPress.RunAt(kmh)
    CalPress.Tap -> CalibrationPress.Tap
    CalPress.TapAgain -> CalibrationPress.TapAgain
    CalPress.Undo -> CalibrationPress.Undo
    CalPress.RunClose -> CalibrationPress.RunClose
    CalPress.StepsStart -> CalibrationPress.StepsStart
    CalPress.StepsSkip -> CalibrationPress.StepsSkip
    CalPress.StepsUndo -> CalibrationPress.StepsUndo
    CalPress.StartFresh -> CalibrationPress.StartFresh
    CalPress.Restore -> CalibrationPress.Restore
    CalPress.KeepNew -> CalibrationPress.KeepNew
}
