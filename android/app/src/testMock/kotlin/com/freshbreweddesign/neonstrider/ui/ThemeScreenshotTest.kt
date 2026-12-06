package com.freshbreweddesign.neonstrider.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.EditorLimits
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.deck.SaveResult
import com.freshbreweddesign.neonstrider.ui.screens.ProgramEditor
import com.freshbreweddesign.neonstrider.ui.screens.StepSheet
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice
import com.github.takahirom.roborazzi.captureRoboImage
import org.junit.Assume.assumeTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File

/**
 * The theme previews as PNGs (#563), rendered by Robolectric and Roborazzi:
 * `./gradlew testMockDebugUnitTest -Pscreenshots` writes them to
 * app/build/screenshots. They are never committed; without -Pscreenshots
 * these tests skip.
 */
@RunWith(RobolectricTestRunner::class)
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class ThemeScreenshotTest {
    private val dir = File(System.getProperty("neonstrider.screenshotDir") ?: "build/screenshots")

    @Before
    fun onlyWhenAsked() {
        assumeTrue(System.getProperty("neonstrider.screenshots") == "true")
    }

    private fun shoot(
        name: String,
        choice: ThemeChoice,
        dark: Boolean,
        tab: Tab = Tab.LIVE,
        snapshot: DeckSnapshot = SampleSnapshots.programRunning,
    ) {
        captureRoboImage(File(dir, "$name.png").path) { ThemedAppSample(choice, dark, tab, snapshot) }
    }

    @Test
    @Config(qualifiers = PHONE)
    fun phoneNeon() = shoot("phone-neon", ThemeChoice.NEON, dark = true)

    @Test
    @Config(qualifiers = PHONE)
    fun phoneMaterialYouLight() = shoot("phone-material-you-light", ThemeChoice.MATERIAL_YOU, dark = false)

    @Test
    @Config(qualifiers = PHONE_NIGHT)
    fun phoneMaterialYouDark() = shoot("phone-material-you-dark", ThemeChoice.MATERIAL_YOU, dark = true)

    @Test
    @Config(qualifiers = PHONE_TALL)
    fun phoneSystemNeon() = shoot("phone-system-neon", ThemeChoice.NEON, dark = true, tab = Tab.SYSTEM)

    @Test
    @Config(qualifiers = PHONE_TALL)
    fun phoneSystemMaterialYouLight() =
        shoot("phone-system-material-you-light", ThemeChoice.MATERIAL_YOU, dark = false, tab = Tab.SYSTEM)

    @Test
    @Config(qualifiers = PHONE)
    fun phoneWalkingNeon() = shoot("phone-walking-neon", ThemeChoice.NEON, dark = true, snapshot = SampleSnapshots.walking)

    @Test
    @Config(qualifiers = PHONE)
    fun phoneProgramsNeon() = shoot("phone-programs-neon", ThemeChoice.NEON, dark = true, tab = Tab.PROGRAMS)

    @Test
    @Config(qualifiers = PHONE)
    fun phoneHistoryNeon() = shoot("phone-history-neon", ThemeChoice.NEON, dark = true, tab = Tab.HISTORY)

    @Test
    @Config(qualifiers = TABLET)
    fun tabletNeon() = shoot("tablet-neon", ThemeChoice.NEON, dark = true)

    @Test
    @Config(qualifiers = TABLET)
    fun tabletMaterialYouLight() = shoot("tablet-material-you-light", ThemeChoice.MATERIAL_YOU, dark = false)

    @Test
    @Config(qualifiers = TABLET_NIGHT)
    fun tabletMaterialYouDark() = shoot("tablet-material-you-dark", ThemeChoice.MATERIAL_YOU, dark = true)

    @Test
    @Config(qualifiers = PHONE, fontScale = 2f)
    fun phoneNeonFontScale2() = shoot("phone-neon-font-2", ThemeChoice.NEON, dark = true)

    /** Each tab from top to bottom, for reviewing a whole screen's layout and words. */
    @Test
    @Config(qualifiers = PHONE_FULL)
    fun phoneLiveFull() = shoot("full-live", ThemeChoice.NEON, dark = true)

    @Test
    @Config(qualifiers = PHONE_FULL)
    fun phoneProgramsFull() = shoot("full-programs", ThemeChoice.NEON, dark = true, tab = Tab.PROGRAMS)

    @Test
    @Config(qualifiers = PHONE_FULL)
    fun phoneHistoryFull() = shoot("full-history", ThemeChoice.NEON, dark = true, tab = Tab.HISTORY)

    @Test
    @Config(qualifiers = PHONE_FULL)
    fun phoneSystemFull() = shoot("full-system", ThemeChoice.NEON, dark = true, tab = Tab.SYSTEM)

    /** The program editor (#560) on VO2 max, with STRIDE_FIT flagging its climbs. */
    private fun shootEditor(name: String, sheet: Boolean = false) {
        val plan = SampleSnapshots.plans.first { it.name == "VO2 max" }
        val limits = EditorLimits.DEFAULT.copy(strideFitKmh = 5.5f)
        captureRoboImage(File(dir, "$name.png").path) {
            NeonStriderTheme(choice = ThemeChoice.NEON) {
                Surface(color = MaterialTheme.colorScheme.background) {
                    if (sheet) {
                        val draft = ProgramDrafts.of(plan)
                        StepSheet(2, draft.steps[1], false, true, limits, StepErrors(), {}, {}, {})
                    } else {
                        ProgramEditor(ProgramDrafts.of(plan), limits, { SaveResult.Saved(it.id) }, { null }, {})
                    }
                }
            }
        }
    }

    @Test
    @Config(qualifiers = PHONE)
    fun phoneProgramEditorNeon() = shootEditor("phone-program-editor-neon")

    @Test
    @Config(qualifiers = PHONE_TALL)
    fun phoneProgramStepNeon() = shootEditor("phone-program-step-neon", sheet = true)

    @Test
    @Config(qualifiers = PHONE_TALL, fontScale = 2f)
    fun phoneProgramStepNeonFontScale2() = shootEditor("phone-program-step-neon-font-2", sheet = true)

    @Test
    @Config(qualifiers = PHONE, fontScale = 2f)
    fun phoneProgramEditorNeonFontScale2() = shootEditor("phone-program-editor-neon-font-2")

    private companion object {
        const val PHONE = "w411dp-h914dp-port-xxhdpi"
        const val PHONE_TALL = "w411dp-h1800dp-port-xxhdpi"
        const val PHONE_FULL = "w411dp-h4000dp-port-hdpi"
        const val TABLET = "w1280dp-h800dp-land-xhdpi"
        const val PHONE_NIGHT = "w411dp-h914dp-port-night-xxhdpi"
        const val TABLET_NIGHT = "w1280dp-h800dp-land-night-xhdpi"
    }
}
