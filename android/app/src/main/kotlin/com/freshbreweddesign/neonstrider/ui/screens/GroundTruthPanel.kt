package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.border
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.deck.CalButton
import com.freshbreweddesign.neonstrider.deck.CalGuide
import com.freshbreweddesign.neonstrider.deck.CalPoint
import com.freshbreweddesign.neonstrider.deck.CalPress
import com.freshbreweddesign.neonstrider.deck.CalReading
import com.freshbreweddesign.neonstrider.deck.CalRun
import com.freshbreweddesign.neonstrider.deck.CalSteps
import com.freshbreweddesign.neonstrider.deck.Calibration
import com.freshbreweddesign.neonstrider.deck.ChipMark
import com.freshbreweddesign.neonstrider.deck.SampleCalibration
import com.freshbreweddesign.neonstrider.ui.components.ButtonLook
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.LinesText
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.RefusalLine
import com.freshbreweddesign.neonstrider.ui.components.StepButton
import com.freshbreweddesign.neonstrider.ui.components.Tag
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey
import java.util.Locale
import kotlin.math.roundToInt

/** The deck's speed step, km/h. */
private const val SPEED_STEP = 0.1f

/** The walk's top speed before the user picks one: a brisk walk, within the deck's range. */
private const val TOP_DEFAULT_KMH = 5.0f

/**
 * GROUND_TRUTH (#561): the desktop's belt calibration on the phone. neon-core
 * runs it all (`pocket_calibration.rs`): this draws its lines and the buttons
 * it offers, and sends the presses. The TAP target takes a pass on the press,
 * not the release, as the dashboard's; volume down taps too (MainActivity).
 * Only RUN moves the belt.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun GroundTruthPanel(cal: Calibration, refusal: String?, onCalibrate: (CalPress) -> Unit) {
    Panel(accent = if (cal.run != null || cal.guide != null) NeonYellow else NeonCyan) {
        Text(text = "GROUND_TRUTH: Belt calibration", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
        cal.lines.forEach { PlainText(it) }
        if (cal.treadmill && cal.run == null && cal.guide == null) BeltLoop(cal, onCalibrate)
        if (cal.guideOffered) TopSpeed(cal, onCalibrate)
        cal.guide?.let { GuideCard(it, onCalibrate) }
        cal.run?.let { RunCard(it, cal.listening, onCalibrate) }
        // A refused press, under the controls that sent it.
        RefusalLine(refusal)
        if (cal.points.isNotEmpty()) {
            Text(text = "POINTS", style = NeonType.label, color = PlainGrey)
            cal.points.forEach { PointRow(it, onCalibrate) }
            cal.learnedNote?.let { PlainText(it) }
        }
        if (cal.freshLines.isNotEmpty()) {
            cal.freshLines.forEach { PlainText(it) }
            Buttons(cal.freshButtons, onCalibrate)
        }
    }
}

/** BELT_LOOP: the length kept for this treadmill, with CHANGE, or the field to enter it. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun BeltLoop(cal: Calibration, onCalibrate: (CalPress) -> Unit) {
    var editing by rememberSaveable { mutableStateOf(false) }
    val belt = cal.beltCm
    if (belt != null && !editing) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Reading(CalReading("BELT_LOOP", "${belt.roundToInt()} cm"))
            NeonButton("CHANGE", "edit belt length", NeonCyan, enabled = true, onClick = { editing = true })
        }
        return
    }
    var text by rememberSaveable { mutableStateOf(belt?.roundToInt()?.toString() ?: "") }
    val cm = text.trim().replace(',', '.').toFloatOrNull()
    OutlinedTextField(
        value = text,
        onValueChange = { text = it },
        label = { Text("BELT_LOOP in cm") },
        supportingText = { Text("${cal.minBeltCm.roundToInt()} to ${cal.maxBeltCm.roundToInt()} cm") },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
        modifier = Modifier.fillMaxWidth(),
    )
    NeonButton(
        "SAVE",
        "keep belt length",
        NeonCyan,
        enabled = cm != null,
        onClick = {
            if (cm != null) {
                onCalibrate(CalPress.SetBelt(cm))
                editing = false
            }
        },
        look = ButtonLook.FILLED,
    )
}

/** "What's the fastest you'll walk?": the top speed's stepper and START. */
@Composable
private fun TopSpeed(cal: Calibration, onCalibrate: (CalPress) -> Unit) {
    val low = cal.slowKmh + SPEED_STEP
    var top by rememberSaveable { mutableFloatStateOf(TOP_DEFAULT_KMH.coerceIn(low, cal.maxKmh.coerceAtLeast(low))) }
    val kmh = String.format(Locale.ROOT, "%.1f", top)
    Text(text = "TOP_SPEED", style = NeonType.label, color = PlainGrey)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        StepButton("−", "Lower top speed", NeonCyan, enabled = top - SPEED_STEP >= low - 1e-3f) {
            top = ((top - SPEED_STEP) * 10).roundToInt() / 10f
        }
        Text(text = "$kmh km/h", style = NeonType.stat, color = NeonCyan)
        StepButton("+", "Raise top speed", NeonCyan, enabled = top + SPEED_STEP <= cal.maxKmh + 1e-3f) {
            top = ((top + SPEED_STEP) * 10).roundToInt() / 10f
        }
    }
    NeonButton("START", "plan the walk", NeonCyan, enabled = true, onClick = { onCalibrate(CalPress.GuideStart(top)) }, look = ButtonLook.FILLED)
}

