package com.freshbreweddesign.neonstrider.update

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
import org.junit.Before
import org.junit.Test

@OptIn(ExperimentalCoroutinesApi::class)
class UpdateViewModelTest {
    private val main = StandardTestDispatcher()

    @Before
    fun setUp() = Dispatchers.setMain(main)

    @After
    fun tearDown() = Dispatchers.resetMain()

    @Test
    fun checksOnStartAndOffersTheNewerApk() = runTest(main) {
        val gateway = MockUpdateGateway()
        val vm = UpdateViewModel(gateway, "2.25.0", io = main)
        advanceUntilIdle()
        assertEquals(1, gateway.checks)
        val ui = vm.ui.value
        assertFalse(ui.checking)
        assertEquals(MockUpdateGateway.SAMPLE.line, ui.line)
        assertEquals(MockUpdateGateway.SAMPLE.apkUrl, ui.download)
        vm.check()
        advanceUntilIdle()
        assertEquals("CHECK asks again", 2, gateway.checks)
    }

    @Test
    fun upToDateOffersNoDownload() = runTest(main) {
        val same = MockUpdateGateway.SAMPLE.copy(version = "2.25.0", newer = false, line = "Up to date: v2.25.0.")
        val vm = UpdateViewModel(MockUpdateGateway(Result.success(same)), "2.25.0", io = main)
        advanceUntilIdle()
        assertEquals("Up to date: v2.25.0.", vm.ui.value.line)
        assertNull(vm.ui.value.download)
        assertNull(vm.ui.value.notes)
    }

    @Test
    fun aFailedCheckSaysWhyInOneLine() = runTest(main) {
        val failing = MockUpdateGateway(Result.failure(IllegalStateException("GitHub could not be reached. Check the connection.")))
        val vm = UpdateViewModel(failing, "2.25.0", io = main)
        advanceUntilIdle()
        assertEquals("GitHub could not be reached. Check the connection.", vm.ui.value.line)
        assertNull(vm.ui.value.download)
    }
}
