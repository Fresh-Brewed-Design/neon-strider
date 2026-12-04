package com.freshbreweddesign.neonstrider.ui

import androidx.compose.foundation.background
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
import androidx.compose.ui.unit.dp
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
import com.freshbreweddesign.neonstrider.ui.screens.ProgramsScreen
import com.freshbreweddesign.neonstrider.ui.screens.StravaAction
import com.freshbreweddesign.neonstrider.ui.screens.SystemScreen
import com.freshbreweddesign.neonstrider.strava.StravaUi
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey

/** The bottom navigation's tabs, named as the desktop dashboard's pages. */
enum class Tab(val label: String, val icon: ImageVector) {
    LIVE("Live", Icons.Filled.PlayArrow),
    PROGRAMS("Programs", Icons.AutoMirrored.Filled.List),
    HISTORY("History", Icons.Filled.DateRange),
    SYSTEM("System", Icons.Filled.Settings),
}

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
    strava: StravaUi = StravaUi(),
    onStrava: (StravaAction) -> Unit = {},
) {
    var tab by rememberSaveable { mutableStateOf(Tab.LIVE) }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        bottomBar = { NeonNavBar(tab, onPick = { tab = it }) },
    ) { padding ->
        val inner = Modifier.padding(padding)
        when (tab) {
            Tab.LIVE -> LiveScreen(snapshot, refusal, onPress, inner)
            Tab.PROGRAMS -> ProgramsScreen(snapshot, programs, refusal, onPress, inner)
            Tab.HISTORY -> HistoryScreen(haven, inner)
            Tab.SYSTEM -> SystemScreen(
                engine,
                snapshot.link.phone,
                permissions,
                linkRefusal,
                onLink,
                inner,
                haven,
                googleReady,
                onHaven,
                keepAwake = snapshot.belt.keepAwake,
                heart = snapshot.heart,
                heartRefusal = heartRefusal,
                strava = strava,
                onStrava = onStrava,
            )
        }
    }
}

/**
 * The bottom navigation: the tabs share the bar's width equally, and a label
 * that no longer fits (a large font size) wraps to a second line, broken at
 * a syllable with a hyphen, and the bar grows taller to hold it. Material's
 * NavigationBar has a fixed height and one-line labels, which cut "Programs"
 * off at font size 2.0 (#573).
 */
@Composable
private fun NeonNavBar(selected: Tab, onPick: (Tab) -> Unit) {
    Surface(color = MaterialTheme.colorScheme.surface) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .windowInsetsPadding(NavigationBarDefaults.windowInsets)
                .selectableGroup(),
        ) {
            Tab.entries.forEach { t ->
                NavItem(t, selected == t, onClick = { onPick(t) }, modifier = Modifier.weight(1f))
            }
        }
    }
}

/** One tab: its icon in the selection pill, then its label. */
@Composable
private fun NavItem(tab: Tab, selected: Boolean, onClick: () -> Unit, modifier: Modifier) {
    val colour = if (selected) NeonCyan else PlainGrey
    Column(
        modifier = modifier
            .selectable(selected = selected, onClick = onClick, role = Role.Tab)
            .padding(horizontal = 2.dp, vertical = 12.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        // Material's indicator pill: 64 by 32 dp.
        Box(
            modifier = Modifier
                .size(width = 64.dp, height = 32.dp)
                .background(if (selected) NeonCyan.copy(alpha = 0.15f) else Color.Transparent, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            Icon(tab.icon, contentDescription = null, tint = colour)
        }
        Text(
            text = tab.label,
            color = colour,
            textAlign = TextAlign.Center,
            style = MaterialTheme.typography.labelMedium.copy(
                hyphens = Hyphens.Auto,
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
