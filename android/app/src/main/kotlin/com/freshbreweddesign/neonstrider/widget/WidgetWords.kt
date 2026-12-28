package com.freshbreweddesign.neonstrider.widget

import com.freshbreweddesign.neonstrider.deck.BeltStatus
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.QuickProgram
import com.freshbreweddesign.neonstrider.ui.Format
import com.freshbreweddesign.neonstrider.ui.LiveWords
import com.freshbreweddesign.neonstrider.ui.NotificationWords
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.temporal.ChronoUnit
import java.time.format.TextStyle
import java.util.Locale

/**
 * A press a widget button sends, by name, so it survives the trip through
 * an Android action. The same presses as the link notification's: only
 * STASIS, DUMP and a program's HOLD, GO, NEXT and END. Nothing here starts
 * a manual walk: ENGAGE and RE-JACK open Live instead.
 */
enum class WidgetPress(val press: DeckPress, val startsBelt: Boolean = false) {
    PAUSE(DeckPress.Pause),
    HOLD(DeckPress.ProgramPause),
    DUMP(DeckPress.Stop),

    /** GO and NEXT may start the belt, so on the lock screen they wait for an unlock (#565). */
    GO(DeckPress.ToggleStart, startsBelt = true),
    NEXT(DeckPress.ProgramSkip, startsBelt = true),
    END(DeckPress.ProgramEnd),
    ;

    companion object {
        fun of(press: DeckPress): WidgetPress? = entries.firstOrNull { it.press == press }
    }
}

/**
 * A widget button: its codename, and the press it sends, or null to open
 * the app: Live, or Programs with [program] picked.
 */
data class WidgetButton(val word: String, val press: WidgetPress?, val program: Int? = null)

/** DAILY_TOTAL's widget: today's km and walking time, and the bar against DAILY_QUOTA. */
data class DailyView(
    val km: String,
    val time: String,
    /** The share of the target walked, 0 to 1; null with no target. */
    val share: Float?,
    /** "/ 5.0 km", or null with no target. */
    val target: String?,
    /** BIO_FEED's line: walks waiting for Health Connect, or today's sent; null when off or nothing to say. */
    val feed: String? = null,
)

/** The week widget: the last 7 days as bars, today last. */
data class WeekView(
    /** Each day's km against the longest day or DAILY_QUOTA's target, whichever is more, 0 to 1. */
    val bars: List<Float>,
    /** Each day's initial ("M"), under its bar. */
    val days: List<String>,
    val totalKm: String,
    /** DAILY_QUOTA's line across the bars, on the same scale; null with no target. */
    val quota: Float? = null,
    /** What a screen reader says for each bar: "Monday, 2.41 km". */
    val spoken: List<String> = emptyList(),
)

/** The Live widget: the link or the walk, with its buttons. */
data class LiveView(
    /** The link's codename with its plain line or the treadmill's name. */
    val title: String,
    /** A walk or a program is under way. */
    val walking: Boolean,
    /** Label and value pairs: TIME, DIST, VEL, TILT. */
    val readings: List<Pair<String, String>>,
    /** The running program's name and step, or null. */
    val program: String?,
    val buttons: List<WidgetButton>,
    /** The last refused press, in the engine's words. */
    val note: String?,
    /** A running program's share of its steps done, 0 to 1, for the bar under its line; null with one step or no program. */
    val stepShare: Float? = null,
    /** Under the bar: "step 2 of 5 · program ends in 24:10"; null for a one-step program that doesn't repeat. */
    val stepLine: String? = null,
)

/** A quick start row: the program, its name (LAST_RUN tagged) and its length and tally line. */
data class ProgramRow(val id: Int, val name: String, val line: String?)

/** The home screen widgets' words (#564): pure, so the rules run on the JVM. */
object WidgetWords {
    fun daily(t: HavenTotals, bio: BioFeedMark = BioFeedMark()): DailyView {
        val quota = t.quotaKm?.takeIf { it > 0 }
        return DailyView(
            km = Format.km(t.todayM),
            time = Format.duration(t.todayS),
            share = quota?.let { (t.todayM / 1000.0 / it).toFloat().coerceIn(0f, 1f) },
            target = quota?.let { "/ ${Format.speed(it.toFloat())} km" },
            feed = feed(t, bio),
        )
    }

    /**
     * Whether Health Connect (and so Cadence) has the walks: the count still
     * waiting, else SENT once today has a walk. Nothing while BIO_FEED is off
     * or before today's first walk.
     */
    fun feed(t: HavenTotals, bio: BioFeedMark): String? = when {
        !bio.on -> null
        bio.waiting > 0 -> "BIO_FEED // ${bio.waiting} WAITING"
        t.todayM > 0 -> "BIO_FEED // SENT"
        else -> null
    }

    /** [today] is the last bar; days with no data read as 0. */
    fun week(t: HavenTotals, today: LocalDate, locale: Locale = Locale.getDefault()): WeekView {
        val metres = List(7) { i -> t.daysM.getOrNull(t.daysM.size - 7 + i) ?: 0.0 }
        val target = t.quotaKm?.takeIf { it > 0 }?.let { it * 1000 }
        // The scale reaches the target too, so its line always sits on the chart.
        val top = maxOf(metres.maxOrNull() ?: 0.0, target ?: 0.0).takeIf { it > 0 }
        val dates = (6 downTo 0).map { back -> today.minusDays(back.toLong()) }
        return WeekView(
            bars = metres.map { m -> if (top == null) 0f else (m / top).toFloat() },
            days = dates.map { initial(it.dayOfWeek, locale) },
            totalKm = Format.km(metres.sum()),
            quota = if (target != null && top != null) (target / top).toFloat() else null,
            spoken = dates.mapIndexed { i, d ->
                val name = if (i == 6) "Today" else d.dayOfWeek.getDisplayName(TextStyle.FULL, locale)
                "$name, ${Format.km(metres[i])} km"
            },
        )
    }

