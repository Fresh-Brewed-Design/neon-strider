package com.freshbreweddesign.neonstrider.ui.theme

import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.freshbreweddesign.neonstrider.R

/**
 * The phone's THEME (#563), kept in neon-core's database: NEON, the deck's
 * dark palette, or MATERIAL_YOU, the wallpaper's colours on Android 12 and
 * later in the system's light or dark.
 */
enum class ThemeChoice { NEON, MATERIAL_YOU }

// The desktop's neon palette (src/index.css). In NEON the colour roles are
// these exact colours on near-black.
private val NeonCyanHex = Color(0xFF00F3FF)
private val NeonMagentaHex = Color(0xFFFF00FF)
private val NeonYellowHex = Color(0xFFFFF300)
val VoidBlack = Color(0xFF050505)
val PanelSurface = Color(0xFF0D1117)
val PanelContainer = Color(0xFF151B24)
private val NeonGrey = Color(0xFF8B98A5)

/**
 * The deck's colour roles (CLAUDE.md, the desktop's index.css): cyan for on,
 * selected and speed; magenta for incline and destructive presses; yellow
 * for programs and warnings; grey for the plain line under a codename.
 *
 * In MATERIAL_YOU the roles stay fixed hues at a fixed tone, never the
 * wallpaper's: tone about 35 in light and about 80 in dark, so each reads
 * at 4.5:1 or more on every surface tone Material puts text on
 * (ThemeContrastTest checks it). Grey becomes the scheme's onSurfaceVariant.
 */
@Immutable
data class DeckColours(
    val cyan: Color,
    val magenta: Color,
    val yellow: Color,
    val plain: Color,
) {
    companion object {
        val NEON = DeckColours(NeonCyanHex, NeonMagentaHex, NeonYellowHex, NeonGrey)

        private val LIGHT_CYAN = Color(0xFF00616D)
        private val LIGHT_MAGENTA = Color(0xFF8B1A8E)
        private val LIGHT_YELLOW = Color(0xFF6B5800)
        private val DARK_CYAN = Color(0xFF4FD8EB)
        private val DARK_MAGENTA = Color(0xFFFFABF3)
        private val DARK_YELLOW = Color(0xFFF0C93A)

        /** The roles over [scheme], a MATERIAL_YOU scheme in light or [dark]. */
        fun materialYou(dark: Boolean, scheme: ColorScheme) = if (dark) {
            DeckColours(DARK_CYAN, DARK_MAGENTA, DARK_YELLOW, scheme.onSurfaceVariant)
        } else {
            DeckColours(LIGHT_CYAN, LIGHT_MAGENTA, LIGHT_YELLOW, scheme.onSurfaceVariant)
        }
    }
}

val LocalDeckColours = staticCompositionLocalOf { DeckColours.NEON }

/** The cyan role: on, selected and speed. */
val NeonCyan: Color @Composable @ReadOnlyComposable get() = LocalDeckColours.current.cyan

/** The magenta role: incline and destructive presses. */
val NeonMagenta: Color @Composable @ReadOnlyComposable get() = LocalDeckColours.current.magenta

/** The yellow role: programs and warnings. */
val NeonYellow: Color @Composable @ReadOnlyComposable get() = LocalDeckColours.current.yellow

/** The plain line's grey. */
val PlainGrey: Color @Composable @ReadOnlyComposable get() = LocalDeckColours.current.plain

/** Orbitron (bundled from @fontsource/orbitron, SIL OFL 1.1): codenames and big stats only. */
val Orbitron = FontFamily(
    Font(R.font.orbitron_400, FontWeight.Normal),
    Font(R.font.orbitron_700, FontWeight.Bold),
)

val NeonScheme: ColorScheme = darkColorScheme(
    primary = NeonCyanHex,
    onPrimary = Color.Black,
    secondary = NeonMagentaHex,
    onSecondary = Color.Black,
    tertiary = NeonYellowHex,
    onTertiary = Color.Black,
    background = VoidBlack,
    onBackground = Color.White,
    surface = PanelSurface,
    onSurface = Color.White,
    surfaceVariant = PanelContainer,
    onSurfaceVariant = Color(0xFFB3C0CC),
    surfaceContainerLowest = VoidBlack,
    surfaceContainerLow = PanelSurface,
    surfaceContainer = PanelSurface,
    surfaceContainerHigh = PanelContainer,
    surfaceContainerHighest = PanelContainer,
    outline = Color(0x4D00F3FF),
    outlineVariant = Color(0x3300F3FF),
    error = NeonMagentaHex,
)

