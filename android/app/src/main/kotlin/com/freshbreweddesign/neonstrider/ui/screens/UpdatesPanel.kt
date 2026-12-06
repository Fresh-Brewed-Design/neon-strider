package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.BuildConfig
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.update.UpdateAction
import com.freshbreweddesign.neonstrider.update.UpdateUi

/**
 * UPDATES (#562): the installed version, CHECK, and DOWNLOAD and NOTES while
 * a newer release is out. The download is Android's; opening the APK
 * installs it over this one (the same signing key).
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun UpdatesPanel(ui: UpdateUi, onUpdate: (UpdateAction) -> Unit) {
    Panel(accent = if (ui.download != null) NeonCyan else MaterialTheme.colorScheme.outline) {
        Text(text = "UPDATES: New versions", style = NeonType.codename, color = MaterialTheme.colorScheme.onSurface)
        PlainText("Installed: v${BuildConfig.VERSION_NAME}.")
        PlainText(if (ui.checking) "Checking GitHub for a newer release." else ui.line ?: "Not checked yet.")
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            ui.download?.let { url ->
                NeonButton("DOWNLOAD", "get the APK", NeonCyan, enabled = true, onClick = { onUpdate(UpdateAction.Open(url)) })
            }
            ui.notes?.let { url ->
                NeonButton("NOTES", "open release page", NeonCyan, enabled = true, onClick = { onUpdate(UpdateAction.Open(url)) })
            }
            NeonButton("CHECK", "ask GitHub", NeonCyan, enabled = !ui.checking, onClick = { onUpdate(UpdateAction.Check) })
        }
    }
}
