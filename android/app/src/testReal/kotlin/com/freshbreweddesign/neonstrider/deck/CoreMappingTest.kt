package com.freshbreweddesign.neonstrider.deck

import com.freshbreweddesign.neonstrider.core.CalButton as CoreCalButton
import com.freshbreweddesign.neonstrider.core.CalGuideCard
import com.freshbreweddesign.neonstrider.core.CalPointRow
import com.freshbreweddesign.neonstrider.core.CalReading as CoreCalReading
import com.freshbreweddesign.neonstrider.core.CalRunCard
import com.freshbreweddesign.neonstrider.core.CalibrationPress
import com.freshbreweddesign.neonstrider.core.CalibrationView
import com.freshbreweddesign.neonstrider.core.ChipMark as CoreChipMark
import com.freshbreweddesign.neonstrider.core.CoreSnapshot
import com.freshbreweddesign.neonstrider.core.GuideChip as CoreGuideChip
import com.freshbreweddesign.neonstrider.core.DeckCommand
import com.freshbreweddesign.neonstrider.core.DeckProfileView
import com.freshbreweddesign.neonstrider.core.TrafficSnapshot
import com.freshbreweddesign.neonstrider.core.DeckStatus
import com.freshbreweddesign.neonstrider.core.DeckView
import com.freshbreweddesign.neonstrider.core.HeartLinkView
import com.freshbreweddesign.neonstrider.core.HeartRateSensor
import com.freshbreweddesign.neonstrider.core.HeartStatus
import com.freshbreweddesign.neonstrider.core.LinkView
import com.freshbreweddesign.neonstrider.core.PhoneLinkView
import com.freshbreweddesign.neonstrider.core.RadioState
import com.freshbreweddesign.neonstrider.core.FoundDeck as CoreFoundDeck
import com.freshbreweddesign.neonstrider.core.PhoneLinkPhase as CorePhase
import com.freshbreweddesign.neonstrider.core.ProgramView
import com.freshbreweddesign.neonstrider.core.SessionView
import org.junit.Assert.assertEquals
import org.junit.Test

/**
 * The mapping between neon-core's generated types and the app's. Pure Kotlin:
 * the generated records load no native library, so these run on the JVM.
 */
