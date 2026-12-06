package com.freshbreweddesign.neonstrider.widget

import android.app.KeyguardManager
import android.content.Context
import android.content.Intent
import android.net.Uri
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpSize
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.GlanceTheme
import androidx.glance.LocalContext
import androidx.glance.LocalSize
import androidx.glance.action.Action
import androidx.glance.action.ActionParameters
import androidx.glance.action.actionParametersOf
import androidx.glance.action.clickable
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.LinearProgressIndicator
import androidx.glance.appwidget.SizeMode
import androidx.glance.appwidget.action.ActionCallback
import androidx.glance.appwidget.action.actionRunCallback
import androidx.glance.appwidget.action.actionStartActivity
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.appwidget.updateAll
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.ColumnScope
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.width
import androidx.glance.material3.ColorProviders
import androidx.glance.semantics.contentDescription
import androidx.glance.semantics.semantics
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import com.freshbreweddesign.neonstrider.MainActivity
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.QuickProgram
import com.freshbreweddesign.neonstrider.ui.theme.NeonScheme
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.time.LocalDate

/**
 * The home screen widgets (#564), in Jetpack Glance: DAILY_TOTAL, the week,
 * Live and the program quick start. Each draws [WidgetWords]' words; what
 * they read sits here, in the process, and changes only when a walk is
 * saved, a sync or a BIO_FEED round finishes, the theme changes or the day
 * turns ([refresh], [MidnightRedraw]), or, for Live, as the deck's snapshot
 * changes. No widget runs on a timer.
 */
object Widgets {
    /** Live's last refused press, under its buttons until the next one. */
    val liveNote = MutableStateFlow<String?>(null)

    internal val totals = MutableStateFlow<HavenTotals?>(null)
    internal val programs = MutableStateFlow<List<QuickProgram>?>(null)
    internal val theme = MutableStateFlow<ThemeChoice?>(null)
    internal val bioFeed = MutableStateFlow<BioFeedMark?>(null)

    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)

    /** At most the quick start widget's rows. */
    const val PROGRAM_ROWS = 3

    /** Read the totals, the programs and the theme again, and redraw every widget. */
    suspend fun refresh(context: Context) {
        val app = context.applicationContext
        load(app)
        DailyWidget().updateAll(app)
        WeekWidget().updateAll(app)
        ProgramWidget().updateAll(app)
        LiveWidget().updateAll(app)
        runCatching { WidgetPreviews.publishIfDue(app) }
    }

    /** [refresh] from code that has no coroutine: a walk saved, a sync done, THEME picked. */
    fun refreshSoon(context: Context) {
        val app = context.applicationContext
        scope.launch { runCatching { refresh(app) } }
    }

    private var lastLive: LiveView? = null
    private var lastSaved: Int? = null

    /**
     * The link service's beat: Live redraws when its words change (about once
     * a second during a walk, the clock), and a walk saved with the app
     * closed reaches DAILY_TOTAL and the week.
     */
    @Synchronized
    fun deckChanged(context: Context, s: DeckSnapshot) {
        val app = context.applicationContext
        val view = liveView(s, liveNote.value)
        if (view != lastLive) {
            lastLive = view
            scope.launch { runCatching { LiveWidget().updateAll(app) } }
        }
        val saved = s.walk.savedWalks
        if (lastSaved != null && saved != lastSaved) refreshSoon(app)
        lastSaved = saved
    }

    /** LIVE's words: the deck, with today's km and the program run last for when no walk is under way. */
    internal fun liveView(s: DeckSnapshot?, note: String?): LiveView =
        WidgetWords.live(s, note, totals.value, programs.value?.firstOrNull { it.lastRun })

    /** The first draw of a widget in this process reads what it needs. */
    internal suspend fun loadIfNeeded(context: Context) {
        if (totals.value == null || programs.value == null || theme.value == null || bioFeed.value == null) load(context)
    }

    private suspend fun load(context: Context) = withContext(Dispatchers.IO) {
        val source = createWidgetSource(context)
        totals.value = runCatching { source.totals() }.getOrDefault(HavenTotals())
        bioFeed.value = runCatching { source.bioFeed() }.getOrDefault(BioFeedMark())
        programs.value = runCatching { source.programs(PROGRAM_ROWS) }.getOrDefault(emptyList())
        // The launcher's shortcuts follow the program run last (#565).
        runCatching { AppShortcuts.update(context, programs.value.orEmpty()) }
        theme.value = runCatching { source.theme() }.getOrDefault(ThemeChoice.NEON)
        // The new day starts at 0 on DAILY_TOTAL and the week without waiting for a walk or sync.
        runCatching { MidnightRedraw.schedule(context) }
    }

    // ---- Opening the app ----

    const val ACTION_OPEN = "com.freshbreweddesign.neonstrider.widget.OPEN"
    const val EXTRA_TAB = "tab"
    const val EXTRA_PROGRAM = "program"
    const val TAB_LIVE = "live"
    const val TAB_PROGRAMS = "programs"
    const val TAB_HISTORY = "history"

    /** The app on [tab], with [program] picked on Programs. Each target its own URI, so Android keeps them apart. */
    fun open(context: Context, tab: String, program: Int? = null): Intent =
        Intent(context, MainActivity::class.java)
            .setAction(ACTION_OPEN)
            .setData(Uri.parse("neonstrider://widget/$tab/${program ?: ""}"))
            .putExtra(EXTRA_TAB, tab)
            .apply { if (program != null) putExtra(EXTRA_PROGRAM, program) }
            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_SINGLE_TOP)
}

