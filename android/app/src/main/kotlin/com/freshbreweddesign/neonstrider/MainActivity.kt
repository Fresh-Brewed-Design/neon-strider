package com.freshbreweddesign.neonstrider

import android.graphics.Color
import android.os.Bundle
import androidx.activity.SystemBarStyle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.compose.runtime.getValue
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewmodel.compose.viewModel
import com.freshbreweddesign.neonstrider.deck.DeckViewModel
import com.freshbreweddesign.neonstrider.ui.NeonStriderApp
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme

class MainActivity : ComponentActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        // The NEON theme is always dark, so the system bars get light icons
        // whatever the phone's own light or dark setting.
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(Color.TRANSPARENT),
        )
        setContent {
            val deck: DeckViewModel = viewModel { DeckViewModel() }
            val snapshot by deck.snapshot.collectAsStateWithLifecycle()
            val refusal by deck.refusal.collectAsStateWithLifecycle()
            NeonStriderTheme {
                NeonStriderApp(
                    snapshot = snapshot,
                    programs = deck.programs,
                    engine = deck.engine,
                    refusal = refusal,
                    onPress = deck::press,
                )
            }
        }
    }
}
