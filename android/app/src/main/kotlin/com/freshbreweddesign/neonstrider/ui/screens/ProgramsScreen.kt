package com.freshbreweddesign.neonstrider.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Add
import androidx.compose.material.icons.filled.Edit
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.unit.dp
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.EditorLimits
import com.freshbreweddesign.neonstrider.deck.ProgramEntry
import com.freshbreweddesign.neonstrider.deck.ProgramPlan
import com.freshbreweddesign.neonstrider.deck.Refusal
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.deck.SaveResult
import com.freshbreweddesign.neonstrider.deck.StepKind
import com.freshbreweddesign.neonstrider.deck.ZoneReach
import com.freshbreweddesign.neonstrider.deck.ZoneTrim
import com.freshbreweddesign.neonstrider.ui.DraftSaving
import com.freshbreweddesign.neonstrider.ui.ProgramDraft
import com.freshbreweddesign.neonstrider.ui.ProgramDrafts
import com.freshbreweddesign.neonstrider.ui.PressWords
import com.freshbreweddesign.neonstrider.ui.StepDraft
import com.freshbreweddesign.neonstrider.ui.StepErrors
import com.freshbreweddesign.neonstrider.ui.components.ButtonLook
import com.freshbreweddesign.neonstrider.ui.components.ChoiceButton
import com.freshbreweddesign.neonstrider.ui.components.CodenameLabel
import com.freshbreweddesign.neonstrider.ui.components.LinesText
import com.freshbreweddesign.neonstrider.ui.components.NeonButton
import com.freshbreweddesign.neonstrider.ui.components.Panel
import com.freshbreweddesign.neonstrider.ui.components.PanelGap
import com.freshbreweddesign.neonstrider.ui.components.PanelSlice
import com.freshbreweddesign.neonstrider.ui.components.PlainText
import com.freshbreweddesign.neonstrider.ui.components.PressButton
import com.freshbreweddesign.neonstrider.ui.components.RefusalLine
import com.freshbreweddesign.neonstrider.ui.components.ScreenHeading
import com.freshbreweddesign.neonstrider.ui.components.Tag
import com.freshbreweddesign.neonstrider.ui.components.deckSwitchColors
import com.freshbreweddesign.neonstrider.ui.theme.NeonCyan
import com.freshbreweddesign.neonstrider.ui.theme.NeonMagenta
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.NeonType
import com.freshbreweddesign.neonstrider.ui.theme.NeonYellow
import com.freshbreweddesign.neonstrider.ui.theme.PlainGrey

/**
 * A " · " line whose parts wrap whole, as the desktop's `Joined`: the spaces
 * inside each part become no-break spaces, so "≈0.3 km a cycle" never splits.
 */
fun wholeParts(line: String): String = line.split(" · ").joinToString(" · ") { it.replace(' ', ' ') }

/** A unit such as "km/h" kept whole: no line break at its slash. */
fun wholeUnits(line: String): String = line.replace("/", "⁠/⁠")

/** A refusal from one program's RUN shows under that program. */
fun programSource(id: Int) = "program-run-$id"

/**
 * What the Programs screen asks of the engine beyond presses: the editor's
 * program and limits, SAVE, DELETE and FIT_TO_DECK. Each answers at once.
 */
class ProgramEditing(
    val load: (Int) -> ProgramPlan?,
    val limits: () -> EditorLimits,
    val save: (ProgramPlan) -> SaveResult,
    val delete: (Int) -> String?,
    val fitToDeck: (Int) -> String?,
) {
    companion object {
        /** Previews: the seeded programs, nothing kept. */
        val SAMPLE = ProgramEditing(
            load = { id -> SampleSnapshots.plans.firstOrNull { it.id == id } },
            limits = { EditorLimits.DEFAULT },
            save = { SaveResult.Saved(it.id) },
            delete = { null },
            fitToDeck = { null },
        )
    }
}


/**
 * The programs the engine knows (ROUTINE_LIBRARY), each with RUN and EDIT,
 * and NEW; FIT_TO_DECK where the engine offers it. EDIT and NEW open the
 * editor in place of the list.
 */
