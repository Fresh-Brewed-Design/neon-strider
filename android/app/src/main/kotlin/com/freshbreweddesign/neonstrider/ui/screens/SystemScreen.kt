package com.freshbreweddesign.neonstrider.ui.screens

import android.os.Build
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.BuildConfig
import com.freshbreweddesign.neonstrider.deck.EngineKind
import com.freshbreweddesign.neonstrider.deck.FoundDeck
import com.freshbreweddesign.neonstrider.deck.PermissionState
import com.freshbreweddesign.neonstrider.deck.PhoneLink
import com.freshbreweddesign.neonstrider.deck.PhoneLinkPhase
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.haven.HavenUi
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.ui.components.ChoiceButton
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.LinesText
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonMagenta
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice

/** What the phone link may ask of Android, and how its answers stand. */
data class LinkPermissionsUi(
    /** The flavor links a treadmill (the mock needs nothing from Android). */
    val needed: Boolean,
    val radio: PermissionState,
    val notifications: PermissionState,
    /** Android 12 and later name the permission Nearby devices; older ones use location. */
    val nearbyDevices: Boolean = Build.VERSION.SDK_INT >= Build.VERSION_CODES.S,
) {
    companion object {
        val NONE_NEEDED = LinkPermissionsUi(false, PermissionState.GRANTED, PermissionState.GRANTED, true)
    }
}

/** A press on the connect screen or the Labs switch. */
sealed interface LinkAction {
    data class Labs(val on: Boolean) : LinkAction
    data object AskRadio : LinkAction
    data object AskNotifications : LinkAction
    data object OpenSettings : LinkAction
    data object Scan : LinkAction
    data class Connect(val id: String) : LinkAction
    data object Forget : LinkAction

    /** LIGHTS_ON: keep the screen on while the belt runs. */
    data class KeepAwake(val on: Boolean) : LinkAction
}

/**
 * The phone's settings. Only what the phone has: the desktop's HUD, Neural
 * flow, LIGHTS_OUT, eye-break and sit cards, desk-day features, shortcuts and
 * GHOST_POD have no settings here.
 */
@Composable
fun SystemScreen(
    engine: EngineKind,
    link: PhoneLink,
    permissions: LinkPermissionsUi,
    linkRefusal: String?,
    onLink: (LinkAction) -> Unit,
    modifier: Modifier = Modifier,
    haven: HavenUi = HavenUi(),
    googleReady: Boolean = false,
    onHaven: (HavenAction) -> Unit = {},
    theme: ThemeChoice = ThemeChoice.NEON,
    themeRefusal: String? = null,
    onTheme: (ThemeChoice) -> Unit = {},
    keepAwake: Boolean = true,
) {
    Column(
        modifier = modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        ScreenHeading("SYSTEM")
        HardwareLink(link, permissions, linkRefusal, onLink)
        if (link.labsOn) LightsOn(keepAwake, onLink)
        DataHavenPanel(haven, googleReady, onHaven)
        if (haven.haven.labsOn) BioFeedPanel(haven, onHaven)
        ThemePanel(theme, themeRefusal, onTheme)
        Labs(link.labsOn, onLink, haven.haven.labsOn, onHaven)
        Panel {
            Text(text = "ABOUT", style = NeonType.codename, color = NeonCyan)
            PlainText("Version ${BuildConfig.VERSION_NAME}.")
            PlainText(
                when (engine) {
                    EngineKind.MOCK -> "Sample data with no treadmill."
                    EngineKind.CORE -> "Runs the desktop's engine, neon-core."
                },
            )
            PlainText("Orbitron font under the SIL Open Font License 1.1.")
        }
    }
}