class CoreMappingTest {
    private val core = CoreSnapshot(
        link = LinkView(
            connected = true,
            awaitingFirstFrame = false,
            phone = PhoneLinkView(
                labsOn = true,
                phase = CorePhase.LINKED,
                word = "LINKED",
                plain = null,
                problem = emptyList(),
                remembered = CoreFoundDeck("C0:FF:EE:00:11:22", "FS-ARES", -58),
                found = listOf(CoreFoundDeck("C0:FF:EE:00:11:22", "FS-ARES", -58)),
                activeId = "C0:FF:EE:00:11:22",
                busy = false,
                keepAlive = true,
            ),
        ),
        deck = DeckView(
            status = DeckStatus.RUNNING,
            speedKmh = 5.0f,
            inclineLevel = 3u,
            inclinePct = 3.5f,
            holdAutoStart = false,
            startRefusal = null,
            keepAwake = true,
            keepScreenOn = true,
        ),
        session = SessionView(
            active = true,
            durationS = 1421,
            distanceM = 1384.0,
            steps = 2412.0,
            climbM = 18.4,
            calories = 96.0,
            cadenceSpm = 102u,
            savedWalks = 2u,
        ),
        program = ProgramView(
            id = 5u,
            name = "Brisk",
            stepIndex = 1u,
            stepCount = 3u,
            secondsRemaining = 192u,
            paused = false,
            waiting = false,
            resting = false,
            speedKmh = 5.0f,
            inclinePct = 0f,
            kindLabel = "WALK",
            cycle = 1u,
            repeats = false,
            programSecondsRemaining = 1392u,
            heart = null,
            passLabel = null,
        ),
        heartRate = HeartLinkView(
            labsOn = true,
            status = HeartStatus.CONNECTED,
            word = "LINKED",
            message = listOf("Reading heart rate from the sensor."),
            sensor = HeartRateSensor("D1:5E:A5:E0:00:01", "Forerunner 265"),
            found = listOf(
                HeartRateSensor("D1:5E:A5:E0:00:01", "Forerunner 265"),
                HeartRateSensor("D1:5E:A5:E0:00:02", "Heart rate sensor"),
            ),
            problem = emptyList(),
            busy = false,
            scanning = false,
            bpm = 121u,
            maxBpm = 185u,
        ),
        programMessage = "REST COMPLETE // PRESS GO",
        programsVersion = 3u,
        zoneTilt = true,
        calibration = CalibrationView(
            treadmill = true,
            linked = true,
            beltCm = 300f,
            minBeltCm = 50f,
            maxBeltCm = 1000f,
            slowKmh = 0.6f,
            maxKmh = 6f,
            lines = listOf("GROUND_TRUTH times your belt to make distance true."),
            guideOffered = false,
            points = listOf(
                CalPointRow(3f, listOf(CoreCalReading("SPEED", "3.0 km/h")), emptyList(), "ADD RUN"),
            ),
            learnedNote = null,
            freshLines = emptyList(),
            freshButtons = emptyList(),
            guide = CalGuideCard(
                title = "WALK 0.6 TO 5.0 km/h",
                chips = listOf(CoreGuideChip("0.6", CoreChipMark.SAVED), CoreGuideChip("5.0", CoreChipMark.NEXT)),
                note = null,
                checks = emptyList(),
                summary = emptyList(),
                hint = null,
                buttons = listOf(CoreCalButton(CalibrationPress.GuideEnd, "END WALK", "end the walk", false)),
            ),
            run = CalRunCard(
                word = "TAPPING",
                readings = emptyList(),
                progress = 0.5f,
                lines = emptyList(),
                note = null,
                buttons = listOf(CoreCalButton(CalibrationPress.RunClose, "NEXT", "skip this speed", false)),
                steps = null,
                stepsOffer = null,
            ),
            listening = true,
        ),
        deckProfile = DeckProfileView(18u, 0.6f, 4.0f, listOf(1.5f), 6u, 12u.toUByte(), byteArrayOf(7), true),
        traffic = TrafficSnapshot(true, "/x/traffic/t.jsonl", "t.jsonl", 812u, 96_400uL, 64u, null, 150u, listOf(150u, 100u)),
    )

    @Test
    fun theSnapshotCarriesOver() {
        val app = core.toApp()
        assertEquals(true, app.link.connected)
        assertEquals(false, app.link.awaitingFirstFrame)
        assertEquals(SampleSnapshots.Links.linked.copy(found = SampleSnapshots.foundDecks.take(1), keepAlive = true), app.link.phone)
        assertEquals(BeltStatus.RUNNING, app.belt.status)
        assertEquals(3, app.belt.inclineLevel)
        assertEquals(1421L, app.walk.durationS)
        assertEquals(2, app.walk.savedWalks)
        assertEquals(18.4, app.walk.climbM, 0.0)
        assertEquals(96.0, app.walk.calories, 0.0)
        assertEquals(102, app.walk.cadenceSpm)
        assertEquals(true, app.belt.keepScreenOn)
        assertEquals(
            ProgramState(5, "Brisk", 1, 3, 192, false, false, false, 5.0f, 0f, kindLabel = "WALK", programSecondsRemaining = 1392),
            app.program,
        )
        assertEquals(121, app.heartBpm)
        assertEquals(SampleSnapshots.Hearts.reading(121), app.heart)
        assertEquals("REST COMPLETE // PRESS GO", app.programMessage)
        assertEquals(SampleDiagnostics.learned.deckProfile, app.diagnostics.deckProfile)
        assertEquals(TrafficUi(true, "t.jsonl", "/x/traffic/t.jsonl", 812, 96_400L, 64, null), app.diagnostics.traffic)
    }

