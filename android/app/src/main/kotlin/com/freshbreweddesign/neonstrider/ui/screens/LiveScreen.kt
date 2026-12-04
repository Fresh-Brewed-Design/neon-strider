package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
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
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.PhoneLinkPhase
import com.freshbreweddesign.neonstrider.deck.ProgramState
import com.freshbreweddesign.neonstrider.deck.Refusal
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.ui.Format
import com.freshbreweddesign.neonstrider.ui.LiveWords
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.PressButton
import com.freshbreweddesign.neonstrider.ui.components.RefusalLine
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.components.StatTile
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
 * The link, the running program, the walk's stats and the belt controls. On
 * a tablet or an unfolded foldable ([twoPane]) the stats sit beside the rest.
 */
@Composable
fun LiveScreen(
    snapshot: DeckSnapshot,
    refusal: Refusal?,
    onPress: (source: String, press: DeckPress) -> Unit,
    modifier: Modifier = Modifier,
    twoPane: Boolean = false,
) {
    val controls: @Composable () -> Unit = {
        ScreenHeading("LIVE")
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
    val belt: @Composable () -> Unit = {
        BeltControls(
            s = snapshot,
            refusal = refusal?.takeIf { it.source == SOURCE_BELT }?.message,
            onPress = { onPress(SOURCE_BELT, it) },
        )
    }
    if (twoPane) {
        Row(modifier = modifier.fillMaxSize(), horizontalArrangement = Arrangement.spacedBy(4.dp)) {
            LiveColumn(Modifier.weight(1f)) {
                controls()
                belt()
            }
            LiveColumn(Modifier.weight(1f)) {
                Stats(snapshot)
            }
        }
    } else {
        LiveColumn(modifier) {
            controls()
            Stats(snapshot)
            belt()
        }
    }
}

/** One scrolling column of the Live screen. */
@Composable
private fun LiveColumn(modifier: Modifier, content: @Composable () -> Unit) {
    Column(
        modifier = modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        content()
    }
}

@Composable
private fun LinkPanel(s: DeckSnapshot) {
    val link = LiveWords.link(s)
    val linked = s.link.connected && !s.link.awaitingFirstFrame &&
        (!s.link.phone.labsOn || s.link.phone.phase == PhoneLinkPhase.LINKED)
    Panel(accent = if (linked) NeonCyan else NeonYellow) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.Top,
        ) {
            CodenameLabel(link.word, link.plain, if (linked) NeonCyan else NeonYellow)
            if (s.link.connected) {
                Text(text = LiveWords.status(s.belt.status), style = NeonType.codename, color = NeonCyan)
            }
        }
        LiveWords.offline(s)?.let { PlainText(it) }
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
            Text(text = LiveWords.step(program), style = NeonType.codename, color = NeonYellow)
            LiveWords.timeLeft(program)?.let { Text(text = it, style = NeonType.plain) }
        }
        if (message != null) Text(text = message, style = NeonType.codename, color = NeonYellow)
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            PressButton(
                words = LiveWords.next,
                accent = NeonYellow,
                enabled = linked,
                onClick = { onPress(LiveWords.next.press) },
                modifier = Modifier.weight(1f),
            )
            // END works with the link down: the engine ends the program either way.
            PressButton(
                words = LiveWords.end,
                accent = NeonMagenta,
                enabled = true,
                onClick = { onPress(LiveWords.end.press) },
                modifier = Modifier.weight(1f),
            )
        }
        RefusalLine(refusal)
    }
}

/**
 * The stat tiles, two to a row while both codenames fit on one line, one to a
 * row when the phone's font size makes them wider. Tiles in a row share its
 * width and height.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Stats(s: DeckSnapshot) {
    FlowRow(
        modifier = Modifier.fillMaxWidth(),
        maxItemsInEachRow = 2,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        val tile = Modifier.weight(1f).fillMaxRowHeight()
        StatTile("VELOCITY", "belt speed", Format.speed(s.belt.speedKmh), "km/h", NeonCyan, tile)
        StatTile("TILT", "incline", Format.grade(s.belt.inclinePct), "%", NeonMagenta, tile)
        StatTile("DECK_CYCLES", "walk time", Format.clock(s.walk.durationS), null, NeonCyan, tile)
        StatTile("DISPLACEMENT", "walk distance", Format.km(s.walk.distanceM), "km", NeonCyan, tile)
        StatTile("LOCOMOTION_INC", "step count", Format.count(s.walk.steps), null, NeonCyan, tile)
        StatTile("PULSE_RATE", "heart rate", Format.orDash(s.heartBpm), "bpm", NeonCyan, tile)
    }
}

@Composable
private fun BeltControls(s: DeckSnapshot, refusal: String?, onPress: (DeckPress) -> Unit) {
    val linked = s.link.connected
    Panel {
        Stepper(
            word = "VELOCITY",
            plain = "belt speed",
            accent = NeonCyan,
            enabled = linked,
            downDescription = "Lower belt speed",
            upDescription = "Raise belt speed",
            onStep = { up -> onPress(DeckPress.NudgeSpeed(up)) },
        )
        Stepper(
            word = "TILT",
            plain = "incline",
            accent = NeonMagenta,
            enabled = linked,
            downDescription = "Lower incline",
            upDescription = "Raise incline",
            onStep = { up -> onPress(DeckPress.NudgeIncline(up)) },
        )
        val main = LiveWords.mainButton(s)
        val mainAccent = if (main.word == "HOLD" || main.word == "GO") NeonYellow else NeonCyan
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            PressButton(
                words = main,
                accent = mainAccent,
                enabled = linked,
                onClick = { onPress(main.press) },
                modifier = Modifier.weight(2f),
            )
            PressButton(
                words = LiveWords.dump,
                accent = NeonMagenta,
                enabled = LiveWords.canDump(s),
                onClick = { onPress(LiveWords.dump.press) },
                modifier = Modifier.weight(1f),
            )
        }
        if (!s.belt.status.moving) s.belt.startRefusal?.let { RefusalLine(it) }
        RefusalLine(refusal)
    }
}

@Composable
private fun Stepper(
    word: String,
    plain: String,
    accent: Color,
    enabled: Boolean,
    downDescription: String,
    upDescription: String,
    onStep: (up: Boolean) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StepButton("-", downDescription, accent, enabled) { onStep(false) }
        Column(modifier = Modifier.weight(1f), horizontalAlignment = Alignment.CenterHorizontally) {
            CodenameLabel(word, plain, accent)
        }
        StepButton("+", upDescription, accent, enabled) { onStep(true) }
    }
}

@Composable
private fun LivePreview(snapshot: DeckSnapshot) {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            LiveScreen(snapshot = snapshot, refusal = null, onPress = { _, _ -> })
        }
    }
}

@Preview(name = "Walk in progress", heightDp = 1100)
@Composable
private fun LiveWalkingPreview() = LivePreview(SampleSnapshots.walking)

@Preview(name = "Idle", heightDp = 1100)
@Composable
private fun LiveIdlePreview() = LivePreview(SampleSnapshots.idle)

@Preview(name = "Program running", heightDp = 1300)
@Composable
private fun LiveProgramPreview() = LivePreview(SampleSnapshots.programRunning)

@Preview(name = "Program waiting for GO", heightDp = 1300)
@Composable
private fun LiveWaitingPreview() = LivePreview(SampleSnapshots.programWaiting)

@Preview(name = "No treadmill", heightDp = 1100)
@Composable
private fun LiveOfflinePreview() = LivePreview(SampleSnapshots.offline)
