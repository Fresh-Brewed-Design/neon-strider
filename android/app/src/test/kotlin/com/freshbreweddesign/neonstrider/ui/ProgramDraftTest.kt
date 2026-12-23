package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.EditorLimits
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.deck.StepKind
import com.freshbreweddesign.neonstrider.deck.ZoneReach
import com.freshbreweddesign.neonstrider.deck.ZoneTrim
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ProgramDraftTest {
    private val limits = EditorLimits.DEFAULT.copy(minSpeedKmh = 0.6f, maxSpeedKmh = 6.0f)

    @Test
    fun anOpenDraftSurvivesARotation() {
        for (plan in SampleSnapshots.plans) {
            val draft = ProgramDrafts.of(plan)
            assertEquals(draft, DraftSaving.restore(DraftSaving.save(draft)))
        }
        // Half-typed edits, every field off its default (#609).
        val typed = ProgramDraft(
            id = 0,
            name = "Half typed",
            repeat = true,
            repeatMinutes = "4",
            steps = listOf(
                StepDraft(minutes = "", speed = "3.", incline = "1", kind = StepKind.WARM_UP),
                StepDraft(
                    open = true,
                    zone = true,
                    zoneLow = "65",
                    zoneHigh = "8",
                    zoneTrim = ZoneTrim.BOTH,
                    zoneReach = ZoneReach.FULL,
                    kind = StepKind.COOL_DOWN,
                    pulse = true,
                    pulseTarget = "60",
                ),
            ),
        )
        assertEquals(typed, DraftSaving.restore(DraftSaving.save(typed)))
    }

    @Test
    fun aValueThatIsNoDraftOpensNothing() {
        assertNull(DraftSaving.restore("draft"))
        assertNull(DraftSaving.restore(arrayListOf(1, "x")))
        assertNull(DraftSaving.restore(null))
    }

    @Test
    fun everySeededProgramComesBackAsSaved() {
        for (plan in SampleSnapshots.plans) {
            val draft = ProgramDrafts.of(plan)
            // The note is the engine's: a save sends none and the engine keeps its own.
            assertEquals(plan.copy(note = null), ProgramDrafts.toPlan(draft).getOrThrow())
            assertFalse(ProgramDrafts.changed(draft, draft))
        }
    }

    @Test
    fun threeAndThreePointZeroAreNoChange() {
        val opened = ProgramDrafts.of(SampleSnapshots.plans[2])
        val typed = opened.copy(steps = opened.steps.map { it.copy(speed = "5") })
        assertFalse(ProgramDrafts.changed(opened, typed))
        assertTrue(ProgramDrafts.changed(opened, typed.copy(name = "Brisker")))
    }

    @Test
    fun errorsShowAtTheirFieldsAndEmptyOnlyAfterSave() {
        val d = ProgramDrafts.new().copy(steps = listOf(StepDraft(minutes = "", speed = "9", incline = "x")))
        val typing = ProgramDrafts.errors(d, limits, showEmpty = false)
        assertNull(typing.name)
        assertNull(typing.steps[0].minutes)
        assertEquals("Speed must be 0 or 0.6 to 6.0 km/h.", typing.steps[0].speed)
        assertEquals("Incline needs a number.", typing.steps[0].incline)
        val saved = ProgramDrafts.errors(d, limits, showEmpty = true)
        assertEquals("Enter a name.", saved.name)
        assertEquals("Minutes need a number.", saved.steps[0].minutes)
        assertEquals("the name and step 1", ProgramDrafts.errorPlaces(saved))
    }

    @Test
    fun aZoneNeedsLowUnderHigh() {
        val step = StepDraft(zone = true, zoneLow = "80", zoneHigh = "70")
        val e = ProgramDrafts.errors(ProgramDrafts.new().copy(name = "Z", steps = listOf(step)), limits, true)
        assertEquals("Heart zone low must be less than high.", e.steps[0].zone)
        val plan = ProgramDrafts.toPlan(ProgramDrafts.new().copy(steps = listOf(step))).getOrThrow()
        assertEquals("a new zone trims both", ZoneTrim.BOTH, plan.steps[0].zone?.trim)
        val speed = ProgramDrafts.toPlan(ProgramDrafts.new().copy(steps = listOf(step.copy(zoneTrim = ZoneTrim.SPEED)))).getOrThrow()
        assertNull("speed is stored as none", speed.steps[0].zone?.trim)
        assertNull("near is stored as none", speed.steps[0].zone?.reach)
        val full = ProgramDrafts.toPlan(ProgramDrafts.new().copy(steps = listOf(step.copy(zoneReach = ZoneReach.FULL)))).getOrThrow()
        assertEquals(ZoneReach.FULL, full.steps[0].zone?.reach)
    }

    @Test
    fun strideFitFlagsStepsInTenthsAndSaysSoOnce() {
        val d = ProgramDrafts.new().copy(steps = listOf(StepDraft(speed = "4.5"), StepDraft(speed = "4.54"), StepDraft(speed = "5.0"), StepDraft(speed = "6")))
        val above = ProgramDrafts.aboveFitSteps(d, 4.5f)
        assertEquals(listOf(3, 4), above)
        assertEquals("Program steps 3 and 4 are faster than STRIDE_FIT 4.5 km/h. They run at STRIDE_FIT with more incline.", ProgramDrafts.strideFitLine(above, 4.5f))
        assertEquals("Program step 3 is faster than STRIDE_FIT 4.5 km/h. It runs at STRIDE_FIT with more incline.", ProgramDrafts.strideFitLine(listOf(3), 4.5f))
        assertNull(ProgramDrafts.strideFitLine(above, null))
    }

    @Test
    fun aStepTurnedCoolDownGetsThePulseTarget() {
        val s = ProgramDrafts.withKind(StepDraft(speed = "3.0"), StepKind.COOL_DOWN, limits)
        assertTrue(s.pulse)
        assertEquals("60", s.pulseTarget)
        val zoned = ProgramDrafts.withKind(StepDraft(zone = true), StepKind.COOL_DOWN, limits)
        assertFalse("a zone step ends on its zone", zoned.pulse)
        // Only a COOL_DOWN keeps it.
        val walk = ProgramDrafts.withKind(s, StepKind.WALK, limits)
        assertNull(ProgramDrafts.toPlan(ProgramDrafts.new().copy(steps = listOf(walk))).getOrThrow().steps[0].pulseEndPct)
    }

    @Test
    fun aNewStepFollowsATimedOneAndRepeatEndsOpenSteps() {
        val open = ProgramDrafts.new().copy(steps = listOf(StepDraft(open = true)))
        val added = ProgramDrafts.addStep(open)
        assertEquals(listOf(false, false), added.steps.map { it.open })
        assertFalse(ProgramDrafts.withRepeat(open, true).steps.single().open)
        assertEquals(1, ProgramDrafts.removeStep(open, 0).steps.size)
    }

    @Test
    fun theEnginesStepRefusalGoesUnderItsStep() {
        assertEquals(2 to "Speed must be 0 or 0.6 to 6.0 km/h.", ProgramDrafts.engineStepError("Step 2: speed must be 0 or 0.6 to 6.0 km/h"))
        assertNull(ProgramDrafts.engineStepError("Program not found"))
    }

    @Test
    fun aStepsRowReadsItsNumbersAndZone() {
        val s = StepDraft(minutes = "4", speed = "6.0", incline = "10", zone = true, zoneLow = "85", zoneHigh = "95")
        assertEquals("4 min · 6.0 km/h · 10 %", ProgramDrafts.stepLine(s))
        assertEquals("85 to 95 % of max · 162 to 181 bpm", ProgramDrafts.zoneLine(s, 190))
        assertEquals("until ended · 6.0 km/h · 10 %", ProgramDrafts.stepLine(s.copy(open = true)))
    }
}
