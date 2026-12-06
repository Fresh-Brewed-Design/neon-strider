package com.freshbreweddesign.neonstrider.widget

import com.freshbreweddesign.neonstrider.deck.BeltStatus
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.QuickProgram
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.LocalDate
import java.util.Locale

class WidgetWordsTest {
    private fun linked(s: DeckSnapshot) = s.copy(link = s.link.copy(phone = SampleSnapshots.Links.linked))

    @Test
    fun bioFeedSaysWhetherHealthConnectHasTheWalks() {
        val walked = HavenTotals(todayM = 2_400.0)
        // Off, or on before today's first walk: no line.
        assertNull(WidgetWords.daily(walked).feed)
        assertNull(WidgetWords.daily(HavenTotals(), BioFeedMark(on = true)).feed)
        // Walks waiting (from today or before) are counted; with none, today's are sent.
        assertEquals("BIO_FEED // 2 WAITING", WidgetWords.daily(walked, BioFeedMark(on = true, waiting = 2)).feed)
        assertEquals("BIO_FEED // 1 WAITING", WidgetWords.daily(HavenTotals(), BioFeedMark(on = true, waiting = 1)).feed)
        assertEquals("BIO_FEED // SENT", WidgetWords.daily(walked, BioFeedMark(on = true)).feed)
    }

    @Test
    fun dailyTotalShowsTodayAgainstTheTarget() {
        val v = WidgetWords.daily(SampleHaven.totals)
        assertEquals("5.76", v.km)
        assertEquals("1h 17m", v.time)
        assertEquals("/ 8.0 km", v.target)
        assertEquals(0.72f, v.share!!, 0.001f)
        // Past the target the bar stays full; with none there is no bar.
        assertEquals(1f, WidgetWords.daily(HavenTotals(todayM = 9_000.0, quotaKm = 5.0)).share!!, 0f)
        val off = WidgetWords.daily(HavenTotals(todayM = 1_000.0))
        assertNull(off.share)
        assertNull(off.target)
    }

    @Test
    fun theWeekEndsTodayWithBarsAgainstTheLongestDay() {
        // Saturday 5 December 2026.
        val v = WidgetWords.week(SampleHaven.totals, LocalDate.of(2026, 12, 5), Locale.UK)
        assertEquals(listOf("S", "M", "T", "W", "T", "F", "S"), v.days)
        assertEquals(1f, v.bars.last(), 0f)
        assertEquals(0f, v.bars[1], 0f)
        assertEquals("17.60", v.totalKm)
        // No walks: flat bars, no division by zero.
        val empty = WidgetWords.week(HavenTotals(), LocalDate.of(2026, 12, 5), Locale.UK)
        assertEquals(List(7) { 0f }, empty.bars)
        assertEquals("0.00", empty.totalKm)
    }

    @Test
    fun aWalkShowsItsReadingsWithStasisAndDump() {
        val v = WidgetWords.live(linked(SampleSnapshots.walking))
        assertTrue(v.walking)
        assertEquals(
            listOf("TIME" to "23:41", "DIST" to "1.38 km", "VEL" to "3.5 km/h", "TILT" to "2.0 %"),
            v.readings,
        )
        assertEquals(listOf(WidgetButton("STASIS", WidgetPress.PAUSE), WidgetButton("DUMP", WidgetPress.DUMP)), v.buttons)
    }

    @Test
    fun aProgramOffersItsOwnButtons() {
        val v = WidgetWords.live(linked(SampleSnapshots.programRunning))
        assertEquals("BRISK // STEP 2/3 3:12 left", v.program)
        assertEquals(listOf("HOLD", "NEXT", "END"), v.buttons.map { it.word })
        val waiting = WidgetWords.live(linked(SampleSnapshots.programWaiting))
        assertEquals(WidgetButton("GO", WidgetPress.GO), waiting.buttons.first())
    }

