package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.PhoneLinkPhase
import com.freshbreweddesign.neonstrider.deck.ProgramState
import com.freshbreweddesign.neonstrider.deck.Refusal
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.ui.Format
import com.freshbreweddesign.neonstrider.ui.LiveWords
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.PressButton
import com.freshbreweddesign.neonstrider.ui.components.RefusalLine
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.unit.em
import com.freshbreweddesign.neonstrider.ui.components.ButtonLook
import com.freshbreweddesign.neonstrider.ui.components.FillLastColumn
import com.freshbreweddesign.neonstrider.ui.components.PanelGap
import com.freshbreweddesign.neonstrider.ui.components.RoomyColumn
import com.freshbreweddesign.neonstrider.ui.components.SectionHeading
import com.freshbreweddesign.neonstrider.ui.components.SegmentDisplay
import com.freshbreweddesign.neonstrider.ui.components.StatRow
import com.freshbreweddesign.neonstrider.ui.components.isNeon
import com.freshbreweddesign.neonstrider.ui.components.roomyRow
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey
import com.freshbreweddesign.neonstrider.ui.components.StepButton
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonMagenta
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow

/** Where a refusal shows: under the belt controls, or under the program card. */
const val SOURCE_BELT = "belt"
const val SOURCE_PROGRAM = "program"

/**
 * The link, the running program and the walk's stats above, the belt
 * controls docked at the bottom for one thumb (#559): speed and incline
 * with their values, then ENGAGE (STASIS, RE-JACK, HOLD or GO) and DUMP.
 * The upper part scrolls; the dock stays put, so the controls never move
 * while the stats change. The stats are the desktop's rows, tight; any
 * height left over stays as space under them (#599). A dock taller than a
 * third of the screen (a large font size) scrolls at the end of the stats
 * instead ([DockOrInline]). On a tablet or an unfolded foldable ([twoPane])
 * the controls follow the link and the program in one pane (#596), and the
 * stats panel fills the other, its rows sharing the height as the desktop's
 * roomy rows do. [totals] are the walks saved on the phone, for DAILY_TOTAL
 * and LIFETIME_ODOMETER.
 */
@Composable
fun LiveScreen(
    snapshot: DeckSnapshot,
    refusal: Refusal?,
    onPress: (source: String, press: DeckPress) -> Unit,
    modifier: Modifier = Modifier,
    twoPane: Boolean = false,
    totals: HavenTotals = HavenTotals(),
) {
    val belt: @Composable (inline: Boolean) -> Unit = { inline ->
        BeltControls(
            s = snapshot,
            refusal = refusal?.takeIf { it.source == SOURCE_BELT }?.message,
            onPress = { onPress(SOURCE_BELT, it) },
            // Inline, the scrolling column already gives the sides their margin.
            modifier = if (inline) Modifier else Modifier.padding(start = 16.dp, end = 16.dp, top = PanelGap, bottom = 16.dp),
        )
    }
    val top: @Composable () -> Unit = {
        ScreenHeading("LOCOMOTION_DECK", "Live")
        LinkPanel(snapshot)
        snapshot.program?.let { program ->
            ProgramCard(
                program = program,
                message = snapshot.programMessage,
                linked = snapshot.link.connected,
                refusal = refusal?.takeIf { it.source == SOURCE_PROGRAM }?.message,
                onPress = { onPress(SOURCE_PROGRAM, it) },
            )
        }
    }
    if (twoPane) {
        Row(modifier = modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            // The controls right under the link and the program (#596): a wide window has the height, so no
            // dock and no gap above them. The stats keep their own height beside them.
            Column(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .verticalScroll(rememberScrollState())
                    .padding(16.dp),
                verticalArrangement = Arrangement.spacedBy(PanelGap),
            ) {
                top()
                belt(true)
            }
            FillLastColumn(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxHeight()
                    .verticalScroll(rememberScrollState())
                    .padding(16.dp),
            ) {
                Stats(snapshot, totals, roomy = true)
            }
        }
    } else {
        DockOrInline(modifier = modifier.fillMaxSize(), dock = belt, top = top) {
            Stats(snapshot, totals, roomy = false)
        }
    }
}

/**
 * How much of the screen the docked controls may take: a third, so the
 * stats keep two thirds, room for all their rows.
 */
private const val DOCK_SHARE = 3