@Composable
fun ProgramsScreen(
    snapshot: DeckSnapshot,
    programs: List<ProgramEntry>,
    refusal: Refusal?,
    onPress: (source: String, press: DeckPress) -> Unit,
    modifier: Modifier = Modifier,
    editing: ProgramEditing = ProgramEditing.SAMPLE,
    startDraft: ProgramDraft? = null,
    /** The program a home screen widget picked (#564): outlined and scrolled to, ready for RUN. */
    picked: Int? = null,
) {
    // The open editor and its draft outlive a rotation (#609).
    var draft by rememberSaveable(stateSaver = OpenDraftSaver) { mutableStateOf(startDraft) }
    val open = draft
    if (open != null) {
        ProgramEditor(
            opened = open,
            limits = remember(open) { editing.limits() },
            onSave = editing.save,
            onDelete = editing.delete,
            onDone = { draft = null },
            modifier = modifier,
        )
        return
    }
    ProgramList(
        snapshot = snapshot,
        programs = programs,
        refusal = refusal,
        onPress = onPress,
        onNew = { draft = ProgramDrafts.new() },
        onEdit = { id -> editing.load(id)?.let { draft = ProgramDrafts.of(it) } },
        onFit = editing.fitToDeck,
        modifier = modifier,
        picked = picked,
    )
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ProgramList(
    snapshot: DeckSnapshot,
    programs: List<ProgramEntry>,
    refusal: Refusal?,
    onPress: (source: String, press: DeckPress) -> Unit,
    onNew: () -> Unit,
    onEdit: (Int) -> Unit,
    onFit: (Int) -> String?,
    modifier: Modifier = Modifier,
    picked: Int? = null,
) {
    val linked = snapshot.link.connected
    val listState = rememberLazyListState()
    // Scroll to the widget's pick: after the heading and the lines above the programs.
    val above = 1 + (if (!linked) 1 else 0) + (if (programs.isEmpty()) 1 else 0)
    val pickedAt = programs.indexOfFirst { it.id == picked }
    LaunchedEffect(picked, pickedAt) { if (pickedAt >= 0) listState.animateScrollToItem(above + pickedAt) }
    // FIT_TO_DECK's confirm, and its result under each program.
    var confirming by remember { mutableStateOf<ProgramEntry?>(null) }
    var fitNotes by remember { mutableStateOf(mapOf<Int, String>()) }
    LazyColumn(
        modifier = modifier.fillMaxSize().padding(16.dp),
        state = listState,
        verticalArrangement = Arrangement.spacedBy(PanelGap),
    ) {
        item {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                ScreenHeading("ROUTINE_LIBRARY", "Programs", modifier = Modifier.weight(1f))
                NeonButton("NEW", "make program", NeonYellow, enabled = true, onClick = onNew, icon = Icons.Filled.Add)
            }
        }
        if (!linked) item { PlainText("Programs run once your treadmill links.") }
        if (programs.isEmpty()) item { PlainText("No programs yet.") }
        items(programs, key = { it.id }) { p ->
            val running = snapshot.program?.id == p.id
            // As the desktop's program row: the name in white with LAST_RUN, RUN in the programs'
            // yellow beside it, then the line of minutes, speed and distance, then the note.
            val isPicked = p.id == picked && !running
            Panel(accent = if (isPicked) NeonCyan else NeonYellow) {
                FlowRow(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(text = p.name, style = NeonType.name, color = MaterialTheme.colorScheme.onSurface)
                    if (p.lastRun) Tag("LAST_RUN", NeonCyan)
                    if (running) Tag("RUNNING", NeonYellow)
                    if (isPicked) Tag("PICKED", NeonCyan)
                }
                if (isPicked) Text(text = "Picked on your home screen: RUN starts it.", style = NeonType.body, color = NeonCyan)
                if (p.detail.isNotEmpty()) Text(text = wholeParts(p.detail), style = NeonType.plain)
                p.note?.let { Text(text = it, style = NeonType.body, color = PlainGrey) }
                p.fitToDeck?.let { Text(text = it.summary, style = NeonType.body, color = NeonYellow) }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    if (!running) {
                        val run = PressWords("RUN", "start program", DeckPress.ProgramRun(p.id))
                        PressButton(
                            words = run,
                            accent = NeonYellow,
                            enabled = linked,
                            onClick = { onPress(programSource(p.id), run.press) },
                            icon = Icons.Outlined.PlayArrow,
                        )
                    }
                    NeonButton("EDIT", "change program", NeonYellow, enabled = true, onClick = { onEdit(p.id) }, icon = Icons.Filled.Edit)
                    if (p.fitToDeck != null) {
                        NeonButton("FIT_TO_DECK", "fit your stride", NeonYellow, enabled = true, onClick = { confirming = p })
                    }
                }
                fitNotes[p.id]?.let { Text(text = it, style = NeonType.body, color = NeonYellow) }
                RefusalLine(refusal?.takeIf { it.source == programSource(p.id) }?.message)
            }
        }
    }
    confirming?.let { p ->
        val offer = p.fitToDeck ?: return@let
        AlertDialog(
            onDismissRequest = { confirming = null },
            title = { Text("FIT_TO_DECK", style = NeonType.codename, color = NeonYellow) },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    LinesText(offer.message.lines(), color = MaterialTheme.colorScheme.onSurface)
                    LinesText(offer.hint.lines(), color = PlainGrey)
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    confirming = null
                    fitNotes = fitNotes + (p.id to (onFit(p.id) ?: offer.done))
                }) { Text("FIT", color = NeonYellow) }
            },
            dismissButton = { TextButton(onClick = { confirming = null }) { Text("CANCEL", color = PlainGrey) } },
        )
    }
}

