package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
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
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow

/** A refusal from one program's RUN shows under that program. */
fun programSource(id: Int) = "program-run-$id"

/** The programs the engine knows, each with RUN. */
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
            // The desktop draws a program's name in white; its RUN takes the programs' yellow.
            Panel(accent = NeonYellow) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(text = p.name, style = NeonType.name, color = MaterialTheme.colorScheme.onSurface, modifier = Modifier.weight(1f))
                    if (running) {
                        Text(text = "RUNNING", style = NeonType.label, color = NeonYellow)
                    } else {
                        val run = PressWords("RUN", "start program", DeckPress.ProgramRun(p.id))
                        PressButton(
                            words = run,
                            accent = NeonYellow,
                            enabled = linked,
                            onClick = { onPress(programSource(p.id), run.press) },
                        )
                    }
                }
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