/**
 * [top] and the [stats] scroll above the [dock], which stays at the bottom
 * while it takes at most a [DOCK_SHARE]th of the height. A taller dock (a large font size) goes at the
 * end of the scrolling content instead, so the stats never shrink to a
 * sliver.
 */
@Composable
private fun DockOrInline(
    dock: @Composable (inline: Boolean) -> Unit,
    top: @Composable () -> Unit,
    modifier: Modifier = Modifier,
    stats: @Composable () -> Unit,
) {
    val scroll = rememberScrollState()
    val column = Modifier
        .fillMaxWidth()
        .verticalScroll(scroll)
        .padding(start = 16.dp, top = 16.dp, end = 16.dp, bottom = 16.dp)
    SubcomposeLayout(modifier) { constraints ->
        val loose = constraints.copy(minHeight = 0)
        val docked = subcompose("probe") { dock(false) }.map { it.measure(loose.copy(maxHeight = Constraints.Infinity)) }
        val dockHeight = docked.sumOf { it.height }
        val fits = constraints.hasBoundedHeight && dockHeight * DOCK_SHARE <= constraints.maxHeight
        val width = constraints.maxWidth
        val height = if (constraints.hasBoundedHeight) constraints.maxHeight else constraints.minHeight
        if (fits) {
            val above = subcompose("top") {
                Column(column, verticalArrangement = Arrangement.spacedBy(PanelGap)) {
                    top()
                    stats()
                }
            }.map { it.measure(loose.copy(maxHeight = height - dockHeight)) }
            layout(width, height) {
                above.forEach { it.place(0, 0) }
                var y = height - dockHeight
                docked.forEach {
                    it.place(0, y)
                    y += it.height
                }
            }
        } else {
            val all = subcompose("all") {
                Column(column, verticalArrangement = Arrangement.spacedBy(PanelGap)) {
                    top()
                    stats()
                    dock(true)
                }
            }.map { it.measure(loose) }
            layout(width, maxOf(height, all.maxOfOrNull { it.height } ?: 0)) {
                all.forEach { it.place(0, 0) }
            }
        }
    }
}

@Composable
private fun LinkPanel(s: DeckSnapshot) {
    val link = LiveWords.link(s)
    val linked = s.link.connected && !s.link.awaitingFirstFrame &&
        s.link.phone.phase.let { it == PhoneLinkPhase.IDLE || it == PhoneLinkPhase.LINKED }
    Panel(accent = if (linked) NeonCyan else NeonYellow) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.Top,
        ) {
            CodenameLabel(link.word, link.plain, if (linked) NeonCyan else NeonYellow)
            if (s.link.connected) {
                Text(text = LiveWords.status(s.belt.status), style = NeonType.label, color = NeonCyan)
            }
        }
        LiveWords.offline(s)?.let { PlainText(it) }
    }
}

/**
 * Buttons side by side, each as wide as its words on one line and sharing
 * what is left by [weights], all as tall as the tallest. When they don't
 * all fit whole on one line (a large font size), each takes a line of its
 * own at full width, so a button never breaks inside a word.
 */
@Composable
internal fun ButtonRow(weights: List<Float>, content: @Composable () -> Unit) {
    Layout(content = content, modifier = Modifier.fillMaxWidth()) { measurables, constraints ->
        val gap = PanelGap.roundToPx()
        val width = constraints.maxWidth
        val needs = measurables.map { it.maxIntrinsicWidth(Constraints.Infinity) }
        val gaps = gap * (measurables.size - 1).coerceAtLeast(0)
        if (needs.sum() + gaps <= width) {
            val spare = width - gaps - needs.sum()
            val total = weights.take(measurables.size).sum().takeIf { it > 0f } ?: 1f
            val widths = needs.mapIndexed { i, need -> need + (spare * (weights.getOrElse(i) { 0f } / total)).toInt() }
            val height = measurables.mapIndexed { i, m -> m.maxIntrinsicHeight(widths[i]) }.maxOrNull() ?: 0
            val placeables = measurables.mapIndexed { i, m -> m.measure(Constraints.fixed(widths[i], height)) }
            layout(width, height) {
                var x = 0
                placeables.forEach {
                    it.place(x, 0)
                    x += it.width + gap
                }
            }
        } else {
            val placeables = measurables.map { it.measure(Constraints.fixedWidth(width)) }
            val height = placeables.sumOf { it.height } + gaps
            layout(width, height) {
                var y = 0
                placeables.forEach {
                    it.place(0, y)
                    y += it.height + gap
                }
            }
        }
    }
}

