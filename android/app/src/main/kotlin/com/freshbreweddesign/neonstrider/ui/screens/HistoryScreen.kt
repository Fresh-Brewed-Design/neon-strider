package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.haven.Account
import com.freshbreweddesign.neonstrider.haven.BeltService
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.HavenUi
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.haven.StravaMark
import com.freshbreweddesign.neonstrider.haven.WalkEntry
import com.freshbreweddesign.neonstrider.ui.Format
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.components.PanelGap
import com.freshbreweddesign.neonstrider.ui.components.PanelSlice
import com.freshbreweddesign.neonstrider.ui.components.RefusalLine
import com.freshbreweddesign.neonstrider.ui.components.SectionHeading
import com.freshbreweddesign.neonstrider.ui.components.StatRow
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonMagenta
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow
import kotlinx.coroutines.delay
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale
import kotlin.math.roundToInt

/**
 * Saved walks: the phone's own (#559) and every walk DATA_HAVEN pulled to
 * the phone, newest first, under DAILY_TOTAL and this week's totals.
 * BELT_SERVICE goes over the walks while due and under them otherwise
 * (`HistoryWords.beltOverWalks`).
 * neon-core keeps them in the phone's database.
 */
@Composable
fun HistoryScreen(ui: HavenUi, modifier: Modifier = Modifier, onHaven: (HavenAction) -> Unit = {}) {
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
        item { TotalsPanel(ui, Modifier.padding(bottom = PanelGap)) }
        // BELT_SERVICE sits over the walks only while it has something to say (HistoryWords.beltOverWalks);
        // the rest of the time it waits under them, so the newest walk is right under the totals.
        val belt = ui.belt
        val beltOver = belt != null && HistoryWords.beltOverWalks(belt, ui.beltNote)
        if (belt != null && beltOver) {
            item { BeltPanel(belt, ui.beltNote, onHaven, Modifier.padding(bottom = PanelGap)) }
        }
        // The walks as rows of one panel, as the desktop's session list.
        itemsIndexed(ui.walks, key = { _, w -> w.cloudId }) { i, w ->
            WalkRow(w, first = i == 0, last = i == ui.walks.lastIndex)
        }
        if (belt != null && !beltOver) {
            item { BeltPanel(belt, ui.beltNote, onHaven, Modifier.padding(top = PanelGap)) }
        }
    }
}

/**
 * DAILY_TOTAL and THIS WEEK as stat rows, as the desktop's summary, then whether Health Connect has
 * the walks ([HistoryWords.health]).
 */
@Composable
private fun TotalsPanel(ui: HavenUi, modifier: Modifier = Modifier) {
    val t = ui.totals
    Panel(modifier) {
        StatRow("DAILY_TOTAL", "distance today", Format.km(t.todayM), "km")
        StatRow("THIS WEEK", HistoryWords.weekLine(t), Format.km(t.weekM), "km")
        HistoryWords.health(ui)?.let { PlainText(it) }
    }
}

/**
 * BELT_SERVICE: the PC's belt reminder (#561), counted over every walk here,
 * the PC's too, as the PC counts the phone's. Yellow when due, as the PC's
 * notice. MARK SERVICED asks once more (CONFIRM?) before the count starts over.
 */
@Composable
private fun BeltPanel(belt: BeltService, note: String?, onHaven: (HavenAction) -> Unit, modifier: Modifier = Modifier) {
    var arming by remember { mutableStateOf(false) }
    LaunchedEffect(arming) {
        if (arming) {
            delay(CONFIRM_MS)
            arming = false
        }
    }
    val accent = if (belt.due) NeonYellow else MaterialTheme.colorScheme.outline
    Panel(modifier, accent = accent) {
        StatRow(
            "BELT_SERVICE",
            if (belt.due) "belt service due" else "belt maintenance",
            HistoryWords.beltShare(belt.progress),
            "%",
            valueColor = if (belt.due) NeonYellow else MaterialTheme.colorScheme.onSurface,
        )
        PlainText(belt.line)
        if (belt.due) PlainText("Lubricate your deck with silicone oil.")
        NeonButton(
            if (arming) "CONFIRM?" else "MARK SERVICED",
            "count from now",
            if (belt.due) NeonYellow else NeonCyan,
            enabled = true,
            onClick = {
                if (arming) onHaven(HavenAction.MarkServiced)
                arming = !arming
            },
        )
        if (belt.waiting) PlainText("Goes to the PC at the next sync.")
        RefusalLine(note)
    }
}

