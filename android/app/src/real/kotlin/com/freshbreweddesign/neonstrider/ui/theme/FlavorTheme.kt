package com.freshbreweddesign.neonstrider.ui.theme

import android.content.Context
import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.core.PhoneTheme
import com.freshbreweddesign.neonstrider.core.phoneTheme
import com.freshbreweddesign.neonstrider.core.setPhoneTheme

/** THEME in neon-core's database, in the app's folder beside the deck's settings. */
fun createThemeStore(context: Context): ThemeStore = CoreThemeStore(context.applicationContext.filesDir.path)

private class CoreThemeStore(private val dataDir: String) : ThemeStore {
    override fun load(): ThemeChoice = when (phoneTheme(dataDir)) {
        PhoneTheme.NEON -> ThemeChoice.NEON
        PhoneTheme.MATERIAL_YOU -> ThemeChoice.MATERIAL_YOU
    }

    override fun save(choice: ThemeChoice): String? =
        try {
            setPhoneTheme(
                dataDir,
                when (choice) {
                    ThemeChoice.NEON -> PhoneTheme.NEON
                    ThemeChoice.MATERIAL_YOU -> PhoneTheme.MATERIAL_YOU
                },
            )
            null
        } catch (e: CoreException.Refused) {
            e.reason
        }
}