    @Test
    fun aProgramShowsItsStepBar() {
        val v = WidgetWords.live(linked(SampleSnapshots.programRunning))
        // Step 2 of 3: one step done.
        assertEquals(1f / 3, v.stepShare!!, 0.001f)
        assertTrue(v.stepLine!!.startsWith("step 2 of 3"))
        // A manual walk has no bar.
        assertNull(WidgetWords.live(linked(SampleSnapshots.walking)).stepShare)
    }

    @Test
    fun withNoWalkTodayAndTheLastProgramShowAndNeitherPresses() {
        val last = QuickProgram(2, "Workday", lastRun = true)
        val v = WidgetWords.live(linked(SampleSnapshots.idle), today = HavenTotals(todayM = 5_760.0), last = last)
        assertFalse(v.walking)
        assertEquals(listOf("TODAY" to "5.76 km", "LAST_RUN" to "Workday"), v.readings)
        // ENGAGE opens Live; the program opens Programs with it picked. Neither sends a press.
        assertEquals(listOf(WidgetWords.ENGAGE, WidgetButton("WORKDAY", null, 2)), v.buttons)
        assertTrue(v.buttons.all { it.press == null })
        // Offline too.
        assertEquals(v.buttons, WidgetWords.live(null, today = HavenTotals(), last = last).buttons)
    }

    @Test
    fun nothingOnTheWidgetStartsAManualWalk() {
        // No walk: ENGAGE opens Live.
        val idle = WidgetWords.live(linked(SampleSnapshots.idle))
        assertFalse(idle.walking)
        assertEquals(listOf(WidgetWords.ENGAGE), idle.buttons)
        assertNull(idle.buttons.single().press)
        // A paused manual walk: RE-JACK opens Live too, DUMP still ends it.
        val walking = linked(SampleSnapshots.walking)
        val paused = walking.copy(belt = walking.belt.copy(status = BeltStatus.PAUSED))
        val v = WidgetWords.live(paused)
        assertEquals(listOf("RE-JACK", "DUMP"), v.buttons.map { it.word })
        assertNull(v.buttons.first().press)
        // The only start a widget sends is a program's GO, as the notification's.
        val starts = listOf(SampleSnapshots.walking, SampleSnapshots.programRunning, SampleSnapshots.idle, paused)
            .flatMap { WidgetWords.live(linked(it)).buttons }
            .mapNotNull { it.press }
        assertFalse(WidgetPress.GO in starts)
    }

    @Test
    fun noDeckReadsAsOfflineAndARefusalShows() {
        val v = WidgetWords.live(null, note = "Open the app to link your treadmill.")
        assertEquals("NO_CARRIER // treadmill offline", v.title)
        assertEquals(listOf(WidgetWords.ENGAGE), v.buttons)
        assertEquals("Open the app to link your treadmill.", v.note)
    }

    @Test
    fun theQuickStartListsTheLastRunFirstTagged() {
        val rows = WidgetWords.programs(listOf(QuickProgram(2, "Workday", true), QuickProgram(1, "Brisk", false)))
        assertEquals(listOf(2 to "Workday // LAST_RUN", 1 to "Brisk"), rows)
    }

    @Test
    fun onlyGoAndNextWaitForAnUnlock() {
        assertEquals(setOf(WidgetPress.GO, WidgetPress.NEXT), WidgetPress.entries.filter { it.startsBelt }.toSet())
    }

    @Test
    fun theShortcutsAreLiveTheLastProgramAndHistory() {
        val entries = AppShortcuts.entries(SampleHaven.programs)
        assertEquals(listOf("live", "last_program", "history"), entries.map { it.id })
        val last = entries[1]
        assertEquals("Workday", last.short)
        assertEquals(Widgets.TAB_PROGRAMS to 2, last.tab to last.program)
        // No program run yet: Live and History only. A long name is cut for the launcher.
        assertEquals(listOf("live", "history"), AppShortcuts.entries(emptyList()).map { it.id })
        val long = AppShortcuts.entries(listOf(QuickProgram(9, "Long recovery walk", true)))[1]
        assertEquals("Long recov", long.short)
        assertEquals("Pick Long recovery walk", long.long)
    }
}
