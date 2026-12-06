package com.freshbreweddesign.neonstrider.deck

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.launch

/** A refused press and the control group it came from, so its words show beside that control. */
data class Refusal(val source: String, val message: String)

/**
 * Holds the flavor's gateway across rotations and closes it with the
 * activity. Presses come only from the user's taps.
 */
class DeckViewModel(private val gateway: DeckGateway) : ViewModel() {
    val snapshot: StateFlow<DeckSnapshot> = gateway.snapshot
    val engine: EngineKind = gateway.engine
    private val programsState = MutableStateFlow(gateway.programs())

    /** The programs, read again whenever the engine's list changes (an edit, a sync, the last run). */
    val programs: StateFlow<List<ProgramEntry>> = programsState.asStateFlow()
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

    private val diagnosticsRefusalState = MutableStateFlow<String?>(null)

    /** Why the last Diagnostics press was refused, in words; null after one that was taken. */
    val diagnosticsRefusal: StateFlow<String?> = diagnosticsRefusalState.asStateFlow()

    fun trafficRecord(on: Boolean) {
        diagnosticsRefusalState.value = gateway.trafficRecord(on)
    }

    fun deckProfileForget() {
        diagnosticsRefusalState.value = gateway.deckProfileForget()
    }

    fun heartSetMax(bpm: Int) {
        heartRefusalState.value = gateway.heartSetMax(bpm)
    }

    fun setRadio(radio: Radio) = gateway.setRadio(radio)

    fun setForeground(visible: Boolean) = gateway.setForeground(visible)

    init {
        viewModelScope.launch {
            snapshot.distinctUntilChangedBy { it.programsVersion }.collect { refreshPrograms() }
        }
    }

    /** Read the program list again (after DATA_HAVEN's sync, which the deck reads lazily). */
    fun refreshPrograms() {
        programsState.value = gateway.programs()
    }

    /** One program for the editor. */
    fun program(id: Int): ProgramPlan? = gateway.program(id)

    /** What the editor needs, read as it opens. */
    fun editorLimits(): EditorLimits = gateway.editorLimits()

    /** SAVE in the editor. */
    fun saveProgram(plan: ProgramPlan): SaveResult = gateway.saveProgram(plan).also { refreshPrograms() }

    /** DELETE in the editor: null when done, else why not. */
    fun deleteProgram(id: Int): String? = gateway.deleteProgram(id).also { refreshPrograms() }

    /** FIT_TO_DECK on a program, once confirmed: null when done, else why not. */
    fun fitToDeck(id: Int): String? = gateway.fitToDeck(id).also { refreshPrograms() }

    private val zoneTiltRefusalState = MutableStateFlow<String?>(null)

    /** A refused ZONE_TILT switch, under it. */
    val zoneTiltRefusal: StateFlow<String?> = zoneTiltRefusalState.asStateFlow()

    fun setZoneTilt(on: Boolean) {
        zoneTiltRefusalState.value = gateway.setZoneTilt(on)
    }

    private val calibrationRefusalState = MutableStateFlow<String?>(null)

    /** Why the last GROUND_TRUTH press was refused, in words; null when it was taken. */
    val calibrationRefusal: StateFlow<String?> = calibrationRefusalState.asStateFlow()

    fun calibrate(press: CalPress) {
        calibrationRefusalState.value = gateway.calibrate(press)
    }

    override fun onCleared() {
        gateway.close()
    }
}
