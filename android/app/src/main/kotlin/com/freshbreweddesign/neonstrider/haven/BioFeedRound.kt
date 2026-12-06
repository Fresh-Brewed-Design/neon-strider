package com.freshbreweddesign.neonstrider.haven

import com.freshbreweddesign.neonstrider.bio.BioFeedSender
import com.freshbreweddesign.neonstrider.bio.HealthStore
import com.freshbreweddesign.neonstrider.bio.SameWalk
import com.freshbreweddesign.neonstrider.bio.SameWalkCheckFailed
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.ZoneId

/**
 * One BIO_FEED round: what waits in neon-core's queue goes to Health
 * Connect, then the walks a watch has sent since are taken back. Shared by
 * the on-screen pass, SEND HISTORY and the background pass (#614), one at
 * a time in the process ([lock]), so `bioFeedDone`'s bookkeeping never races.
 */
object BioFeedRound {
    val lock = Mutex()

    /** Walks fetched from neon-core per round, so a long queue never sits in memory at once. */
    const val BATCH = 50

    /**
     * Sends what waits. Call it holding [lock], once Health Connect is ready.
     * Null when everything went, else the sentence for under BIO_FEED.
     */
    suspend fun send(gateway: HavenGateway, store: HealthStore, io: CoroutineDispatcher): String? {
        val sender = BioFeedSender(store, ZoneId.systemDefault())
        return try {
            while (true) {
                val work = withContext(io) { gateway.bioFeedWork(BATCH) }
                if (work.send.isEmpty() && work.delete.isEmpty()) break
                work.send.forEach { walk ->
                    // A walk another app (a watch) already sent is left to it: done all the same.
                    sender.send(walk)
                    withContext(io) { gateway.bioFeedDone(listOf(walk.cloudId), emptyList()) }
                }
                work.delete.forEach { id ->
                    sender.delete(id)
                    withContext(io) { gateway.bioFeedDone(emptyList(), listOf(id)) }
                }
            }
            // A watch that synced after BIO_FEED sent the same walk: take ours back.
            val now = Instant.now()
            sender.takeBack(now.minus(SameWalk.LOOK_BACK), now)
            null
        } catch (e: SameWalkCheckFailed) {
            CHECK_FAILED
        } catch (e: Exception) {
            // The message may name a record; the line stays one plain sentence.
            SEND_FAILED
        }
    }

    const val SEND_FAILED = "Health Connect did not take a walk, so sending stopped."

    /** Reading other apps' workouts failed (Health Connect refuses it with the app off screen). */
    const val CHECK_FAILED = "Health Connect could not be checked for the same walk from your watch, so sending waits."
}

/**
 * BIO_FEED's background pass (#614): a sync and a BIO_FEED round every
 * [EVERY_MINUTES] with the app closed, so a walk from the PC reaches Health
 * Connect the same day without opening the phone app. The `real` flavor
 * schedules it with WorkManager; the mock records what it was asked.
 */
fun interface BioFeedScheduler {
    /** Keep the pass scheduled ([on]) or cancel it. */
    fun set(on: Boolean)

    companion object {
        /** WorkManager's shortest period: Cadence counts a walk only before local midnight. */
        const val EVERY_MINUTES = 15L

        /** Nothing scheduled: tests and previews. */
        val NONE = BioFeedScheduler {}

        /**
         * The pass is scheduled only while it can do something: signed in,
         * BIO_FEED on and Health Connect's permissions held.
         */
        fun wanted(haven: HavenState, healthGranted: Boolean): Boolean =
            haven.account == Account.SIGNED_IN && haven.bioFeedOn && healthGranted
    }
}