/** A widget button's press, through Glance's callback. */
class WidgetPressCallback : ActionCallback {
    override suspend fun onAction(context: Context, glanceId: GlanceId, parameters: ActionParameters) {
        val press = parameters[PressKey]?.let { name -> WidgetPress.entries.firstOrNull { it.name == name } } ?: return
        // A widget on the lock screen: a press that may start the belt needs the phone unlocked (#565).
        val locked = context.getSystemService(KeyguardManager::class.java)?.isKeyguardLocked == true
        Widgets.liveNote.value = if (press.startsBelt && locked) {
            WidgetWords.UNLOCK_FIRST
        } else {
            withContext(Dispatchers.IO) { createWidgetSource(context).press(press) }
        }
        LiveWidget().updateAll(context)
    }

    companion object {
        val PressKey = ActionParameters.Key<String>("press")
    }
}

// ---- Look ----

/** The theme the app uses: NEON's own colours, or Material You's (Glance's default, the wallpaper's on Android 12+). */
@Composable
private fun Themed(content: @Composable () -> Unit) {
    val choice by Widgets.theme.collectAsState()
    if (choice == ThemeChoice.MATERIAL_YOU) {
        GlanceTheme(content = content)
    } else {
        GlanceTheme(colors = NeonColours, content = content)
    }
}

private val NeonColours = ColorProviders(scheme = NeonScheme)

/** The widget's panel: the theme's surface with rounded corners. */
@Composable
private fun Frame(onClick: Action?, pad: Dp = 12.dp, content: @Composable () -> Unit) {
    val base = GlanceModifier
        .fillMaxSize()
        .background(GlanceTheme.colors.widgetBackground)
        .cornerRadius(16.dp)
        .padding(pad)
    Box(modifier = if (onClick != null) base.clickable(onClick) else base) { content() }
}

@Composable
private fun Codename(text: String) = Text(
    text = text,
    style = TextStyle(color = GlanceTheme.colors.primary, fontSize = 12.sp, fontWeight = FontWeight.Bold),
    maxLines = 1,
)

@Composable
private fun Plain(text: String, maxLines: Int = 1) = Text(
    text = text,
    style = TextStyle(color = GlanceTheme.colors.onSurfaceVariant, fontSize = 12.sp),
    maxLines = maxLines,
)

@Composable
private fun Big(text: String, unit: String?) {
    Row(verticalAlignment = Alignment.Bottom) {
        Text(
            text = text,
            style = TextStyle(color = GlanceTheme.colors.onSurface, fontSize = 26.sp, fontWeight = FontWeight.Bold),
            maxLines = 1,
        )
        if (unit != null) {
            Spacer(GlanceModifier.width(4.dp))
            Text(text = unit, style = TextStyle(color = GlanceTheme.colors.onSurfaceVariant, fontSize = 13.sp), maxLines = 1)
        }
    }
}

/** A button: its codename on the theme's container colour. */
@Composable
private fun Press(word: String, onClick: Action) {
    Box(
        modifier = GlanceModifier
            .background(GlanceTheme.colors.primaryContainer)
            .cornerRadius(8.dp)
            .padding(horizontal = 12.dp, vertical = 8.dp)
            .clickable(onClick),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = word,
            style = TextStyle(color = GlanceTheme.colors.onPrimaryContainer, fontSize = 13.sp, fontWeight = FontWeight.Bold),
            maxLines = 1,
        )
    }
}

// ---- DAILY_TOTAL (small) ----

/** DAILY_TOTAL: today's km and walking time, with DAILY_QUOTA's bar and BIO_FEED's line. A tap opens History. */
class DailyWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact
    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(110.dp, 110.dp), DpSize(250.dp, 110.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadIfNeeded(context)
        provideContent { Daily() }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadIfNeeded(context)
        provideContent { Daily() }
    }
}

