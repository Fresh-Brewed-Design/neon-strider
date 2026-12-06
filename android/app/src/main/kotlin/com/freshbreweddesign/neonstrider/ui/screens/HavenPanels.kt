package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.input.TextFieldState
import androidx.compose.foundation.text.input.clearText
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DateRangePicker
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedSecureTextField
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import com.freshbreweddesign.neonstrider.ui.components.deckSwitchColors
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberDateRangePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.bio.HealthAvailability
import com.freshbreweddesign.neonstrider.haven.Account
import com.freshbreweddesign.neonstrider.haven.HavenUi
import com.freshbreweddesign.neonstrider.haven.HavenWords
import com.freshbreweddesign.neonstrider.haven.ProjectKind
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.LinesText
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonMagenta
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId
import java.time.ZoneOffset

/** A press on DATA_HAVEN's or BIO_FEED's controls. */
sealed interface HavenAction {
    data class Labs(val on: Boolean) : HavenAction
    data object SignInGoogle : HavenAction
    data class SignInPassword(val email: String, val password: String) : HavenAction
    data object ScanQr : HavenAction
    data object UseBuiltIn : HavenAction
    data object SignOut : HavenAction
    data object Sync : HavenAction
    data class BioFeed(val on: Boolean) : HavenAction
    data object AllowHealth : HavenAction
    data object InstallHealth : HavenAction

    /** SEND HISTORY: walks that started from [fromMs] up to [toMs]. */
    data class SendHistory(val fromMs: Long, val toMs: Long) : HavenAction

    /** MARK SERVICED on BELT_SERVICE (#561). */
    data object MarkServiced : HavenAction
}

/** DATA_HAVEN: the account on the phone, with SIGN OUT. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun DataHavenPanel(ui: HavenUi, googleReady: Boolean, onHaven: (HavenAction) -> Unit) {
    val h = ui.haven
    val signedIn = h.account == Account.SIGNED_IN
    Panel(accent = if (signedIn) NeonCyan else NeonYellow) {
        Text(text = "DATA_HAVEN: Cloud account", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
        when (h.account) {
            Account.OFF -> {
                PlainText("Turn on DATA_HAVEN in LABS to sign in.")
                return@Panel
            }
            Account.NOT_CONFIGURED -> {
                PlainText("The app has no built-in cloud project.")
                PlainText("Scan the code from SHOW QR on your PC.")
                Buttons {
                    ScanButton(ui, onHaven)
                }
            }
            Account.SIGNED_OUT -> if (h.project == ProjectKind.OWN) {
                OwnSignIn(ui, onHaven)
            } else {
                PlainText("Sign in to see walks from every device.")
                if (!googleReady) PlainText("The app has no Google sign-in client.")
                Buttons {
                    if (googleReady) {
                        NeonButton("SIGN IN", "use Google", NeonCyan, enabled = !ui.busy, onClick = { onHaven(HavenAction.SignInGoogle) })
                    }
                    ScanButton(ui, onHaven)
                }
            }
            Account.SIGNED_IN -> {
                h.email?.let { Text(text = it, style = NeonType.name, color = MaterialTheme.colorScheme.onSurface) }
                PlainText(if (h.project == ProjectKind.OWN) "Your own project, ${h.ownProjectId}." else "The built-in project.")
                h.syncLine?.let { PlainText(it) }
                HavenWords.uploads(h.uploadWaiting)?.let { PlainText(it) }
                Buttons {
                    NeonButton("SYNC", "sync walks now", NeonCyan, enabled = !ui.busy, onClick = { onHaven(HavenAction.Sync) })
                    NeonButton("SIGN OUT", "end sign-in", NeonMagenta, enabled = !ui.busy, onClick = { onHaven(HavenAction.SignOut) })
                }
            }
        }
        // Signed out, the phone's walks wait for a sign-in.
        if (h.account != Account.SIGNED_IN) HavenWords.uploads(h.uploadWaiting)?.let { PlainText(it) }
        // Progress and problems under the controls that sent them.
        if (ui.busy) PlainText("Waiting for Firebase.")
        LinesText(listOfNotNull(ui.accountNote, h.error).distinct())
    }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun Buttons(content: @Composable () -> Unit) {
    FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        content()
    }
}

@Composable
private fun ScanButton(ui: HavenUi, onHaven: (HavenAction) -> Unit) {
    NeonButton("SCAN QR", "use own project", NeonCyan, enabled = !ui.busy, onClick = { onHaven(HavenAction.ScanQr) })
}

/** Your own project (#568): email and password, as on the PC. */
@Composable
private fun OwnSignIn(ui: HavenUi, onHaven: (HavenAction) -> Unit) {
    var email by rememberSaveable { mutableStateOf("") }
    // Not saved across a rotation, so the password never sits in saved state.
    val password = remember { TextFieldState() }
    PlainText("Your own project, ${ui.haven.ownProjectId}.")
    OutlinedTextField(
        value = email,
        onValueChange = { email = it },
        label = { Text("Email") },
        singleLine = true,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email),
        modifier = Modifier.fillMaxWidth(),
    )
    OutlinedSecureTextField(
        state = password,
        label = { Text("Password") },
        modifier = Modifier.fillMaxWidth(),
    )
    Buttons {
        NeonButton(
            "SIGN IN",
            "use email",
            NeonCyan,
            enabled = !ui.busy && email.isNotBlank() && password.text.isNotEmpty(),
            onClick = {
                onHaven(HavenAction.SignInPassword(email, password.text.toString()))
                password.clearText()
            },
        )
        ScanButton(ui, onHaven)
        if (ui.haven.builtIn) {
            NeonButton("BUILT-IN", "use built-in project", NeonCyan, enabled = !ui.busy, onClick = { onHaven(HavenAction.UseBuiltIn) })
        }
    }
}

