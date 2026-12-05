package com.freshbreweddesign.neonstrider.ui.theme

import android.app.UiModeManager
import android.content.Context
import android.graphics.Color
import android.os.Build
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect

/**
 * What THEME decides outside Compose, shared by every activity: edge to edge
 * with system bar icons that read on the theme, and the app's night mode.
 * NEON is always dark; MATERIAL_YOU follows the phone's light or dark.
 */
@Composable
fun ThemeSystemBars(activity: ComponentActivity, choice: ThemeChoice) {
    val dark = isDark(choice, isSystemInDarkTheme())
    DisposableEffect(activity, dark) {
        val bars = if (dark) {
            SystemBarStyle.dark(Color.TRANSPARENT)
        } else {
            SystemBarStyle.light(Color.TRANSPARENT, Color.TRANSPARENT)
        }
        activity.enableEdgeToEdge(statusBarStyle = bars, navigationBarStyle = bars)
        onDispose {}
    }
}

/**
 * The app's night mode for [choice]. The splash screen is drawn by Android
 * before any app code runs, from the app's night mode as last set, so NEON
 * pins night (a dark splash on a light phone) and MATERIAL_YOU follows the
 * phone. Android keeps the setting, so the next launch's splash matches.
 * Before Android 12 there is no per-app night mode and the splash keeps the
 * phone's light or dark.
 */
fun applyNightMode(context: Context, choice: ThemeChoice) {
    if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S) return
    val mode = if (choice == ThemeChoice.NEON) UiModeManager.MODE_NIGHT_YES else UiModeManager.MODE_NIGHT_AUTO
    context.getSystemService(UiModeManager::class.java)?.setApplicationNightMode(mode)
}
