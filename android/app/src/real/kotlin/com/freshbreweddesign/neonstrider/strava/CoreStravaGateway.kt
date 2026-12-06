package com.freshbreweddesign.neonstrider.strava

import android.content.Context
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.core.Strava
import com.freshbreweddesign.neonstrider.core.StravaView
import com.freshbreweddesign.neonstrider.haven.KeystoreSecrets
import java.util.concurrent.TimeUnit

/**
 * Strava over neon-core's `Strava` (UniFFI): the sign-in, the uploads and
 * the phone's database are Rust's. The client secret and the token set go
 * to [KeystoreSecrets], never to the database.
 */
class CoreStravaGateway(context: Context) : StravaGateway {
    private val app = context.applicationContext
    private val strava: Strava = open(app)

    override val fake = false

    override fun state(): StravaState = strava.view().toApp()

    override fun setLabs(on: Boolean): String? = act { strava.setLabs(on) }

    override fun setAutoSync(on: Boolean): String? = act { strava.setAutoSync(on) }

    override fun saveApp(clientId: String, clientSecret: String): String? = act { strava.saveApp(clientId, clientSecret) }

    override fun connectUrl(): Opened = try {
        Opened(strava.connectUrl(), null)
    } catch (e: CoreException.Refused) {
        Opened(null, e.reason)
    }

    override fun cancelConnect() = strava.cancelConnect()

    override fun finishConnect(redirect: String): String? = act { strava.finishConnect(redirect) }

    override fun disconnect() = strava.disconnect()

    override fun upload(manual: Boolean): String? = act { strava.upload(manual) }

    override fun scheduleAfterWalk(mergeMinutes: Int) {
        // One minute past the wait (the merge window, at least the watch grace), so a
        // walk resumed inside it joins first and a watch's copy reaches Strava first.
        val request = OneTimeWorkRequestBuilder<StravaUploadWorker>()
            .setInitialDelay(mergeMinutes + 1L, TimeUnit.MINUTES)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        WorkManager.getInstance(app).enqueueUniqueWork(WORK_NAME, ExistingWorkPolicy.REPLACE, request)
    }

    /** Run [call]; null when the core took it, else its refusal in words. */
    private fun act(call: () -> Unit): String? =
        try {
            call()
            null
        } catch (e: CoreException.Refused) {
            e.reason
        }

    companion object {
        const val WORK_NAME = "strava-after-walk"

        fun open(context: Context): Strava = Strava(context.filesDir.path, KeystoreSecrets(context))
    }
}

/**
 * One Strava pass after a walk, with the app closed or not: neon-core sends
 * what is due, one pass at a time in the process. A failure waits for the
 * next pass (the app on screen, UPLOAD NOW or the next walk), as on the PC.
 */
class StravaUploadWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        try {
            CoreStravaGateway.open(applicationContext).use { it.upload(false) }
        } catch (e: CoreException.Refused) {
            // The reason shows on the STRAVA panel; nothing to log here.
        }
        return Result.success()
    }
}

internal fun StravaView.toApp() = StravaState(
    labsOn = labsOn,
    autoSync = autoSync,
    clientId = clientId,
    hasApp = hasApp,
    connected = connected,
    athlete = athlete,
    authorizing = authorizing,
    busy = busy,
    result = result,
    error = error,
    retry = retry,
    waiting = waiting.toInt(),
    mergeMinutes = mergeMinutes.toInt(),
)

fun createStravaGateway(context: Context): StravaGateway = CoreStravaGateway(context)
