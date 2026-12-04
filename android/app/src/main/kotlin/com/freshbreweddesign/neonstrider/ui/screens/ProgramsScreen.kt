package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.ProgramEntry
import com.freshbreweddesign.neonstrider.deck.Refusal
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.ui.PressWords
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PanelGap
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.PressButton
import com.freshbreweddesign.neonstrider.ui.components.RefusalLine
import com.freshbreweddesign.neonstrider.ui.components.Tag
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow

/**
 * A " · " line whose parts wrap whole, as the desktop's `Joined`: the spaces
 * inside each part become no-break spaces, so "≈0.3 km a cycle" never splits.
 */
fun wholeParts(line: String): String = line.split(" · ").joinToString(" · ") { it.replace(' ', '\u00a0') }

/** A refusal from one program's RUN shows under that program. */
fun programSource(id: Int) = "program-run-$id"

/** The programs the engine knows, each with RUN. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ProgramsScreen(
    snapshot: DeckSnapshot,
    programs: List<ProgramEntry>,
    refusal: Refusal?,
    onPress: (source: String, press: DeckPress) -> Unit,
    modifier: Modifier = Modifier,
) {
    val linked = snapshot.link.connected
    LazyColumn(
        modifier = modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(PanelGap),
    ) {
        item { ScreenHeading("ROUTINE_LIBRARY", "Programs") }
        if (!linked) item { PlainText("Programs run once your treadmill links.") }
        if (programs.isEmpty()) item { PlainText("No programs yet.") }
        items(programs, key = { it.id }) { p ->
            val running = snapshot.program?.id == p.id
            // As the desktop's program row: the name in white with LAST_RUN, RUN in the programs'
            // yellow beside it, then the line of minutes, speed and distance, then the note.
            Panel(accent = NeonYellow) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    FlowRow(
                        modifier = Modifier.weight(1f),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                        verticalArrangement = Arrangement.spacedBy(4.dp),
                        itemVerticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text(text = p.name, style = NeonType.name, color = MaterialTheme.colorScheme.onSurface)
                        if (p.lastRun) Tag("LAST_RUN", NeonCyan)
                    }
                    if (running) {
                        Text(text = "RUNNING", style = NeonType.label, color = NeonYellow)
                    } else {
                        val run = PressWords("RUN", "start program", DeckPress.ProgramRun(p.id))
                        PressButton(
                            words = run,
                            accent = NeonYellow,
                            enabled = linked,
                            onClick = { onPress(programSource(p.id), run.press) },
                            icon = Icons.Outlined.PlayArrow,
                        )
                    }
                }
                if (p.detail.isNotEmpty()) Text(text = wholeParts(p.detail), style = NeonType.plain)
                p.note?.let { Text(text = it, style = NeonType.body, color = PlainGrey) }
                RefusalLine(refusal?.takeIf { it.source == programSource(p.id) }?.message)
            }
        }
    }
}

@Preview(name = "Programs, one running", heightDp = 900)
@Composable
private fun ProgramsPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            ProgramsScreen(SampleSnapshots.programRunning, SampleSnapshots.programs, null, { _, _ -> })
        }
    }
}
