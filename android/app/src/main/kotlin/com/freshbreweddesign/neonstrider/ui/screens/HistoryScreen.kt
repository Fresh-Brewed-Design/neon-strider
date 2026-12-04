package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme

/**
 * Saved walks. neon-core keeps walks in memory for now, so the list waits
 * for the phone's own database (a later step).
 */
@Composable
fun HistoryScreen(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        ScreenHeading("HISTORY")
        Panel {
            PlainText("No walks on the phone yet.")
            PlainText("The phone saves walks in a later build.")
        }
    }
}

@Preview(name = "History, empty")
@Composable
private fun HistoryPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) { HistoryScreen() }
    }
}