@Composable
private fun Daily() {
    val totals by Widgets.totals.collectAsState()
    val bio by Widgets.bioFeed.collectAsState()
    val programs by Widgets.programs.collectAsState()
    val last = programs.orEmpty().firstOrNull { it.lastRun }
    Themed { DailyContent(WidgetWords.daily(totals ?: HavenTotals(), bio ?: BioFeedMark()), last) }
}

@Composable
private fun DailyContent(v: DailyView, last: QuickProgram?) {
    val context = LocalContext.current
    val size = LocalSize.current
    if (size.height < COMPACT_HEIGHT) {
        // 1×1 or 2×1: the km alone, its unit and the quota bar where they fit.
        Frame(actionStartActivity(Widgets.open(context, Widgets.TAB_HISTORY)), pad = 8.dp) {
            Column(modifier = GlanceModifier.fillMaxSize(), verticalAlignment = Alignment.CenterVertically) {
                Big(v.km, if (size.width >= COMPACT_UNIT_WIDTH) "km" else null)
                if (v.share != null && size.height >= COMPACT_BAR_HEIGHT) {
                    Spacer(GlanceModifier.height(4.dp))
                    LinearProgressIndicator(
                        progress = v.share,
                        modifier = GlanceModifier.fillMaxWidth().height(4.dp),
                        color = GlanceTheme.colors.primary,
                        backgroundColor = GlanceTheme.colors.surfaceVariant,
                    )
                }
            }
        }
        return
    }
    if (size.width >= TODAY_WIDTH) {
        // TODAY: wide, DAILY_TOTAL beside the program run last, one tap from Programs.
        Frame(actionStartActivity(Widgets.open(context, Widgets.TAB_HISTORY))) {
            Row(modifier = GlanceModifier.fillMaxSize()) {
                Column(modifier = GlanceModifier.defaultWeight()) { DailyColumn(v) }
                Spacer(GlanceModifier.width(12.dp))
                Column(modifier = GlanceModifier.defaultWeight()) { LastRunColumn(last) }
            }
        }
        return
    }
    Frame(actionStartActivity(Widgets.open(context, Widgets.TAB_HISTORY))) {
        Column(modifier = GlanceModifier.fillMaxSize()) { DailyColumn(v) }
    }
}

/** DAILY_TOTAL's own column: the km, the time and target, the bar and BIO_FEED's line. */
@Composable
private fun DailyColumn(v: DailyView) {
    Codename("DAILY_TOTAL")
    Big(v.km, "km")
    Plain(listOfNotNull(v.time, v.target).joinToString(" · "))
    if (v.share != null) {
        Spacer(GlanceModifier.height(6.dp))
        LinearProgressIndicator(
            progress = v.share,
            modifier = GlanceModifier.fillMaxWidth().height(4.dp),
            color = GlanceTheme.colors.primary,
            backgroundColor = GlanceTheme.colors.surfaceVariant,
        )
    }
    // BIO_FEED under the bar, where the widget is tall enough for a line more.
    if (v.feed != null && LocalSize.current.height >= FEED_MIN_HEIGHT) {
        Spacer(GlanceModifier.height(6.dp))
        Plain(v.feed)
    }
}

/** TODAY's second column: the program run last with its length and tally, and a button that picks it on Programs. */
@Composable
private fun ColumnScope.LastRunColumn(last: QuickProgram?) {
    val context = LocalContext.current
    Codename("LAST_RUN")
    if (last == null) {
        Plain(WidgetWords.NO_LAST_RUN, maxLines = 2)
        return
    }
    Text(
        text = last.name,
        style = TextStyle(color = GlanceTheme.colors.onSurface, fontSize = 15.sp, fontWeight = FontWeight.Bold),
        maxLines = 1,
    )
    WidgetWords.programs(listOf(last.copy(lastRun = false))).first().line?.let { Plain(it, maxLines = 2) }
    Spacer(GlanceModifier.defaultWeight())
    // Opens Programs with it PICKED; RUN there starts it. Nothing runs from the home screen.
    Press("PICK", actionStartActivity(Widgets.open(context, Widgets.TAB_PROGRAMS, last.id)))
}

/** From this width DAILY_TOTAL grows into TODAY, with the program run last beside it. */
private val TODAY_WIDTH = 250.dp

/** The smallest DAILY_TOTAL that has room for BIO_FEED's line under the bar. */
private val FEED_MIN_HEIGHT = 120.dp

