package com.freshbreweddesign.neonstrider.ui

import org.junit.Assert.assertEquals
import org.junit.Test

class FormatTest {
    @Test
    fun clockShowsMinutesThenHours() {
        assertEquals("0:00", Format.clock(0))
        assertEquals("23:41", Format.clock(23 * 60 + 41L))
        assertEquals("1:02:05", Format.clock(3725))
        assertEquals("0:00", Format.clock(-5))
    }

    @Test
    fun decimalsUseAPointLikeTheDesktop() {
        assertEquals("3.5", Format.speed(3.5f))
        assertEquals("1.38", Format.km(1384.0))
        assertEquals("2.0", Format.grade(2f))
    }

    @Test
    fun countsAndMissingReadings() {
        assertEquals("2412", Format.count(2412.7))
        assertEquals("--", Format.orDash(null))
        assertEquals("104", Format.orDash(104))
    }
}
