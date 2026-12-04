package com.freshbreweddesign.neonstrider.ui

import java.util.Locale

/**
 * Number formats for stats, as the desktop writes them: a point for decimals
 * whatever the phone's locale, so the two apps read alike.
 */
object Format {
    /** "3.5" (km/h). */
    fun speed(kmh: Float): String = String.format(Locale.ROOT, "%.1f", kmh)

    /** "2.0" (%). */
    fun grade(pct: Float): String = String.format(Locale.ROOT, "%.1f", pct)

    /** "1.38" (km) from metres. */
    fun km(metres: Double): String = String.format(Locale.ROOT, "%.2f", metres / 1000.0)

    /** "23:41", or "1:02:05" past an hour. */
    fun clock(seconds: Long): String {
        val s = seconds.coerceAtLeast(0)
        val h = s / 3600
        val m = (s % 3600) / 60
        val sec = s % 60
        return if (h > 0) {
            String.format(Locale.ROOT, "%d:%02d:%02d", h, m, sec)
        } else {
            String.format(Locale.ROOT, "%d:%02d", m, sec)
        }
    }

    /** A whole count: "2412". */
    fun count(value: Double): String = value.toLong().coerceAtLeast(0).toString()

    /** A reading that may be missing: "--" when there is none. */
    fun orDash(value: Int?): String = value?.toString() ?: "--"

    /** Metres climbed (ALTITUDE_GAIN), the desktop's `climbM`: one decimal under 10 m, then whole metres. */
    fun climb(metres: Double): String {
        val m = metres.coerceAtLeast(0.0)
        return if (m < 10) String.format(Locale.ROOT, "%.1f", Math.floor(m * 10) / 10) else Math.floor(m).toLong().toString()
    }

    /** Lifetime distance (LIFETIME_ODOMETER), the desktop's `lifetimeKm`: one decimal, whole km from 1000 up. */
    fun lifetimeKm(metres: Double): String {
        val km = metres / 1000.0
        return if (km >= 1000) Math.round(km).toString() else String.format(Locale.ROOT, "%.1f", km)
    }

    /** A length of time as the desktop's History writes it: "1h 05m", "20m", "45s". */
    fun duration(seconds: Long): String {
        val s = seconds.coerceAtLeast(0)
        val h = s / 3600
        val m = (s % 3600) / 60
        return when {
            h > 0 -> String.format(Locale.ROOT, "%dh %02dm", h, m)
            m > 0 -> "${m}m"
            else -> "${s}s"
        }
    }

    /** Whole kcal: "96". */
    fun kcal(value: Double): String = Math.round(value.coerceAtLeast(0.0)).toString()
}
