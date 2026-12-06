package com.freshbreweddesign.neonstrider.widget

import org.junit.Assert.assertEquals
import org.junit.Test
import java.time.ZoneId
import java.time.ZonedDateTime

class MidnightRedrawTest {
    private val zone = ZoneId.of("America/Los_Angeles")
    private fun at(y: Int, mo: Int, d: Int, h: Int, mi: Int) = ZonedDateTime.of(y, mo, d, h, mi, 0, 0, zone)

    @Test
    fun redrawsAMinutePastTheComingMidnight() {
        assertEquals(at(2026, 12, 7, 0, 1), MidnightRedraw.nextAt(at(2026, 12, 6, 21, 30)))
        // Just before the redraw minute, it is still tonight's; at it or after, tomorrow's.
        assertEquals(at(2026, 12, 7, 0, 1), MidnightRedraw.nextAt(at(2026, 12, 7, 0, 0)))
        assertEquals(at(2026, 12, 8, 0, 1), MidnightRedraw.nextAt(at(2026, 12, 7, 0, 1)))
    }

    @Test
    fun followsTheLocalDayAcrossAClockChange() {
        // The night the clocks go back (1 Nov 2026 in Los Angeles) is still one redraw at 00:01 local.
        assertEquals(at(2026, 11, 2, 0, 1), MidnightRedraw.nextAt(at(2026, 11, 1, 12, 0)))
        assertEquals(at(2026, 11, 1, 0, 1), MidnightRedraw.nextAt(at(2026, 10, 31, 23, 0)))
    }
}
