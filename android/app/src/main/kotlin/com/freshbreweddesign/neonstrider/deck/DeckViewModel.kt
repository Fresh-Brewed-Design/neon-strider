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
class DeckViewModel(private val gateway: DeckGateway) : ViewModel() {
    val snapshot: StateFlow<DeckSnapshot> = gateway.snapshot
    val engine: EngineKind = gateway.engine
    val programs: List<ProgramEntry> = gateway.programs()
    val needsRadioPermissions: Boolean = gateway.needsRadioPermissions

    private val refusalState = MutableStateFlow<Refusal?>(null)
    val refusal: StateFlow<Refusal?> = refusalState.asStateFlow()

    private val linkRefusalState = MutableStateFlow<String?>(null)

    /** A refused link press (SCAN, CONNECT, FORGET, the Labs switch), shown under the link's controls. */
    val linkRefusal: StateFlow<String?> = linkRefusalState.asStateFlow()

    /** Send a press; a refusal shows under [source] until the next press. */
    fun press(source: String, press: DeckPress) {
        refusalState.value = gateway.press(press)?.let { Refusal(source, it) }
    }

    fun setPhoneLinkLab(on: Boolean) {
        linkRefusalState.value = gateway.setPhoneLinkLab(on)
    }

    fun scan() {
        linkRefusalState.value = gateway.scan()
    }

    fun connect(id: String) {
        linkRefusalState.value = gateway.connect(id)
    }

    fun forget() {
        linkRefusalState.value = gateway.forget()
    }

    /** LIGHTS_ON; a refusal shows under the link's controls. */
    fun setKeepAwake(on: Boolean) {
        linkRefusalState.value = gateway.setKeepAwake(on)
    }

    private val heartRefusalState = MutableStateFlow<String?>(null)

    /** A refused HEART_LINK press (SCAN, PICK, FORGET, its Labs switch), shown under HEART_LINK's controls. */
    val heartRefusal: StateFlow<String?> = heartRefusalState.asStateFlow()

    fun setHeartLab(on: Boolean) {
        heartRefusalState.value = gateway.setHeartLab(on)
    }

    fun heartScan() {
        heartRefusalState.value = gateway.heartScan()
    }

    fun heartPick(id: String) {
        heartRefusalState.value = gateway.heartPick(id)
    }

    fun heartForget() {
        heartRefusalState.value = gateway.heartForget()
    }

    fun setRadio(radio: Radio) = gateway.setRadio(radio)

    fun setForeground(visible: Boolean) = gateway.setForeground(visible)

    override fun onCleared() {
        gateway.close()
    }
}