/** HARDWARE_LINK: the link's state, Android's permissions, SCAN, the scan list, FORGET. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun HardwareLink(
    link: PhoneLink,
    permissions: LinkPermissionsUi,
    refusal: String?,
    onLink: (LinkAction) -> Unit,
) {
    val linked = link.phase == PhoneLinkPhase.LINKED
    Panel(accent = if (linked) NeonCyan else NeonYellow) {
        Text(text = "HARDWARE_LINK: Connect treadmill", style = NeonType.codename, color = NeonCyan)
        if (!link.labsOn) {
            PlainText("Turn on HARDWARE_LINK in LABS to link a treadmill.")
            return@Panel
        }
        CodenameLabel(link.word, link.plain, if (linked) NeonCyan else NeonYellow)
        link.remembered?.let { deck ->
            Column {
                Text(text = deck.name, style = NeonType.name, color = MaterialTheme.colorScheme.onSurface)
                Text(text = "remembered treadmill", style = NeonType.plain)
            }
        }
        val asking = permissions.needed && permissions.radio != PermissionState.GRANTED
        if (asking) {
            RadioPermission(permissions, onLink)
        } else {
            FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                NeonButton("SCAN", "find treadmills", NeonCyan, enabled = !link.busy, onClick = { onLink(LinkAction.Scan) })
                if (link.remembered != null) {
                    NeonButton("FORGET", "unlink treadmill", NeonMagenta, enabled = true, onClick = { onLink(LinkAction.Forget) })
                }
            }
            // Errors under the controls that sent them.
            LinesText(listOfNotNull(refusal))
            LinesText(link.problem)
            link.found.forEach { deck -> FoundRow(deck, link, onLink) }
            if (permissions.needed) NotificationPermission(permissions, onLink)
        }
    }
}

/** One treadmill the scan heard, with CONNECT, or LINKED when it is the linked one. */
@Composable
private fun FoundRow(deck: FoundDeck, link: PhoneLink, onLink: (LinkAction) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            Text(text = deck.name, style = NeonType.body, color = MaterialTheme.colorScheme.onSurface)
            Text(text = "signal ${deck.rssi} dBm", style = NeonType.plain)
        }
        if (deck.id == link.activeId && link.phase == PhoneLinkPhase.LINKED) {
            Text(text = "LINKED", style = NeonType.codename, color = NeonCyan)
        } else {
            NeonButton(
                "CONNECT",
                "link treadmill",
                NeonCyan,
                enabled = !link.busy,
                onClick = { onLink(LinkAction.Connect(deck.id)) },
            )
        }
    }
}

/** Nearby devices (or location): one plain sentence before Android's own prompt, refusals in place. */
@Composable
private fun RadioPermission(p: LinkPermissionsUi, onLink: (LinkAction) -> Unit) {
    val name = if (p.nearbyDevices) "Nearby devices" else "Location"
    when (p.radio) {
        PermissionState.NOT_ASKED -> {
            PlainText(
                if (p.nearbyDevices) {
                    "Nearby devices lets Neon Strider find and link your treadmill."
                } else {
                    "Android 11 and older need location access to find a treadmill."
                },
            )
            NeonButton("ALLOW", "ask Android", NeonCyan, enabled = true, onClick = { onLink(LinkAction.AskRadio) })
        }
        PermissionState.DENIED -> {
            LinesText(listOf("$name is off for Neon Strider."))
            NeonButton("ALLOW", "ask Android", NeonCyan, enabled = true, onClick = { onLink(LinkAction.AskRadio) })
        }
        PermissionState.BLOCKED -> {
            LinesText(listOf("$name is off for Neon Strider.", "Allow $name in Android settings."))
            NeonButton("SETTINGS", "open app settings", NeonCyan, enabled = true, onClick = { onLink(LinkAction.OpenSettings) })
        }
        PermissionState.GRANTED -> Unit
    }
}

/** Notifications (Android 13 and later), asked after Nearby devices. */
@Composable
private fun NotificationPermission(p: LinkPermissionsUi, onLink: (LinkAction) -> Unit) {
    when (p.notifications) {
        PermissionState.NOT_ASKED, PermissionState.DENIED -> {
            PlainText("Notifications show the treadmill link and your walk with the screen off.")
            NeonButton("ALLOW", "ask Android", NeonCyan, enabled = true, onClick = { onLink(LinkAction.AskNotifications) })
        }
        PermissionState.BLOCKED -> {
            LinesText(listOf("Notifications are off for Neon Strider.", "The treadmill link still holds with the screen off."))
            NeonButton("SETTINGS", "open app settings", NeonCyan, enabled = true, onClick = { onLink(LinkAction.OpenSettings) })
        }
        PermissionState.GRANTED -> Unit
    }
}

