package com.freshbreweddesign.neonstrider.deck

import com.freshbreweddesign.neonstrider.core.CoreSnapshot
import com.freshbreweddesign.neonstrider.core.DeckCommand
import com.freshbreweddesign.neonstrider.core.DeckStatus
import com.freshbreweddesign.neonstrider.core.DeckView
import com.freshbreweddesign.neonstrider.core.HeartRateView
import com.freshbreweddesign.neonstrider.core.LinkView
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
        link = LinkView(connected = true, awaitingFirstFrame = false),
        deck = DeckView(
            status = DeckStatus.RUNNING,
            speedKmh = 5.0f,
            inclineLevel = 3u,
            inclinePct = 3.5f,
            holdAutoStart = false,
            startRefusal = null,
        ),
        session = SessionView(active = true, durationS = 1421, distanceM = 1384.0, steps = 2412.0),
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
        ),
        heartRate = HeartRateView(bpm = 121u),
        programMessage = "REST COMPLETE // PRESS GO",
    )

    @Test
    fun theSnapshotCarriesOver() {
        val app = core.toApp()
        assertEquals(LinkState(connected = true, awaitingFirstFrame = false), app.link)
        assertEquals(BeltStatus.RUNNING, app.belt.status)
        assertEquals(3, app.belt.inclineLevel)
        assertEquals(1421L, app.walk.durationS)
        assertEquals(ProgramState(5, "Brisk", 1, 3, 192, false, false, false, 5.0f, 0f), app.program)
        assertEquals(121, app.heartBpm)
        assertEquals("REST COMPLETE // PRESS GO", app.programMessage)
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
}
