package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.EditorLimits
import com.freshbreweddesign.neonstrider.deck.HeartZone
import com.freshbreweddesign.neonstrider.deck.PlanStep
import com.freshbreweddesign.neonstrider.deck.ProgramPlan
import com.freshbreweddesign.neonstrider.deck.StepKind
import com.freshbreweddesign.neonstrider.deck.ZoneReach
import com.freshbreweddesign.neonstrider.deck.ZoneTrim
import kotlin.math.roundToInt

/**
 * One step in the editor. Numbers stay as typed text until SAVE, as in the
 * desktop's `programs/draft.ts`; the engine checks everything again.
 */
data class StepDraft(
    val minutes: String = "10",
    /** Runs until ended: only the last step of a program that doesn't repeat. */
    val open: Boolean = false,
    val speed: String = "3.0",
    val incline: String = "0",
    val zone: Boolean = false,
    /** The zone's bounds, % of max. */
    val zoneLow: String = ZONE_LOW,
    val zoneHigh: String = ZONE_HIGH,
    val zoneTrim: ZoneTrim = ZoneTrim.BOTH,
    val zoneReach: ZoneReach = ZoneReach.NEAR,
    val kind: StepKind? = null,
    /** A COOL_DOWN step walks on after its minutes until the pulse is down. */
    val pulse: Boolean = false,
    /** The pulse target, % of max. */
    val pulseTarget: String = "",
) {
    companion object {
        /** A zone switched on starts at 60 to 70 % of max, a steady aerobic walk (the desktop's). */
        const val ZONE_LOW = "60"
        const val ZONE_HIGH = "70"
    }
}

/** A program in the editor. */
data class ProgramDraft(
    val id: Int,
    val name: String,
    val steps: List<StepDraft>,
    val repeat: Boolean = false,
    val repeatMinutes: String = "30",
)

/** What can be wrong with one step, a line each. */
data class StepErrors(
    val minutes: String? = null,
    val speed: String? = null,
    val incline: String? = null,
    val zone: String? = null,
    val pulse: String? = null,
) {
    val lines: List<String> get() = listOfNotNull(minutes, speed, incline, zone, pulse)
    val any: Boolean get() = lines.isNotEmpty()
}

data class DraftErrors(val name: String? = null, val steps: List<StepErrors> = emptyList(), val repeat: String? = null)

/**
 * The phone's program editor, pure so its rules run on the JVM: the desktop
 * editor's rules (`programs/draft.ts`) in the same words.
 */
object ProgramDrafts {
    /** NEW: one 10 minute step at 3.0 km/h, as the desktop's. */
    fun new(): ProgramDraft = ProgramDraft(id = 0, name = "", steps = listOf(StepDraft()))

    fun of(p: ProgramPlan): ProgramDraft = ProgramDraft(
        id = p.id,
        name = p.name,
        steps = p.steps.map { s ->
            StepDraft(
                minutes = s.minutes?.let(::number) ?: "10",
                open = s.minutes == null,
                speed = String.format(java.util.Locale.ROOT, "%.1f", s.speedKmh),
                incline = number(s.inclinePct),
                zone = s.zone != null,
                zoneLow = s.zone?.let { number(it.lowPct) } ?: StepDraft.ZONE_LOW,
                zoneHigh = s.zone?.let { number(it.highPct) } ?: StepDraft.ZONE_HIGH,
                zoneTrim = s.zone?.let { it.trim ?: ZoneTrim.SPEED } ?: ZoneTrim.BOTH,
                zoneReach = s.zone?.reach ?: ZoneReach.NEAR,
                kind = s.kind,
                pulse = s.pulseEndPct != null,
                pulseTarget = s.pulseEndPct?.let(::number) ?: "",
            )
        },
        repeat = p.repeatEveryMinutes != null,
        repeatMinutes = p.repeatEveryMinutes?.let(::number) ?: "30",
    )

    /** "5" for 5.0, "2.5" for 2.5: what the user would type. */
    fun number(v: Float): String =
        if (v == v.roundToInt().toFloat()) v.roundToInt().toString() else v.toBigDecimal().stripTrailingZeros().toPlainString()

    private fun parse(text: String): Float? = text.trim().takeIf { it.isNotEmpty() }?.toFloatOrNull()?.takeIf { it.isFinite() }

