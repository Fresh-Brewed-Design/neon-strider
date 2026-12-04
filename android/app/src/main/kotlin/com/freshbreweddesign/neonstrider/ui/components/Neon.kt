package com.freshbreweddesign.neonstrider.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.ui.PressHaptics
import com.freshbreweddesign.neonstrider.ui.PressWords
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey

/** The desktop's `NEON STRIDER // SECTION` heading. */
@Composable
fun ScreenHeading(section: String, modifier: Modifier = Modifier) {
    Text(
        text = "NEON STRIDER // $section",
        style = NeonType.heading,
        color = MaterialTheme.colorScheme.primary,
        modifier = modifier,
    )
}

/** A panel: the dark card the desktop's panels sit in, edged in [accent]. */
@Composable
fun Panel(
    modifier: Modifier = Modifier,
    accent: Color = MaterialTheme.colorScheme.outline,
    content: @Composable ColumnScope.() -> Unit,
) {
    Card(
        modifier = modifier.fillMaxWidth(),
        shape = MaterialTheme.shapes.large,
        colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
        border = BorderStroke(1.dp, accent.copy(alpha = 0.45f)),
    ) {
        Column(
            modifier = Modifier.padding(14.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            content = content,
        )
    }
}

/**
 * A codename in its colour with its grey plain line under it. The codename
 * stays on one line, so a row of tiles wraps a tile instead of a word.
 */
@Composable
fun CodenameLabel(word: String, plain: String?, accent: Color) {
    Column {
        Text(text = word, style = NeonType.codename, color = accent, softWrap = false)
        if (plain != null) Text(text = plain, style = NeonType.plain)
    }
}

/** One stat: codename, plain line, then the number and its unit. */
@Composable
fun StatTile(
    word: String,
    plain: String,
    value: String,
    unit: String?,
    accent: Color,
    modifier: Modifier = Modifier,
) {
    Panel(modifier = modifier, accent = accent) {
        CodenameLabel(word, plain, accent)
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(text = value, style = NeonType.stat, color = MaterialTheme.colorScheme.onSurface)
            if (unit != null) Text(text = unit, style = NeonType.unit, modifier = Modifier.padding(bottom = 6.dp))
        }
    }
}

/**
 * A press: its codename over its plain line, edged in [accent]. At least
 * 56 dp tall, a comfortable thumb target. ENGAGE, STASIS, GO and END tap
 * the phone ([PressHaptics]).
 */
@Composable
fun PressButton(
    words: PressWords,
    accent: Color,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) = NeonButton(words.word, words.plain, accent, enabled, onClick, modifier, haptic = PressHaptics.of(words.word))

/**
 * A button with a codename over its plain line, for any action (the link's,
 * Android's). [haptic] is felt on the user's tap only; most buttons have none.
 */
@Composable
fun NeonButton(
    word: String,
    plain: String,
    accent: Color,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    haptic: HapticFeedbackType? = null,
) {
    val haptics = LocalHapticFeedback.current
    val source = remember { MutableInteractionSource() }
    OutlinedButton(
        onClick = {
            haptic?.let { haptics.performHapticFeedback(it) }
            onClick()
        },
        enabled = enabled,
        modifier = modifier.heightIn(min = 56.dp),
        shape = pressShape(source),
        border = BorderStroke(1.dp, if (enabled) accent else PlainGrey.copy(alpha = 0.4f)),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = accent),
        interactionSource = source,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(text = word, style = NeonType.codename, textAlign = TextAlign.Center)
            Text(text = plain, style = NeonType.plain, textAlign = TextAlign.Center)
        }
    }
}

/**
 * One of a set of choices (THEME's values): a codename over its plain line,
 * filled faintly and edged thicker in [accent] while picked.
 */
@Composable
fun ChoiceButton(
    word: String,
    plain: String,
    selected: Boolean,
    accent: Color,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val source = remember { MutableInteractionSource() }
    val fill by animateColorAsState(
        if (selected) accent.copy(alpha = 0.15f) else Color.Transparent,
        animationSpec = MaterialTheme.motionScheme.fastEffectsSpec(),
        label = "choice fill",
    )
    OutlinedButton(
        onClick = onClick,
        modifier = modifier
            .heightIn(min = 56.dp)
            .semantics { this.selected = selected; role = Role.RadioButton },
        shape = pressShape(source),
        border = BorderStroke(if (selected) 2.dp else 1.dp, if (selected) accent else PlainGrey.copy(alpha = 0.6f)),
        colors = ButtonDefaults.outlinedButtonColors(containerColor = fill, contentColor = accent),
        interactionSource = source,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Text(text = word, style = NeonType.codename, textAlign = TextAlign.Center, softWrap = false)
            // On the picked value's wash the grey falls under 4.5:1, so it takes onSurface.
            Text(
                text = plain,
                style = NeonType.plain,
                color = if (selected) MaterialTheme.colorScheme.onSurface else PlainGrey,
                textAlign = TextAlign.Center,
            )
        }
    }
}

/**
 * Material 3 Expressive's shape morph: a button's corners square down from
 * medium (16 dp) to 8 dp while pressed, on the theme's spatial spring.
 */
@Composable
private fun pressShape(source: MutableInteractionSource): Shape {
    val pressed by source.collectIsPressedAsState()
    val corner by animateDpAsState(
        if (pressed) 8.dp else 16.dp,
        animationSpec = MaterialTheme.motionScheme.fastSpatialSpec(),
        label = "press corner",
    )
    return RoundedCornerShape(corner)
}

/** Sentences one a line, in [color]: a problem or a refusal under its control. */
@Composable
fun LinesText(lines: List<String>, color: Color = NeonYellow) {
    lines.forEach { Text(text = it, style = NeonType.body, color = color) }
}

/** A small square press for a stepper's minus or plus. */
@Composable
fun StepButton(
    symbol: String,
    description: String,
    accent: Color,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    OutlinedButton(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier
            .heightIn(min = 52.dp)
            .widthIn(min = 64.dp)
            .semantics { contentDescription = description },
        shape = pressShape(source),
        border = BorderStroke(1.dp, if (enabled) accent else PlainGrey.copy(alpha = 0.4f)),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = accent),
        interactionSource = source,
    ) {
        Text(text = symbol, style = NeonType.stat)
    }
}

/** A refused press, in the engine's words, under the control that sent it. */
@Composable
fun RefusalLine(message: String?) {
    if (message != null) Text(text = message, style = NeonType.body, color = NeonYellow)
}

/** A sentence-case explanation in grey. */
@Composable
fun PlainText(text: String, modifier: Modifier = Modifier) {
    Text(text = text, style = NeonType.body, color = PlainGrey, modifier = modifier)
}