@Composable
private fun ProgramCard(
    program: ProgramState,
    message: String?,
    linked: Boolean,
    refusal: String?,
    onPress: (DeckPress) -> Unit,
) {
    Panel(accent = NeonYellow) {
        Text(text = program.name, style = NeonType.name, color = NeonYellow)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.Bottom) {
            Text(text = LiveWords.step(program), style = NeonType.label, color = NeonYellow)
            LiveWords.timeLeft(program)?.let { Text(text = it, style = NeonType.plain) }
        }
        LiveWords.progress(program)?.let { Text(text = wholeParts(it), style = NeonType.plain) }
        LiveWords.runLeft(program)?.let { Text(text = it, style = NeonType.plain) }
        LiveWords.heart(program)?.let { Text(text = wholeParts(it), style = NeonType.label, color = NeonYellow) }
        program.heart?.let { Text(text = it.message, style = NeonType.body, color = PlainGrey) }
        program.passLabel?.let { Text(text = it, style = NeonType.label, color = NeonYellow) }
        if (message != null) Text(text = message, style = NeonType.label, color = NeonYellow)
        ButtonRow(if (program.repeats) listOf(1f, 1f, 1f) else listOf(1f, 1f)) {
            PressButton(
                words = LiveWords.next(program),
                accent = NeonYellow,
                enabled = linked,
                onClick = { onPress(LiveWords.next.press) },
            )
            if (program.repeats) {
                PressButton(
                    words = LiveWords.pass,
                    accent = NeonYellow,
                    enabled = linked,
                    onClick = { onPress(LiveWords.pass.press) },
                )
            }
            // END works with the link down: the engine ends the program either way.
            PressButton(
                words = LiveWords.end,
                accent = NeonMagenta,
                enabled = true,
                onClick = { onPress(LiveWords.end.press) },
            )
        }
        RefusalLine(refusal)
    }
}

/**
 * The walk's stats as the desktop's Live page groups them (statGroups.ts):
 * THIS WALK, TODAY AND ALL TIME, then NOW, each a ruled heading over rows of
 * codename, plain line and number. PC time and NEURAL_FLUIDITY are the
 * desktop's own and stay off the phone. DAILY_TOTAL and LIFETIME_ODOMETER
 * count the walk under way with the saved ones. [roomy] rows share any
 * spare height the panel is given; otherwise they sit tight.
 */
@Composable
private fun Stats(s: DeckSnapshot, totals: HavenTotals, roomy: Boolean) {
    val walking = if (s.walk.active) s.walk.distanceM else 0.0
    val row = if (roomy) Modifier.roomyRow() else Modifier
    Panel(modifier = if (roomy) Modifier.fillMaxHeight() else Modifier) {
        RoomyColumn(modifier = if (roomy) Modifier.fillMaxHeight() else Modifier, gap = 6.dp) {
            SectionHeading("This walk")
            StatRow("DECK_CYCLES", "walk time", Format.clock(s.walk.durationS), null, row)
            StatRow("DISPLACEMENT", "walk distance", Format.km(s.walk.distanceM), "km", row)
            // The climb keeps the desktop's magenta: TILT's colour.
            StatRow("ALTITUDE_GAIN", "metres climbed", Format.climb(s.walk.climbM), "m", row, valueColor = NeonMagenta)
            StatRow("LOCOMOTION_INC", "step count", Format.count(s.walk.steps), null, row)
            StatRow("GAIT_TEMPO", "steps per minute", Format.orDash(s.walk.cadenceSpm), "spm", row)
            StatRow("METABOLIC_BURN", "calories burned", Format.kcal(s.walk.calories), "kcal", row)
            SectionHeading("Today and all time")
            StatRow("DAILY_TOTAL", "distance today", Format.km(totals.todayM + walking), "km", row)
            StatRow("LIFETIME_ODOMETER", "all-time distance", Format.lifetimeKm(totals.lifetimeM + walking), "km", row)
            SectionHeading("Now")
            StatRow("PULSE_RATE", "heart rate", Format.orDash(s.heartBpm), "bpm", row)
        }
    }
}