    /** The program to save, or the first reason it can't be read yet. */
    fun toPlan(d: ProgramDraft): Result<ProgramPlan> {
        val steps = d.steps.mapIndexed { i, s ->
            val n = i + 1
            val speed = parse(s.speed) ?: return Result.failure(IllegalArgumentException("Step $n has an empty or non-numeric value."))
            val incline = parse(s.incline) ?: return Result.failure(IllegalArgumentException("Step $n has an empty or non-numeric value."))
            val minutes = if (s.open) null else parse(s.minutes) ?: return Result.failure(IllegalArgumentException("Step $n has an empty or non-numeric value."))
            val zone = if (s.zone) {
                val low = parse(s.zoneLow)
                val high = parse(s.zoneHigh)
                if (low == null || high == null) return Result.failure(IllegalArgumentException("Step $n needs both heart zone bounds."))
                // Speed and near are the defaults: left out, as the engine stores them.
                HeartZone(low, high, s.zoneTrim.takeIf { it != ZoneTrim.SPEED }, s.zoneReach.takeIf { it != ZoneReach.NEAR })
            } else {
                null
            }
            // Only a COOL_DOWN step keeps a pulse end: a step switched to another kind drops it.
            val pulse = if (s.pulse && s.kind == StepKind.COOL_DOWN) {
                parse(s.pulseTarget) ?: return Result.failure(IllegalArgumentException("Step $n needs a pulse target."))
            } else {
                null
            }
            PlanStep(minutes, speed, incline, zone, s.kind, pulse)
        }
        val every = if (d.repeat) parse(d.repeatMinutes) ?: return Result.failure(IllegalArgumentException("Enter how often the program repeats.")) else null
        return Result.success(ProgramPlan(id = d.id, name = d.name.trim(), steps = steps, repeatEveryMinutes = every))
    }

    /** The draft would save something other than what the editor opened with. */
    fun changed(opened: ProgramDraft, d: ProgramDraft): Boolean {
        val a = toPlan(opened).getOrNull()
        val b = toPlan(d).getOrNull()
        return if (a == null || b == null) opened != d else a != b
    }

    /** A speed limit as text: to 0.1 km/h, or 0.01 when a calibrated limit needs it. */
    private fun kmh(v: Float): String {
        val tenths = v * 10
        return if (kotlin.math.abs(tenths - tenths.roundToInt()) < 1e-4f) {
            String.format(java.util.Locale.ROOT, "%.1f", v)
        } else {
            String.format(java.util.Locale.ROOT, "%.2f", v)
        }
    }

    /**
     * What the editor can tell is wrong before the engine sees the program,
     * field by field. An empty field only counts once [showEmpty] is set
     * (after a SAVE), so clearing a field to retype it shows nothing.
     */
    fun errors(d: ProgramDraft, limits: EditorLimits, showEmpty: Boolean): DraftErrors {
        fun needs(text: String, line: String): String? = when {
            text.trim().isEmpty() -> if (showEmpty) line else null
            parse(text) == null -> line
            else -> null
        }
        val steps = d.steps.map { s ->
            val minutes = if (s.open) {
                null
            } else {
                parse(s.minutes)?.let { if (it < 0) "Minutes can't be below 0." else null } ?: needs(s.minutes, "Minutes need a number.")
            }
            val speed = parse(s.speed)?.let { v ->
                // The engine's rule: 0, or from the floor (to the 0.01 km/h it is shown to) to the top.
                val outside = v != 0f && (v < 0 || v < limits.minSpeedKmh - 0.005f || v > limits.maxSpeedKmh)
                if (outside) "Speed must be 0 or ${kmh(limits.minSpeedKmh)} to ${kmh(limits.maxSpeedKmh)} km/h." else null
            } ?: needs(s.speed, "Speed needs a number.")
            val incline = parse(s.incline)?.let { if (it < 0) "Incline can't be below 0 %." else null } ?: needs(s.incline, "Incline needs a number.")
            val zone = if (!s.zone) {
                null
            } else {
                val low = parse(s.zoneLow)
                val high = parse(s.zoneHigh)
                when {
                    low != null && high != null -> if (low >= high) "Heart zone low must be less than high." else null
                    s.zoneLow.isBlank() || s.zoneHigh.isBlank() -> if (showEmpty) "Heart zone needs both bounds." else null
                    else -> "Heart zone needs both bounds."
                }
            }
            val pulse = if (!(s.pulse && s.kind == StepKind.COOL_DOWN)) {
                null
            } else {
                parse(s.pulseTarget)?.let { t ->
                    if (t < limits.pulseMinPct - 0.05f || t > limits.pulseMaxPct + 0.05f) {
                        "Pulse target must be ${number(limits.pulseMinPct)} to ${number(limits.pulseMaxPct)} % of max."
                    } else {
                        null
                    }
                } ?: needs(s.pulseTarget, "Pulse target needs a number.")
            }
            StepErrors(minutes, speed, incline, zone, pulse)
        }
        val repeat = if (!d.repeat) {
            null
        } else {
            parse(d.repeatMinutes)?.let { if (it < 0) "Repeat minutes can't be below 0." else null }
                ?: needs(d.repeatMinutes, "Repeat needs a number of minutes.")
        }
        val name = if (showEmpty && d.name.isBlank()) "Enter a name." else null
        return DraftErrors(name, steps, repeat)
    }