/**
 * MATERIAL_YOU before Android 12, which has no wallpaper colours: Material's
 * own scheme with the cyan role as its primary.
 */
private val FallbackLight = lightColorScheme(primary = Color(0xFF00616D), onPrimary = Color.White)
private val FallbackDark = darkColorScheme(primary = Color(0xFF4FD8EB), onPrimary = Color(0xFF00363D))

/** The Material scheme for [choice]: NEON is always dark; MATERIAL_YOU uses [dynamic] when Android has one. */
fun colourScheme(choice: ThemeChoice, dark: Boolean, dynamic: ColorScheme?): ColorScheme = when (choice) {
    ThemeChoice.NEON -> NeonScheme
    ThemeChoice.MATERIAL_YOU -> dynamic ?: if (dark) FallbackDark else FallbackLight
}

/** The colour roles for [choice] over [scheme]. */
fun deckColours(choice: ThemeChoice, dark: Boolean, scheme: ColorScheme): DeckColours = when (choice) {
    ThemeChoice.NEON -> DeckColours.NEON
    ThemeChoice.MATERIAL_YOU -> DeckColours.materialYou(dark, scheme)
}

/** NEON is dark whatever the system says; MATERIAL_YOU follows the system. */
fun isDark(choice: ThemeChoice, systemDark: Boolean): Boolean = choice == ThemeChoice.NEON || systemDark

/**
 * Material 3 Expressive's rounder shape scale: panels take large (20 dp),
 * buttons medium (16 dp), and a press squares a button's corners down.
 */
val DeckShapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp),
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(20.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

/**
 * Material's type scale in the phone's sans-serif for explanations, labels
 * and names. Orbitron is only in [NeonType]'s codename, heading and stat.
 */
val DeckTypography = Typography()

/** Text sizes. None is under 11 sp, the desktop's floor for UI text. */
object NeonType {
    /** A codename on a tile, card or button. */
    val codename = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 13.sp, letterSpacing = 0.5.sp)

    /** A big stat. */
    val stat = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 30.sp)

    /** A name the user gave (a program's): sans-serif, not a codename. */
    val name: TextStyle
        @Composable @ReadOnlyComposable
        get() = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold, fontSize = 18.sp)

    /** A `NEON STRIDER // ...` heading. */
    val heading = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 16.sp, letterSpacing = 1.sp)

    /** The grey plain line under a codename. */
    val plain: TextStyle
        @Composable @ReadOnlyComposable
        get() = MaterialTheme.typography.bodySmall.copy(fontSize = 12.sp, color = PlainGrey)

    /** A unit beside a stat. */
    val unit: TextStyle
        @Composable @ReadOnlyComposable
        get() = MaterialTheme.typography.labelMedium.copy(fontSize = 12.sp, color = PlainGrey)

    /** A sentence-case explanation. */
    val body: TextStyle
        @Composable @ReadOnlyComposable
        get() = MaterialTheme.typography.bodyMedium
}

/**
 * The app's theme. [choice] is the stored THEME; [dark] is the system's
 * light or dark, which only MATERIAL_YOU follows. Previews pass [dynamic]
 * false to use the fallback scheme where no wallpaper colours exist.
 */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun NeonStriderTheme(
    choice: ThemeChoice = ThemeChoice.NEON,
    dark: Boolean = isSystemInDarkTheme(),
    dynamic: Boolean = true,
    content: @Composable () -> Unit,
) {
    val useDark = isDark(choice, dark)
    val context = LocalContext.current
    // Android 12 and later; Android Studio's preview feeds its wallpaper picker to the same calls.
    val wallpaper = if (choice == ThemeChoice.MATERIAL_YOU && dynamic && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        if (useDark) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
    } else {
        null
    }
    val scheme = colourScheme(choice, useDark, wallpaper)
    CompositionLocalProvider(LocalDeckColours provides deckColours(choice, useDark, scheme)) {
        MaterialExpressiveTheme(
            colorScheme = scheme,
            motionScheme = MotionScheme.expressive(),
            shapes = DeckShapes,
            typography = DeckTypography,
            content = content,
        )
    }
}
