package com.freshbreweddesign.neonstrider.widget

import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.QuickProgram
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice
import kotlinx.coroutines.flow.Flow

/**
 * What the home screen widgets read and send (#564). The `real` flavor
 * reads neon-core (the app's deck, once the app made it, and the phone's
 * database); the `mock` flavor the samples. Each flavor's
 * `createWidgetSource()` picks its own. The database reads block: call
 * them off the main thread.
 */
interface WidgetSource {
    /** The deck's snapshot, or null while the app has no deck in this process. */
    fun deck(): Flow<DeckSnapshot?>

    /** Send a widget button's press to the deck; null when taken, else the refusal in words. */
    fun press(press: WidgetPress): String?

    fun totals(): HavenTotals

    fun programs(limit: Int): List<QuickProgram>

    /** BIO_FEED's switch and the walks waiting for Health Connect, for DAILY_TOTAL's line. */
    fun bioFeed(): BioFeedMark

    /** THEME: NEON, or Material You's wallpaper colours. */
    fun theme(): ThemeChoice
}

/** BIO_FEED as DAILY_TOTAL shows it: on or off, and how many walks wait for Health Connect. */
data class BioFeedMark(val on: Boolean = false, val waiting: Int = 0)
