package com.freshbreweddesign.neonstrider.deck

import android.content.Context
import com.freshbreweddesign.neonstrider.BuildConfig
import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.link.CoreRuntime
import kotlinx.coroutines.flow.StateFlow

/**
 * The UI's gateway onto neon-core's `Deck` (UniFFI bindings, libneon_core.so),
 * shared with the link's foreground service through [CoreRuntime]. HEART_LINK's
 * presses go to the same `Deck`, and its transport rides the same service.
 *
 * With the HARDWARE_LINK Labs switch off the link stays down, nothing ticks,
 * and the snapshot changes only on a press, as the first build had it. On,
 * the service beats and reads the snapshot each beat; a press that needs the
 * link kept (SCAN, CONNECT, the switch) starts the service.
 */
class CoreDeckGateway(context: Context) : DeckGateway {
    private val runtime = CoreRuntime.get(context)

    /**
     * Where the traffic recorder writes: the app's external files, which a
     * computer reads over USB (Android/data/<package>/files/traffic), or
     * its private files when there is no such storage.
     */
    private val trafficFolder: String =
        (context.getExternalFilesDir(null) ?: context.filesDir).absolutePath
    override val snapshot: StateFlow<DeckSnapshot> = runtime.snapshot
    override val engine = EngineKind.CORE
    override val needsRadioPermissions = true

    override fun programs(): List<ProgramEntry> = runtime.deck.programs().map { it.toApp() }

    override fun program(id: Int): ProgramPlan? =
        if (id <= 0) null else runtime.deck.program(id.toUInt())?.toApp()

    override fun saveProgram(plan: ProgramPlan): SaveResult =
        try {
            SaveResult.Saved(runtime.deck.saveProgram(plan.toCore()).toInt())
        } catch (e: CoreException.Refused) {
            SaveResult.Refused(e.reason)
        } finally {
            runtime.refresh()
        }

    override fun deleteProgram(id: Int): String? = act { runtime.deck.deleteProgram(id.coerceAtLeast(0).toUInt()) }

    override fun fitToDeck(id: Int): String? = act { runtime.deck.fitProgramToDeck(id.coerceAtLeast(0).toUInt()) }

    override fun editorLimits(): EditorLimits = runtime.deck.programEditor().toApp()

    override fun setZoneTilt(on: Boolean): String? = act { runtime.deck.setZoneTilt(on) }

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

    override fun setHeartLab(on: Boolean): String? = act { runtime.deck.setLabsPhoneHeart(on) }

    override fun heartScan(): String? = act { runtime.deck.heartScan() }

    override fun heartPick(id: String): String? = act { runtime.deck.heartPick(id) }

    override fun heartForget(): String? = act { runtime.deck.heartForget() }

    override fun trafficRecord(on: Boolean): String? =
        act { runtime.deck.trafficRecord(on, trafficFolder, BuildConfig.VERSION_NAME) }

    override fun deckProfileForget(): String? = act { runtime.deck.deckProfileForget() }

    override fun heartSetMax(bpm: Int): String? = act { runtime.deck.heartSetMax(bpm.coerceAtLeast(0).toUInt()) }

    override fun calibrate(press: CalPress): String? = act { runtime.deck.calibrate(press.toCore()) }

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