@Composable
private fun BeltControls(
    s: DeckSnapshot,
    refusal: String?,
    onPress: (DeckPress) -> Unit,
    modifier: Modifier = Modifier,
) {
    val linked = s.link.connected
    Panel(modifier = modifier) {
        Stepper(
            word = "VELOCITY",
            value = Format.speed(s.belt.speedKmh),
            unit = "km/h",
            accent = NeonCyan,
            enabled = linked,
            downDescription = "Lower belt speed",
            upDescription = "Raise belt speed",
            onStep = { up -> onPress(DeckPress.NudgeSpeed(up)) },
        )
        Stepper(
            word = "TILT",
            value = Format.grade(s.belt.inclinePct),
            unit = "%",
            accent = NeonMagenta,
            enabled = linked,
            downDescription = "Lower incline",
            upDescription = "Raise incline",
            onStep = { up -> onPress(DeckPress.NudgeIncline(up)) },
        )
        val main = LiveWords.mainButton(s)
        val mainAccent = if (main.word == "HOLD" || main.word == "GO") NeonYellow else NeonCyan
        // The desktop fills GO while a program waits for it: the press the program is waiting for.
        val waitsForGo = main.word == "GO" && s.program?.waiting == true
        ButtonRow(listOf(2f, 1f)) {
            PressButton(
                words = main,
                accent = mainAccent,
                enabled = linked,
                onClick = { onPress(main.press) },
                look = if (waitsForGo) ButtonLook.FILLED else ButtonLook.OUTLINE,
            )
            PressButton(
                words = LiveWords.dump,
                accent = NeonMagenta,
                enabled = LiveWords.canDump(s),
                onClick = { onPress(LiveWords.dump.press) },
                look = ButtonLook.STOP,
            )
        }
        if (!s.belt.status.moving) s.belt.startRefusal?.let { RefusalLine(it) }
        RefusalLine(refusal)
    }
}

/**
 * Minus, the value with its codename, plus: one row a thumb can work. In
 * NEON the value is the desktop's seven-segment reading in [accent].
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Stepper(
    word: String,
    value: String,
    unit: String,
    accent: Color,
    enabled: Boolean,
    downDescription: String,
    upDescription: String,
    onStep: (up: Boolean) -> Unit,
) {
    val neon = isNeon
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StepButton("-", downDescription, accent, enabled) { onStep(false) }
        Column(modifier = Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
            Text(
                text = word,
                style = if (neon) NeonType.label.copy(letterSpacing = 0.2.em) else NeonType.codename,
                color = if (neon) PlainGrey else accent,
            )
            // The unit wraps under the value when a large font size leaves no room beside it.
            FlowRow(
                horizontalArrangement = Arrangement.spacedBy(4.dp, Alignment.CenterHorizontally),
                itemVerticalAlignment = Alignment.Bottom,
            ) {
                if (neon) {
                    SegmentDisplay(value, accent, Modifier.alpha(if (enabled) 1f else 0.45f))
                } else {
                    Text(text = value, style = NeonType.stat, color = MaterialTheme.colorScheme.onSurface)
                }
                Text(text = unit, style = NeonType.unit, modifier = Modifier.padding(bottom = 2.dp))
            }
        }
        StepButton("+", upDescription, accent, enabled) { onStep(true) }
    }
}

@Composable
private fun LivePreview(snapshot: DeckSnapshot) {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            LiveScreen(snapshot = snapshot, refusal = null, onPress = { _, _ -> }, totals = SampleHaven.totals)
        }
    }
}

@Preview(name = "Walk in progress", heightDp = 800)
@Composable
private fun LiveWalkingPhonePreview() = LivePreview(SampleSnapshots.walking)

@Preview(name = "Walk in progress, font size 2.0", heightDp = 800, fontScale = 2f)
@Composable
private fun LiveWalkingLargeFontPreview() = LivePreview(SampleSnapshots.walking)

@Preview(name = "Walk in progress, tall", heightDp = 1100)
@Composable
private fun LiveWalkingPreview() = LivePreview(SampleSnapshots.walking)

@Preview(name = "Idle", heightDp = 1100)
@Composable
private fun LiveIdlePreview() = LivePreview(SampleSnapshots.idle)

@Preview(name = "Program running", heightDp = 1300)
@Composable
private fun LiveProgramPreview() = LivePreview(SampleSnapshots.programRunning)

@Preview(name = "One-step program running", heightDp = 1300)
@Composable
private fun LiveOneStepPreview() = LivePreview(SampleSnapshots.programOneStep)

@Preview(name = "Program waiting for GO", heightDp = 1300)
@Composable
private fun LiveWaitingPreview() = LivePreview(SampleSnapshots.programWaiting)

@Preview(name = "No treadmill", heightDp = 1100)
@Composable
private fun LiveOfflinePreview() = LivePreview(SampleSnapshots.offline)
