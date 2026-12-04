package com.freshbreweddesign.neonstrider.ui

import androidx.compose.ui.hapticfeedback.HapticFeedbackType

/**
 * Which presses tap the phone (#563): the ones that start, pause or end the
 * belt or a program, and GROUND_TRUTH's mark taps should the phone get them.
 * Felt only on the user's own tap, never when the deck or a program changes
 * state by itself.
 */
object PressHaptics {
    /** The codenames that tap the phone. */
    val WORDS = setOf("ENGAGE", "STASIS", "GO", "END", "GROUND_TRUTH")

    /** The haptic for a press named [word], or null for none. */
    fun of(word: String): HapticFeedbackType? = when (word) {
        "ENGAGE", "GO" -> HapticFeedbackType.Confirm
        "STASIS", "END" -> HapticFeedbackType.LongPress
        "GROUND_TRUTH" -> HapticFeedbackType.SegmentTick
        else -> null
    }
}
