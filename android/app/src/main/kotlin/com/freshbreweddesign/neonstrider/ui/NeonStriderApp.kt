package com.freshbreweddesign.neonstrider.ui

import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.List
import androidx.compose.material.icons.filled.DateRange
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.NavigationBarItemDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.sp
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.EngineKind
import com.freshbreweddesign.neonstrider.deck.ProgramEntry
import com.freshbreweddesign.neonstrider.deck.Refusal
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.ui.screens.HistoryScreen
import com.freshbreweddesign.neonstrider.ui.screens.LinkAction
import com.freshbreweddesign.neonstrider.ui.screens.LinkPermissionsUi
import com.freshbreweddesign.neonstrider.ui.screens.LiveScreen
import com.freshbreweddesign.neonstrider.ui.screens.ProgramsScreen
import com.freshbreweddesign.neonstrider.ui.screens.SystemScreen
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
) {
    var tab by rememberSaveable { mutableStateOf(Tab.LIVE) }

    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        bottomBar = {
            NavigationBar(containerColor = MaterialTheme.colorScheme.surface) {
                Tab.entries.forEach { t ->
                    NavigationBarItem(
                        selected = tab == t,
                        onClick = { tab = t },
                        icon = { Icon(t.icon, contentDescription = null) },
                        // One line: a large font size shrinks the label (never under
                        // 11 sp) instead of breaking the word, then ends it with an
                        // ellipsis if it still doesn't fit.
                        label = {
                            Text(
                                t.label,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                                autoSize = TextAutoSize.StepBased(minFontSize = 11.sp, maxFontSize = 12.sp),
                            )
                        },
                        colors = NavigationBarItemDefaults.colors(
                            selectedIconColor = NeonCyan,
                            selectedTextColor = NeonCyan,
                            indicatorColor = NeonCyan.copy(alpha = 0.15f),
                            unselectedIconColor = PlainGrey,
                            unselectedTextColor = PlainGrey,
                        ),
                    )
                }
            }
        },
    ) { padding ->
        val inner = Modifier.padding(padding)
        when (tab) {
            Tab.LIVE -> LiveScreen(snapshot, refusal, onPress, inner)
            Tab.PROGRAMS -> ProgramsScreen(snapshot, programs, refusal, onPress, inner)
            Tab.HISTORY -> HistoryScreen(inner)
            Tab.SYSTEM -> SystemScreen(engine, snapshot.link.phone, permissions, linkRefusal, onLink, inner)
        }
    }
}

@Preview(name = "App, walk in progress", heightDp = 900)
@Composable
private fun AppPreview() {
    NeonStriderTheme {
        NeonStriderApp(SampleSnapshots.walking, SampleSnapshots.programs, EngineKind.MOCK, null, onPress = { _, _ -> })
    }
}
