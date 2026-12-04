package com.freshbreweddesign.neonstrider.ui.screens

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.BuildConfig
import com.freshbreweddesign.neonstrider.deck.EngineKind
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType

/**
 * The phone's settings. Only what the phone has: the desktop's HUD, Neural
 * flow, LIGHTS_OUT, eye-break and sit cards, desk-day features, shortcuts and
 * GHOST_POD have no settings here.
 */
@Composable
fun SystemScreen(engine: EngineKind, modifier: Modifier = Modifier) {
    Column(
        modifier = modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        ScreenHeading("SYSTEM")
        Panel {
            Text(text = "HARDWARE_LINK: Connect treadmill", style = NeonType.codename, color = NeonCyan)
            PlainText("Pairing with a treadmill comes in a later build.")
        }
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

@Preview(name = "System")
@Composable
private fun SystemPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) { SystemScreen(EngineKind.MOCK) }
    }
}
