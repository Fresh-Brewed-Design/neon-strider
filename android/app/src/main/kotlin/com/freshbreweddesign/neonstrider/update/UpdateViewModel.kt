package com.freshbreweddesign.neonstrider.update

import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/** The newest release against the installed APK, in neon-core's words (#562). */
data class UpdateFound(
    val version: String,
    val newer: Boolean,
    /** The release's APK; null while it has none. */
    val apkUrl: String?,
    val pageUrl: String,
    val line: String,
)

/**
 * The door to the update check. The `real` flavor asks GitHub through
 * neon-core; the `mock` flavor answers from memory. [check] waits on the
 * network: call it off the main thread.
 */
interface UpdateGateway {
    /** The release found, or why not in one sentence. */
    fun check(installed: String): Result<UpdateFound>
}

/** What System's UPDATES panel shows. */
data class UpdateUi(
    val checking: Boolean = false,
    /** The result's line, or why the check failed. */
    val line: String? = null,
    /** DOWNLOAD's link: the newer release's APK. */
    val download: String? = null,
    /** The newer release's page, for its notes. */
    val notes: String? = null,
)

/** The UPDATES panel's presses. */
sealed interface UpdateAction {
    data object Check : UpdateAction

    data class Open(val url: String) : UpdateAction
}

/**
 * System -> Updates (#562): checks once when the app starts and on CHECK,
 * and offers the newer release's APK. Installing is Android's (the
 * download, or Obtainium); nothing here installs.
 */
class UpdateViewModel(
    private val gateway: UpdateGateway,
    private val installed: String,
    private val io: CoroutineDispatcher = Dispatchers.IO,
) : ViewModel() {
    private val state = MutableStateFlow(UpdateUi())
    val ui: StateFlow<UpdateUi> = state.asStateFlow()

    init {
        check()
    }

    fun check() {
        if (state.value.checking) return
        viewModelScope.launch {
            state.update { it.copy(checking = true) }
            val result = withContext(io) { gateway.check(installed) }
            state.update {
                result.fold(
                    onSuccess = { found ->
                        UpdateUi(
                            line = found.line,
                            download = found.apkUrl.takeIf { found.newer },
                            notes = found.pageUrl.takeIf { found.newer },
                        )
                    },
                    // A failed check keeps the last offer.
                    onFailure = { e -> it.copy(checking = false, line = e.message ?: FAILED) },
                )
            }
        }
    }

    companion object {
        const val FAILED = "The update check failed. Try again later."
    }
}
