package com.freshbreweddesign.neonstrider.widget

import android.content.Context
import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.toCore
import com.freshbreweddesign.neonstrider.haven.HavenTotals
import com.freshbreweddesign.neonstrider.haven.QuickProgram
import com.freshbreweddesign.neonstrider.haven.createHavenGateway
import com.freshbreweddesign.neonstrider.link.CoreRuntime
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice
import com.freshbreweddesign.neonstrider.ui.theme.createThemeStore
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.flatMapLatest
import kotlinx.coroutines.flow.flowOf

/** The real flavor's widgets: neon-core's deck and the phone's database. */
fun createWidgetSource(context: Context): WidgetSource = CoreWidgetSource(context.applicationContext)

private class CoreWidgetSource(private val context: Context) : WidgetSource {
    @OptIn(ExperimentalCoroutinesApi::class)
    override fun deck(): Flow<DeckSnapshot?> =
        CoreRuntime.current.flatMapLatest { it?.snapshot ?: flowOf(null) }

    override fun press(press: WidgetPress): String? {
        val runtime = CoreRuntime.current.value ?: return NOT_LINKED
        return try {
            runtime.deck.dispatch(press.press.toCore())
            null
        } catch (e: CoreException.Refused) {
            e.reason
        } finally {
            runtime.refresh()
        }
    }

    override fun totals(): HavenTotals = createHavenGateway(context).totals()

    override fun programs(limit: Int): List<QuickProgram> = createHavenGateway(context).programPicks(limit)

    override fun bioFeed(): BioFeedMark = createHavenGateway(context).state().let { BioFeedMark(it.bioFeedOn, it.bioFeedWaiting) }

    override fun theme(): ThemeChoice = createThemeStore(context).load()

    private companion object {
        const val NOT_LINKED = "Open the app to link your treadmill."
    }
}