    /** Where the draft has errors, for SAVE's line ("step 2", "the name and steps 1 and 3"), or null. */
    fun errorPlaces(e: DraftErrors): String? {
        val steps = e.steps.mapIndexedNotNull { i, s -> if (s.any) (i + 1).toString() else null }
        val parts = buildList {
            if (e.name != null) add("the name")
            if (steps.isNotEmpty()) add("${if (steps.size == 1) "step" else "steps"} ${list(steps)}")
            if (e.repeat != null) add("the repeat minutes")
        }
        return if (parts.isEmpty()) null else list(parts)
    }

    private fun list(items: List<String>): String =
        if (items.size < 2) items.joinToString("") else "${items.dropLast(1).joinToString(", ")} and ${items.last()}"

    /**
     * STRIDE_FIT's flag on a step: its typed speed is above the fastest
     * speed the stride still fits the deck, compared in tenths. Only a flag.
     */
    fun aboveStrideFit(speedText: String, fitKmh: Float?): Boolean {
        val fit = fitKmh ?: return false
        val v = parse(speedText) ?: return false
        return (v * 10).roundToInt() > (fit * 10).roundToInt()
    }

    /** The editor's one STRIDE_FIT line under the steps, naming the flagged steps (1-based). */
    fun strideFitLine(steps: List<Int>, fitKmh: Float?): String? {
        if (fitKmh == null || steps.isEmpty()) return null
        val fit = "STRIDE_FIT ${String.format(java.util.Locale.ROOT, "%.1f", fitKmh)} km/h"
        if (steps.size == 1) return "Program step ${steps[0]} is faster than $fit. It runs at STRIDE_FIT with more incline."
        return "Program steps ${steps.dropLast(1).joinToString(", ")} and ${steps.last()} are faster than $fit. They run at STRIDE_FIT with more incline."
    }

    /** The 1-based steps above STRIDE_FIT. */
    fun aboveFitSteps(d: ProgramDraft, fitKmh: Float?): List<Int> =
        d.steps.mapIndexedNotNull { i, s -> if (aboveStrideFit(s.speed, fitKmh)) i + 1 else null }

    /**
     * A step set to [kind]. One set to COOL_DOWN that can end on heart rate
     * (minutes, a walking speed, no zone: the engine's rules) gets the pulse
     * target on at the default, as on the desktop; any other change only sets
     * the kind.
     */
    fun withKind(s: StepDraft, kind: StepKind?, limits: EditorLimits): StepDraft {
        if (kind != StepKind.COOL_DOWN || s.kind == StepKind.COOL_DOWN) return s.copy(kind = kind)
        val speed = parse(s.speed)
        val qualifies = !s.open && !s.zone && speed != null && speed > 0
        if (!qualifies) return s.copy(kind = kind)
        return s.copy(kind = kind, pulse = true, pulseTarget = number(limits.pulseDefaultPct))
    }

    /** ADD: a copy of the last step after it; the old last step can't stay open-ended. */
    fun addStep(d: ProgramDraft): ProgramDraft {
        val steps = d.steps.map { it.copy(open = false) }
        return d.copy(steps = steps + steps.last())
    }