    private fun initial(day: DayOfWeek, locale: Locale): String =
        day.getDisplayName(TextStyle.NARROW, locale)

    /**
     * During a walk: TIME, DIST, VEL and TILT, the program's step, and the
     * notification's buttons, with RE-JACK on a paused manual walk opening
     * Live. Otherwise the link, and ENGAGE opening Live: the belt only
     * starts from inside the app.
     */
    fun live(
        s: DeckSnapshot?,
        note: String? = null,
        today: HavenTotals? = null,
        last: QuickProgram? = null,
    ): LiveView {
        if (s == null) return idle("NO_CARRIER // treadmill offline", note, today, last)
        val title = NotificationWords.title(s)
        val walking = s.link.connected && (s.walk.active || s.program != null)
        if (!walking) return idle(title, note, today, last)
        val readings = listOf(
            "TIME" to Format.clock(s.walk.durationS),
            "DIST" to "${Format.km(s.walk.distanceM)} km",
            "VEL" to "${Format.speed(s.belt.speedKmh)} km/h",
            "TILT" to "${Format.grade(s.belt.inclinePct)} %",
        )
        val program = s.program?.let { p ->
            val left = LiveWords.timeLeft(p)?.let { " $it" } ?: ""
            "${p.name.uppercase()} // ${LiveWords.step(p)}$left"
        }
        val pressed = NotificationWords.actions(s).mapNotNull { a ->
            WidgetPress.of(a.press)?.let { WidgetButton(a.word, it) }
        }
        val rejack = s.program == null && s.belt.status == BeltStatus.PAUSED
        val buttons = (if (rejack) listOf(REJACK) else emptyList()) + pressed
        val p = s.program
        return LiveView(
            title, true, readings, program, buttons.take(3), note,
            stepShare = p?.takeIf { it.stepCount > 1 }?.let { (it.stepIndex.toFloat() / it.stepCount).coerceIn(0f, 1f) },
            stepLine = p?.let { listOfNotNull(LiveWords.progress(it), LiveWords.runLeft(it)).joinToString(" · ").ifEmpty { null } },
        )
    }

    /**
     * No walk: the link, today's km, and ENGAGE, which opens Live, beside the
     * program run last, which opens Programs with it picked. Neither starts
     * the belt.
     */
    private fun idle(title: String, note: String?, today: HavenTotals?, last: QuickProgram?): LiveView {
        val readings = listOfNotNull(
            today?.let { "TODAY" to "${Format.km(it.todayM)} km" },
            last?.let { "LAST_RUN" to it.name },
        )
        val pick = last?.let { WidgetButton(it.name.uppercase().take(PICK_MAX), null, it.id) }
        return LiveView(title, false, readings, null, listOfNotNull(ENGAGE, pick), note)
    }

    /** The program button's longest name before it would crowd ENGAGE. */
    private const val PICK_MAX = 12

    /** ENGAGE on the widget opens Live; the belt starts there. */
    val ENGAGE = WidgetButton("ENGAGE", null)

    /** RE-JACK on a paused walk opens Live, as ENGAGE does. */
    val REJACK = WidgetButton("RE-JACK", null)

    /**
     * The quick start widget's rows: the one run last first, tagged, each
     * with its length and PROGRAM_TALLY. [today] dates the last run in whole
     * days, which the midnight redraw keeps true.
     */
    fun programs(list: List<QuickProgram>, today: LocalDate = LocalDate.now(), zone: ZoneId = ZoneId.systemDefault()): List<ProgramRow> =
        list.map {
            ProgramRow(
                id = it.id,
                name = if (it.lastRun) "${it.name} // LAST_RUN" else it.name,
                line = listOfNotNull(it.detail.substringBefore(" · ").takeIf { d -> d.isNotEmpty() }, tally(it, today, zone))
                    .joinToString(" · ")
                    .takeIf { l -> l.isNotEmpty() },
            )
        }

    /** "12 WALKS · LAST 3 d AGO", or LAST TODAY; null for a program never run. */
    fun tally(p: QuickProgram, today: LocalDate, zone: ZoneId): String? {
        val end = p.lastEndMs ?: return null
        if (p.walks <= 0) return null
        val days = ChronoUnit.DAYS.between(Instant.ofEpochMilli(end).atZone(zone).toLocalDate(), today).coerceAtLeast(0)
        val walks = "${p.walks}${NBSP}${if (p.walks == 1) "WALK" else "WALKS"}"
        val last = if (days == 0L) "LAST${NBSP}TODAY" else "LAST${NBSP}$days${NBSP}d${NBSP}AGO"
        return "$walks · $last"
    }

    private const val NBSP = '\u00A0'

    /** A GO or NEXT pressed on the lock screen: only an unlocked phone starts the belt. */
    const val UNLOCK_FIRST = "Unlock the phone to press GO or NEXT."

    /** The quick start widget with no programs. */
    const val NO_PROGRAMS = "No programs yet."

    /** TODAY with no program run yet. */
    const val NO_LAST_RUN = "No program run yet."
}
