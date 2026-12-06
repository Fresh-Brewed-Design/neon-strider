package com.freshbreweddesign.neonstrider.link

import android.bluetooth.BluetoothManager
import android.content.Context
import android.content.pm.PackageManager
import androidx.core.content.ContextCompat
import com.freshbreweddesign.neonstrider.core.Deck
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.LinkPermissions
import com.freshbreweddesign.neonstrider.deck.PermissionState
import com.freshbreweddesign.neonstrider.deck.Radio
import com.freshbreweddesign.neonstrider.deck.toApp
import com.freshbreweddesign.neonstrider.deck.toCore
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The one neon-core `Deck` of the app's process, with its Bluetooth
 * transport. The screens (through `CoreDeckGateway`) and the foreground
 * service ([LinkService]) share it, so a walk outlives the activity.
 */
class CoreRuntime private constructor(context: Context) {
    private val app = context.applicationContext
    val transport = GattTransport(app)

    /** HEART_LINK's transport for the heart rate sensor, beside the treadmill's. */
    val heart = HeartTransport(app)

    /** neon-core's database sits in the app's private files. */
    val deck = Deck(transport, app.filesDir.path)

    private val state: MutableStateFlow<DeckSnapshot>

    init {
        transport.deck = deck
        heart.deck = deck
        deck.setRadio(radioNow(app).toCore())
        state = MutableStateFlow(deck.snapshot().toApp())
    }

    val snapshot: StateFlow<DeckSnapshot> = state.asStateFlow()

    /** Read the core's snapshot again (after a press, and on each service beat). */
    fun refresh() {
        state.value = deck.snapshot().toApp()
    }

    /** Check the radio again (permissions answered, Bluetooth switched). */
    fun checkRadio() {
        deck.setRadio(radioNow(app).toCore())
        refresh()
    }

    /** Start the foreground service when the core wants the link kept and Android allows it. */
    fun keepAliveIfWanted() {
        if (snapshot.value.link.phone.keepAlive && radioNow(app) == Radio.READY) LinkService.start(app)
    }

    companion object {
        @Volatile private var made: CoreRuntime? = null

        private val madeState = MutableStateFlow<CoreRuntime?>(null)

        /**
         * The runtime once the app made it, else null: the home screen
         * widgets read it without making one, so a widget never opens a
         * Bluetooth link by itself (#564).
         */
        val current: StateFlow<CoreRuntime?> = madeState.asStateFlow()

        fun get(context: Context): CoreRuntime =
            made ?: synchronized(this) {
                made ?: CoreRuntime(context).also {
                    made = it
                    madeState.value = it
                }
            }

        /** The radio now: permissions granted, an adapter, Bluetooth on. */
        fun radioNow(context: Context): Radio {
            val adapter = context.getSystemService(BluetoothManager::class.java)?.adapter
            val granted = LinkPermissions.radio().all {
                ContextCompat.checkSelfPermission(context, it) == PackageManager.PERMISSION_GRANTED
            }
            val permissions = if (granted) PermissionState.GRANTED else PermissionState.NOT_ASKED
            return LinkPermissions.radio(permissions, adapter != null, adapter?.isEnabled == true)
        }
    }
}
