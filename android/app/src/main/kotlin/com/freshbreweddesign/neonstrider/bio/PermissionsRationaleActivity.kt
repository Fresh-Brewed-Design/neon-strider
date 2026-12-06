package com.freshbreweddesign.neonstrider.bio

import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.runtime.remember
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.ThemeSystemBars
import com.freshbreweddesign.neonstrider.ui.theme.createThemeStore

/**
 * What BIO_FEED does with Health Connect, which Health Connect opens from
 * its permission screen and its app permissions page (the privacy policy it
 * asks every app for). Declared in the real flavor's manifest.
 */
class PermissionsRationaleActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        setContent {
            val choice = remember { createThemeStore(applicationContext).load() }
            ThemeSystemBars(this, choice)
            NeonStriderTheme(choice = choice) {
                Surface(color = MaterialTheme.colorScheme.background, modifier = Modifier.fillMaxSize()) {
                    Column(
                        modifier = Modifier
                            .safeDrawingPadding()
                            .verticalScroll(rememberScrollState())
                            .padding(16.dp),
                        verticalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        ScreenHeading("BIO_FEED")
                        Panel {
                            RATIONALE.forEach { PlainText(it) }
                        }
                        NeonButton("CLOSE", "leave details", NeonCyan, enabled = true, onClick = { finish() })
                    }
                }
            }
        }
    }

    companion object {
        /** One sentence a line. */
        val RATIONALE = listOf(
            "BIO_FEED writes your walks to Health Connect.",
            "Each walk sends its time, distance, steps, calories and heart rate, and if you allow them its speed, climb and effort.",
            "It reads only workouts, to skip a walk another app such as your watch already sent.",
            "With the app closed it checks every 15 minutes, so a walk from your PC arrives the same day.",
            "The walks come from your DATA_HAVEN account.",
            "Switch BIO_FEED off in System to stop sending.",
        )
    }
}
