package com.freshbreweddesign.neonstrider.ui.theme

import android.content.Context

/** The mock keeps THEME in memory, NEON at each start, as neon-core's default. */
@Suppress("UNUSED_PARAMETER")
fun createThemeStore(context: Context? = null): ThemeStore = MemoryThemeStore()

class MemoryThemeStore(private var choice: ThemeChoice = ThemeChoice.NEON) : ThemeStore {
    override fun load(): ThemeChoice = choice

    override fun save(choice: ThemeChoice): String? {
        this.choice = choice
        return null
    }
}
