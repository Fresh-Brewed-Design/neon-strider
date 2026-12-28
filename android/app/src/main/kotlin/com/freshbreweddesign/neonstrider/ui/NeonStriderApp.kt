package com.freshbreweddesign.neonstrider.ui

import androidx.activity.compose.PredictiveBackHandler
import androidx.compose.animation.AnimatedContent
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.togetherWith
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.width
import androidx.compose.material3.adaptive.currentWindowAdaptiveInfo
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.graphicsLayer
import androidx.window.core.layout.WindowSizeClass
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBarDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.style.Hyphens
import androidx.compose.ui.text.style.LineBreak
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.freshbreweddesign.neonstrider.ui.components.isNeon
import com.freshbreweddesign.neonstrider.ui.theme.NeonHairline
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.deck.CalPress
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.EngineKind
import com.freshbreweddesign.neonstrider.deck.ProgramEntry
import com.freshbreweddesign.neonstrider.deck.Refusal
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.haven.HavenUi
import com.freshbreweddesign.neonstrider.ui.screens.HavenAction
import com.freshbreweddesign.neonstrider.ui.screens.HistoryScreen
import com.freshbreweddesign.neonstrider.ui.screens.LinkAction
import com.freshbreweddesign.neonstrider.ui.screens.LinkPermissionsUi
import com.freshbreweddesign.neonstrider.ui.screens.LiveScreen
import com.freshbreweddesign.neonstrider.ui.screens.ProgramEditing
import com.freshbreweddesign.neonstrider.ui.screens.ProgramsScreen
import com.freshbreweddesign.neonstrider.ui.screens.StravaAction
import com.freshbreweddesign.neonstrider.ui.screens.DiagnosticsAction
import com.freshbreweddesign.neonstrider.ui.screens.SystemScreen
import com.freshbreweddesign.neonstrider.strava.StravaUi
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice
import com.freshbreweddesign.neonstrider.update.UpdateAction
import com.freshbreweddesign.neonstrider.update.UpdateUi

/**
 * Where a home screen widget's tap goes (#564): a tab, and on Programs a picked program; and where a program's RUN
 * goes ([jumpAfter]). [seq] tells two taps apart.
 */
data class WidgetJump(val tab: Tab, val program: Int?, val seq: Long)

/** A program's RUN the engine took opens Live, which has its clock, HOLD and DUMP. Any other press, or a refused one, stays put. */
fun jumpAfter(press: DeckPress, taken: Boolean, seq: Long): WidgetJump? =
    if (taken && press is DeckPress.ProgramRun) WidgetJump(Tab.LIVE, null, seq) else null

/** The bottom navigation's tabs, named as the desktop dashboard's pages. */
enum class Tab(val label: String, val icon: ImageVector) {
    LIVE("Live", Icons.Filled.PlayArrow),
    PROGRAMS("Programs", Icons.AutoMirrored.Filled.List),
    HISTORY("History", Icons.Filled.DateRange),
    SYSTEM("System", Icons.Filled.Settings),
}

/**
 * The deck's layout for the window: a phone gets the bottom bar; a window at
 * least Material's medium width (600 dp: a tablet, an unfolded foldable, a
 * phone on its side) gets the navigation rail and Live in two panes.
 */
@Composable
fun isWideWindow(): Boolean =
    currentWindowAdaptiveInfo().windowSizeClass.isWidthAtLeastBreakpoint(WindowSizeClass.WIDTH_DP_MEDIUM_LOWER_BOUND)

