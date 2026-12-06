package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.deck.DeckProfileUi
import com.freshbreweddesign.neonstrider.deck.Diagnostics
import com.freshbreweddesign.neonstrider.deck.SampleDiagnostics
import com.freshbreweddesign.neonstrider.deck.TrafficUi
import com.freshbreweddesign.neonstrider.ui.components.ButtonLook
import com.freshbreweddesign.neonstrider.ui.components.LinesText
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonMagenta
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import java.util.Locale

/** A press on the Diagnostics panel. */
sealed interface DiagnosticsAction {
    /** RECORD (true) or STOP (false) on the traffic recorder. */
    data class Record(val on: Boolean) : DiagnosticsAction

    /** FORGET on DECK_PROFILE. */
    data object Forget : DiagnosticsAction
}

/**
 * Diagnostics on the phone (#561), as the PC's System -> Diagnostics:
 * DECK_PROFILE (what the treadmill taught about the speeds and levels it
 * runs, with FORGET) and the traffic recorder (every packet to and from the
 * treadmill in a file in the app's folder). Both only read the deck.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DiagnosticsPanel(diagnostics: Diagnostics, refusal: String?, onDiagnostics: (DiagnosticsAction) -> Unit) {
    val profile = diagnostics.deckProfile
    val traffic = diagnostics.traffic
    Panel {
        Text(text = "DIAGNOSTICS: Treadmill data", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
        Text(text = "DECK_PROFILE: Learned speeds and levels", style = NeonType.label, color = MaterialTheme.colorScheme.onSurface)
        profileLines(profile).forEach { PlainText(it) }
        Text(text = "TRAFFIC_TAP: Record treadmill traffic", style = NeonType.label, color = MaterialTheme.colorScheme.onSurface)
        trafficLines(traffic).forEach { PlainText(it) }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            if (traffic.recording) {
                NeonButton("STOP", "end recording", NeonMagenta, enabled = true, onClick = { onDiagnostics(DiagnosticsAction.Record(false)) }, look = ButtonLook.FILLED)
            } else {
                NeonButton("RECORD", "start recording", NeonCyan, enabled = true, onClick = { onDiagnostics(DiagnosticsAction.Record(true)) })
            }
            if (profile.learned > 0 || profile.learnedLevels > 0) {
                NeonButton("FORGET", "clear deck profile", NeonMagenta, enabled = profile.linked, onClick = { onDiagnostics(DiagnosticsAction.Forget) })
            }
        }
        LinesText(listOfNotNull(refusal, traffic.stopReason))
    }
}

/** DECK_PROFILE in plain sentences. */
internal fun profileLines(p: DeckProfileUi): List<String> {
    if (p.learned == 0 && p.learnedLevels == 0) {
        return listOf("Nothing learned yet. Each speed and level the treadmill answers is noted here and synced with the PC.")
    }
    val lines = mutableListOf<String>()
    val range = if (p.floorKmh != null && p.ceilingKmh != null) ", ${kmh(p.floorKmh)} to ${kmh(p.ceilingKmh)} km/h" else ""
    lines += "${count(p.learned, "speed")} learned$range."
    if (p.skippedKmh.isNotEmpty()) lines += "Skips ${p.skippedKmh.joinToString(", ") { kmh(it) }} km/h."
    if (p.learnedLevels > 0) {
        val top = p.ceilingLevel?.let { ", top level $it" } ?: ""
        lines += "${count(p.learnedLevels, "incline level")} learned$top."
    }
    if (p.skippedLevels.isNotEmpty()) lines += "Skips level ${p.skippedLevels.joinToString(", ")}."
    return lines
}

/** The recorder's state in plain sentences. */
internal fun trafficLines(t: TrafficUi): List<String> {
    val name = t.fileName ?: return listOf("Off. A recording saves every packet to a file in the app's folder, for a bug report.")
    val size = "${count(t.packets, "packet")}, ${kb(t.bytes)}, ${clock(t.elapsedS)}"
    return listOf(
        if (t.recording) "Recording: $size." else "Saved: $size.",
        name,
        "In Android/data/<app>/files/traffic, which a computer reads over USB.",
    )
}

private fun kmh(v: Float): String = String.format(Locale.ROOT, "%.1f", v)

private fun count(n: Int, what: String): String = if (n == 1) "1 $what" else "$n ${what}s"

private fun kb(bytes: Long): String =
    if (bytes >= 1024 * 1024) String.format(Locale.ROOT, "%.1f MB", bytes / (1024f * 1024f)) else "${(bytes + 1023) / 1024} KB"

private fun clock(s: Int): String = String.format(Locale.ROOT, "%d:%02d", s / 60, s % 60)

@Preview(showBackground = true, backgroundColor = 0xFF0B0B12)
@Composable
private fun DiagnosticsLearnedPreview() {
    NeonStriderTheme { DiagnosticsPanel(SampleDiagnostics.learned, null) {} }
}

@Preview(showBackground = true, backgroundColor = 0xFF0B0B12)
@Composable
private fun DiagnosticsRecordingPreview() {
    NeonStriderTheme { DiagnosticsPanel(SampleDiagnostics.recording, null) {} }
}