/** A kind's plain line on its choice in the step sheet. */
private fun kindPlain(kind: StepKind?): String = when (kind) {
    null -> "no name"
    StepKind.WARM_UP -> "start easy"
    StepKind.WALK -> "hold pace"
    StepKind.INTERVAL -> "push hard"
    StepKind.REST -> "ease off"
    StepKind.COOL_DOWN -> "wind down"
}

/**
 * The program editor: the name, one program step per row, then the
 * program's repeat. Tapping a row opens the step in a bottom sheet. Errors
 * show under their field as typed; the engine checks everything again on
 * SAVE and names a step it refuses. Back with unsaved edits asks first.
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ProgramEditor(
    opened: ProgramDraft,
    limits: EditorLimits,
    onSave: (ProgramPlan) -> SaveResult,
    onDelete: (Int) -> String?,
    onDone: () -> Unit,
    modifier: Modifier = Modifier,
) {
    // The edits, the step sheet and a question being asked outlive a rotation (#609).
    var d by rememberSaveable(opened, stateSaver = DraftSaver) { mutableStateOf(opened) }
    var tried by rememberSaveable(opened) { mutableStateOf(false) }
    var sheet by rememberSaveable(opened) { mutableStateOf<Int?>(null) }
    var saveNote by remember(opened) { mutableStateOf<String?>(null) }
    var engineStep by remember(opened) { mutableStateOf<Pair<Int, String>?>(null) }
    var asking by rememberSaveable(opened) { mutableStateOf<Ask?>(null) }
    val changed = ProgramDrafts.changed(opened, d)
    val errors = ProgramDrafts.errors(d, limits, tried)
    val above = ProgramDrafts.aboveFitSteps(d, limits.strideFitKmh)
    val edit = { next: ProgramDraft ->
        d = next
        saveNote = null
        engineStep = null
    }
    val leave = { if (changed) asking = Ask.DISCARD else onDone() }
    BackHandler(onBack = leave)

    val save = save@{
        tried = true
        ProgramDrafts.errorPlaces(ProgramDrafts.errors(d, limits, true))?.let {
            saveNote = "Fix $it to save."
            return@save
        }
        val plan = ProgramDrafts.toPlan(d).getOrElse {
            saveNote = it.message
            return@save
        }
        when (val result = onSave(plan)) {
            is SaveResult.Saved -> onDone()
            is SaveResult.Refused -> {
                val step = ProgramDrafts.engineStepError(result.reason)
                engineStep = step
                saveNote = if (step != null) "Fix step ${step.first} to save." else result.reason
            }
        }
    }

    LazyColumn(
        modifier = modifier.fillMaxSize().padding(16.dp),
        verticalArrangement = Arrangement.spacedBy(PanelGap),
    ) {
        item { ScreenHeading("ROUTINE_LIBRARY", if (d.id == 0) "New program" else "Edit program") }
        item {
            Panel(accent = NeonYellow) {
                OutlinedTextField(
                    value = d.name,
                    onValueChange = { edit(d.copy(name = it.take(limits.maxNameChars))) },
                    label = { Text("Name") },
                    placeholder = { Text("Name your program") },
                    singleLine = true,
                    isError = errors.name != null,
                    modifier = Modifier.fillMaxWidth(),
                )
                errors.name?.let { RefusalLine(it) }
            }
        }
        // The program steps as one panel, a row each.
        item {
            Column {
                d.steps.forEachIndexed { i, s ->
                    val stepErrors = errors.steps.getOrElse(i) { StepErrors() }
                    StepRow(
                        n = i + 1,
                        step = s,
                        first = i == 0,
                        last = i == d.steps.lastIndex,
                        maxBpm = limits.maxHeartRateBpm,
                        aboveFit = (i + 1) in above,
                        errors = stepErrors.lines + listOfNotNull(engineStep?.takeIf { it.first == i + 1 }?.second),
                        onOpen = { sheet = i },
                    )
                }
            }
        }
        item {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                ProgramDrafts.strideFitLine(above, limits.strideFitKmh)?.let {
                    Text(text = wholeUnits(it), style = NeonType.body, color = NeonYellow)
                }
                NeonButton(
                    "ADD",
                    "add step",
                    NeonYellow,
                    enabled = d.steps.size < limits.maxSteps,
                    onClick = { edit(ProgramDrafts.addStep(d)) },
                    icon = Icons.Filled.Add,
                )
                PlainText("Tap any program step to edit minutes, speed and heart zone.")
            }
        }
        item {
            Panel(accent = NeonYellow) {
                SwitchRow("Repeat", "start again every few minutes", d.repeat) { edit(ProgramDrafts.withRepeat(d, it)) }
                if (d.repeat) {
                    OutlinedTextField(
                        value = d.repeatMinutes,
                        onValueChange = { edit(d.copy(repeatMinutes = it)) },
                        label = { Text("Repeat every, minutes") },
                        singleLine = true,
                        isError = errors.repeat != null,
                        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    errors.repeat?.let { RefusalLine(it) }
                }
                PlainText("Between cycles and after the last step, your belt returns to the pre-program speed.")
                PlainText("After a rest or a 0 km/h step, the next walk waits for GO.")
            }
        }
        item {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                RefusalLine(saveNote)
                ButtonRow(listOf(2f, 1f)) {
                    NeonButton("SAVE", "keep program", NeonYellow, enabled = true, onClick = save, look = ButtonLook.FILLED)
                    NeonButton("CANCEL", "drop edits", PlainGrey, enabled = true, onClick = leave)
                }
                if (d.id != 0) {
                    NeonButton("DELETE", "delete program", NeonMagenta, enabled = true, onClick = { asking = Ask.DELETE })
                }
            }
        }
    }

    sheet?.let { i ->
        ModalBottomSheet(onDismissRequest = { sheet = null }) {
            val s = d.steps.getOrNull(i) ?: return@ModalBottomSheet
            StepSheet(
                n = i + 1,
                step = s,
                canRunOpen = i == d.steps.lastIndex && !d.repeat,
                canRemove = d.steps.size > 1,
                limits = limits,
                errors = errors.steps.getOrElse(i) { StepErrors() },
                onChange = { next -> edit(d.copy(steps = d.steps.mapIndexed { j, old -> if (j == i) next else old })) },
                onRemove = {
                    sheet = null
                    edit(ProgramDrafts.removeStep(d, i))
                },
                onDone = { sheet = null },
            )
        }
    }

    when (asking) {
        Ask.DISCARD -> AlertDialog(
            onDismissRequest = { asking = null },
            title = { Text("Discard edits", style = NeonType.codename) },
            text = {
                PlainText(if (opened.id == 0) "Discard the new program?" else "Discard the unsaved edits to \"${opened.name}\"?")
            },
            confirmButton = {
                TextButton(onClick = {
                    asking = null
                    onDone()
                }) { Text("DISCARD", color = NeonMagenta) }
            },
            dismissButton = { TextButton(onClick = { asking = null }) { Text("KEEP EDITING", color = PlainGrey) } },
        )
        Ask.DELETE -> AlertDialog(
            onDismissRequest = { asking = null },
            title = { Text("Delete program", style = NeonType.codename) },
            text = { PlainText("Delete \"${opened.name}\"? A deleted program can't be restored.") },
            confirmButton = {
                TextButton(onClick = {
                    asking = null
                    val refused = onDelete(opened.id)
                    if (refused == null) onDone() else saveNote = refused
                }) { Text("DELETE", color = NeonMagenta) }
            },
            dismissButton = { TextButton(onClick = { asking = null }) { Text("CANCEL", color = PlainGrey) } },
        )
        null -> Unit
    }
}

private enum class Ask { DISCARD, DELETE }

/** A draft in saved instance state, through [DraftSaving]. */
private val DraftSaver = Saver<ProgramDraft, Any>(
    save = { DraftSaving.save(it) },
    restore = { DraftSaving.restore(it) },
)

