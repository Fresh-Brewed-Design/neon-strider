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
import androidx.compose.ui.unit.em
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
// The desktop's panel: `.hacker-panel`, near-black (8 to 12 of 255) with a
// white hairline at 10 % (src/index.css, ui.tsx).
val PanelSurface = Color(0xFF080808)
val PanelContainer = Color(0xFF0C0C0C)

/** The desktop's grey: white at 60 % (`text-white/60`) over the near-black. */
private val NeonGrey = Color(0xFF9C9C9C)

/** A panel's hairline on the desktop: white at 10 % (`border-white/10`). */
val NeonHairline = Color(0x1AFFFFFF)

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
    onSurfaceVariant = Color(0xFFB8B8B8),
    surfaceContainerLowest = VoidBlack,
    surfaceContainerLow = PanelSurface,
    surfaceContainer = PanelSurface,
    surfaceContainerHigh = PanelContainer,
    surfaceContainerHighest = PanelContainer,
    outline = NeonHairline,
    outlineVariant = Color(0x14FFFFFF),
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
 * MATERIAL_YOU's shapes, Material 3 Expressive's rounder scale: panels take
 * large (20 dp), buttons medium (16 dp), and a press squares a button's
 * corners down.
 */
val DeckShapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp),
    small = RoundedCornerShape(10.dp),
    medium = RoundedCornerShape(16.dp),
    large = RoundedCornerShape(20.dp),
    extraLarge = RoundedCornerShape(28.dp),
)

/**
 * NEON's shapes, the desktop deck's tight corners (src/dashboard/ui.tsx):
 * a panel's 8 dp (`rounded-lg`), a button's 4 dp (`rounded`).
 */
val NeonShapes = Shapes(
    extraSmall = RoundedCornerShape(2.dp),
    small = RoundedCornerShape(4.dp),
    medium = RoundedCornerShape(4.dp),
    large = RoundedCornerShape(8.dp),
    extraLarge = RoundedCornerShape(8.dp),
)

/**
 * The desktop's plain face is a monospace (Tailwind's `font-mono`, Consolas
 * on Windows; the HUD names Cascadia Mono). The phone bundles Cascadia Mono
 * (Microsoft, SIL OFL 1.1, unmodified) so NEON's plain text matches on every
 * device. MATERIAL_YOU keeps Material's own type.
 */
val PlainMono: FontFamily = FontFamily(
    Font(R.font.cascadia_mono_400, FontWeight.Normal),
    Font(R.font.cascadia_mono_700, FontWeight.Bold),
)

/** MATERIAL_YOU's type scale: Material's own, in the phone's sans-serif. */
val DeckTypography = Typography()

/** NEON's type scale: Material's sizes in the deck's monospace, for anything a screen leaves to Material. */
val NeonTypography: Typography = Typography().let { t ->
    fun TextStyle.mono() = copy(fontFamily = PlainMono)
    Typography(
        displayLarge = t.displayLarge.mono(),
        displayMedium = t.displayMedium.mono(),
        displaySmall = t.displaySmall.mono(),
        headlineLarge = t.headlineLarge.mono(),
        headlineMedium = t.headlineMedium.mono(),
        headlineSmall = t.headlineSmall.mono(),
        titleLarge = t.titleLarge.mono(),
        titleMedium = t.titleMedium.mono(),
        titleSmall = t.titleSmall.mono(),
        bodyLarge = t.bodyLarge.mono(),
        bodyMedium = t.bodyMedium.mono(),
        bodySmall = t.bodySmall.mono(),
        labelLarge = t.labelLarge.mono(),
        labelMedium = t.labelMedium.mono(),
        labelSmall = t.labelSmall.mono(),
    )
}

/**
 * The text styles of one look. Colours are left to the caller, except the
 * plain line's and the unit's grey. None is under 11 sp, the desktop's
 * floor for UI text.
 */