@Composable
fun NeonStriderApp(
    snapshot: DeckSnapshot,
    programs: List<ProgramEntry>,
    engine: EngineKind,
    refusal: Refusal?,
    onPress: (source: String, press: DeckPress) -> Unit,
    permissions: LinkPermissionsUi = LinkPermissionsUi.NONE_NEEDED,
    linkRefusal: String? = null,
    onLink: (LinkAction) -> Unit = {},
    heartRefusal: String? = null,
    haven: HavenUi = HavenUi(),
    googleReady: Boolean = false,
    onHaven: (HavenAction) -> Unit = {},
    theme: ThemeChoice = ThemeChoice.NEON,
    themeRefusal: String? = null,
    onTheme: (ThemeChoice) -> Unit = {},
    wide: Boolean = isWideWindow(),
    startTab: Tab = Tab.LIVE,
    strava: StravaUi = StravaUi(),
    onStrava: (StravaAction) -> Unit = {},
    editing: ProgramEditing = ProgramEditing.SAMPLE,
    update: UpdateUi = UpdateUi(),
    onUpdate: (UpdateAction) -> Unit = {},
    calibrationRefusal: String? = null,
    onCalibrate: (CalPress) -> Unit = {},
    diagnosticsRefusal: String? = null,
    onDiagnostics: (DiagnosticsAction) -> Unit = {},
    jump: WidgetJump? = null,
) {
    var tab by rememberSaveable { mutableStateOf(startTab) }
    // A home screen widget's tap (#564) or a program's RUN opens its tab.
    LaunchedEffect(jump) { jump?.let { tab = it.tab } }
    val backScale = remember { Animatable(1f) }

    // Predictive back: from another tab, back returns to Live and the screen
    // shrinks a little with the gesture; on Live, back leaves the app.
    PredictiveBackHandler(enabled = tab != Tab.LIVE) { progress ->
        try {
            progress.collect { backScale.snapTo(1f - 0.08f * it.progress) }
            tab = Tab.LIVE
        } finally {
            backScale.snapTo(1f)
        }
    }

    val screens: @Composable (Modifier) -> Unit = { inner ->
        val motion = MaterialTheme.motionScheme
        AnimatedContent(
            targetState = tab,
            transitionSpec = {
                fadeIn(motion.defaultEffectsSpec()) togetherWith fadeOut(motion.fastEffectsSpec())
            },
            modifier = inner.graphicsLayer {
                scaleX = backScale.value
                scaleY = backScale.value
            },
            label = "tab",
        ) { shown ->
            when (shown) {
                Tab.LIVE -> LiveScreen(snapshot, refusal, onPress, twoPane = wide, totals = haven.totals)
                Tab.PROGRAMS -> ProgramsScreen(snapshot, programs, refusal, onPress, editing = editing, picked = jump?.program)
                Tab.HISTORY -> HistoryScreen(haven, onHaven = onHaven)
                Tab.SYSTEM -> SystemScreen(
                    engine,
                    snapshot.link.phone,
                    permissions,
                    linkRefusal,
                    onLink,
                    haven = haven,
                    googleReady = googleReady,
                    onHaven = onHaven,
                    theme = theme,
                    themeRefusal = themeRefusal,
                    onTheme = onTheme,
                    keepAwake = snapshot.belt.keepAwake,
                    heart = snapshot.heart,
                    heartRefusal = heartRefusal,
                    strava = strava,
                    onStrava = onStrava,
                    update = update,
                    onUpdate = onUpdate,
                    calibration = snapshot.calibration,
                    calibrationRefusal = calibrationRefusal,
                    onCalibrate = onCalibrate,
                    diagnostics = snapshot.diagnostics,
                    diagnosticsRefusal = diagnosticsRefusal,
                    onDiagnostics = onDiagnostics,
                )
            }
        }
    }

    if (wide) {
        Surface(color = MaterialTheme.colorScheme.background, modifier = Modifier.fillMaxSize()) {
            Row {
                NeonNavRail(tab, onPick = { tab = it })
                screens(
                    Modifier
                        .weight(1f)
                        .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.End + WindowInsetsSides.Vertical)),
                )
            }
        }
    } else {
        Scaffold(
            containerColor = MaterialTheme.colorScheme.background,
            contentWindowInsets = WindowInsets.safeDrawing,
            bottomBar = { NeonNavBar(tab, onPick = { tab = it }) },
        ) { padding ->
            screens(Modifier.padding(padding).consumeWindowInsets(padding))
        }
    }
}

/**
 * The navigation rail on a wide window: the same tabs down the start edge,
 * clear of the status bar, the navigation bar and a camera cut-out.
 */