    @Test
    fun everyStatusMaps() {
        assertEquals(
            BeltStatus.entries.toList(),
            listOf(DeckStatus.STOPPED, DeckStatus.STARTING, DeckStatus.RUNNING, DeckStatus.PAUSED, DeckStatus.STOPPING)
                .map { it.toApp() },
        )
    }

    @Test
    fun pressesMapToCommands() {
        assertEquals(DeckCommand.ToggleStart, DeckPress.ToggleStart.toCore())
        assertEquals(DeckCommand.NudgeSpeed(true), DeckPress.NudgeSpeed(up = true).toCore())
        assertEquals(DeckCommand.SetInclineLevel(255u), DeckPress.SetInclineLevel(900).toCore())
        assertEquals(DeckCommand.SetInclineLevel(0u), DeckPress.SetInclineLevel(-1).toCore())
        assertEquals(DeckCommand.ProgramRun(7u, 30u), DeckPress.ProgramRun(7, 30).toCore())
        assertEquals(DeckCommand.ProgramRun(7u, null), DeckPress.ProgramRun(7).toCore())
        assertEquals(DeckCommand.ProgramEnd, DeckPress.ProgramEnd.toCore())
    }

    @Test
    fun everyLinkPhaseAndRadioMaps() {
        assertEquals(PhoneLinkPhase.entries.toList(), CorePhase.entries.map { it.toApp() })
        assertEquals(RadioState.entries.toList(), Radio.entries.map { it.toCore() })
    }

    @Test
    fun everyHeartStatusMaps() {
        assertEquals(
            HeartPhase.entries.toList(),
            listOf(HeartStatus.OFF, HeartStatus.SEARCHING, HeartStatus.WAITING, HeartStatus.CONNECTED, HeartStatus.ERROR)
                .map { it.toApp() },
        )
    }

    @Test
    fun aProgramGoesToTheEngineAndComesBackTheSame() {
        for (plan in SampleSnapshots.plans) {
            assertEquals(plan, plan.toCore().toApp())
        }
        val zoned = PlanStep(4f, 6f, 10f, HeartZone(85f, 95f, ZoneTrim.BOTH), StepKind.INTERVAL)
        assertEquals(zoned, zoned.toCore().toApp())
        assertEquals(DeckCommand.ProgramPass, DeckPress.ProgramPass.toCore())
    }

    @Test
    fun theSnapshotCarriesTheProgramsVersionAndZoneTilt() {
        val app = core.toApp()
        assertEquals(3, app.programsVersion)
        assertEquals(true, app.zoneTilt)
        assertEquals("WALK", app.program?.kindLabel)
        assertEquals(1392, app.program?.programSecondsRemaining)
    }

    @Test
    fun groundTruthMapsWithItsPresses() {
        val cal = core.toApp().calibration
        assertEquals(300f, cal.beltCm)
        assertEquals(true, cal.listening)
        assertEquals("ADD RUN", cal.points.single().runLabel)
        assertEquals(ChipMark.NEXT, cal.guide?.chips?.get(1)?.mark)
        assertEquals(CalPress.GuideEnd, cal.guide?.buttons?.single()?.press)
        assertEquals(CalPress.RunClose, cal.run?.buttons?.single()?.press)
        val presses = listOf(
            CalPress.SetBelt(300f), CalPress.GuideStart(5f), CalPress.GuideRun, CalPress.GuideSkip,
            CalPress.GuideEnd, CalPress.RunAt(3f), CalPress.Tap, CalPress.TapAgain, CalPress.Undo,
            CalPress.RunClose, CalPress.StepsStart, CalPress.StepsSkip, CalPress.StepsUndo,
            CalPress.StartFresh, CalPress.Restore, CalPress.KeepNew,
        )
        presses.forEach { assertEquals(it, it.toCore().toApp()) }
    }
}
