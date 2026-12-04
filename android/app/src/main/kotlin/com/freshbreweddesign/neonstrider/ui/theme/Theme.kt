package com.freshbreweddesign.neonstrider.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp
import com.freshbreweddesign.neonstrider.R

// The desktop's colour roles (src/index.css): cyan for on, selected and speed;
// magenta for incline and destructive presses; yellow for programs and warnings.
val NeonCyan = Color(0xFF00F3FF)
val NeonMagenta = Color(0xFFFF00FF)
val NeonYellow = Color(0xFFFFF300)
val VoidBlack = Color(0xFF050505)
val PanelSurface = Color(0xFF0D1117)
val PanelContainer = Color(0xFF151B24)
val PlainGrey = Color(0xFF8B98A5)

/** Orbitron (bundled from @fontsource/orbitron, SIL OFL 1.1): codenames and big stats only. */
val Orbitron = FontFamily(
    Font(R.font.orbitron_400, FontWeight.Normal),
    Font(R.font.orbitron_700, FontWeight.Bold),
)

private val NeonScheme = darkColorScheme(
    primary = NeonCyan,
    onPrimary = Color.Black,
    secondary = NeonMagenta,
    onSecondary = Color.Black,
    tertiary = NeonYellow,
    onTertiary = Color.Black,
    background = VoidBlack,
    onBackground = Color.White,
    surface = PanelSurface,
    onSurface = Color.White,
    surfaceVariant = PanelContainer,
    onSurfaceVariant = Color(0xFFB3C0CC),
    surfaceContainer = PanelSurface,
    outline = Color(0x4D00F3FF),
    error = NeonMagenta,
)

/** Text sizes. None is under 11 sp, the desktop's floor for UI text. */
object NeonType {
    /** A codename on a tile, card or button. */
    val codename = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 13.sp, letterSpacing = 0.5.sp)

    /** A big stat. */
    val stat = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 30.sp)

    /** A name the user gave (a program's): sans-serif, not a codename. */
    val name = TextStyle(fontWeight = FontWeight.Bold, fontSize = 18.sp)

    /** A `NEON STRIDER // ...` heading. */
    val heading = TextStyle(fontFamily = Orbitron, fontWeight = FontWeight.Bold, fontSize = 16.sp, letterSpacing = 1.sp)

    /** The grey plain line under a codename. */
    val plain = TextStyle(fontSize = 12.sp, color = PlainGrey)

    /** A unit beside a stat. */
    val unit = TextStyle(fontSize = 12.sp, color = PlainGrey)

    /** A sentence-case explanation. */
    val body = TextStyle(fontSize = 14.sp)
}

/** Always the dark NEON theme for now. */
@Composable
fun NeonStriderTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = NeonScheme,
        typography = Typography(),
        content = content,
    )
}
