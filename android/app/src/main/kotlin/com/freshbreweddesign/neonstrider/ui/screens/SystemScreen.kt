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
import com.freshbreweddesign.neonstrider.ui.components.deckSwitchColors
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey
import com.freshbreweddesign.neonstrider.ui.components.StepButton
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.setValue
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.BuildConfig
import com.freshbreweddesign.neonstrider.deck.CalPress
import com.freshbreweddesign.neonstrider.deck.Calibration
import com.freshbreweddesign.neonstrider.deck.Diagnostics
import com.freshbreweddesign.neonstrider.deck.EngineKind
import com.freshbreweddesign.neonstrider.deck.FoundDeck
import com.freshbreweddesign.neonstrider.deck.HeartLink
import com.freshbreweddesign.neonstrider.deck.HeartPhase
import com.freshbreweddesign.neonstrider.deck.HeartSensor
import com.freshbreweddesign.neonstrider.deck.PermissionState
import com.freshbreweddesign.neonstrider.deck.PhoneLink
import com.freshbreweddesign.neonstrider.deck.PhoneLinkPhase
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.haven.HavenUi
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.strava.StravaUi
import com.freshbreweddesign.neonstrider.update.UpdateAction
import com.freshbreweddesign.neonstrider.update.UpdateUi
import com.freshbreweddesign.neonstrider.ui.components.ChoiceButton
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.LinesText
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.RefusalLine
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

    /** HEART_LINK's Labs switch. */
    data class HeartLabs(val on: Boolean) : LinkAction

    /** ZONE_TILT's Labs switch: heart zones may trim incline too. */
    data class ZoneTilt(val on: Boolean) : LinkAction
    data object HeartScan : LinkAction
    data class HeartPick(val id: String) : LinkAction
    data object HeartForget : LinkAction

    /** SET on MAX_HR: the maximum heart rate, synced to the PC. */
    data class HeartSetMax(val bpm: Int) : LinkAction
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
    heart: HeartLink = HeartLink.OFF,
    heartRefusal: String? = null,
    strava: StravaUi = StravaUi(),
    onStrava: (StravaAction) -> Unit = {},
    zoneTilt: Boolean = false,
    zoneTiltRefusal: String? = null,
    update: UpdateUi = UpdateUi(),
    onUpdate: (UpdateAction) -> Unit = {},
    calibration: Calibration = Calibration.NONE,
    calibrationRefusal: String? = null,
    onCalibrate: (CalPress) -> Unit = {},
    diagnostics: Diagnostics = Diagnostics.NONE,
    diagnosticsRefusal: String? = null,
    onDiagnostics: (DiagnosticsAction) -> Unit = {},
) {
    Column(
        modifier = modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        ScreenHeading("SYSTEM_CONFIG", "System")
        HardwareLink(link, permissions, linkRefusal, onLink)
        if (link.labsOn) LightsOn(keepAwake, onLink)
        if (link.labsOn) GroundTruthPanel(calibration, calibrationRefusal, onCalibrate)
        if (heart.labsOn) HeartLinkPanel(heart, permissions, heartRefusal, onLink)
        DataHavenPanel(haven, googleReady, onHaven)
        if (haven.haven.labsOn) BioFeedPanel(haven, onHaven)
        if (strava.state.labsOn) StravaPanel(strava, onStrava)
        ThemePanel(theme, themeRefusal, onTheme)
        Labs(link.labsOn, heart.labsOn, onLink, haven.haven.labsOn, onHaven, strava.state.labsOn, onStrava, zoneTilt, zoneTiltRefusal)
        if (link.labsOn) DiagnosticsPanel(diagnostics, diagnosticsRefusal, onDiagnostics)
        UpdatesPanel(update, onUpdate)
        Panel {
            Text(text = "ABOUT", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
            PlainText("Version ${BuildConfig.VERSION_NAME}.")
            PlainText(
                when (engine) {
                    EngineKind.MOCK -> "Sample data with no treadmill."
                    EngineKind.CORE -> "Runs the desktop's engine, neon-core."
                },
            )
            PlainText("Orbitron font under the SIL Open Font License 1.1.")
            PlainText("Cascadia Mono font under the SIL Open Font License 1.1.")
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
        Text(text = "HARDWARE_LINK: Connect treadmill", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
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
            RadioPermission(permissions, onLink, "your treadmill", "a treadmill")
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

/**
 * HEART_LINK: the sensor's state in neon-core's words, the reading, SCAN,
 * FORGET and the scan list with USE. Refusals and scan results show under
 * the buttons.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun HeartLinkPanel(
    heart: HeartLink,
    permissions: LinkPermissionsUi,
    refusal: String?,
    onLink: (LinkAction) -> Unit,
) {
    val linked = heart.phase == HeartPhase.CONNECTED
    Panel(accent = if (linked) NeonCyan else NeonYellow) {
        Text(text = "HEART_LINK: Read heart rate", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
        CodenameLabel(heart.word, heart.bpm?.let { "$it bpm" }, if (linked) NeonCyan else NeonYellow)
        // One sentence a line; a fault in the warning colour.
        if (heart.phase == HeartPhase.ERROR) LinesText(heart.message) else heart.message.forEach { PlainText(it) }
        heart.sensor?.let { sensor ->
            Column {
                Text(text = sensor.name, style = NeonType.name, color = MaterialTheme.colorScheme.onSurface)
                Text(text = "sensor in use", style = NeonType.plain)
            }
        }
        MaxHeartRate(heart.maxBpm, onLink)
        val asking = permissions.needed && permissions.radio != PermissionState.GRANTED
        if (asking) {
            RadioPermission(permissions, onLink, "your watch", "a watch")
            return@Panel
        }
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            NeonButton("SCAN", "find sensors", NeonCyan, enabled = !heart.busy, onClick = { onLink(LinkAction.HeartScan) })
            if (heart.sensor != null) {
                NeonButton("FORGET", "drop sensor", NeonMagenta, enabled = true, onClick = { onLink(LinkAction.HeartForget) })
            }
        }
        // Progress and errors under the controls that sent them.
        if (heart.scanning) PlainText("Listening for heart rate sensors for about 5 s.")
        LinesText(listOfNotNull(refusal))
        LinesText(heart.problem)
        heart.found.forEach { sensor -> SensorRow(sensor, heart, onLink) }
    }
}

/**
 * MAX_HR: the maximum heart rate a program's heart zones are a share of, with
 * − and + a bpm at a time and SET. It starts from the one kept (or the
 * engine's 190 bpm estimate) and goes to the PC through DATA_HAVEN.
 */
@Composable
private fun MaxHeartRate(maxBpm: Int?, onLink: (LinkAction) -> Unit) {
    var bpm by rememberSaveable(maxBpm) { mutableIntStateOf(maxBpm ?: MAX_HR_ESTIMATE) }
    Text(text = "MAX_HR: Maximum heart rate", style = NeonType.label, color = PlainGrey)
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        StepButton("−", "Lower maximum heart rate", NeonCyan, enabled = bpm > MAX_HR_LOW) { bpm -= 1 }
        Text(text = "$bpm bpm", style = NeonType.stat, color = MaterialTheme.colorScheme.onSurface)
        StepButton("+", "Raise maximum heart rate", NeonCyan, enabled = bpm < MAX_HR_HIGH) { bpm += 1 }
        NeonButton(
            "SET",
            "keep maximum",
            NeonCyan,
            enabled = bpm != maxBpm,
            onClick = { onLink(LinkAction.HeartSetMax(bpm)) },
        )
    }
    PlainText(
        if (maxBpm == null) {
            "Not set yet: heart zones use an estimate of $MAX_HR_ESTIMATE bpm."
        } else {
            "Heart zones are a share of $maxBpm bpm. DATA_HAVEN shares it with the PC."
        },
    )
}

/** neon-core's `heart_rate` range and default estimate. */
private const val MAX_HR_LOW = 120
private const val MAX_HR_HIGH = 230
private const val MAX_HR_ESTIMATE = 190

/** One sensor the scan heard, with USE, or IN USE when it is the picked one. */
@Composable
private fun SensorRow(sensor: HeartSensor, heart: HeartLink, onLink: (LinkAction) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = sensor.name,
            style = NeonType.body,
            color = MaterialTheme.colorScheme.onSurface,
            modifier = Modifier.weight(1f),
        )
        if (sensor.id == heart.sensor?.id) {
            Text(text = "IN USE", style = NeonType.codename, color = NeonCyan)
        } else {
            NeonButton("USE", "read sensor", NeonCyan, enabled = !heart.busy, onClick = { onLink(LinkAction.HeartPick(sensor.id)) })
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

/**
 * Nearby devices (or location): one plain sentence before Android's own
 * prompt, refusals in place. [yours] and [any] name what the panel links
 * ("your treadmill", "a treadmill").
 */
@Composable
private fun RadioPermission(p: LinkPermissionsUi, onLink: (LinkAction) -> Unit, yours: String, any: String) {
    val name = if (p.nearbyDevices) "Nearby devices" else "Location"
    when (p.radio) {
        PermissionState.NOT_ASKED -> {
            PlainText(
                if (p.nearbyDevices) {
                    "Nearby devices lets Neon Strider find and link $yours."
                } else {
                    "Android 11 and older need location access to find $any."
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
                colors = deckSwitchColors(),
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
private fun Labs(
    phoneLinkOn: Boolean,
    heartOn: Boolean,
    onLink: (LinkAction) -> Unit,
    havenOn: Boolean,
    onHaven: (HavenAction) -> Unit,
    stravaOn: Boolean,
    onStrava: (StravaAction) -> Unit,
    zoneTilt: Boolean,
    zoneTiltRefusal: String?,
) {
    Panel {
        Text(text = "LABS", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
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
                colors = deckSwitchColors(),
            )
        }
        PlainText("Links your treadmill to your phone over Bluetooth.")
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CodenameLabel("HEART_LINK", "watch heart rate", NeonCyan)
            Switch(
                checked = heartOn,
                onCheckedChange = { onLink(LinkAction.HeartLabs(it)) },
                modifier = Modifier.semantics { contentDescription = "HEART_LINK" },
                colors = deckSwitchColors(),
            )
        }
        PlainText("Reads heart rate from your watch over Bluetooth.")
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CodenameLabel("ZONE_TILT", "incline heart zones", NeonCyan)
            Switch(
                checked = zoneTilt,
                onCheckedChange = { onLink(LinkAction.ZoneTilt(it)) },
                modifier = Modifier.semantics { contentDescription = "ZONE_TILT" },
                colors = deckSwitchColors(),
            )
        }
        PlainText("Lets a program's heart zone trim incline as well as speed.")
        RefusalLine(zoneTiltRefusal)
        DataHavenLab(havenOn, onHaven)
        StravaLab(stravaOn, onStrava)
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

@Preview(name = "System, HEART_LINK scan list", heightDp = 1400)
@Composable
private fun SystemHeartFoundPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(
                EngineKind.CORE,
                PhoneLink.OFF,
                LinkPermissionsUi.NONE_NEEDED,
                null,
                {},
                heart = SampleSnapshots.Hearts.found,
            )
        }
    }
}

@Preview(name = "System, HEART_LINK reading", heightDp = 1400)
@Composable
private fun SystemHeartReadingPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(
                EngineKind.CORE,
                SampleSnapshots.Links.linked,
                LinkPermissionsUi.NONE_NEEDED,
                null,
                {},
                heart = SampleSnapshots.Hearts.reading(112),
            )
        }
    }
}

@Preview(name = "System, HEART_LINK waiting for the watch", heightDp = 1400)
@Composable
private fun SystemHeartWaitingPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            SystemScreen(
                EngineKind.CORE,
                PhoneLink.OFF,
                LinkPermissionsUi.NONE_NEEDED,
                null,
                {},
                heart = SampleSnapshots.Hearts.waiting,
            )
        }
    }
}