/** The guided walk: its speeds as chips, the checks, the summary, and its buttons. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun GuideCard(guide: CalGuide, onCalibrate: (CalPress) -> Unit) {
    Text(text = guide.title, style = NeonType.codename, color = NeonYellow)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        guide.chips.forEach { chip ->
            val accent = when (chip.mark) {
                ChipMark.NEXT -> NeonYellow
                ChipMark.SAVED -> NeonCyan
                ChipMark.PENDING, ChipMark.SKIPPED -> PlainGrey
            }
            val words = when (chip.mark) {
                ChipMark.SAVED -> "✓ ${chip.label}"
                ChipMark.SKIPPED -> "${chip.label} skipped"
                else -> chip.label
            }
            Tag(words, accent)
        }
    }
    guide.note?.let { LinesText(listOf(it)) }
    guide.checks.forEach { PlainText(it) }
    guide.summary.forEach { Text(text = it, style = NeonType.body, color = MaterialTheme.colorScheme.onSurface) }
    guide.hint?.let { PlainText(it) }
    Buttons(guide.buttons, onCalibrate)
}

/** A tap run: its phase, readings and progress, the TAP target while it listens, and its buttons. */
@Composable
private fun RunCard(run: CalRun, listening: Boolean, onCalibrate: (CalPress) -> Unit) {
    CodenameLabel(run.word, null, NeonYellow)
    Readings(run.readings)
    if (run.steps == null && run.progress < 1f) Progress(run.progress)
    if (listening && run.steps == null) TapTarget(onCalibrate)
    run.lines.forEach { PlainText(it) }
    run.note?.let { LinesText(listOf(it)) }
    run.stepsOffer?.let { PlainText(it) }
    Buttons(run.buttons, onCalibrate)
    run.steps?.let { StepsCard(it, listening, onCalibrate) }
}

/** GAIT_SYNC: the footsteps' readings and progress, the TAP target while tapping, and its buttons. */
@Composable
private fun StepsCard(steps: CalSteps, listening: Boolean, onCalibrate: (CalPress) -> Unit) {
    CodenameLabel("GAIT_SYNC", "stride timing", NeonYellow)
    Readings(steps.readings)
    if (steps.progress < 1f) Progress(steps.progress)
    // While the deck counts, TAP INSTEAD switches to tapping; the target is for tapped footsteps.
    if (listening && steps.buttons.none { it.press == CalPress.Tap }) TapTarget(onCalibrate)
    steps.lines.forEach { PlainText(it) }
    steps.note?.let { LinesText(listOf(it)) }
    Buttons(steps.buttons, onCalibrate)
}

/** The big TAP: the press is the moment, so it fires on the way down. */
@Composable
private fun TapTarget(onCalibrate: (CalPress) -> Unit) {
    val shape = MaterialTheme.shapes.large
    Box(
        contentAlignment = Alignment.Center,
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 120.dp)
            .border(2.dp, NeonCyan.copy(alpha = 0.7f), shape)
            .pointerInput(Unit) { detectTapGestures(onPress = { onCalibrate(CalPress.Tap) }) }
            .semantics {
                role = Role.Button
                contentDescription = "Tap as the mark passes"
                onClick { onCalibrate(CalPress.Tap); true }
            },
    ) {
        Text(text = "TAP", style = NeonType.stat, color = NeonCyan)
    }
}

/** One saved point: its readings, DECK_GAIT's lines, and RUN or ADD RUN. */
@Composable
private fun PointRow(point: CalPoint, onCalibrate: (CalPress) -> Unit) {
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Readings(point.readings)
        point.lines.forEach { PlainText(it) }
        point.runLabel?.let { label ->
            NeonButton(label, "time this speed", NeonCyan, enabled = true, onClick = { onCalibrate(CalPress.RunAt(point.kmh)) })
        }
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Readings(readings: List<CalReading>) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        readings.forEach { Reading(it) }
    }
}

@Composable
private fun Reading(r: CalReading) {
    Column {
        Text(text = r.label, style = NeonType.label, color = PlainGrey)
        Text(text = r.value, style = NeonType.name, color = MaterialTheme.colorScheme.onSurface)
    }
}

@Composable
private fun Progress(share: Float) {
    LinearProgressIndicator(
        progress = { share },
        color = NeonCyan,
        trackColor = Color.White.copy(alpha = 0.1f),
        modifier = Modifier.fillMaxWidth(),
    )
}

/** The card's buttons in a wrap row; the way on filled. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Buttons(buttons: List<CalButton>, onCalibrate: (CalPress) -> Unit) {
    if (buttons.isEmpty()) return
    FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        buttons.forEach { b ->
            NeonButton(
                b.label,
                b.plain,
                NeonCyan,
                enabled = true,
                onClick = { onCalibrate(b.press) },
                look = if (b.primary) ButtonLook.FILLED else ButtonLook.OUTLINE,
            )
        }
    }
}

@Preview(showBackground = true, backgroundColor = 0xFF050505, widthDp = 360)
@Composable
private fun GroundTruthReadyPreview() {
    NeonStriderTheme { GroundTruthPanel(SampleCalibration.ready, null) {} }
}

@Preview(showBackground = true, backgroundColor = 0xFF050505, widthDp = 360)
@Composable
private fun GroundTruthBeltPreview() {
    NeonStriderTheme { GroundTruthPanel(SampleCalibration.noBelt, null) {} }
}

@Preview(showBackground = true, backgroundColor = 0xFF050505, widthDp = 360, heightDp = 900)
@Composable
private fun GroundTruthTappingPreview() {
    NeonStriderTheme { GroundTruthPanel(SampleCalibration.tapping, null) {} }
}

@Preview(showBackground = true, backgroundColor = 0xFF050505, widthDp = 360, heightDp = 900)
@Composable
private fun GroundTruthMeasuredPreview() {
    NeonStriderTheme { GroundTruthPanel(SampleCalibration.measured, null) {} }
}