@Composable
private fun NeonNavRail(selected: Tab, onPick: (Tab) -> Unit) {
    val neon = isNeon
    Surface(color = MaterialTheme.colorScheme.surface) {
        Column(
            modifier = Modifier
                .fillMaxHeight()
                .drawBehind { if (neon) drawLine(NeonHairline, Offset(size.width, 0f), Offset(size.width, size.height), 1f) }
                .windowInsetsPadding(WindowInsets.safeDrawing.only(WindowInsetsSides.Start + WindowInsetsSides.Vertical))
                .widthIn(min = 80.dp)
                .padding(vertical = 12.dp)
                .selectableGroup(),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Tab.entries.forEach { t ->
                NavItem(t, selected == t, onClick = { onPick(t) }, modifier = Modifier.widthIn(min = 80.dp))
            }
        }
    }
}

/**
 * The bottom navigation: each tab is as wide as its longest word and the bar
 * spreads the spare width. A label with several words that no longer fits (a
 * large font size) wraps between words, never inside one, and the bar grows
 * taller to hold it. Material's
 * NavigationBar has a fixed height and one-line labels, which cut "Programs"
 * off at font size 2.0 (#573).
 */
@Composable
private fun NeonNavBar(selected: Tab, onPick: (Tab) -> Unit) {
    val neon = isNeon
    Surface(color = MaterialTheme.colorScheme.surface) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .drawBehind { if (neon) drawLine(NeonHairline, Offset(0f, 0f), Offset(size.width, 0f), 1f) }
                .windowInsetsPadding(NavigationBarDefaults.windowInsets)
                .selectableGroup(),
            horizontalArrangement = Arrangement.SpaceEvenly,
        ) {
            Tab.entries.forEach { t ->
                // Each tab is as wide as its longest word (never narrower), and the
                // bar spreads the spare width, so no word is split across lines.
                NavItem(t, selected == t, onClick = { onPick(t) }, modifier = Modifier.width(IntrinsicSize.Min))
            }
        }
    }
}

/** One tab: its icon in the selection pill, then its label. */
@Composable
private fun NavItem(tab: Tab, selected: Boolean, onClick: () -> Unit, modifier: Modifier) {
    val colour by animateColorAsState(
        if (selected) NeonCyan else PlainGrey,
        animationSpec = MaterialTheme.motionScheme.fastEffectsSpec(),
        label = "tab colour",
    )
    val pill by animateColorAsState(
        if (selected) NeonCyan.copy(alpha = 0.15f) else Color.Transparent,
        animationSpec = MaterialTheme.motionScheme.fastEffectsSpec(),
        label = "tab pill",
    )
    Column(
        modifier = modifier
            .selectable(selected = selected, onClick = onClick, role = Role.Tab)
            .padding(horizontal = 2.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        // Material's indicator pill: 64 by 32 dp; NEON squares it to the desktop's 4 dp corners.
        Box(
            modifier = Modifier
                .size(width = 64.dp, height = 32.dp)
                .background(pill, if (isNeon) MaterialTheme.shapes.small else CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(tab.icon, contentDescription = null, tint = colour)
        }
        // NEON writes the tab's name as the desktop rail does: capitals, letter-spaced, in the deck's monospace.
        Text(
            text = NeonType.caps(tab.label),
            color = colour,
            textAlign = TextAlign.Center,
            style = (if (isNeon) NeonType.label.copy(fontSize = 11.sp, letterSpacing = 0.04.em) else MaterialTheme.typography.labelMedium).copy(
                hyphens = Hyphens.None,
                lineBreak = LineBreak.Heading,
            ),
        )
    }
}

@Preview(name = "App, walk in progress", heightDp = 900)
@Composable
private fun AppPreview() {
    NeonStriderTheme {
        NeonStriderApp(SampleSnapshots.walking, SampleSnapshots.programs, EngineKind.MOCK, null, onPress = { _, _ -> })
    }
}

@Preview(name = "App, font size 2.0", heightDp = 900, fontScale = 2f)
@Composable
private fun AppLargeFontPreview() {
    NeonStriderTheme {
        NeonStriderApp(SampleSnapshots.walking, SampleSnapshots.programs, EngineKind.MOCK, null, onPress = { _, _ -> })
    }
}
