package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot

/**
 * The Quick Settings tile (#565): the link's codename, the walk's km under it
 * during a walk, and what a tap does. [press] is the tap's press, only ever
 * a pause; null opens Live. The tile never starts the belt.
 */
data class TileView(val label: String, val subtitle: String?, val active: Boolean, val press: DeckPress?)

/** The tile's words. Pure, so the rules run on the JVM. */
object TileWords {
    /** With no deck in the process (the app not opened since the phone started). */
    val OFFLINE = TileView("NO_CARRIER", "treadmill offline", active = false, press = null)

    fun tile(s: DeckSnapshot?): TileView {
        if (s == null) return OFFLINE
        val phone = s.link.phone
        val walking = s.link.connected && (s.walk.active || s.program != null)
        if (!walking) {
            val beside = if (s.link.connected) phone.remembered?.name else phone.plain
            return TileView(phone.word, beside, active = s.link.connected, press = null)
        }
        val press = when {
            LiveWords.holdsProgram(s) -> DeckPress.ProgramPause
            s.belt.status.moving -> DeckPress.Pause
            else -> null
        }
        return TileView(phone.word, "${Format.km(s.walk.distanceM)} km", active = true, press = press)
    }
}
