package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.haven.Account
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.HavenUi
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.haven.StravaMark
import com.freshbreweddesign.neonstrider.haven.WalkEntry
import com.freshbreweddesign.neonstrider.ui.Format
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.components.PanelGap
import com.freshbreweddesign.neonstrider.ui.components.PanelSlice
import com.freshbreweddesign.neonstrider.ui.components.SectionHeading
import com.freshbreweddesign.neonstrider.ui.components.StatRow
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

/**
 * Saved walks: the phone's own (#559) and every walk DATA_HAVEN pulled to
 * the phone, newest first, under DAILY_TOTAL and this week's totals.
 * neon-core keeps them in the phone's database.
 */
@Composable
fun HistoryScreen(ui: HavenUi, modifier: Modifier = Modifier) {
    LazyColumn(
        modifier = modifier.fillMaxSize(),
        contentPadding = PaddingValues(16.dp),
    ) {
        // No gap between items: the walks join into one panel, so each item above them keeps its own.
        item { ScreenHeading("SESSION_ARCHIVE", "History", Modifier.padding(bottom = PanelGap)) }
        if (ui.walks.isEmpty()) {
            item {
                Panel(Modifier.padding(bottom = PanelGap)) {
                    when (ui.haven.account) {
                        Account.OFF -> PlainText("Turn on DATA_HAVEN in LABS to see your walks.")
                        Account.SIGNED_IN -> {
                            PlainText("No walks yet.")
                            PlainText("Walks from your PC show after the next sync.")
                        }
                        else -> PlainText("Sign in to DATA_HAVEN on the System tab to see your walks.")
                    }
                }
            }
            return@LazyColumn
        }
        item { TotalsPanel(ui.totals, Modifier.padding(bottom = PanelGap)) }
        // The walks as rows of one panel, as the desktop's session list.
        itemsIndexed(ui.walks, key = { _, w -> w.cloudId }) { i, w ->
            WalkRow(w, first = i == 0, last = i == ui.walks.lastIndex)
        }
    }
}

/** DAILY_TOTAL as a stat row, then this week under its ruled heading. */
@Composable
private fun TotalsPanel(t: HavenTotals, modifier: Modifier = Modifier) {
    Panel(modifier) {
        StatRow("DAILY_TOTAL", "distance today", Format.km(t.todayM), "km")
        SectionHeading("This week")
        Text(text = HistoryWords.week(t), style = NeonType.body, color = MaterialTheme.colorScheme.onSurface)
    }
}

@Composable
private fun WalkRow(w: WalkEntry, first: Boolean, last: Boolean) {
    PanelSlice(first = first, last = last) {
        Text(text = HistoryWords.day(w.startMs), style = NeonType.label, color = MaterialTheme.colorScheme.onSurface)
        Text(text = HistoryWords.walk(w), style = NeonType.body, color = MaterialTheme.colorScheme.onSurface)
        Text(text = HistoryWords.device(w.fromDevice, w.recordedHere), style = NeonType.plain)
        HistoryWords.strava(w.strava)?.let { Text(text = it, style = NeonType.plain) }
    }
}

/** History's sentences. */
object HistoryWords {
    private val dayFormat = DateTimeFormatter.ofPattern("EEE d MMM, HH:mm", Locale.getDefault())

    fun day(ms: Long, zone: ZoneId = ZoneId.systemDefault()): String =
        dayFormat.format(Instant.ofEpochMilli(ms).atZone(zone))

    /** "2.41 km in 32:10, 3120 steps." */
    fun walk(w: WalkEntry): String =
        "${Format.km(w.distanceM)} km in ${Format.clock(w.durationS)}, ${Format.count(w.steps)} steps."

    /** "12.42 km in 2:37:10 over 4 walks." */
    fun week(t: HavenTotals): String {
        val walks = if (t.weekWalks == 1) "1 walk" else "${t.weekWalks} walks"
        return "${Format.km(t.weekM)} km in ${Format.clock(t.weekS)} over $walks."
    }

    /** The walk's Strava state; null when it is neither on Strava nor waiting. */
    fun strava(mark: StravaMark): String? = when (mark) {
        StravaMark.UPLOADED -> "On Strava."
        StravaMark.WAITING -> "Waits for Strava."
        StravaMark.NONE -> null
    }

    fun device(name: String, here: Boolean = false): String = when {
        here -> "Recorded on the phone."
        name.isBlank() -> "Recorded on another device."
        else -> "Recorded on $name."
    }
}

@Preview(name = "History, walks from the PC", heightDp = 900)
@Composable
private fun HistoryPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            HistoryScreen(HavenUi(haven = SampleHaven.signedIn, walks = SampleHaven.walks, totals = SampleHaven.totals))
        }
    }
}

@Preview(name = "History, signed out")
@Composable
private fun HistoryEmptyPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) { HistoryScreen(HavenUi(haven = SampleHaven.signedOut)) }
    }
}
