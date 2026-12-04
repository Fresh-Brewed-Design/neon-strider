package com.freshbreweddesign.neonstrider.deck

import androidx.lifecycle.ViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** A refused press and the control group it came from, so its words show beside that control. */
data class Refusal(val source: String, val message: String)

/**
 * Holds the flavor's gateway across rotations and closes it with the
 * activity. Presses come only from the user's taps.
 */
class DeckViewModel(private val gateway: DeckGateway = createDeckGateway()) : ViewModel() {
    val snapshot: StateFlow<DeckSnapshot> = gateway.snapshot
    val engine: EngineKind = gateway.engine
    val programs: List<ProgramEntry> = gateway.programs()

    private val refusalState = MutableStateFlow<Refusal?>(null)
    val refusal: StateFlow<Refusal?> = refusalState.asStateFlow()

    /** Send a press; a refusal shows under [source] until the next press. */
    fun press(source: String, press: DeckPress) {
        refusalState.value = gateway.press(press)?.let { Refusal(source, it) }
    }

    override fun onCleared() {
        gateway.close()
    }
}
