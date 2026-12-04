package com.freshbreweddesign.neonstrider.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SwitchColors
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.runtime.Immutable
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.ui.PressHaptics
import com.freshbreweddesign.neonstrider.ui.PressWords
import com.freshbreweddesign.neonstrider.ui.theme.LocalThemeChoice
import com.freshbreweddesign.neonstrider.ui.theme.NeonHairline
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice

/** Whether the screens draw in NEON's desktop look, not Material's. */
val isNeon: Boolean @Composable get() = LocalThemeChoice.current == ThemeChoice.NEON

/**
 * A page's header as the desktop dashboard's: a small letter-spaced
 * codename over the page's title (src/dashboard/ui.tsx, `Page`).
 */
@Composable
fun ScreenHeading(codename: String, title: String, modifier: Modifier = Modifier) {
    Column(modifier = modifier.semantics(mergeDescendants = true) { heading() }) {
        Text(text = codename, style = NeonType.pageCodename, color = PlainGrey)
        Text(text = title, style = NeonType.title, color = MaterialTheme.colorScheme.onSurface)
    }
}

/** A `NEON STRIDER // SECTION` heading, for a screen outside the four tabs. */
@Composable
fun ScreenHeading(section: String, modifier: Modifier = Modifier) {
    Text(
        text = "NEON STRIDER // $section",
        style = NeonType.title,
        color = MaterialTheme.colorScheme.primary,
        modifier = modifier.semantics { heading() },
    )
}

/** The gap between panels, as the desktop's `gap-2`. */
val PanelGap: Dp = 8.dp

/** The room inside a panel's edge, as the desktop's `px-3`. */
private val PanelPadding = 12.dp

/**
 * The desktop's scanlines over a panel (`.hacker-panel::before`): a cyan line
 * at 3 % every 2 dp. Static, as on the desktop.
 */
private fun Modifier.scanlines(): Modifier = drawBehind {
    val step = 2.dp.toPx()
    val line = Color(0x0800F3FF)
    var y = 0f
    while (y < size.height) {
        drawLine(line, Offset(0f, y), Offset(size.width, y), strokeWidth = 1f)
        y += step
    }
}

/** NEON's panel fill: the desktop's near-black diagonal. */
private val PanelFill = Brush.linearGradient(listOf(Color(0xFA080808), Color(0xFA0C0C0C)))

/**
 * A panel. In NEON, the desktop's: near-black, 8 dp corners, a white
 * hairline at 10 % and faint scanlines; [accent] colours the content, not the
 * edge. In MATERIAL_YOU, a Material card edged in [accent].
 */
@Composable
fun Panel(
    modifier: Modifier = Modifier,
    accent: Color = MaterialTheme.colorScheme.outline,
    content: @Composable ColumnScope.() -> Unit,
) {
    if (isNeon) {
        val shape = MaterialTheme.shapes.large
        Column(
            modifier = modifier
                .fillMaxWidth()
                .clip(shape)
                .background(PanelFill)
                .scanlines()
                .border(Dp.Hairline, NeonHairline, shape)
                .padding(PanelPadding),
            verticalArrangement = Arrangement.spacedBy(8.dp),
            content = content,
        )
    } else {
        Card(
            modifier = modifier.fillMaxWidth(),
            shape = MaterialTheme.shapes.large,
            colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.surfaceContainerHigh),
            border = BorderStroke(1.dp, accent.copy(alpha = 0.45f)),
        ) {
            // Fills a card given a set height (Live's stats); wraps its content otherwise.
            Column(
                modifier = Modifier.fillMaxHeight().padding(14.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
                content = content,
            )
        }
    }
}

/**
 * One row of a list drawn as one panel (History's walks): its sides, the
 * panel's top edge and corners on the [first] row, its foot on the [last],
 * and a hairline between rows. A lazy list can keep each row its own item.
 */
