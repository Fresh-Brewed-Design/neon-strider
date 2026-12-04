package com.freshbreweddesign.neonstrider.ui.theme

import androidx.compose.material3.ColorScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.compositeOver
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/**
 * Every colour role's text reads at WCAG AA (4.5:1 for body text) on every
 * surface the app puts text on, in NEON and in MATERIAL_YOU light and dark.
 * Dynamic colours depend on the wallpaper, so MATERIAL_YOU is checked over
 * fixed sample schemes: Material's baseline and two wallpaper-shaped ones.
 */
class ThemeContrastTest {
    private data class Case(val name: String, val choice: ThemeChoice, val dark: Boolean, val dynamic: ColorScheme?)

    /** A green wallpaper's scheme, with the surface tones Android 12+ gives it. */
    private val greenLight = lightColorScheme(
        primary = Color(0xFF386A20),
        background = Color(0xFFF8FAF0),
        surface = Color(0xFFF8FAF0),
        surfaceContainerHigh = Color(0xFFE6E9DF),
        surfaceContainerHighest = Color(0xFFE1E4D9),
        onSurface = Color(0xFF191D16),
        onSurfaceVariant = Color(0xFF43483E),
    )
    private val greenDark = darkColorScheme(
        primary = Color(0xFF9CD67D),
        background = Color(0xFF11140F),
        surface = Color(0xFF11140F),
        surfaceContainerHigh = Color(0xFF272B24),
        surfaceContainerHighest = Color(0xFF32362E),
        onSurface = Color(0xFFE1E4D9),
        onSurfaceVariant = Color(0xFFC3C8BB),
    )

    /** A warm, orange wallpaper's scheme. */
    private val warmLight = lightColorScheme(
        primary = Color(0xFF8B5000),
        background = Color(0xFFFFF8F4),
        surface = Color(0xFFFFF8F4),
        surfaceContainerHigh = Color(0xFFF7E6DA),
        surfaceContainerHighest = Color(0xFFF1E0D4),
        onSurface = Color(0xFF221A13),
        onSurfaceVariant = Color(0xFF51443A),
    )
    private val warmDark = darkColorScheme(
        primary = Color(0xFFFFB870),
        background = Color(0xFF19120C),
        surface = Color(0xFF19120C),
        surfaceContainerHigh = Color(0xFF312821),
        surfaceContainerHighest = Color(0xFF3C332B),
        onSurface = Color(0xFFEFDFD4),
        onSurfaceVariant = Color(0xFFD6C3B6),
    )

    private val cases = listOf(
        Case("NEON", ThemeChoice.NEON, dark = true, dynamic = null),
        // NEON ignores the system's light mode.
        Case("NEON, system light", ThemeChoice.NEON, dark = false, dynamic = null),
        Case("MATERIAL_YOU light, baseline", ThemeChoice.MATERIAL_YOU, dark = false, dynamic = lightColorScheme()),
        Case("MATERIAL_YOU dark, baseline", ThemeChoice.MATERIAL_YOU, dark = true, dynamic = darkColorScheme()),
        Case("MATERIAL_YOU light, green", ThemeChoice.MATERIAL_YOU, dark = false, dynamic = greenLight),
        Case("MATERIAL_YOU dark, green", ThemeChoice.MATERIAL_YOU, dark = true, dynamic = greenDark),
        Case("MATERIAL_YOU light, warm", ThemeChoice.MATERIAL_YOU, dark = false, dynamic = warmLight),
        Case("MATERIAL_YOU dark, warm", ThemeChoice.MATERIAL_YOU, dark = true, dynamic = warmDark),
        // Below Android 12: no wallpaper scheme.
        Case("MATERIAL_YOU light, no wallpaper", ThemeChoice.MATERIAL_YOU, dark = false, dynamic = null),
        Case("MATERIAL_YOU dark, no wallpaper", ThemeChoice.MATERIAL_YOU, dark = true, dynamic = null),
    )