/** Under this height (a 1×1 or 2×1 cell) DAILY_TOTAL shows only the km. */
private val COMPACT_HEIGHT = 100.dp

/** A compact DAILY_TOTAL this wide or more keeps "km" beside the number. */
private val COMPACT_UNIT_WIDTH = 100.dp

/** A compact DAILY_TOTAL this tall or more keeps DAILY_QUOTA's bar. */
private val COMPACT_BAR_HEIGHT = 64.dp

class DailyWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = DailyWidget()
}

// ---- The week (medium) ----

/** The last 7 days as bars, today last, with their total. A tap opens History. */
class WeekWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact
    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(180.dp, 110.dp), DpSize(250.dp, 110.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadIfNeeded(context)
        provideContent { Week() }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadIfNeeded(context)
        provideContent { Week() }
    }
}

@Composable
private fun Week() {
    val totals by Widgets.totals.collectAsState()
    Themed { WeekContent(WidgetWords.week(totals ?: HavenTotals(), LocalDate.now())) }
}

@Composable
private fun WeekContent(v: WeekView) {
    val context = LocalContext.current
    val size = LocalSize.current
    // The bars take what the words leave: the heading, the day letters and the padding.
    val tallest: Dp = (size.height - 72.dp).coerceAtLeast(16.dp)
    Frame(actionStartActivity(Widgets.open(context, Widgets.TAB_HISTORY))) {
        Column(modifier = GlanceModifier.fillMaxSize()) {
            Row(verticalAlignment = Alignment.Bottom, modifier = GlanceModifier.fillMaxWidth()) {
                Codename("LAST 7 DAYS")
                Spacer(GlanceModifier.defaultWeight())
                Text(
                    text = "${v.totalKm} km",
                    style = TextStyle(color = GlanceTheme.colors.onSurface, fontSize = 14.sp, fontWeight = FontWeight.Bold),
                    maxLines = 1,
                )
            }
            Spacer(GlanceModifier.height(6.dp))
            Box(modifier = GlanceModifier.fillMaxWidth().height(tallest)) {
                Row(modifier = GlanceModifier.fillMaxSize(), verticalAlignment = Alignment.Bottom) {
                    v.bars.forEachIndexed { i, share ->
                        Column(
                            modifier = GlanceModifier.defaultWeight().semantics { contentDescription = v.spoken.getOrElse(i) { "" } },
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            val today = i == v.bars.lastIndex
                            Box(
                                modifier = GlanceModifier
                                    .width(14.dp)
                                    .height((tallest * share).coerceAtLeast(2.dp))
                                    .cornerRadius(3.dp)
                                    .background(if (today) GlanceTheme.colors.primary else GlanceTheme.colors.secondary),
                            ) {}
                        }
                    }
                }
                // DAILY_QUOTA's target across the bars, drawn over them.
                if (v.quota != null) {
                    Column(modifier = GlanceModifier.fillMaxSize()) {
                        Spacer(GlanceModifier.height((tallest * (1f - v.quota)).coerceAtLeast(0.dp)))
                        Box(modifier = GlanceModifier.fillMaxWidth().height(1.dp).background(GlanceTheme.colors.onSurfaceVariant)) {}
                    }
                }
            }
            Row(modifier = GlanceModifier.fillMaxWidth()) {
                v.days.forEach { day ->
                    Column(modifier = GlanceModifier.defaultWeight(), horizontalAlignment = Alignment.CenterHorizontally) {
                        Plain(day)
                    }
                }
            }
        }
    }
}

class WeekWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = WeekWidget()
}

// ---- Live (medium) ----

/**
 * During a walk: TIME, DIST, VEL and TILT with STASIS and DUMP, or a
 * program's HOLD or GO, NEXT and END, its step bar and how far it has to go.
 * With no walk: the link, today's km and ENGAGE, which opens Live, beside
 * the program run last, which opens Programs with it picked; the belt only
 * starts from inside the app.
 */
class LiveWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact
    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(180.dp, 110.dp), DpSize(250.dp, 110.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadIfNeeded(context)
        // Today's km and the program run last show while no walk is under way.
        val views = combine(createWidgetSource(context).deck(), Widgets.liveNote, Widgets.totals, Widgets.programs) { s, note, _, _ ->
            Widgets.liveView(s, note)
        }.distinctUntilChanged()
        provideContent {
            val view by remember { views }.collectAsState(initial = Widgets.liveView(null, null))
            Themed { LiveContent(view) }
        }
    }

    /** The picker shows LIVE as it looks with no walk: today's km and the program run last. */
    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadIfNeeded(context)
        val view = Widgets.liveView(null, null)
        provideContent { Themed { LiveContent(view) } }
    }
}