@Composable
fun PanelSlice(
    first: Boolean,
    last: Boolean,
    modifier: Modifier = Modifier,
    content: @Composable ColumnScope.() -> Unit,
) {
    val neon = isNeon
    val corner = if (neon) 8.dp else 20.dp
    val shape = RoundedCornerShape(
        topStart = if (first) corner else 0.dp,
        topEnd = if (first) corner else 0.dp,
        bottomStart = if (last) corner else 0.dp,
        bottomEnd = if (last) corner else 0.dp,
    )
    val edge = if (neon) NeonHairline else MaterialTheme.colorScheme.outline.copy(alpha = 0.45f)
    val rule = if (neon) NeonHairline else MaterialTheme.colorScheme.outlineVariant
    val fill = MaterialTheme.colorScheme.surfaceContainerHigh
    Column(
        modifier = modifier
            .fillMaxWidth()
            .clip(shape)
            .then(if (neon) Modifier.background(PanelFill).scanlines() else Modifier.background(fill))
            .drawBehind {
                // One physical pixel, the desktop's 1 px border.
                val w = 1f
                val r = corner.toPx()
                val path = Path().apply {
                    // Down the start side, along the foot if last, up the end side; the top only if first.
                    moveTo(w / 2, if (first) r else 0f)
                    lineTo(w / 2, if (last) size.height - r else size.height)
                    if (last) {
                        quadraticTo(w / 2, size.height - w / 2, r, size.height - w / 2)
                        lineTo(size.width - r, size.height - w / 2)
                        quadraticTo(size.width - w / 2, size.height - w / 2, size.width - w / 2, size.height - r)
                    } else {
                        moveTo(size.width - w / 2, size.height)
                    }
                    lineTo(size.width - w / 2, if (first) r else 0f)
                    if (first) {
                        quadraticTo(size.width - w / 2, w / 2, size.width - r, w / 2)
                        lineTo(r, w / 2)
                        quadraticTo(w / 2, w / 2, w / 2, r)
                    }
                }
                drawPath(path, edge, style = Stroke(width = w))
                if (!last) {
                    val inset = PanelPadding.toPx()
                    drawLine(rule, Offset(inset, size.height - w / 2), Offset(size.width - inset, size.height - w / 2), w)
                }
            }
            .padding(horizontal = PanelPadding, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
        content = content,
    )
}

/**
 * A group's heading with the rule that runs on from it, as the desktop's
 * Live stats (THIS WALK, NOW).
 */
@Composable
fun SectionHeading(title: String, modifier: Modifier = Modifier) {
    val rule = if (isNeon) NeonHairline else MaterialTheme.colorScheme.outlineVariant
    Row(
        modifier = modifier.fillMaxWidth().semantics(mergeDescendants = true) { heading() },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(text = NeonType.caps(title), style = NeonType.section, color = PlainGrey)
        Box(Modifier.weight(1f).height(onePixel()).background(rule))
    }
}

/**
 * A codename in its colour with its grey plain line under it. The codename
 * stays on one line, so a row wraps whole labels instead of a word.
 */
@Composable
fun CodenameLabel(word: String, plain: String?, accent: Color) {
    Column {
        Text(text = word, style = NeonType.label, color = accent, softWrap = false)
        if (plain != null) Text(text = plain, style = NeonType.plain)
    }
}

/**
 * One stat on a row, as a row of the desktop's Live stats: its codename over
 * its plain line, the number and unit at the row's end on the codename's
 * line. Where both don't fit on one line (a large font size) the number
 * wraps under the codename. [roomy] centres the row in any extra height
 * its parent gives it.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun StatRow(
    word: String,
    plain: String,
    value: String,
    unit: String?,
    modifier: Modifier = Modifier,
    valueColor: Color = MaterialTheme.colorScheme.onSurface,
) {
    val nameColour = if (isNeon) Color.White.copy(alpha = 0.85f) else MaterialTheme.colorScheme.onSurface
    FlowRow(
        modifier = modifier.fillMaxWidth().semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalArrangement = Arrangement.Center,
        itemVerticalAlignment = Alignment.Top,
    ) {
        Column(modifier = Modifier.padding(end = 12.dp)) {
            Text(text = word, style = NeonType.label, color = nameColour, softWrap = false)
            Text(text = plain, style = NeonType.plain)
        }
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(text = value, style = NeonType.stat, color = valueColor, softWrap = false)
            if (unit != null) Text(text = unit, style = NeonType.unit, modifier = Modifier.padding(bottom = 3.dp))
        }
    }
}

/** How a [NeonButton] draws in NEON (src/dashboard/ui.tsx, Transport.tsx). */
enum class ButtonLook {
    /** A hairline in the tone at 60 % over a 5 % fill: most presses. */
    OUTLINE,

    /** Filled in the tone with dark words and a glow: the press a program waits for (GO). */
    FILLED,

    /** A 2 dp outline on the dark fill with a stop square: DUMP, which ends the walk. */
    STOP,
}

/**
 * A press: its codename over its plain line, in [accent]. At least 56 dp
 * tall, a comfortable thumb target. ENGAGE, STASIS, GO and END tap the
 * phone ([PressHaptics]).
 */
@Composable
fun PressButton(
    words: PressWords,
    accent: Color,
    enabled: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    look: ButtonLook = ButtonLook.OUTLINE,
    icon: ImageVector? = null,
) = NeonButton(words.word, words.plain, accent, enabled, onClick, modifier, haptic = PressHaptics.of(words.word), look = look, icon = icon)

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
    look: ButtonLook = ButtonLook.OUTLINE,
    /** An icon before the codename, as the desktop's RUN has its play sign. */
    icon: ImageVector? = null,
) {
    val haptics = LocalHapticFeedback.current
    val tap = {
        haptic?.let { haptics.performHapticFeedback(it) }
        onClick()
    }
    if (isNeon) {
        DeckButton(
            accent = accent,
            enabled = enabled,
            onClick = tap,
            look = look,
            modifier = modifier.heightIn(min = 56.dp),
        ) { ink ->
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                if (look == ButtonLook.STOP) Box(Modifier.size(8.dp).background(ink))
                icon?.let { Icon(it, contentDescription = null, tint = ink, modifier = Modifier.size(16.dp)) }
                Text(text = word, style = NeonType.codename, color = ink, textAlign = TextAlign.Center)
            }
            Text(text = plain, style = NeonType.plain, color = ink.copy(alpha = 0.9f), textAlign = TextAlign.Center)
        }
        return
    }
    val source = remember { MutableInteractionSource() }
    OutlinedButton(
        onClick = tap,
        enabled = enabled,
        modifier = modifier.heightIn(min = 56.dp),
        shape = pressShape(source),
        border = BorderStroke(1.dp, if (enabled) accent else PlainGrey.copy(alpha = 0.4f)),
        colors = ButtonDefaults.outlinedButtonColors(contentColor = accent),
        interactionSource = source,
    ) {
        Column(horizontalAlignment = Alignment.CenterHorizontally) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                icon?.let { Icon(it, contentDescription = null, modifier = Modifier.size(16.dp)) }
                Text(text = word, style = NeonType.codename, textAlign = TextAlign.Center)
            }
            Text(text = plain, style = NeonType.plain, textAlign = TextAlign.Center)
        }
    }
}

