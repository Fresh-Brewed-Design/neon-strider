package com.freshbreweddesign.neonstrider.haven

import android.content.Context
import android.util.Log
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import com.freshbreweddesign.neonstrider.bio.HealthAvailability
import com.freshbreweddesign.neonstrider.bio.HealthPermissions
import com.freshbreweddesign.neonstrider.widget.Widgets
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.util.concurrent.TimeUnit

/** Keeps BIO_FEED's background pass in WorkManager (#614): unique, KEEP, on a network. */
class WorkBioFeedScheduler(context: Context) : BioFeedScheduler {
    private val app = context.applicationContext

    override fun set(on: Boolean) {
        val work = WorkManager.getInstance(app)
        if (!on) {
            work.cancelUniqueWork(WORK_NAME)
            return
        }
        val request = PeriodicWorkRequestBuilder<BioFeedWorker>(BioFeedScheduler.EVERY_MINUTES, TimeUnit.MINUTES)
            .setConstraints(Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build())
            .build()
        work.enqueueUniquePeriodicWork(WORK_NAME, ExistingPeriodicWorkPolicy.KEEP, request)
    }

    companion object {
        const val WORK_NAME = "bio-feed-background"
    }
}

/**
 * BIO_FEED's background pass, with the app closed or not: the same pass as
 * the on-screen timer (a sync, then a BIO_FEED round). It ends quietly when
 * it can't send: the reason shows under BIO_FEED the next time the app
 * opens, and a walk left waiting goes on the next pass. Signed out or with
 * BIO_FEED off it cancels itself.
 */
class BioFeedWorker(context: Context, params: WorkerParameters) : CoroutineWorker(context, params) {
    override suspend fun doWork(): Result {
        val gateway = createHavenGateway(applicationContext)
        val health = createHealthPort(applicationContext)
        val haven = withContext(Dispatchers.IO) { gateway.state() }
        if (haven.account != Account.SIGNED_IN || !haven.bioFeedOn) {
            WorkBioFeedScheduler(applicationContext).set(false)
            return Result.success()
        }
        val granted = health.availability() == HealthAvailability.AVAILABLE &&
            runCatching { health.granted().containsAll(HealthPermissions.NEEDED) }.getOrDefault(false)
        if (!granted) return Result.success()
        val synced = withContext(Dispatchers.IO) { gateway.sync() }
        if (synced != null) return Result.success()
        // Walks the pass brought reach DAILY_TOTAL and the week widget (#564).
        runCatching { Widgets.refresh(applicationContext) }
        // The same-walk check reads other apps' workouts, which Health Connect
        // refuses off screen without the background read: the walks wait.
        if (!health.readsInBackground()) return Result.success()
        BioFeedRound.lock.withLock {
            BioFeedRound.send(gateway, health.store(), Dispatchers.IO)?.let {
                Log.i(TAG, "Background BIO_FEED round stopped; the walks wait for the next pass.")
            }
        }
        // Again after the round, so the widgets show what it sent.
        runCatching { Widgets.refresh(applicationContext) }
        return Result.success()
    }

    private companion object {
        const val TAG = "BioFeedWorker"
    }
}