@Composable
private fun LiveContent(v: LiveView) {
    val context = LocalContext.current
    val wide = LocalSize.current.width >= 250.dp
    Frame(actionStartActivity(Widgets.open(context, Widgets.TAB_LIVE))) {
        Column(modifier = GlanceModifier.fillMaxSize()) {
            Codename(v.title)
            v.program?.let { Plain(it) }
            if (v.stepShare != null) {
                Spacer(GlanceModifier.height(4.dp))
                LinearProgressIndicator(
                    progress = v.stepShare,
                    modifier = GlanceModifier.fillMaxWidth().height(4.dp),
                    color = GlanceTheme.colors.primary,
                    backgroundColor = GlanceTheme.colors.surfaceVariant,
                )
                v.stepLine?.let { Plain(it) }
            }
            if (v.readings.isNotEmpty()) {
                Spacer(GlanceModifier.height(4.dp))
                Row(modifier = GlanceModifier.fillMaxWidth()) {
                    // Narrow, TIME and DIST; wide, VEL and TILT too.
                    v.readings.take(if (wide) 4 else 2).forEach { (label, value) ->
                        Column(modifier = GlanceModifier.defaultWeight()) {
                            Plain(label)
                            Text(
                                text = value,
                                style = TextStyle(color = GlanceTheme.colors.onSurface, fontSize = 15.sp, fontWeight = FontWeight.Bold),
                                maxLines = 1,
                            )
                        }
                    }
                }
            }
            Spacer(GlanceModifier.defaultWeight())
            Row {
                v.buttons.forEachIndexed { i, b ->
                    if (i > 0) Spacer(GlanceModifier.width(6.dp))
                    val action = b.press?.let { actionRunCallback<WidgetPressCallback>(actionParametersOf(WidgetPressCallback.PressKey to it.name)) }
                        ?: b.program?.let { actionStartActivity(Widgets.open(context, Widgets.TAB_PROGRAMS, it)) }
                        ?: actionStartActivity(Widgets.open(context, Widgets.TAB_LIVE))
                    Press(b.word, action)
                }
            }
            v.note?.let { Plain(it, maxLines = 2) }
        }
    }
}

class LiveWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = LiveWidget()
}

// ---- Program quick start ----

/**
 * Programs, the one run last first: a tap opens Programs with that program
 * picked, where RUN starts it. Nothing runs from the home screen.
 */
class ProgramWidget : GlanceAppWidget() {
    override val sizeMode = SizeMode.Exact
    override val previewSizeMode = SizeMode.Responsive(setOf(DpSize(110.dp, 110.dp), DpSize(180.dp, 250.dp)))

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        Widgets.loadIfNeeded(context)
        provideContent { Programs() }
    }

    override suspend fun providePreview(context: Context, widgetCategory: Int) {
        Widgets.loadIfNeeded(context)
        provideContent { Programs() }
    }
}

@Composable
private fun Programs() {
    val programs by Widgets.programs.collectAsState()
    Themed { ProgramContent(WidgetWords.programs(programs.orEmpty())) }
}

@Composable
private fun ProgramContent(rows: List<ProgramRow>) {
    val context = LocalContext.current
    // Each row's length and tally line where the widget is tall enough for every row to have one.
    val lines = LocalSize.current.height >= ROW_WITH_LINE * rows.size.coerceAtLeast(1) + 40.dp
    Frame(actionStartActivity(Widgets.open(context, Widgets.TAB_PROGRAMS))) {
        Column(modifier = GlanceModifier.fillMaxSize()) {
            Codename("ROUTINE_LIBRARY")
            if (rows.isEmpty()) Plain(WidgetWords.NO_PROGRAMS)
            rows.forEach { row ->
                Spacer(GlanceModifier.height(6.dp))
                Box(
                    modifier = GlanceModifier
                        .fillMaxWidth()
                        .background(GlanceTheme.colors.surfaceVariant)
                        .cornerRadius(8.dp)
                        .padding(horizontal = 10.dp, vertical = 8.dp)
                        .clickable(actionStartActivity(Widgets.open(context, Widgets.TAB_PROGRAMS, row.id))),
                ) {
                    Column {
                        Text(
                            text = row.name,
                            style = TextStyle(color = GlanceTheme.colors.onSurface, fontSize = 14.sp, fontWeight = FontWeight.Bold),
                            maxLines = 1,
                        )
                        if (lines && row.line != null) Plain(row.line)
                    }
                }
            }
        }
    }
}

/** A quick start row with its second line: two lines of text, the padding and the gap above. */
private val ROW_WITH_LINE = 56.dp

class ProgramWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = ProgramWidget()
}
