package com.freshbreweddesign.neonstrider.widget

import android.content.Context
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.QuickProgram
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flowOf

/** The mock flavor's widgets: the samples, and presses that change nothing. */
@Suppress("UNUSED_PARAMETER")
fun createWidgetSource(context: Context? = null): WidgetSource = SampleWidgetSource

private object SampleWidgetSource : WidgetSource {
    override fun deck(): Flow<DeckSnapshot?> = flowOf(SampleSnapshots.walking)

    override fun press(press: WidgetPress): String? = null

    override fun totals(): HavenTotals = SampleHaven.totals

    override fun programs(limit: Int): List<QuickProgram> = SampleHaven.programs.take(limit)

    override fun bioFeed(): BioFeedMark = BioFeedMark(on = SampleHaven.signedIn.bioFeedOn, waiting = SampleHaven.signedIn.bioFeedWaiting)

    override fun theme(): ThemeChoice = ThemeChoice.NEON
}
