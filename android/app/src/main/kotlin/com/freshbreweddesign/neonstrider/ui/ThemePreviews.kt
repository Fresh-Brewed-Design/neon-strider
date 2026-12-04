package com.freshbreweddesign.neonstrider.ui

import android.content.res.Configuration
import androidx.compose.runtime.Composable
import androidx.compose.ui.tooling.preview.Devices
import androidx.compose.ui.tooling.preview.Preview
import androidx.compose.ui.tooling.preview.Wallpapers
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.EngineKind
import com.freshbreweddesign.neonstrider.deck.SampleSnapshots
import com.freshbreweddesign.neonstrider.haven.HavenUi
import com.freshbreweddesign.neonstrider.haven.SampleHaven
import com.freshbreweddesign.neonstrider.ui.theme.NeonStriderTheme
import com.freshbreweddesign.neonstrider.ui.theme.ThemeChoice

/**
 * The whole app in [choice], light or [dark], on [tab]: a walk with a
 * program running (or [snapshot]) and DATA_HAVEN signed in. The theme previews below and the
 * screenshot test render it.
 */
@Composable
fun ThemedAppSample(
    choice: ThemeChoice,
    dark: Boolean,
    tab: Tab = Tab.LIVE,
    snapshot: DeckSnapshot = SampleSnapshots.programRunning,
) {
    NeonStriderTheme(choice = choice, dark = dark) {
        NeonStriderApp(
            snapshot = snapshot,
            programs = SampleSnapshots.programs,
            engine = EngineKind.MOCK,
            refusal = null,
            onPress = { _, _ -> },
            haven = HavenUi(haven = SampleHaven.signedIn, walks = SampleHaven.walks, totals = SampleHaven.totals, healthGranted = true),
            googleReady = true,
            theme = choice,
            startTab = tab,
        )
    }
}

private const val LIGHT = Configuration.UI_MODE_NIGHT_NO or Configuration.UI_MODE_TYPE_NORMAL
private const val DARK = Configuration.UI_MODE_NIGHT_YES or Configuration.UI_MODE_TYPE_NORMAL

@Preview(name = "Phone, NEON", device = Devices.PIXEL_7, uiMode = DARK, showSystemUi = true)
@Composable
private fun PhoneNeonPreview() = ThemedAppSample(ThemeChoice.NEON, dark = true)

@Preview(name = "Phone, NEON with the system light", device = Devices.PIXEL_7, uiMode = LIGHT, showSystemUi = true)
@Composable
private fun PhoneNeonLightSystemPreview() = ThemedAppSample(ThemeChoice.NEON, dark = false)

@Preview(
    name = "Phone, MATERIAL_YOU light",
    device = Devices.PIXEL_7,
    uiMode = LIGHT,
    showSystemUi = true,
    wallpaper = Wallpapers.GREEN_DOMINATED_EXAMPLE,
)
@Composable
private fun PhoneYouLightPreview() = ThemedAppSample(ThemeChoice.MATERIAL_YOU, dark = false)

@Preview(
    name = "Phone, MATERIAL_YOU dark",
    device = Devices.PIXEL_7,
    uiMode = DARK,
    showSystemUi = true,
    wallpaper = Wallpapers.GREEN_DOMINATED_EXAMPLE,
)
@Composable
private fun PhoneYouDarkPreview() = ThemedAppSample(ThemeChoice.MATERIAL_YOU, dark = true)

@Preview(name = "Phone, System THEME row", device = Devices.PIXEL_7, uiMode = DARK, heightDp = 1800)
@Composable
private fun PhoneSystemPreview() = ThemedAppSample(ThemeChoice.NEON, dark = true, tab = Tab.SYSTEM)

@Preview(name = "Tablet, NEON", device = Devices.PIXEL_TABLET, uiMode = DARK, showSystemUi = true)
@Composable
private fun TabletNeonPreview() = ThemedAppSample(ThemeChoice.NEON, dark = true)

@Preview(
    name = "Tablet, MATERIAL_YOU light",
    device = Devices.PIXEL_TABLET,
    uiMode = LIGHT,
    showSystemUi = true,
    wallpaper = Wallpapers.BLUE_DOMINATED_EXAMPLE,
)
@Composable
private fun TabletYouLightPreview() = ThemedAppSample(ThemeChoice.MATERIAL_YOU, dark = false)

@Preview(
    name = "Tablet, MATERIAL_YOU dark",
    device = Devices.PIXEL_TABLET,
    uiMode = DARK,
    showSystemUi = true,
    wallpaper = Wallpapers.BLUE_DOMINATED_EXAMPLE,
)
@Composable
private fun TabletYouDarkPreview() = ThemedAppSample(ThemeChoice.MATERIAL_YOU, dark = true)

@Preview(name = "Foldable, MATERIAL_YOU dark", device = Devices.PIXEL_FOLD, uiMode = DARK, showSystemUi = true)
@Composable
private fun FoldYouDarkPreview() = ThemedAppSample(ThemeChoice.MATERIAL_YOU, dark = true)