/** The open draft, or none: a closed editor saves nothing and opens closed. */
private val OpenDraftSaver = Saver<ProgramDraft?, Any>(
    save = { d -> d?.let { DraftSaving.save(it) } },
    restore = { DraftSaving.restore(it) },
)

/** One program step on its row: its number and kind, its minutes, speed and tilt, its zone. */
@Composable
private fun StepRow(
    n: Int,
    step: StepDraft,
    first: Boolean,
    last: Boolean,
    maxBpm: Int,
    aboveFit: Boolean,
    errors: List<String>,
    onOpen: () -> Unit,
) {
    PanelSlice(
        first = first,
        last = last,
        modifier = Modifier
            .clickable(onClick = onOpen)
            .semantics { contentDescription = "Program step $n" },
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(12.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(text = "$n", style = NeonType.label, color = PlainGrey, modifier = Modifier.widthIn(min = 20.dp))
            Column(modifier = Modifier.weight(1f)) {
                Text(text = step.kind?.code ?: "STEP $n", style = NeonType.label, color = NeonYellow)
                Text(
                    text = wholeParts(ProgramDrafts.stepLine(step)),
                    style = NeonType.body,
                    color = if (aboveFit) NeonYellow else MaterialTheme.colorScheme.onSurface,
                )
                if (step.zone) ProgramDrafts.zoneLine(step, maxBpm)?.let { Text(text = wholeParts(it), style = NeonType.plain) }
                ProgramDrafts.pulseLine(step, maxBpm)?.let { Text(text = wholeParts(it), style = NeonType.plain) }
            }
            if (step.zone) Icon(Icons.Filled.Favorite, contentDescription = "Heart zone", tint = NeonYellow, modifier = Modifier.size(16.dp))
        }
        errors.forEach { RefusalLine(it) }
    }
}

