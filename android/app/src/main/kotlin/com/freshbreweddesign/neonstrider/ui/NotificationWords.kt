package com.freshbreweddesign.neonstrider.ui

import com.freshbreweddesign.neonstrider.deck.BeltStatus
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import kotlin.math.roundToInt

/**
 * A notification button: its codename and the press it sends. [needsUnlock]
 * marks a press that may start the belt (GO, NEXT): on the lock screen
 * Android asks for the phone to be unlocked first (#565).
 */
data class NotificationAction(val word: String, val press: DeckPress, val needsUnlock: Boolean = false)

/**
 * The Live Update's bar (Android 16, #565): segments of the given lengths,
 * filled up to [progress]. A program's steps, one segment each, or today's
 * km against DAILY_QUOTA in metres.
 */
data class LiveProgress(val segments: List<Int>, val progress: Int)

/**
 * The link notification's words, which keep the link and the walk going
 * with the screen off. Pure, so the rules run on the JVM.
 *
 * On a manual walk its buttons only pause or stop: STASIS pauses the belt,
 * and DUMP stops it and ends the walk (#559). While a program runs (#560)
 * they are the program's, as on Live: HOLD or GO, NEXT and END. GO is the
 * one start here, and only the user's tap on it starts the belt, as GO on
 * Live does; there is no ENGAGE or RE-JACK.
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
        if (s.program != null) {
            val p = s.program
            val left = LiveWords.timeLeft(p)?.let { " $it" } ?: ""
            "${p.name.uppercase()} // ${LiveWords.step(p)}$left" +
                if (s.walk.active) " // SPEED ${Format.speed(s.belt.speedKmh)} km/h" else ""
        } else if (s.walk.active) {
            "TIME ${Format.clock(s.walk.durationS)} // DIST ${Format.km(s.walk.distanceM)} km" +
                " // SPEED ${Format.speed(s.belt.speedKmh)} km/h"
        } else {
            s.link.phone.problem.firstOrNull()
        }

    /**
     * A program's HOLD or GO, NEXT and END; else STASIS while the belt moves
     * and DUMP while there is a walk to end. Android shows three at most.
     */
    fun actions(s: DeckSnapshot): List<NotificationAction> {
        if (!s.link.connected) return emptyList()
        if (s.program != null) {
            val main = LiveWords.mainButton(s).takeIf { it.word == "HOLD" || it.word == "GO" }
            return listOfNotNull(
                main?.let { NotificationAction(it.word, it.press, needsUnlock = it.word == "GO") },
                NotificationAction(LiveWords.next.word, LiveWords.next.press, needsUnlock = true),
                NotificationAction(LiveWords.end.word, LiveWords.end.press),
            )
        }
        val pause = when {
            LiveWords.holdsProgram(s) -> NotificationAction("HOLD", DeckPress.ProgramPause)
            s.belt.status.moving -> NotificationAction("STASIS", DeckPress.Pause)
            else -> null
        }
        val dump = NotificationAction(LiveWords.dump.word, DeckPress.Stop).takeIf { LiveWords.canDump(s) }
        return listOfNotNull(pause, dump)
    }

    /**
     * The status bar chip's few characters during a walk (a Live Update on
     * Android 16): GO while a program waits for it, STASIS on a paused belt,
     * else the walk's km. Null with no walk.
     */
    fun chip(s: DeckSnapshot): String? {
        if (!s.link.connected || (!s.walk.active && s.program == null)) return null
        return when {
            s.program?.waiting == true -> "GO"
            s.belt.status == BeltStatus.PAUSED -> "STASIS"
            else -> "${Format.km(s.walk.distanceM)} km"
        }
    }

    /**
     * The Live Update's bar: a running program's steps, one segment each,
     * filled to the step under way; else (a one-step program too, whose bar
     * would never fill), on a walk with DAILY_QUOTA set, today's metres
     * ([todayBeforeM] walked before this walk) against it.
     * Null shows no bar.
     */
    fun progress(s: DeckSnapshot, todayBeforeM: Double?, quotaKm: Double?): LiveProgress? {
        if (!s.link.connected) return null
        val p = s.program
        if (p != null && p.stepCount > 1) {
            return LiveProgress(List(p.stepCount) { 1 }, p.stepIndex.coerceIn(0, p.stepCount))
        }
        if (!s.walk.active || quotaKm == null || quotaKm <= 0 || todayBeforeM == null) return null
        val target = (quotaKm * 1000).roundToInt()
        val walked = (todayBeforeM + s.walk.distanceM).roundToInt().coerceIn(0, target)
        return LiveProgress(listOf(target), walked)
    }
}
