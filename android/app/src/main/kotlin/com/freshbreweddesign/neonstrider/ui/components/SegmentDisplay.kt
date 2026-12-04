package com.freshbreweddesign.neonstrider.ui.components

import android.graphics.BlurMaskFilter
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.asAndroidPath
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.drawscope.translate
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.TextUnit
import androidx.compose.ui.unit.sp

/**
 * The desktop's seven-segment reading (src/dashboard/live/SegmentedDisplay.tsx),
 * drawn the same way: each digit's segments in a 50 x 90 cell, unlit ones a
 * faint ghost, lit ones in [colour] with a glow. [height] is in sp, so the
 * reading grows with the phone's font size like text. Screen readers hear
 * [text].
 */
@Composable
fun SegmentDisplay(text: String, colour: Color, modifier: Modifier = Modifier, height: TextUnit = 34.sp) {
    val h = with(LocalDensity.current) { height.toDp() }
    val units = widthUnits(text)
    Canvas(
        modifier = modifier
            .height(h)
            .width(h * (units / HEIGHT))
            .semantics { contentDescription = text },
    ) {
        val scale = size.height / HEIGHT
        drawReading(text, colour, scale)
    }
}

// Lit segments a to g, clockwise from the top, then the middle bar.
private val SEGMENTS: Map<Char, BooleanArray> = mapOf(
    '0' to booleanArrayOf(true, true, true, true, true, true, false),
    '1' to booleanArrayOf(false, true, true, false, false, false, false),
    '2' to booleanArrayOf(true, true, false, true, true, false, true),
    '3' to booleanArrayOf(true, true, true, true, false, false, true),
    '4' to booleanArrayOf(false, true, true, false, false, true, true),
    '5' to booleanArrayOf(true, false, true, true, false, true, true),
    '6' to booleanArrayOf(true, false, true, true, true, true, true),
    '7' to booleanArrayOf(true, true, true, false, false, false, false),
    '8' to booleanArrayOf(true, true, true, true, true, true, true),
    '9' to booleanArrayOf(true, true, true, true, false, true, true),
    '-' to booleanArrayOf(false, false, false, false, false, false, true),
)

// A digit's segments in its 50 x 90 cell, the desktop's paths.
private val PATHS: List<List<Pair<Float, Float>>> = listOf(
    listOf(10f to 5f, 40f to 5f, 45f to 10f, 40f to 15f, 10f to 15f, 5f to 10f),
    listOf(42f to 10f, 47f to 15f, 47f to 38f, 42f to 43f, 37f to 38f, 37f to 15f),
    listOf(42f to 45f, 47f to 50f, 47f to 73f, 42f to 78f, 37f to 73f, 37f to 50f),
    listOf(10f to 73f, 40f to 73f, 45f to 78f, 40f to 83f, 10f to 83f, 5f to 78f),
    listOf(8f to 45f, 13f to 50f, 13f to 73f, 8f to 78f, 3f to 73f, 3f to 50f),
    listOf(8f to 10f, 13f to 15f, 13f to 38f, 8f to 43f, 3f to 38f, 3f to 15f),
    listOf(10f to 39f, 40f to 39f, 45f to 44f, 40f to 49f, 10f to 49f, 5f to 44f),
)

// The desktop's layout in the drawing's units: a digit in a 5:8 cell, gaps
// of 22.5 between cells, the point a dot of radius 8.4 raised to the upper half.
private const val CELL_W = 56.25f
private const val DIGIT_INSET = (CELL_W - 50f) / 2f
private const val HEIGHT = 90f
private const val GAP = 22.5f
private const val DOT_R = 8.4f
private const val DOT_Y = 22.5f

/** The desktop's unlit segment: white at 2 %, raised a little to show on a phone's panel. */
private val UNLIT = Color(0x0DFFFFFF)

/** How wide [text] draws, in the drawing's units. */
private fun widthUnits(text: String): Float {
    var x = 0f
    text.forEachIndexed { i, c ->
        val at = if (i == 0) 0f else x + GAP
        x = at + if (c == '.') 2 * DOT_R else CELL_W
    }
    return x.coerceAtLeast(1f)
}

private fun DrawScope.drawReading(text: String, colour: Color, scale: Float) {
    // The desktop's glows: 4 px on a digit, 10 px on the point, at a 2rem display.
    val digitGlow = 5.6f * scale
    val dotGlow = 14f * scale
    var x = 0f
    text.forEachIndexed { i, c ->
        val at = if (i == 0) 0f else x + GAP
        if (c == '.') {
            x = at + 2 * DOT_R
            val centre = Offset((at + DOT_R) * scale, DOT_Y * scale)
            glowCircle(centre, DOT_R * scale, colour, dotGlow)
            drawCircle(colour, DOT_R * scale, centre)
            return@forEachIndexed
        }
        x = at + CELL_W
        val lit = SEGMENTS[c] ?: BooleanArray(7)
        translate(left = (at + DIGIT_INSET) * scale) {
            PATHS.forEachIndexed { j, points ->
                val path = Path().apply {
                    points.forEachIndexed { k, (px, py) ->
                        if (k == 0) moveTo(px * scale, py * scale) else lineTo(px * scale, py * scale)
                    }
                    close()
                }
                if (lit[j]) {
                    glowPath(path, colour, digitGlow)
                    drawPath(path, colour)
                } else {
                    drawPath(path, UNLIT)
                }
            }
        }
    }
}

/** A blurred paint in [colour]: the digits' glow. */
private fun glowPaint(colour: Color, radius: Float) = android.graphics.Paint().apply {
    isAntiAlias = true
    color = colour.copy(alpha = 0.8f).toArgb()
    maskFilter = BlurMaskFilter(radius.coerceAtLeast(0.5f), BlurMaskFilter.Blur.NORMAL)
}

/** A blurred copy under a lit segment. */
private fun DrawScope.glowPath(path: Path, colour: Color, radius: Float) {
    drawIntoCanvas { it.nativeCanvas.drawPath(path.asAndroidPath(), glowPaint(colour, radius)) }
}

private fun DrawScope.glowCircle(centre: Offset, r: Float, colour: Color, radius: Float) {
    drawIntoCanvas { it.nativeCanvas.drawCircle(centre.x, centre.y, r, glowPaint(colour, radius)) }
}
