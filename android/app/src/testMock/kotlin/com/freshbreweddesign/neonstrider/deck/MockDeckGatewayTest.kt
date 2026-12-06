package com.freshbreweddesign.neonstrider.deck

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class MockDeckGatewayTest {
    @Test
    fun startsOnAWalkInProgress() {
        val gateway = MockDeckGateway()
        assertEquals(EngineKind.MOCK, gateway.engine)
        assertEquals(SampleSnapshots.walking, gateway.snapshot.value)
        assertTrue(gateway.programs().isNotEmpty())
    }

    @Test
    fun theFactoryGivesTheMock() {
        assertTrue(createDeckGateway() is MockDeckGateway)
    }

    @Test
    fun toggleStartPausesThenResumes() {
        val gateway = MockDeckGateway()
        assertNull(gateway.press(DeckPress.ToggleStart))
        assertEquals(BeltStatus.PAUSED, gateway.snapshot.value.belt.status)
        assertNull(gateway.press(DeckPress.ToggleStart))
        assertEquals(BeltStatus.RUNNING, gateway.snapshot.value.belt.status)
    }

    @Test
    fun stopEndsTheWalk() {
        val gateway = MockDeckGateway(SampleSnapshots.programRunning)
        assertNull(gateway.press(DeckPress.Stop))
        val s = gateway.snapshot.value
        assertEquals(BeltStatus.STOPPED, s.belt.status)
        assertEquals(0f, s.belt.speedKmh)
        assertFalse(s.walk.active)
        assertNull(s.program)
    }

    @Test
    fun nudgesMoveSpeedAndIncline() {
        val gateway = MockDeckGateway()
        gateway.press(DeckPress.NudgeSpeed(up = true))
        assertEquals(3.6f, gateway.snapshot.value.belt.speedKmh, 1e-4f)
        gateway.press(DeckPress.NudgeIncline(up = false))
        assertEquals(1, gateway.snapshot.value.belt.inclineLevel)
        gateway.press(DeckPress.SetInclineLevel(99))
        assertEquals(12, gateway.snapshot.value.belt.inclineLevel)
    }

    @Test
    fun aBadSpeedIsRefusedInWordsAndChangesNothing() {
        val gateway = MockDeckGateway()
        assertNotNull(gateway.press(DeckPress.SetSpeed(Float.NaN)))
        assertNotNull(gateway.press(DeckPress.SetSpeed(40f)))
        assertEquals(SampleSnapshots.walking, gateway.snapshot.value)
    }

    @Test
    fun runningAProgramIsTheStartPress() {
        val gateway = MockDeckGateway(SampleSnapshots.idle)
        assertNull(gateway.press(DeckPress.ProgramRun(5)))
        val s = gateway.snapshot.value
        assertEquals("Brisk", s.program?.name)
        assertEquals(BeltStatus.RUNNING, s.belt.status)
        assertTrue(s.walk.active)
        assertNotNull(gateway.press(DeckPress.ProgramRun(999)))
    }

    @Test
    fun skipWalksTheStepsThenEnds() {
        val gateway = MockDeckGateway(SampleSnapshots.programRunning)
        assertNull(gateway.press(DeckPress.ProgramSkip))
        assertEquals(2, gateway.snapshot.value.program?.stepIndex)
        assertNull(gateway.press(DeckPress.ProgramSkip))
        assertNull(gateway.snapshot.value.program)
        assertNotNull(gateway.press(DeckPress.ProgramSkip))
    }

    @Test
    fun goResumesAWaitingProgram() {
        val gateway = MockDeckGateway(SampleSnapshots.programWaiting)
        assertNull(gateway.press(DeckPress.ProgramResume))
        val s = gateway.snapshot.value
        assertEquals(BeltStatus.RUNNING, s.belt.status)
        assertFalse(s.program!!.paused)
        assertFalse(s.program.waiting)
        assertNull(s.programMessage)
    }

    @Test
    fun offlineOnlyEndGoesThrough() {
        val withProgram = SampleSnapshots.offline.copy(program = SampleSnapshots.programRunning.program)
        val gateway = MockDeckGateway(withProgram)
        assertEquals("Treadmill offline.", gateway.press(DeckPress.ToggleStart))
        assertEquals(withProgram, gateway.snapshot.value)
        assertNull(gateway.press(DeckPress.ProgramEnd))
        assertNull(gateway.snapshot.value.program)
    }

    @Test
    fun theFakeLinkIsOffUntilItsLabsSwitch() {
        val gateway = MockDeckGateway()
        assertFalse(gateway.needsRadioPermissions)
        assertEquals(PhoneLink.OFF, gateway.snapshot.value.link.phone)
        assertEquals("Turn on HARDWARE_LINK in LABS first.", gateway.scan())
        assertNull(gateway.setPhoneLinkLab(true))
        assertEquals(PhoneLinkPhase.IDLE, gateway.snapshot.value.link.phone.phase)
    }

    @Test
    fun aFakeScanConnectAndForget() {
        val gateway = MockDeckGateway()
        gateway.setPhoneLinkLab(true)
        assertNull(gateway.scan())
        val found = gateway.snapshot.value.link.phone.found
        assertEquals(SampleSnapshots.foundDecks, found)
        assertNull(gateway.connect(found[0].id))
        var phone = gateway.snapshot.value.link.phone
        assertEquals(PhoneLinkPhase.LINKED, phone.phase)
        assertEquals("LINKED", phone.word)
        assertEquals(found[0], phone.remembered)
        assertNotNull(gateway.connect("not listed"))
        assertNull(gateway.forget())
        phone = gateway.snapshot.value.link.phone
        assertNull(phone.remembered)
        assertEquals(PhoneLinkPhase.IDLE, phone.phase)
    }

    @Test
    fun theFakeLinkShowsBluetoothOffAndTheSwitchOff() {
        val gateway = MockDeckGateway()
        gateway.setPhoneLinkLab(true)
        gateway.setRadio(Radio.BLUETOOTH_OFF)
        assertEquals("BT OFF", gateway.snapshot.value.link.phone.word)
        gateway.setPhoneLinkLab(false)
        assertEquals(PhoneLinkPhase.OFF, gateway.snapshot.value.link.phone.phase)
    }

    @Test
    fun aWalkCountsOnWhileTheBeltMovesAndDumpSavesIt() {
        val gateway = MockDeckGateway(SampleSnapshots.idle)
        assertNull(gateway.press(DeckPress.ToggleStart))
        gateway.advance(60)
        val walking = gateway.snapshot.value.walk
        assertTrue(walking.active)
        assertEquals(60L, walking.durationS)
        assertEquals(3.5 / 3.6 * 60, walking.distanceM, 1e-6)
        assertTrue(gateway.snapshot.value.belt.keepScreenOn)
        // STASIS: the clock holds and the screen may sleep.
        gateway.press(DeckPress.ToggleStart)
        gateway.advance(30)
        assertEquals(60L, gateway.snapshot.value.walk.durationS)
        assertFalse(gateway.snapshot.value.belt.keepScreenOn)
        assertNull(gateway.press(DeckPress.Stop))
        assertEquals(1, gateway.snapshot.value.walk.savedWalks)
        // The next ENGAGE is a new walk.
        gateway.press(DeckPress.ToggleStart)
        assertEquals(0L, gateway.snapshot.value.walk.durationS)
        assertEquals(1, gateway.snapshot.value.walk.savedWalks)
    }

    @Test
    fun lightsOnOffLetsTheScreenSleep() {
        val gateway = MockDeckGateway(SampleSnapshots.idle)
        gateway.press(DeckPress.ToggleStart)
        assertTrue(gateway.snapshot.value.belt.keepScreenOn)
        assertNull(gateway.setKeepAwake(false))
        assertFalse(gateway.snapshot.value.belt.keepAwake)
        assertFalse(gateway.snapshot.value.belt.keepScreenOn)
    }

    @Test
    fun heartLinkScansPicksAndReads() {
        val gateway = MockDeckGateway(SampleSnapshots.idle)
        assertEquals("Turn on HEART_LINK in LABS first.", gateway.heartScan())
        assertNull(gateway.setHeartLab(true))
        assertNull(gateway.heartScan())
        assertEquals(SampleSnapshots.foundSensors, gateway.snapshot.value.heart.found)
        assertNull(gateway.heartPick(SampleSnapshots.foundSensors[0].id))
        val heart = gateway.snapshot.value.heart
        assertEquals(HeartPhase.CONNECTED, heart.phase)
        assertNotNull(gateway.snapshot.value.heartBpm)
        assertNull(gateway.heartForget())
        assertNull(gateway.snapshot.value.heart.sensor)
        assertNull(gateway.snapshot.value.heartBpm)
    }

    @Test
    fun diagnosticsRecordAndForget() {
        val gateway = MockDeckGateway(SampleSnapshots.idle)
        assertNull(gateway.trafficRecord(true))
        assertEquals(true, gateway.snapshot.value.diagnostics.traffic.recording)
        assertNull(gateway.trafficRecord(false))
        assertEquals(false, gateway.snapshot.value.diagnostics.traffic.recording)
        assertNull(gateway.deckProfileForget())
        assertEquals(0, gateway.snapshot.value.diagnostics.deckProfile.learned)
        assertNotNull(MockDeckGateway(SampleSnapshots.offline).deckProfileForget())
    }

    @Test
    fun maxHeartRateIsKeptInsideItsRange() {
        val gateway = MockDeckGateway(SampleSnapshots.idle)
        assertNotNull(gateway.heartSetMax(300))
        assertNull(gateway.heartSetMax(182))
        assertEquals(182, gateway.snapshot.value.heart.maxBpm)
    }

    @Test
    fun theFakePulseClimbsOnAWalk() {
        val gateway = MockDeckGateway(SampleSnapshots.walking)
        val before = gateway.snapshot.value.heartBpm!!
        gateway.advance(5)
        assertEquals(before + 5, gateway.snapshot.value.heartBpm)
    }

    @Test
    fun aProgramRunsItsStepsAgainstTheSampleDeck() {
        val gateway = MockDeckGateway(SampleSnapshots.idle.copy(link = SampleSnapshots.walking.link))
        val plan = ProgramPlan(0, "Two steps", listOf(PlanStep(1f, 3.0f, 0f), PlanStep(1f, 4.0f, 2f)))
        val id = (gateway.saveProgram(plan) as SaveResult.Saved).id
        assertNull(gateway.press(DeckPress.ProgramRun(id)))
        var s = gateway.snapshot.value
        assertEquals(BeltStatus.RUNNING, s.belt.status)
        assertEquals(3.0f, s.belt.speedKmh)
        gateway.advance(61)
        s = gateway.snapshot.value
        assertEquals(1, s.program?.stepIndex)
        assertEquals(4.0f, s.belt.speedKmh)
        gateway.advance(61)
        assertNull("the program ends after its last step", gateway.snapshot.value.program)
        assertEquals("the belt keeps going", BeltStatus.RUNNING, gateway.snapshot.value.belt.status)
    }

    @Test
    fun aWalkAfterARestStepWaitsForGo() {
        val gateway = MockDeckGateway(SampleSnapshots.idle.copy(link = SampleSnapshots.walking.link))
        val plan = ProgramPlan(0, "Rest", listOf(PlanStep(1f, 3.0f, 0f), PlanStep(1f, 0f, 0f), PlanStep(1f, 3.0f, 0f)))
        val id = (gateway.saveProgram(plan) as SaveResult.Saved).id
        gateway.press(DeckPress.ProgramRun(id))
        gateway.advance(61)
        assertEquals(BeltStatus.PAUSED, gateway.snapshot.value.belt.status)
        gateway.advance(61)
        val waiting = gateway.snapshot.value
        assertEquals(2, waiting.program?.stepIndex)
        assertTrue(waiting.program?.waiting == true)
        gateway.advance(120)
        assertFalse("nothing starts the belt by itself", gateway.snapshot.value.belt.status.moving)
        gateway.press(DeckPress.ToggleStart)
        assertEquals(BeltStatus.RUNNING, gateway.snapshot.value.belt.status)
    }

    @Test
    fun aRepeatingProgramRestsThenWaitsForGo() {
        val gateway = MockDeckGateway(SampleSnapshots.idle.copy(link = SampleSnapshots.walking.link))
        val plan = ProgramPlan(0, "Every 5", listOf(PlanStep(1f, 3.0f, 0f), PlanStep(1f, 4.0f, 0f)), repeatEveryMinutes = 5f)
        val id = (gateway.saveProgram(plan) as SaveResult.Saved).id
        gateway.press(DeckPress.ProgramRun(id))
        gateway.advance(61)
        assertEquals(1, gateway.snapshot.value.program?.stepIndex)
        gateway.advance(61)
        val resting = gateway.snapshot.value
        assertTrue("the cycle ends in its rest", resting.program?.resting == true)
        assertEquals(1, resting.program?.cycle)
        assertEquals("the rest is the repeat less the steps", 180, resting.program?.secondsRemaining)
        assertFalse("a belt still before the program pauses", resting.belt.status.moving)
        gateway.advance(181)
        val waiting = gateway.snapshot.value
        assertEquals(2, waiting.program?.cycle)
        assertEquals(0, waiting.program?.stepIndex)
        assertTrue(waiting.program?.waiting == true)
        assertEquals("REST COMPLETE // PRESS GO", waiting.programMessage)
        gateway.advance(120)
        assertFalse("nothing starts the belt by itself", gateway.snapshot.value.belt.status.moving)
        gateway.press(DeckPress.ProgramResume)
        assertEquals(BeltStatus.RUNNING, gateway.snapshot.value.belt.status)
        assertEquals(3.0f, gateway.snapshot.value.belt.speedKmh)
    }

    @Test
    fun goDuringARestStartsTheNextCycle() {
        val gateway = MockDeckGateway(SampleSnapshots.idle.copy(link = SampleSnapshots.walking.link))
        val plan = ProgramPlan(0, "Every 5", listOf(PlanStep(1f, 3.0f, 0f)), repeatEveryMinutes = 5f)
        val id = (gateway.saveProgram(plan) as SaveResult.Saved).id
        gateway.press(DeckPress.ProgramRun(id))
        gateway.advance(61)
        assertTrue(gateway.snapshot.value.program?.resting == true)
        gateway.press(DeckPress.ToggleStart)
        val s = gateway.snapshot.value
        assertEquals(2, s.program?.cycle)
        assertFalse(s.program!!.resting)
        assertEquals(BeltStatus.RUNNING, s.belt.status)
    }

    @Test
    fun editsAreKeptAndBumpTheList() {
        val gateway = MockDeckGateway()
        val before = gateway.snapshot.value.programsVersion
        val brisk = gateway.program(5)!!
        assertEquals(SaveResult.Saved(5), gateway.saveProgram(brisk.copy(name = "Brisker")))
        assertEquals("Brisker", gateway.programs().first { it.id == 5 }.name)
        assertTrue(gateway.snapshot.value.programsVersion > before)
        assertTrue(gateway.saveProgram(brisk.copy(steps = listOf(PlanStep(5f, 9f, 0f)))) is SaveResult.Refused)
        assertNull(gateway.deleteProgram(5))
        assertNull(gateway.program(5))
    }

    @Test
    fun groundTruthWalksThroughItsSampleStates() {
        val gateway = MockDeckGateway(SampleSnapshots.idle)
        assertNotNull(gateway.calibrate(CalPress.SetBelt(10f)))
        assertNull(gateway.calibrate(CalPress.SetBelt(280f)))
        assertEquals(280f, gateway.snapshot.value.calibration.beltCm)
        assertNotNull("no run open", gateway.calibrate(CalPress.Tap))
        assertNull(gateway.calibrate(CalPress.GuideStart(5f)))
        assertTrue(gateway.snapshot.value.calibration.listening)
        repeat(8) { assertNull(gateway.calibrate(CalPress.Tap)) }
        val cal = gateway.snapshot.value.calibration
        assertFalse(cal.listening)
        assertEquals("MEASURED", cal.run?.word)
        assertNull(gateway.calibrate(CalPress.GuideEnd))
        assertNull(gateway.snapshot.value.calibration.run)
        assertEquals(SampleSnapshots.idle.belt, gateway.snapshot.value.belt)
    }

    @Test
    fun groundTruthNeedsATreadmill() {
        val gateway = MockDeckGateway(SampleSnapshots.offline)
        assertNotNull(gateway.calibrate(CalPress.SetBelt(280f)))
    }
}