    @Test
    fun every_role_reads_at_aa_on_every_surface() {
        val failures = mutableListOf<String>()
        for (case in cases) {
            val dark = isDark(case.choice, case.dark)
            val scheme = colourScheme(case.choice, dark, case.dynamic)
            val roles = deckColours(case.choice, dark, scheme)
            val texts = mapOf(
                "cyan" to roles.cyan,
                "magenta" to roles.magenta,
                "yellow" to roles.yellow,
                "plain" to roles.plain,
                "onSurface" to scheme.onSurface,
                "onSurfaceVariant" to scheme.onSurfaceVariant,
                "primary" to scheme.primary,
            )
            val grounds = mapOf(
                "background" to scheme.background,
                "surface" to scheme.surface,
                "panel" to scheme.surfaceContainerHigh,
            )
            for ((textName, text) in texts) {
                for ((groundName, ground) in grounds) {
                    val ratio = contrast(text, ground)
                    if (ratio < AA) failures += "${case.name}: $textName on $groundName is ${"%.2f".format(ratio)}:1"
                }
            }
            // A picked tab's pill and a picked THEME value: the codename in
            // cyan and the plain line in onSurface on a 15 % cyan wash.
            for ((textName, text) in mapOf("cyan" to roles.cyan, "onSurface" to scheme.onSurface)) {
                for ((groundName, ground) in mapOf("surface" to scheme.surface, "panel" to scheme.surfaceContainerHigh)) {
                    val wash = roles.cyan.copy(alpha = 0.15f).compositeOver(ground)
                    val ratio = contrast(text, wash)
                    if (ratio < AA) failures += "${case.name}: $textName on cyan wash over $groundName is ${"%.2f".format(ratio)}:1"
                }
            }
        }
        assertTrue(failures.joinToString("\n"), failures.isEmpty())
    }

    @Test
    fun neon_stays_dark_and_material_you_follows_the_system() {
        assertTrue(isDark(ThemeChoice.NEON, systemDark = false))
        assertTrue(isDark(ThemeChoice.MATERIAL_YOU, systemDark = true))
        assertEquals(false, isDark(ThemeChoice.MATERIAL_YOU, systemDark = false))
        assertEquals(NeonScheme, colourScheme(ThemeChoice.NEON, dark = true, dynamic = lightColorScheme()))
    }

    @Test
    fun the_roles_keep_their_hues_in_material_you() {
        // Cyan stays blue-green, magenta purple-red, yellow yellow, whatever the wallpaper.
        for (dark in listOf(false, true)) {
            for (scheme in listOf(greenLight, warmLight, greenDark, warmDark)) {
                val roles = DeckColours.materialYou(dark, scheme)
                assertTrue("cyan hue", hue(roles.cyan) in 175f..195f)
                assertTrue("magenta hue", hue(roles.magenta) in 290f..320f)
                assertTrue("yellow hue", hue(roles.yellow) in 40f..60f)
            }
        }
    }

    private fun luminance(c: Color): Double {
        fun channel(v: Float): Double = if (v <= 0.03928f) v / 12.92 else ((v + 0.055) / 1.055).pow(2.4)
        return 0.2126 * channel(c.red) + 0.7152 * channel(c.green) + 0.0722 * channel(c.blue)
    }

    private fun contrast(a: Color, b: Color): Double {
        val la = luminance(a)
        val lb = luminance(b)
        return (max(la, lb) + 0.05) / (min(la, lb) + 0.05)
    }

    private fun hue(c: Color): Float {
        val mx = maxOf(c.red, c.green, c.blue)
        val mn = minOf(c.red, c.green, c.blue)
        val d = mx - mn
        if (d == 0f) return 0f
        val h = when (mx) {
            c.red -> 60f * (((c.green - c.blue) / d) % 6f)
            c.green -> 60f * ((c.blue - c.red) / d + 2f)
            else -> 60f * ((c.red - c.green) / d + 4f)
        }
        return if (h < 0) h + 360f else h
    }

    private companion object {
        /** WCAG 2.1 AA for body text. */
        const val AA = 4.5
    }
}
