package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot

/** A notification button: its codename and the press it sends. */
data class NotificationAction(val word: String, val press: DeckPress)

/**
 * The link notification's words, which keep the link and the walk going
 * with the screen off. Pure, so the rules run on the JVM.
 *
 * Its buttons only ever pause or stop: there is no start, resume or GO
 * here, because the belt never starts without the user at the app or the
 * treadmill. STASIS pauses the belt (HOLD a walking program), and DUMP
 * stops it and ends the walk, the issue's END (#559).
 */
object NotificationWords {
    /** The link's codename, with its plain line or the treadmill's name. */
    fun title(s: DeckSnapshot): String {
        val phone = s.link.phone
        val beside = if (s.link.connected) phone.remembered?.name else phone.plain
        return if (beside == null) phone.word else "${phone.word} // $beside"
    }

    /** During a walk its time, distance and belt speed, else the link's first problem line. */
    fun text(s: DeckSnapshot): String? =
        if (s.walk.active) {
            "TIME ${Format.clock(s.walk.durationS)} // DIST ${Format.km(s.walk.distanceM)} km" +
                " // SPEED ${Format.speed(s.belt.speedKmh)} km/h"
        } else {
            s.link.phone.problem.firstOrNull()
        }

    /** HOLD or STASIS while the belt moves, DUMP while there is a walk to end. Never a start. */
    fun actions(s: DeckSnapshot): List<NotificationAction> {
        if (!s.link.connected) return emptyList()
        val pause = when {
            LiveWords.holdsProgram(s) -> NotificationAction("HOLD", DeckPress.ProgramPause)
            s.belt.status.moving -> NotificationAction("STASIS", DeckPress.Pause)
            else -> null
        }
        val dump = NotificationAction(LiveWords.dump.word, DeckPress.Stop).takeIf { LiveWords.canDump(s) }
        return listOfNotNull(pause, dump)
    }
}