/** A small outlined tag in [accent], as the desktop's LAST_RUN. */
@Composable
fun Tag(text: String, accent: Color, modifier: Modifier = Modifier) {
    val shape = MaterialTheme.shapes.small
    Text(
        text = text,
        style = NeonType.label,
        color = accent,
        softWrap = false,
        modifier = modifier
            .border(Dp.Hairline, accent.copy(alpha = 0.6f), shape)
            .padding(horizontal = 6.dp, vertical = 1.dp),
    )
}

/**
 * NEON's button box: the desktop's 4 dp corners and hairline in the tone,
 * its fill deepening from 5 % to 15 % while pressed; dimmed to 30 % while
 * disabled. [content] gets the words' colour.
 */
@Composable
private fun DeckButton(
    accent: Color,
    enabled: Boolean,
    onClick: () -> Unit,
    look: ButtonLook,
    modifier: Modifier = Modifier,
    selected: Boolean? = null,
    /** A neutral box's own edge and fill (the steppers', an unpicked choice's), in place of the tone's. */
    neutral: NeutralBox? = null,
    content: @Composable ColumnScope.(ink: Color) -> Unit,
) {
    val source = remember { MutableInteractionSource() }
    val pressed by source.collectIsPressedAsState()
    val shape = MaterialTheme.shapes.small
    // The desktop's NeonButton (src/dashboard/ui.tsx): a 1 px edge in the tone at 60 % over a
    // 5 % fill, 15 % while pressed (its hover); DUMP's 2 px edge (Transport.tsx) is the one heavy
    // edge. One physical pixel here, as a CSS px is on a desktop screen at 100 %.
    val fill = when {
        neutral != null -> if (pressed) Color.White.copy(alpha = 0.05f) else neutral.fill
        look == ButtonLook.FILLED -> accent
        look == ButtonLook.STOP -> if (pressed) accent.copy(alpha = 0.25f) else Color.Transparent
        else -> accent.copy(alpha = if (pressed) 0.15f else 0.05f)
    }
    val edge = when {
        neutral != null -> BorderStroke(Dp.Hairline, neutral.edge)
        look == ButtonLook.FILLED -> BorderStroke(Dp.Hairline, accent)
        look == ButtonLook.STOP -> BorderStroke(physicalPixels(2), accent)
        else -> BorderStroke(Dp.Hairline, accent.copy(alpha = 0.6f))
    }
    val ink = if (look == ButtonLook.FILLED) Color.Black else accent
    Column(
        modifier = modifier
            .alpha(if (enabled) 1f else 0.3f)
            .then(
                // The digits' glow round a filled press (the desktop's 14 px).
                if (look == ButtonLook.FILLED) Modifier.drawBehind { glow(accent) } else Modifier,
            )
            .clip(shape)
            .background(fill)
            .border(edge, shape)
            .clickable(
                interactionSource = source,
                indication = null,
                enabled = enabled,
                role = Role.Button,
                onClick = onClick,
            )
            .then(if (selected != null) Modifier.semantics { this.selected = selected } else Modifier)
            .padding(horizontal = 12.dp, vertical = 8.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        content(ink)
    }
}

/** A neutral box's edge and fill: the desktop's grey boxes, never a light grey outline. */
@Immutable
data class NeutralBox(val edge: Color, val fill: Color) {
    companion object {
        /** A − / + step button (Axis.tsx): `border-white/10`, no fill. */
        val STEP = NeutralBox(Color.White.copy(alpha = 0.10f), Color.Transparent)

        /** An unpicked choice (fields.tsx `CHOICE_OFF`): `border-white/15 bg-black/40`. */
        val CHOICE_OFF = NeutralBox(Color.White.copy(alpha = 0.15f), Color.Black.copy(alpha = 0.40f))
    }
}

/** [n] physical pixels as dp: the desktop's px borders, which a phone's dp would make three times as heavy. */
@Composable
fun physicalPixels(n: Int): Dp = with(LocalDensity.current) { n.toFloat().toDp() }

/** One physical pixel. */
@Composable
fun onePixel(): Dp = physicalPixels(1)

/**
 * A switch's colours. In NEON, the desktop's (system/fields.tsx): a track
 * with no edge, white at 15 % with a white knob at 70 % while off, solid cyan
 * with a black knob while on.
 */
@Composable
fun deckSwitchColors(): SwitchColors = if (isNeon) {
    SwitchDefaults.colors(
        checkedTrackColor = NeonCyan,
        checkedThumbColor = Color.Black,
        checkedBorderColor = Color.Transparent,
        uncheckedTrackColor = Color.White.copy(alpha = 0.15f),
        uncheckedThumbColor = Color.White.copy(alpha = 0.70f),
        uncheckedBorderColor = Color.Transparent,
    )
} else {
    SwitchDefaults.colors(checkedTrackColor = NeonCyan)
}

/** A soft glow round a box, drawn behind it in rings fading out. */
private fun androidx.compose.ui.graphics.drawscope.DrawScope.glow(colour: Color) {
    val spread = 10.dp.toPx()
    val radius = 4.dp.toPx()
    val rings = 6
    for (i in rings downTo 1) {
        val grow = spread * i / rings
        drawRoundRect(
            color = colour.copy(alpha = 0.10f),
            topLeft = Offset(-grow, -grow),
            size = Size(size.width + 2 * grow, size.height + 2 * grow),
            cornerRadius = CornerRadius(radius + grow),
        )
    }
}

/**
 * One of a set of choices (THEME's values): a codename over its plain line,
 * filled faintly in [accent] while picked.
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
    if (isNeon) {
        // fields.tsx: CHOICE_ON a full cyan edge over 15 %, CHOICE_OFF white at 15 % over black at 40 %.
        DeckButton(
            accent = if (selected) accent else PlainGrey,
            enabled = true,
            onClick = onClick,
            look = ButtonLook.OUTLINE,
            selected = selected,
            neutral = if (selected) NeutralBox(accent, accent.copy(alpha = 0.15f)) else NeutralBox.CHOICE_OFF,
            modifier = modifier
                .heightIn(min = 56.dp)
                .semantics { role = Role.RadioButton },
        ) { ink ->
            Text(text = word, style = NeonType.codename, color = ink, textAlign = TextAlign.Center, softWrap = false)
            // On the picked value's wash the grey falls under 4.5:1, so it takes onSurface.
            Text(
                text = plain,
                style = NeonType.plain,
                color = if (selected) MaterialTheme.colorScheme.onSurface else PlainGrey,
                textAlign = TextAlign.Center,
            )
        }
        return
    }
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

/**
 * A small square press for a stepper's minus or plus. In NEON, the
 * desktop's: a grey hairline box with the sign in white.
 */
@Composable
fun StepButton(
    symbol: String,
    description: String,
    accent: Color,
    enabled: Boolean,
    onClick: () -> Unit,
) {
    if (isNeon) {
        DeckButton(
            accent = Color.White,
            enabled = enabled,
            onClick = onClick,
            look = ButtonLook.OUTLINE,
            neutral = NeutralBox.STEP,
            modifier = Modifier
                .heightIn(min = 52.dp)
                .widthIn(min = 56.dp)
                .semantics { contentDescription = description },
        ) { _ ->
            // Axis.tsx: the sign in white at 60 %.
            Text(text = symbol, style = NeonType.stat, color = Color.White.copy(alpha = 0.6f))
        }
        return
    }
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

/** Marks a row of a [RoomyColumn] that takes a share of any spare height. */
fun Modifier.roomyRow(): Modifier = layoutId(ROOMY_ROW)

private const val ROOMY_ROW = "roomy-row"

/**
 * A column with [gap] between its children that, given more height than
 * they need (its parent's minimum), shares the spare height out among the
 * children marked [roomyRow], each centred in its share; a heading stays
 * tight above its rows. With no spare height it is a plain column, so it
 * works in a scrolling list too. The desktop's Live stats do the same with
 * their `roomy` rows.
 */
@Composable
fun RoomyColumn(modifier: Modifier = Modifier, gap: Dp = 8.dp, content: @Composable () -> Unit) {
    Layout(content = content, modifier = modifier) { measurables, constraints ->
        val g = gap.roundToPx()
        val loose = constraints.copy(minHeight = 0, minWidth = 0, maxHeight = Constraints.Infinity)
        val placeables = measurables.map { it.measure(loose) }
        val rows = measurables.count { it.layoutId == ROOMY_ROW }
        val used = placeables.sumOf { it.height } + g * (placeables.size - 1).coerceAtLeast(0)
        val spare = (constraints.minHeight - used).coerceAtLeast(0)
        val share = if (rows > 0) spare / rows else 0
        val width = constraints.maxWidth.takeIf { it != Constraints.Infinity } ?: (placeables.maxOfOrNull { it.width } ?: 0)
        val height = maxOf(constraints.minHeight, used)
        layout(width, height) {
            var y = 0
            placeables.forEachIndexed { i, p ->
                val roomy = measurables[i].layoutId == ROOMY_ROW
                val slot = p.height + if (roomy) share else 0
                p.place(0, y + (slot - p.height) / 2)
                y += slot + g
            }
        }
    }
}

/**
 * A column whose last child takes whatever height the others leave of the
 * column's minimum, never less than it needs: Live's stats panel reaching
 * down to the docked controls, so no empty gap is left above them.
 */
@Composable
fun FillLastColumn(modifier: Modifier = Modifier, gap: Dp = PanelGap, content: @Composable () -> Unit) {
    Layout(content = content, modifier = modifier) { measurables, constraints ->
        val g = gap.roundToPx()
        val w = constraints.maxWidth
        val loose = Constraints(maxWidth = w)
        val head = measurables.dropLast(1).map { it.measure(loose) }
        val gaps = g * (measurables.size - 1).coerceAtLeast(0)
        val used = head.sumOf { it.height } + gaps
        val last = measurables.lastOrNull()?.let { m ->
            val h = maxOf(m.minIntrinsicHeight(w), constraints.minHeight - used)
            m.measure(Constraints(maxWidth = w, minHeight = h, maxHeight = h))
        }
        val all = head + listOfNotNull(last)
        val height = maxOf(constraints.minHeight, all.sumOf { it.height } + gaps)
        layout(w, height) {
            var y = 0
            all.forEach {
                it.place(0, y)
                y += it.height + g
            }
        }
    }
}
