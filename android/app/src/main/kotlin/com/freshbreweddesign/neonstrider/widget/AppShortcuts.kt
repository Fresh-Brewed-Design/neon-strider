package com.freshbreweddesign.neonstrider.widget

import android.content.Context
import androidx.core.content.pm.ShortcutInfoCompat
import androidx.core.content.pm.ShortcutManagerCompat
import androidx.core.graphics.drawable.IconCompat
import com.freshbreweddesign.neonstrider.R
import com.freshbreweddesign.neonstrider.haven.QuickProgram

/**
 * The launcher icon's shortcuts (#565): Live, the program run last (Programs
 * with it picked, RUN starts it) and History. Each opens the app as a widget
 * does ([Widgets.open]); none presses anything.
 */
object AppShortcuts {
    /** The shortcuts' ids, labels and what they open. Pure, so the rules run on the JVM. */
    data class Entry(val id: String, val short: String, val long: String, val tab: String, val program: Int? = null)

    fun entries(programs: List<QuickProgram>): List<Entry> {
        val last = programs.firstOrNull { it.lastRun }
        return listOfNotNull(
            Entry("live", "LIVE", "Open Live", Widgets.TAB_LIVE),
            last?.let { Entry("last_program", it.name.take(SHORT_MAX), "Pick ${it.name}", Widgets.TAB_PROGRAMS, it.id) },
            Entry("history", "HISTORY", "Open History", Widgets.TAB_HISTORY),
        )
    }

    /** Launchers show about 10 characters of a short label. */
    private const val SHORT_MAX = 10

    fun update(context: Context, programs: List<QuickProgram>) {
        val shortcuts = entries(programs).mapIndexed { rank, e ->
            ShortcutInfoCompat.Builder(context, e.id)
                .setShortLabel(e.short)
                .setLongLabel(e.long)
                .setIcon(IconCompat.createWithResource(context, icon(e.tab)))
                .setIntent(Widgets.open(context, e.tab, e.program))
                .setRank(rank)
                .build()
        }
        ShortcutManagerCompat.setDynamicShortcuts(context, shortcuts)
    }

    private fun icon(tab: String): Int = when (tab) {
        Widgets.TAB_PROGRAMS -> R.drawable.ic_shortcut_program
        Widgets.TAB_HISTORY -> R.drawable.ic_shortcut_history
        else -> R.drawable.ic_shortcut_live
    }
}
