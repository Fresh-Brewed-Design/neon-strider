package com.freshbreweddesign.neonstrider.widget

import android.app.PendingIntent
import android.os.Build
import android.service.quicksettings.Tile
import android.service.quicksettings.TileService
import com.freshbreweddesign.neonstrider.ui.TileView
import com.freshbreweddesign.neonstrider.ui.TileWords
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * The Quick Settings tile (#565): [TileWords]' link codename, with the walk's
 * km during a walk. While the belt moves a tap pauses it (STASIS, or HOLD on
 * a program), which works on the lock screen; otherwise a tap opens Live,
 * after the phone is unlocked. It never starts the belt, and it opens no link
 * itself: it reads the deck the app made in this process, as the widgets do.
 */
class DeckTileService : TileService() {
    private var scope: CoroutineScope? = null
    private var view: TileView = TileWords.OFFLINE

    override fun onStartListening() {
        super.onStartListening()
        val listening = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        scope = listening
        show(view)
        listening.launch {
            createWidgetSource(this@DeckTileService).deck().collect { show(TileWords.tile(it)) }
        }
    }

    override fun onStopListening() {
        scope?.cancel()
        scope = null
        super.onStopListening()
    }

    override fun onClick() {
        super.onClick()
        val press = view.press?.let(WidgetPress::of)
        if (press == null) {
            if (isLocked) unlockAndRun(::openLive) else openLive()
            return
        }
        // A pause, so no unlock: STASIS works from the lock screen.
        val running = scope ?: CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
        running.launch {
            Widgets.liveNote.value = withContext(Dispatchers.IO) {
                createWidgetSource(this@DeckTileService).press(press)
            }
        }
    }

    private fun show(v: TileView) {
        view = v
        val tile = qsTile ?: return
        tile.label = v.label
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) tile.subtitle = v.subtitle
        tile.state = if (v.active) Tile.STATE_ACTIVE else Tile.STATE_INACTIVE
        tile.contentDescription = listOfNotNull(v.label, v.subtitle).joinToString(", ")
        tile.updateTile()
    }

    private fun openLive() {
        val intent = Widgets.open(this, Widgets.TAB_LIVE)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            startActivityAndCollapse(
                PendingIntent.getActivity(
                    this,
                    0,
                    intent,
                    PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                ),
            )
        } else {
            @Suppress("DEPRECATION")
            startActivityAndCollapse(intent)
        }
    }
}
