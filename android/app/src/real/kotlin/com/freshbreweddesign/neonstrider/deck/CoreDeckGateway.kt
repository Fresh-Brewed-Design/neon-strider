package com.freshbreweddesign.neonstrider.deck

import android.content.Context
import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.link.CoreRuntime
import kotlinx.coroutines.flow.StateFlow

/**
 * The UI's gateway onto neon-core's `Deck` (UniFFI bindings, libneon_core.so),
 * shared with the link's foreground service through [CoreRuntime].
 *
 * With the HARDWARE_LINK Labs switch off the link stays down, nothing ticks,
 * and the snapshot changes only on a press, as the first build had it. On,
 * the service beats and reads the snapshot each beat; a press that needs the
 * link kept (SCAN, CONNECT, the switch) starts the service.
 */
class CoreDeckGateway(context: Context) : DeckGateway {
    private val runtime = CoreRuntime.get(context)
    override val snapshot: StateFlow<DeckSnapshot> = runtime.snapshot
    override val engine = EngineKind.CORE
    override val needsRadioPermissions = true

    override fun programs(): List<ProgramEntry> = runtime.deck.programs().map { it.toApp() }

    override fun press(press: DeckPress): String? = act { runtime.deck.dispatch(press.toCore()) }

    override fun setPhoneLinkLab(on: Boolean): String? = act { runtime.deck.setLabsPhoneLink(on) }

    override fun setRadio(radio: Radio) {
        runtime.deck.setRadio(radio.toCore())
        runtime.refresh()
        runtime.keepAliveIfWanted()
    }

    override fun setForeground(visible: Boolean) = runtime.deck.setForeground(visible)

    override fun scan(): String? = act { runtime.deck.scan() }

    override fun connect(id: String): String? = act { runtime.deck.connect(id) }

    override fun forget(): String? = act { runtime.deck.forget() }

    override fun setKeepAwake(on: Boolean): String? = act { runtime.deck.setKeepAwake(on) }

    /** The deck lives on with the service; the activity going away leaves it be. */
    override fun close() = Unit

    /** Run [call]; null when the core took it, else its refusal in words. */
    private fun act(call: () -> Unit): String? =
        try {
            call()
            null
        } catch (e: CoreException.Refused) {
            e.reason
        } finally {
            runtime.refresh()
            runtime.keepAliveIfWanted()
        }
}