/** A switch with its name and plain line, the whole row one tap target. */
@Composable
private fun SwitchRow(word: String, plain: String, on: Boolean, onChange: (Boolean) -> Unit) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
            CodenameLabel(NeonType.caps(word), plain, NeonYellow)
        }
        Switch(
            checked = on,
            onCheckedChange = onChange,
            modifier = Modifier.semantics { contentDescription = word },
            colors = deckSwitchColors(),
        )
    }
}

/** A number field in the step sheet. */
@Composable
private fun NumberField(label: String, value: String, error: String?, enabled: Boolean = true, onChange: (String) -> Unit) {
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        label = { Text(label) },
        singleLine = true,
        enabled = enabled,
        isError = error != null,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Decimal),
        modifier = Modifier.fillMaxWidth(),
    )
    error?.let { RefusalLine(it) }
}

/** One program step in the bottom sheet: its kind, minutes, speed, tilt, heart zone and pulse target. */
@OptIn(ExperimentalLayoutApi::class)
@Composable
internal fun StepSheet(
    n: Int,
    step: StepDraft,
    canRunOpen: Boolean,
    canRemove: Boolean,
    limits: EditorLimits,
    errors: StepErrors,
    onChange: (StepDraft) -> Unit,
    onRemove: () -> Unit,
    onDone: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 16.dp)
            .navigationBarsPadding()
            .padding(bottom = 16.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(text = "PROGRAM STEP $n", style = NeonType.codename, color = NeonYellow)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            (listOf<StepKind?>(null) + StepKind.entries).forEach { kind ->
                ChoiceButton(
                    word = kind?.code ?: "NONE",
                    plain = kindPlain(kind),
                    selected = step.kind == kind,
                    accent = NeonYellow,
                    onClick = { onChange(ProgramDrafts.withKind(step, kind, limits)) },
                )
            }
        }
        PlainText("A kind names a program step on Live and in the notification.")
        if (canRunOpen) {
            SwitchRow("Until ended", "run until END", step.open) { onChange(step.copy(open = it)) }
        }
        NumberField("Minutes", if (step.open) "" else step.minutes, errors.minutes, enabled = !step.open) { onChange(step.copy(minutes = it)) }
        NumberField("Speed km/h", step.speed, errors.speed) { onChange(step.copy(speed = it)) }
        if (ProgramDrafts.aboveStrideFit(step.speed, limits.strideFitKmh)) {
            ProgramDrafts.strideFitLine(listOf(n), limits.strideFitKmh)?.let { Text(text = wholeUnits(it), style = NeonType.body, color = NeonYellow) }
        }
        NumberField("Tilt %", step.incline, errors.incline) { onChange(step.copy(incline = it)) }
        SwitchRow("Heart zone", "trim to hold a pulse", step.zone) { onChange(step.copy(zone = it)) }
        if (step.zone) {
            NumberField("Low, % of max", step.zoneLow, null) { onChange(step.copy(zoneLow = it)) }
            NumberField("High, % of max", step.zoneHigh, errors.zone) { onChange(step.copy(zoneHigh = it)) }
            ProgramDrafts.zoneLine(step, limits.maxHeartRateBpm)?.let { Text(text = wholeParts(it), style = NeonType.plain) }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(ZoneTrim.SPEED to "trim speed", ZoneTrim.INCLINE to "trim incline", ZoneTrim.BOTH to "trim both").forEach { (trim, plain) ->
                    ChoiceButton(trim.name, plain, step.zoneTrim == trim, NeonYellow, onClick = { onChange(step.copy(zoneTrim = trim)) })
                }
            }
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf(ZoneReach.NEAR to "stay near step", ZoneReach.FULL to "use full range").forEach { (reach, plain) ->
                    ChoiceButton(reach.name, plain, step.zoneReach == reach, NeonYellow, onClick = { onChange(step.copy(zoneReach = reach)) })
                }
            }
            PlainText("NEAR stays within 1 km/h and 2 % of the step. FULL uses every incline and any walking speed up to 7 km/h, or STRIDE_FIT if that is lower.")
            PlainText("A zone waits for the pulse to settle and never starts the belt.")
            PlainText("Zones are a share of the ${limits.maxHeartRateBpm} bpm MAX_HR, set under System.")
        }
        if (step.kind == StepKind.COOL_DOWN) {
            SwitchRow("Pulse target", "walk on until the pulse is down", step.pulse) {
                onChange(step.copy(pulse = it, pulseTarget = step.pulseTarget.ifEmpty { ProgramDrafts.number(limits.pulseDefaultPct) }))
            }
            if (step.pulse) {
                NumberField("Down to, % of max", step.pulseTarget, errors.pulse) { onChange(step.copy(pulseTarget = it)) }
                ProgramDrafts.pulseLine(step, limits.maxHeartRateBpm)?.let { Text(text = wholeParts(it), style = NeonType.plain) }
                PlainText("With a pulse target, a cool-down step walks on until heart rate holds at the target for 30 s.")
                PlainText("With no heart rate reading, the cool-down step ends on its minutes.")
            }
        }
        ButtonRow(listOf(2f, 1f)) {
            NeonButton("DONE", "keep step", NeonYellow, enabled = true, onClick = onDone)
            NeonButton("REMOVE", "remove step", NeonMagenta, enabled = canRemove, onClick = onRemove)
        }
    }
}

@Preview(name = "Programs, one running", heightDp = 1200)
@Composable
private fun ProgramsPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            ProgramsScreen(SampleSnapshots.programRunning, SampleSnapshots.programs, null, { _, _ -> })
        }
    }
}

@Preview(name = "Program editor, Interval walk", heightDp = 1400)
@Composable
private fun ProgramEditorPreview() {
    NeonStriderTheme {
        Surface(color = MaterialTheme.colorScheme.background) {
            ProgramEditor(
                opened = ProgramDrafts.of(SampleSnapshots.plans.first { it.name == "VO2 max" }),
                limits = EditorLimits.DEFAULT.copy(strideFitKmh = 5.5f),
                onSave = { SaveResult.Saved(it.id) },
                onDelete = { null },
                onDone = {},
            )
        }
    }
}
