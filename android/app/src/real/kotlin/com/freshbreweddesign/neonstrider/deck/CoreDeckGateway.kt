package com.freshbreweddesign.neonstrider.deck

import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.core.Deck
import com.freshbreweddesign.neonstrider.core.DeckWriter
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * The UI's gateway onto neon-core's `Deck` (UniFFI bindings, libneon_core.so).
 *
 * No transport yet: the Bluetooth link arrives in a later step, so the link
 * stays down and nothing calls `tick`, `linkUp` or `onNotification`. With the
 * link down the engine writes nothing and the snapshot changes only on a
 * press, so the gateway reads it again after each press instead of polling.
 */
class CoreDeckGateway(private val deck: Deck = Deck(NoTransport)) : DeckGateway {
    private val state = MutableStateFlow(deck.snapshot().toApp())
    override val snapshot: StateFlow<DeckSnapshot> = state.asStateFlow()
    override val engine = EngineKind.CORE

    override fun programs(): List<ProgramEntry> = deck.programs().map { it.toApp() }

    override fun press(press: DeckPress): String? =
        try {
            deck.dispatch(press.toCore())
            null
        } catch (e: CoreException.Refused) {
            e.reason
        } finally {
            state.value = deck.snapshot().toApp()
        }

    override fun close() = deck.close()
}

/**
 * The deck writer while there is no Bluetooth link: every write fails, so the
 * engine counts nothing as sent. With the link down it never writes anyway.
 */
object NoTransport : DeckWriter {
    override fun write(bytes: ByteArray): Boolean = false
}