/** LIGHTS_ON: the screen stays on while the belt runs, a setting in neon-core, on by default. */
@Composable
private fun LightsOn(on: Boolean, onLink: (LinkAction) -> Unit) {
    Panel {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CodenameLabel("LIGHTS_ON", "screen stays on", NeonCyan)
            Switch(
                checked = on,
                onCheckedChange = { onLink(LinkAction.KeepAwake(it)) },
                modifier = Modifier.semantics { contentDescription = "LIGHTS_ON" },
                colors = SwitchDefaults.colors(checkedTrackColor = NeonCyan),
            )
        }
        PlainText("Keeps the phone's screen on while the belt runs.")
    }
}

/** THEME: NEON or MATERIAL_YOU, kept in neon-core's database. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ThemePanel(theme: ThemeChoice, refusal: String?, onTheme: (ThemeChoice) -> Unit) {
    Panel {
        CodenameLabel("THEME", "app colours", NeonCyan)
        FlowRow(
            modifier = Modifier.selectableGroup(),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            ChoiceButton("NEON", "deck colours", theme == ThemeChoice.NEON, NeonCyan, onClick = { onTheme(ThemeChoice.NEON) })
            ChoiceButton(
                "MATERIAL_YOU",
                "phone colours",
                theme == ThemeChoice.MATERIAL_YOU,
                NeonCyan,
                onClick = { onTheme(ThemeChoice.MATERIAL_YOU) },
            )
        }
        PlainText("MATERIAL_YOU follows the phone's light or dark mode.")
        PlainText(
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                "MATERIAL_YOU takes its colours from the wallpaper."
            } else {
                "Wallpaper colours need Android 12 or later."
            },
        )
        LinesText(listOfNotNull(refusal))
    }
}

/** LABS: switches for what is new and untested, each off by default. */
@Composable
private fun Labs(phoneLinkOn: Boolean, onLink: (LinkAction) -> Unit, havenOn: Boolean, onHaven: (HavenAction) -> Unit) {
    Panel {
        Text(text = "LABS", style = NeonType.codename, color = NeonCyan)
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CodenameLabel("HARDWARE_LINK", "phone Bluetooth link", NeonCyan)
            Switch(
                checked = phoneLinkOn,
                onCheckedChange = { onLink(LinkAction.Labs(it)) },
                modifier = Modifier.semantics { contentDescription = "HARDWARE_LINK" },
                colors = SwitchDefaults.colors(checkedTrackColor = NeonCyan),
            )
        }
        PlainText("Links your treadmill to your phone over Bluetooth.")
        DataHavenLab(havenOn, onHaven)
    }
}

@Preview(name = "System, link off")
@Composable
private fun SystemPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(EngineKind.MOCK, PhoneLink.OFF, LinkPermissionsUi.NONE_NEEDED, null, {})
        }
    }
}

@Preview(name = "System, scan list", heightDp = 1000)
@Composable
private fun SystemFoundPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(EngineKind.CORE, SampleSnapshots.Links.found, LinkPermissionsUi.NONE_NEEDED, null, {})
        }
    }
}

@Preview(name = "System, PC holds the treadmill", heightDp = 1000)
@Composable
private fun SystemBusyPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(EngineKind.CORE, SampleSnapshots.Links.relinkBusy, LinkPermissionsUi.NONE_NEEDED, null, {})
        }
    }
}

@Preview(name = "System, Nearby devices not asked", heightDp = 1000)
@Composable
private fun SystemAskPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(
                EngineKind.CORE,
                SampleSnapshots.Links.noPermission,
                LinkPermissionsUi(true, PermissionState.NOT_ASKED, PermissionState.NOT_ASKED, true),
                null,
                {},
            )
        }
    }
}

@Preview(name = "System, DATA_HAVEN signed in", heightDp = 1400)
@Composable
private fun SystemHavenPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(
                EngineKind.MOCK,
                PhoneLink.OFF,
                LinkPermissionsUi.NONE_NEEDED,
                null,
                {},
                haven = HavenUi(haven = SampleHaven.signedIn, healthGranted = true),
                googleReady = true,
            )
        }
    }
}