/** How long CONFIRM? waits for the second press: the HUD's 4 s. */
private const val CONFIRM_MS = 4_000L

/**
 * One walk as a row of the desktop's session list: the day and time, then
 * its numbers (distance, time, kcal, average speed, and the climb in TILT's
 * magenta when it went uphill), then where it was recorded and its Strava
 * state, a short line each.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun WalkRow(w: WalkEntry, first: Boolean, last: Boolean) {
    PanelSlice(first = first, last = last) {
        Text(text = HistoryWords.day(w.startMs), style = NeonType.plain)
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(16.dp),
            itemVerticalAlignment = Alignment.Bottom,
        ) {
            WalkNumber(Format.km(w.distanceM), "km")
            WalkNumber(Format.duration(w.durationS), null)
            WalkNumber(Format.kcal(w.calories), "kcal")
            WalkNumber(if (w.avgSpeedKmh > 0) Format.speed(w.avgSpeedKmh.toFloat()) else "-", "km/h")
            if (w.climbM > 0) WalkNumber(Format.climb(w.climbM), "m", NeonMagenta)
        }
        Text(text = HistoryWords.device(w.fromDevice, w.recordedHere), style = NeonType.plain)
        HistoryWords.strava(w.strava)?.let { Text(text = it, style = NeonType.plain) }
    }
}

/** A number of a walk's row with its unit, kept together on one line. */
@Composable
private fun WalkNumber(value: String, unit: String?, colour: Color = MaterialTheme.colorScheme.onSurface) {
    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(text = value, style = NeonType.body, color = colour, softWrap = false)
        if (unit != null) Text(text = unit, style = NeonType.unit, softWrap = false)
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

    /** THIS WEEK's plain line, as the desktop's summary: "2h 37m · 4 walks". */
    fun weekLine(t: HavenTotals): String {
        val walks = if (t.weekWalks == 1) "1 walk" else "${t.weekWalks} walks"
        return "${Format.duration(t.weekS)} · $walks"
    }

    /** "12.42 km in 2:37:10 over 4 walks." */
    fun week(t: HavenTotals): String {
        val walks = if (t.weekWalks == 1) "1 walk" else "${t.weekWalks} walks"
        return "${Format.km(t.weekM)} km in ${Format.clock(t.weekS)} over $walks."
    }

    /**
     * Whether Health Connect (and so Cadence) has the walks: BIO_FEED's problem, the walks still
     * waiting, or today's sent, by the DAILY_TOTAL widget's rule (`WidgetWords.feed`). Null while
     * BIO_FEED is off, or with nothing waiting and no walk today.
     */
    fun health(ui: HavenUi): String? {
        val h = ui.haven
        return when {
            !h.bioFeedOn -> null
            ui.healthNote != null -> ui.healthNote
            h.bioFeedWaiting == 1 -> "1 walk waits for Health Connect."
            h.bioFeedWaiting > 1 -> "${h.bioFeedWaiting} walks wait for Health Connect."
            ui.totals.todayM > 0 -> "Today's walks are in Health Connect."
            else -> null
        }
    }

    /** The walk's Strava state; null when it is neither on Strava nor waiting. */
    fun strava(mark: StravaMark): String? = when (mark) {
        StravaMark.UPLOADED -> "On Strava."
        StravaMark.WAITING -> "Waits for Strava."
        StravaMark.NONE -> null
    }

    /**
     * Whether BELT_SERVICE goes over the walks: while due, while MARK SERVICED waits for the
     * next sync, or with a refusal to read. Otherwise it goes under them.
     */
    fun beltOverWalks(belt: BeltService, note: String?): Boolean = belt.due || belt.waiting || note != null

    /** BELT_SERVICE's share of the interval, whole percent: "73". */
    fun beltShare(progress: Float): String = (progress * 100).roundToInt().coerceAtLeast(0).toString()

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
            HistoryScreen(
                HavenUi(haven = SampleHaven.signedIn, walks = SampleHaven.walks, totals = SampleHaven.totals, belt = SampleHaven.belt),
            )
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

@Preview(name = "History, belt service due")
@Composable
private fun HistoryBeltDuePreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            HistoryScreen(
                HavenUi(
                    haven = SampleHaven.signedIn,
                    walks = SampleHaven.walks,
                    totals = SampleHaven.totals,
                    belt = SampleHaven.beltDue,
                ),
            )
        }
    }
}
