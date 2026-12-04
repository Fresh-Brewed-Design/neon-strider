package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.strava.StravaState
import com.freshbreweddesign.neonstrider.strava.StravaUi
import com.freshbreweddesign.neonstrider.strava.StravaWords
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.LinesText
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonMagenta
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow

/** A press on STRAVA's controls. */
sealed interface StravaAction {
    data class Labs(val on: Boolean) : StravaAction
    data class AutoSync(val on: Boolean) : StravaAction
    data class SaveApp(val clientId: String, val clientSecret: String) : StravaAction
    data object Connect : StravaAction
    data object Cancel : StravaAction
    data object Disconnect : StravaAction
    data object UploadNow : StravaAction
}

/**
 * STRAVA: the phone's own sign-in with your Strava API app, the auto-sync
 * switch and UPLOAD NOW. Progress and problems show under the buttons.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StravaPanel(ui: StravaUi, onStrava: (StravaAction) -> Unit) {
    val s = ui.state
    val syncing = StravaWords.syncs(s)
    Panel(accent = if (syncing && s.error == null) NeonCyan else NeonYellow) {
        Text(text = "STRAVA: Walks to Strava", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
        PlainText("The phone sends walks recorded on the phone.")
        PlainText("The PC sends its own walks.")
        if (!s.hasApp || !s.connected) AppFields(s, ui.working, onStrava)
        PlainText(StravaWords.account(s))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            when {
                s.authorizing -> NeonButton("CANCEL", "stop waiting", NeonMagenta, enabled = true, onClick = { onStrava(StravaAction.Cancel) })
                s.connected -> NeonButton("DISCONNECT", "end sign-in", NeonMagenta, enabled = !ui.working, onClick = { onStrava(StravaAction.Disconnect) })
                else -> NeonButton("CONNECT", "sign in to Strava", NeonCyan, enabled = s.hasApp && !ui.working, onClick = { onStrava(StravaAction.Connect) })
            }
        }
        if (s.connected) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CodenameLabel("AUTO_SYNC", "phone walks to Strava", NeonCyan)
                Switch(
                    checked = s.autoSync,
                    onCheckedChange = { onStrava(StravaAction.AutoSync(it)) },
                    modifier = Modifier.semantics { contentDescription = "Strava auto-sync" },
                    colors = SwitchDefaults.colors(checkedTrackColor = NeonCyan),
                )
            }
            if (s.autoSync) {
                PlainText(StravaWords.after(s.mergeMinutes))
                StravaWords.waiting(s.waiting)?.let { PlainText(it) }
                NeonButton("UPLOAD NOW", "send waiting walks", NeonCyan, enabled = !ui.working, onClick = { onStrava(StravaAction.UploadNow) })
            }
        }
        // Progress and problems under the controls that sent them.
        s.busy?.let { PlainText(it) }
        if (ui.working && s.busy == null) PlainText("Waiting for Strava.")
        s.result?.let { PlainText(it) }
        LinesText(listOfNotNull(ui.note, s.error, s.retry).distinct().flatMap(StravaWords::lines))
    }
}

/** Your own Strava API app: the client ID and secret, as on the PC. */
@Composable
private fun AppFields(s: StravaState, working: Boolean, onStrava: (StravaAction) -> Unit) {
    var clientId by rememberSaveable { mutableStateOf(s.clientId.orEmpty()) }
    // Not saved across a rotation, so the secret never sits in saved state.
    val secret = remember { TextFieldState() }
    PlainText("Use your own Strava API app from strava.com/settings/api.")
    OutlinedTextField(
        value = clientId,
        onValueChange = { clientId = it },
        label = { Text("Client ID") },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        modifier = Modifier.fillMaxWidth(),
    )
    OutlinedSecureTextField(
        state = secret,
        label = { Text("Client secret") },
        modifier = Modifier.fillMaxWidth(),
    )
    NeonButton(
        "SAVE APP",
        "keep app on the phone",
        NeonCyan,
        enabled = !working && clientId.isNotBlank() && secret.text.isNotEmpty(),
        onClick = {
            onStrava(StravaAction.SaveApp(clientId, secret.text.toString()))
            secret.clearText()
        },
    )
}

/** STRAVA's row in LABS. */
@Composable
fun StravaLab(on: Boolean, onStrava: (StravaAction) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CodenameLabel("STRAVA", "phone uploads", NeonCyan)
        Switch(
            checked = on,
            onCheckedChange = { onStrava(StravaAction.Labs(it)) },
            modifier = Modifier.semantics { contentDescription = "STRAVA" },
            colors = SwitchDefaults.colors(checkedTrackColor = NeonCyan),
        )
    }
    PlainText("Sends walks from the phone to Strava.")
}

@Preview(name = "STRAVA, no app saved", heightDp = 700)
@Composable
private fun StravaNoAppPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            StravaPanel(StravaUi(StravaState(labsOn = true)), {})
        }
    }
}

@Preview(name = "STRAVA, auto-sync with a walk waiting", heightDp = 700)
@Composable
private fun StravaSyncingPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            StravaPanel(
                StravaUi(
                    StravaState(
                        labsOn = true,
                        autoSync = true,
                        clientId = "12345",
                        hasApp = true,
                        connected = true,
                        athlete = "Ada Walker",
                        result = "Uploaded 2.41 km to Strava.",
                        waiting = 1,
                    ),
                ),
                {},
            )
        }
    }
}

@Preview(name = "STRAVA, failed and backing off", heightDp = 700, fontScale = 2f)
@Composable
private fun StravaFailedPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            StravaPanel(
                StravaUi(
                    StravaState(
                        labsOn = true,
                        autoSync = true,
                        hasApp = true,
                        connected = true,
                        error = "Can't reach Strava. Check your internet connection.",
                        retry = "Strava auto-sync tries again in 15 min.",
                        waiting = 2,
                    ),
                ),
                {},
            )
        }
    }
}
