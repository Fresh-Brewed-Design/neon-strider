package com.freshbreweddesign.neonstrider.haven

import com.freshbreweddesign.neonstrider.bio.HealthPermissions
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.test.StandardTestDispatcher
import kotlinx.coroutines.test.advanceUntilIdle
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class MockHavenTest {
    private val main = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(main)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun theFactoriesGiveTheFakes() {
        assertTrue(createHavenGateway() is MockHavenGateway)
        assertTrue(createHealthPort() is FakeHealthPort)
    }

    @Test
    fun everythingWaitsForTheLabsSwitch() {
        val g = MockHavenGateway()
        assertEquals(Account.OFF, g.state().account)
        assertEquals("Switch DATA_HAVEN on in Labs first.", g.signInGoogle("t"))
        assertNull(g.setLabs(true))
        assertNull(g.signInGoogle("t"))
        assertEquals(Account.SIGNED_IN, g.state().account)
        assertTrue(g.walks().isEmpty())
        assertNull(g.sync())
        assertEquals(SampleHaven.walks, g.walks())
    }

    @Test
    fun ownProjectSignInRefusesAWrongPassword() {
        val g = MockHavenGateway()
        g.setLabs(true)
        g.useScannedProject("mock")
        assertEquals(ProjectKind.OWN, g.state().project)
        assertEquals("Firebase did not take the email or password.", g.signInPassword("wrong@example.com", "x"))
        assertNull(g.signInPassword("me@example.com", "x"))
        g.signOut()
        assertEquals(Account.SIGNED_OUT, g.state().account)
    }

    @Test
    fun bioFeedSendsPulledWalksOnceHealthConnectAllowsIt() = runTest(main) {
        val port = FakeHealthPort()
        val vm = HavenViewModel(MockHavenGateway(), port, io = main)
        vm.setLabs(true)
        advanceUntilIdle()
        vm.setBioFeed(true)
        vm.signInGoogle("mock")
        advanceUntilIdle()
        // Health Connect has not allowed anything yet: the walks wait.
        assertEquals("Allow Health Connect to take walks and read workouts.", vm.ui.value.healthNote)
        assertEquals(SampleHaven.walks.size, vm.ui.value.haven.bioFeedWaiting)
        vm.grantFake()
        advanceUntilIdle()
        assertEquals(0, vm.ui.value.haven.bioFeedWaiting)
        assertNull(vm.ui.value.healthNote)
        assertTrue(port.records.keys.any { it.startsWith("neon-strider:w4:") })
        assertTrue(port.records.isNotEmpty())
        assertTrue(HealthPermissions.WRITE.size == 5)
        assertTrue(HealthPermissions.NEEDED.containsAll(HealthPermissions.READ))
    }

    @Test
    fun beltServiceShowsAfterASyncAndMarkServicedStartsItOver() = runTest(main) {
        val vm = HavenViewModel(MockHavenGateway(), FakeHealthPort(), io = main)
        advanceUntilIdle()
        assertNull("no service date from the PC yet", vm.ui.value.belt)
        vm.setLabs(true)
        vm.signInGoogle("mock")
        advanceUntilIdle()
        assertEquals(SampleHaven.belt, vm.ui.value.belt)
        vm.markServiced()
        advanceUntilIdle()
        val belt = vm.ui.value.belt!!
        assertEquals(0f, belt.progress)
        assertFalse(belt.due)
        assertNull(vm.ui.value.beltNote)
    }

    @Test
    fun theBackgroundPassRunsOnlyWhileBioFeedCanSend() = runTest(main) {
        val schedule = FakeBioFeedScheduler()
        val vm = HavenViewModel(MockHavenGateway(), FakeHealthPort(), io = main, background = schedule)
        vm.setLabs(true)
        vm.setBioFeed(true)
        advanceUntilIdle()
        assertFalse("signed out: nothing scheduled", schedule.on)
        vm.signInGoogle("mock")
        advanceUntilIdle()
        assertFalse("Health Connect has allowed nothing yet", schedule.on)
        vm.grantFake()
        advanceUntilIdle()
        assertTrue("signed in, BIO_FEED on, allowed", schedule.on)
        vm.setBioFeed(false)
        advanceUntilIdle()
        assertFalse("BIO_FEED off cancels it", schedule.on)
        vm.setBioFeed(true)
        advanceUntilIdle()
        assertTrue(schedule.on)
        vm.signOut()
        advanceUntilIdle()
        assertFalse("sign-out cancels it", schedule.on)
        // Told only of a change.
        assertEquals(schedule.calls.zipWithNext().count { (a, b) -> a == b }, 0)
    }

    @Test
    fun theBackgroundRule() {
        val signedIn = HavenState.OFF.copy(account = Account.SIGNED_IN, bioFeedOn = true)
        assertTrue(BioFeedScheduler.wanted(signedIn, healthGranted = true))
        assertFalse(BioFeedScheduler.wanted(signedIn, healthGranted = false))
        assertFalse(BioFeedScheduler.wanted(signedIn.copy(bioFeedOn = false), healthGranted = true))
        assertFalse(BioFeedScheduler.wanted(signedIn.copy(account = Account.SIGNED_OUT), healthGranted = true))
    }
}