/** BIO_FEED: walks to Health Connect, SEND HISTORY with its progress, and the last walk sent. */
@OptIn(ExperimentalLayoutApi::class, ExperimentalMaterial3Api::class)
@Composable
fun BioFeedPanel(ui: HavenUi, onHaven: (HavenAction) -> Unit) {
    val h = ui.haven
    var picking by rememberSaveable { mutableStateOf(false) }
    Panel(accent = if (h.bioFeedOn && ui.healthNote == null) NeonCyan else NeonYellow) {
        Text(text = "BIO_FEED: Health Connect", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
        if (h.account != Account.SIGNED_IN) {
            PlainText("Sign in to DATA_HAVEN to send walks.")
            return@Panel
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            CodenameLabel("BIO_FEED", "send walks", NeonCyan)
            Switch(
                checked = h.bioFeedOn,
                onCheckedChange = { onHaven(HavenAction.BioFeed(it)) },
                modifier = Modifier.semantics { contentDescription = "BIO_FEED" },
                colors = deckSwitchColors(),
            )
        }
        PlainText("Each new walk goes to Health Connect.")
        if (!h.bioFeedOn) return@Panel
        LinesText(listOfNotNull(ui.healthNote))
        when {
            ui.health == HealthAvailability.NOT_INSTALLED || ui.health == HealthAvailability.UPDATE_NEEDED ->
                NeonButton("INSTALL", "open Play Store", NeonCyan, enabled = true, onClick = { onHaven(HavenAction.InstallHealth) })
            ui.health == HealthAvailability.AVAILABLE && !ui.healthGranted ->
                NeonButton("ALLOW", "ask Health Connect", NeonCyan, enabled = true, onClick = { onHaven(HavenAction.AllowHealth) })
            ui.health == HealthAvailability.AVAILABLE && ui.healthMore -> {
                PlainText("Allow speed and climb too, so apps like Cadence can tell a hard walk from a stroll.")
                NeonButton("ALLOW MORE", "ask Health Connect", NeonCyan, enabled = true, onClick = { onHaven(HavenAction.AllowHealth) })
            }
            else -> Unit
        }
        h.bioFeedLast?.let { PlainText(it) }
        if (h.bioFeedWaiting > 0) {
            PlainText(if (h.bioFeedWaiting == 1) "1 walk waits to send." else "${h.bioFeedWaiting} walks wait to send.")
        }
        NeonButton("SEND HISTORY", "pick dates", NeonCyan, enabled = !ui.sending, onClick = { picking = true })
        ui.sendNote?.let { PlainText(it) }
    }
    if (picking) {
        val range = rememberDateRangePickerState()
        DatePickerDialog(
            onDismissRequest = { picking = false },
            confirmButton = {
                TextButton(
                    enabled = range.selectedStartDateMillis != null,
                    onClick = {
                        picking = false
                        val start = range.selectedStartDateMillis ?: return@TextButton
                        val end = range.selectedEndDateMillis ?: start
                        onHaven(HavenAction.SendHistory(localStartOf(start), localStartOf(end, plusDays = 1)))
                    },
                ) { Text("SEND") }
            },
            dismissButton = { TextButton(onClick = { picking = false }) { Text("CANCEL") } },
        ) {
            DateRangePicker(state = range, modifier = Modifier.height(500.dp))
        }
    }
}

/** The picker gives a date as UTC midnight; the walks count by the phone's local day. */
private fun localStartOf(utcMidnightMs: Long, plusDays: Long = 0): Long =
    LocalDate.ofInstant(Instant.ofEpochMilli(utcMidnightMs), ZoneOffset.UTC)
        .plusDays(plusDays)
        .atStartOfDay(ZoneId.systemDefault())
        .toInstant()
        .toEpochMilli()

/** DATA_HAVEN's row in LABS. */
@Composable
fun DataHavenLab(on: Boolean, onHaven: (HavenAction) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CodenameLabel("DATA_HAVEN", "cloud account", NeonCyan)
        Switch(
            checked = on,
            onCheckedChange = { onHaven(HavenAction.Labs(it)) },
            modifier = Modifier.semantics { contentDescription = "DATA_HAVEN" },
            colors = deckSwitchColors(),
        )
    }
    PlainText("Brings walks from your PC to the phone.")
}