@Immutable
data class DeckType(
    /** A codename on a button or a panel's title: Orbitron. */
    val codename: TextStyle,
    /** A codename over its plain line in a list (DECK_CYCLES, a LABS switch). */
    val label: TextStyle,
    /** A ruled section heading (THIS WALK, NOW). */
    val section: TextStyle,
    /** A stat's number. */
    val stat: TextStyle,
    /** A name the user gave (a program's). */
    val name: TextStyle,
    /** A page's title under its codename. */
    val title: TextStyle,
    /** A page's codename over its title. */
    val pageCodename: TextStyle,
    /** The plain line under a codename, without its colour. */
    val plain: TextStyle,
    /** A unit beside a stat, without its colour. */
    val unit: TextStyle,
    /** A sentence-case explanation. */
    val body: TextStyle,
    /** Whether labels and section headings show in capitals, as the desktop's do. */
    val caps: Boolean,
) {
    companion object {
        /** The desktop's type (src/dashboard/ui.tsx, LiveStats.tsx): Orbitron for presses, titles and numbers, monospace for the rest. */
        val NEON = DeckType(
            // NeonButton: font-digital, bold, letter-spaced 0.18em.
            codename = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 13.sp, letterSpacing = 0.14.em),
            // Label tight: font-mono, bold, 0.12em.
            label = TextStyle(fontFamily = PlainMono, fontWeight = FontWeight.Bold, fontSize = 12.sp, letterSpacing = 0.12.em),
            // A stat group's heading: font-mono 11 px, 0.25em.
            section = TextStyle(fontFamily = PlainMono, fontSize = 11.sp, letterSpacing = 0.25.em),
            // A stat's reading: font-digital, tracking-wider.
            stat = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Normal, fontSize = 20.sp, letterSpacing = 0.05.em),
            // ActiveProgramCard's name: font-digital, bold.
            name = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 18.sp, letterSpacing = 0.02.em),
            // Page's h1: font-digital, bold, 0.12em.
            title = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 22.sp, letterSpacing = 0.12.em),
            // Page's codename: font-mono, 0.25em.
            pageCodename = TextStyle(fontFamily = PlainMono, fontSize = 12.sp, letterSpacing = 0.25.em),
            plain = TextStyle(fontFamily = PlainMono, fontSize = 12.sp, lineHeight = 16.sp),
            unit = TextStyle(fontFamily = PlainMono, fontSize = 12.sp),
            body = TextStyle(fontFamily = PlainMono, fontSize = 13.sp, lineHeight = 20.sp),
            caps = true,
        )

        /** MATERIAL_YOU: Orbitron codenames and numbers, the phone's sans-serif for the rest. */
        val MATERIAL_YOU: DeckType = DeckTypography.let { t ->
            DeckType(
                codename = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 13.sp, letterSpacing = 0.5.sp),
                label = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 13.sp, letterSpacing = 0.5.sp),
                section = t.labelMedium.copy(letterSpacing = 1.5.sp),
                stat = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 22.sp),
                name = t.titleMedium.copy(fontWeight = FontWeight.Bold, fontSize = 18.sp),
                title = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 20.sp, letterSpacing = 1.sp),
                pageCodename = t.labelMedium.copy(letterSpacing = 2.sp),
                plain = t.bodySmall.copy(fontSize = 12.sp),
                unit = t.labelMedium.copy(fontSize = 12.sp),
                body = t.bodyMedium,
                caps = false,
            )
        }
    }
}

val LocalDeckType = staticCompositionLocalOf { DeckType.NEON }

/** The stored THEME the screens draw in: NEON's panels and buttons differ from Material's, not only in colour. */
val LocalThemeChoice = staticCompositionLocalOf { ThemeChoice.NEON }

/** Text sizes, from the look in use ([DeckType]). */
object NeonType {
    /** A codename on a button or a panel's title. */
    val codename: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.codename

    /** A codename over its plain line in a list. */
    val label: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.label

    /** A ruled section heading. */
    val section: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.section

    /** A stat's number. */
    val stat: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.stat

    /** A name the user gave (a program's). */
    val name: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.name

    /** A page's title. */
    val title: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.title

    /** A page's codename over its title. */
    val pageCodename: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.pageCodename

    /** The grey plain line under a codename. */
    val plain: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.plain.copy(color = PlainGrey)

    /** A unit beside a stat. */
    val unit: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.unit.copy(color = PlainGrey)

    /** A sentence-case explanation. */
    val body: TextStyle @Composable @ReadOnlyComposable get() = LocalDeckType.current.body

    /** A label's or a section heading's words as the look shows them: capitals in NEON. */
    @Composable @ReadOnlyComposable
    fun caps(text: String): String = if (LocalDeckType.current.caps) text.uppercase() else text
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
    val neon = choice == ThemeChoice.NEON
    CompositionLocalProvider(
        LocalDeckColours provides deckColours(choice, useDark, scheme),
        LocalDeckType provides if (neon) DeckType.NEON else DeckType.MATERIAL_YOU,
        LocalThemeChoice provides choice,
    ) {
        MaterialExpressiveTheme(
            colorScheme = scheme,
            motionScheme = MotionScheme.expressive(),
            shapes = if (neon) NeonShapes else DeckShapes,
            typography = if (neon) NeonTypography else DeckTypography,
            content = content,
        )
    }
}