    /** REMOVE: a program keeps at least one step. */
    fun removeStep(d: ProgramDraft, index: Int): ProgramDraft =
        if (d.steps.size <= 1 || index !in d.steps.indices) d else d.copy(steps = d.steps.filterIndexed { i, _ -> i != index })

    /** Repeat on: no step runs until ended. */
    fun withRepeat(d: ProgramDraft, on: Boolean): ProgramDraft =
        d.copy(repeat = on, steps = if (on) d.steps.map { it.copy(open = false) } else d.steps)

    /** A step's row: its minutes, speed and tilt ("5 min · 3.0 km/h · 5 %"). */
    fun stepLine(s: StepDraft): String {
        val time = if (s.open) "until ended" else "${s.minutes.trim().ifEmpty { "-" }} min"
        return "$time · ${s.speed.trim().ifEmpty { "-" }} km/h · ${s.incline.trim().ifEmpty { "-" }} %"
    }

    /** A zone in both units ("60 to 70 % of max · 114 to 133 bpm"), or null while a bound isn't a number. */
    fun zoneLine(s: StepDraft, maxBpm: Int): String? {
        val low = parse(s.zoneLow) ?: return null
        val high = parse(s.zoneHigh) ?: return null
        return "${number(low)} to ${number(high)} % of max · ${bpm(low, maxBpm)} to ${bpm(high, maxBpm)} bpm"
    }

    /** A cool-down's pulse target in both units ("down to 60 % of max · 114 bpm"), or null. */
    fun pulseLine(s: StepDraft, maxBpm: Int): String? {
        if (!s.pulse || s.kind != StepKind.COOL_DOWN) return null
        val t = parse(s.pulseTarget) ?: return null
        return "down to ${number(t)} % of max · ${bpm(t, maxBpm)} bpm"
    }

    private fun bpm(pct: Float, maxBpm: Int): Int = (pct / 100f * maxBpm).roundToInt()

    /** The engine's save refusal for one step ("Step 2: speed must be ..."), as its step and a sentence. */
    fun engineStepError(message: String): Pair<Int, String>? {
        val m = Regex("""^Step (\d+): (.+?)\.?$""").find(message.trim()) ?: return null
        val text = m.groupValues[2]
        return m.groupValues[1].toInt() to "${text.replaceFirstChar { it.uppercase() }}."
    }
}

/**
 * An open draft as values a saved instance state holds (strings, numbers,
 * booleans and lists of them), so the editor and its unsaved changes outlive
 * a rotation or a process the system recreates (#609). Pure, for the JVM tests.
 */
object DraftSaving {
    fun save(d: ProgramDraft): ArrayList<Any?> = arrayListOf(
        d.id,
        d.name,
        d.repeat,
        d.repeatMinutes,
        ArrayList(d.steps.map(::saveStep)),
    )

    /** The draft [save] made; null for anything else, so a stale or foreign value opens nothing. */
    fun restore(saved: Any?): ProgramDraft? = runCatching {
        val v = saved as List<*>
        ProgramDraft(
            id = v[0] as Int,
            name = v[1] as String,
            repeat = v[2] as Boolean,
            repeatMinutes = v[3] as String,
            steps = (v[4] as List<*>).map { restoreStep(it as List<*>) },
        )
    }.getOrNull()

    private fun saveStep(s: StepDraft): ArrayList<Any?> = arrayListOf(
        s.minutes,
        s.open,
        s.speed,
        s.incline,
        s.zone,
        s.zoneLow,
        s.zoneHigh,
        s.zoneTrim.name,
        s.kind?.name,
        s.pulse,
        s.pulseTarget,
        s.zoneReach.name,
    )

    private fun restoreStep(v: List<*>): StepDraft = StepDraft(
        minutes = v[0] as String,
        open = v[1] as Boolean,
        speed = v[2] as String,
        incline = v[3] as String,
        zone = v[4] as Boolean,
        zoneLow = v[5] as String,
        zoneHigh = v[6] as String,
        zoneTrim = ZoneTrim.valueOf(v[7] as String),
        kind = (v[8] as String?)?.let { StepKind.valueOf(it) },
        pulse = v[9] as Boolean,
        pulseTarget = v[10] as String,
        zoneReach = ZoneReach.valueOf(v[11] as String),
    )
}
