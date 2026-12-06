package com.freshbreweddesign.neonstrider.bio

import android.content.Context
import android.os.Build
import androidx.health.connect.client.HealthConnectClient
import androidx.health.connect.client.HealthConnectFeatures
import androidx.health.connect.client.permission.HealthPermission
import androidx.health.connect.client.records.ActivityIntensityRecord
import androidx.health.connect.client.records.DistanceRecord
import androidx.health.connect.client.records.ElevationGainedRecord
import androidx.health.connect.client.records.ExerciseSessionRecord
import androidx.health.connect.client.records.HeartRateRecord
import androidx.health.connect.client.records.Record
import androidx.health.connect.client.records.SpeedRecord
import androidx.health.connect.client.records.StepsRecord
import androidx.health.connect.client.records.TotalCaloriesBurnedRecord
import androidx.health.connect.client.request.ReadRecordsRequest
import androidx.health.connect.client.time.TimeRangeFilter
import com.freshbreweddesign.neonstrider.haven.HealthWalk
import java.time.Instant
import java.time.ZoneId
import kotlin.reflect.KClass

/** Where Health Connect stands on the phone. */
enum class HealthAvailability { AVAILABLE, NOT_INSTALLED, UPDATE_NEEDED, NOT_SUPPORTED }

/**
 * The records BIO_FEED writes when they are allowed, beyond the [HealthPermissions.NEEDED]
 * ones: each its write permission, and the Health Connect feature it needs, if any.
 */
enum class HealthExtra(val permission: String, val feature: Int? = null) {
    /** Moderate and vigorous stretches. */
    INTENSITY(
        HealthPermission.getWritePermission(ActivityIntensityRecord::class),
        HealthConnectFeatures.FEATURE_ACTIVITY_INTENSITY,
    ),

    /** The belt's speed series. */
    SPEED(HealthPermission.getWritePermission(SpeedRecord::class)),

    /** Metres climbed, per climbing stretch. */
    ELEVATION(HealthPermission.getWritePermission(ElevationGainedRecord::class)),
}

/** The records BIO_FEED writes, and the one it reads. */
object HealthPermissions {
    val WRITE: Set<String> = setOf(
        HealthPermission.getWritePermission(ExerciseSessionRecord::class),
        HealthPermission.getWritePermission(DistanceRecord::class),
        HealthPermission.getWritePermission(StepsRecord::class),
        HealthPermission.getWritePermission(TotalCaloriesBurnedRecord::class),
        HealthPermission.getWritePermission(HeartRateRecord::class),
    )

    /** Exercise sessions only: whether another app (a watch) already has the walk ([SameWalk]). */
    val READ: Set<String> = setOf(HealthPermission.getReadPermission(ExerciseSessionRecord::class))

    /** What BIO_FEED needs before it sends: [WRITE] and [READ]. */
    val NEEDED: Set<String> = WRITE + READ

    /**
     * Activity intensity, asked for with [NEEDED] where Health Connect has it
     * (Android 14 and later with a recent Health Connect). Optional, like
     * every [HealthExtra]: BIO_FEED sends the rest without it.
     */
    val INTENSITY: String = HealthExtra.INTENSITY.permission

    /**
     * Reading with the app off screen, for BIO_FEED's background pass (#614):
     * the same-walk check reads other apps' workouts, which Health Connect
     * refuses in the background without it. Optional: without it the
     * background pass only syncs, and walks go to Health Connect on screen.
     */
    val BACKGROUND: String = HealthPermission.PERMISSION_READ_HEALTH_DATA_IN_BACKGROUND

    /**
     * What ALLOW asks for: [NEEDED], with every [HealthExtra] and [BACKGROUND]
     * this Health Connect has.
     */
    fun toAsk(context: Context): Set<String> = NEEDED + optional(context)

    /** The optional permissions this Health Connect has: every [HealthExtra] it supports, and [BACKGROUND]. */
    fun optional(context: Context): Set<String> {
        val client = runCatching { HealthConnectClient.getOrCreate(context.applicationContext) }.getOrNull()
        fun has(feature: Int) = runCatching {
            client?.features?.getFeatureStatus(feature) == HealthConnectFeatures.FEATURE_STATUS_AVAILABLE
        }.getOrDefault(false)
        return HealthExtra.entries.filter { e -> e.feature?.let { has(it) } ?: true }.map { it.permission }.toSet() +
            listOfNotNull(BACKGROUND.takeIf { has(HealthConnectFeatures.FEATURE_READ_HEALTH_DATA_IN_BACKGROUND) })
    }

    /** Health Connect's app, for the Play Store link on Android 13 and older. */
    const val PROVIDER = "com.google.android.apps.healthdata"
}

/** Where BIO_FEED's records go: Health Connect, or a fake in tests and the mock. */
interface HealthStore {
    /** Insert, or replace the records with the same clientRecordId and a lower version. */
    suspend fun upsert(records: List<Record>)

    suspend fun delete(type: KClass<out Record>, clientIds: List<String>)

    /** Every exercise session, from any app, that overlaps [from]..[to]. */
    suspend fun sessions(from: Instant, to: Instant): List<SessionSpan>

    /** The optional records that can be written here: supported and allowed. */
    suspend fun extrasAllowed(): Set<HealthExtra> = emptySet()
}

/** Health Connect could not be read, so BIO_FEED cannot tell whether a walk is already there. */
class SameWalkCheckFailed(cause: Throwable) : Exception(cause)

/** Health Connect for BIO_FEED: availability, the permissions held, and the store. */
interface HealthPort {
    /** Fake Health Connect (the mock flavor): ALLOW grants at once. */
    val fake: Boolean

    fun availability(): HealthAvailability

    suspend fun granted(): Set<String>

    fun store(): HealthStore

    /** The mock's ALLOW. */
    fun grantAll() = Unit

    /** Whether reads work with the app off screen: Health Connect has the feature and [HealthPermissions.BACKGROUND] is held. */
    suspend fun readsInBackground(): Boolean = false

    /**
     * Whether ALLOW would ask for an optional permission not held yet (speed,
     * climb, intensity, background): BIO_FEED then offers it again.
     */
    suspend fun optionalMissing(): Boolean = false
}

/** Sends a walk's records, or deletes them all. */
class BioFeedSender(private val store: HealthStore, private val zone: ZoneId) {
    /**
     * Sends the walk, unless another app already put it in Health Connect
     * ([SameWalk]): then any session, totals and heart rate of ours go, so
     * nothing counts twice, and only the belt's speed and climb go in beside
     * the other app's session, which a watch on a treadmill can't record.
     * True when the walk was sent.
     */
    suspend fun send(walk: HealthWalk): Boolean {
        val start = Instant.ofEpochMilli(walk.startMs)
        val end = Instant.ofEpochMilli(walk.endMs)
        val around = read(start.minus(SameWalk.READ_PAD), end.plus(SameWalk.READ_PAD))
        val extras = store.extrasAllowed()
        if (SameWalk.recordedElsewhere(start, end, around) != null) {
            standAside(walk.cloudId, extras)
            val details = HealthRecords.details(walk, zone, extras)
            if (details.isNotEmpty()) store.upsert(details)
            return false
        }
        val records = HealthRecords.build(walk, zone, extras)
        if (records.isNotEmpty()) store.upsert(records)
        return true
    }

    /**
     * Takes back the walks BIO_FEED sent from [from] up to [to] that another
     * app has sent since (a watch that synced after BIO_FEED's pass), keeping
     * their speed and climb. The number taken back.
     */
    suspend fun takeBack(from: Instant, to: Instant): Int {
        val ids = SameWalk.walksToTakeBack(read(from.minus(SameWalk.READ_PAD), to))
        val extras = store.extrasAllowed()
        ids.forEach { standAside(it, extras) }
        return ids.size
    }

    private suspend fun standAside(cloudId: String, extras: Set<HealthExtra>) {
        HealthRecords.summaryIds(cloudId, extras).forEach { (type, ids) -> store.delete(type, ids) }
    }

    private suspend fun read(from: Instant, to: Instant): List<SessionSpan> =
        try {
            store.sessions(from, to)
        } catch (e: Exception) {
            throw SameWalkCheckFailed(e)
        }

    suspend fun delete(cloudId: String) {
        HealthRecords.idsByType(cloudId, store.extrasAllowed())
            .forEach { (type, ids) -> store.delete(type, ids) }
    }
}

/** The real Health Connect. */
class HealthConnectPort(context: Context) : HealthPort {
    private val app = context.applicationContext
    override val fake = false

    override fun availability(): HealthAvailability = when (HealthConnectClient.getSdkStatus(app)) {
        HealthConnectClient.SDK_AVAILABLE -> HealthAvailability.AVAILABLE
        HealthConnectClient.SDK_UNAVAILABLE_PROVIDER_UPDATE_REQUIRED -> HealthAvailability.UPDATE_NEEDED
        // Android 14 and later carry Health Connect in the system: unavailable
        // there means the phone can't run it. Older ones install it from Play.
        else -> if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.UPSIDE_DOWN_CAKE) {
            HealthAvailability.NOT_SUPPORTED
        } else {
            HealthAvailability.NOT_INSTALLED
        }
    }

    private fun client() = HealthConnectClient.getOrCreate(app)

    override suspend fun granted(): Set<String> = client().permissionController.getGrantedPermissions()

    override suspend fun optionalMissing(): Boolean = runCatching {
        !granted().containsAll(HealthPermissions.optional(app))
    }.getOrDefault(false)

    override suspend fun readsInBackground(): Boolean = runCatching {
        client().features.getFeatureStatus(HealthConnectFeatures.FEATURE_READ_HEALTH_DATA_IN_BACKGROUND) ==
            HealthConnectFeatures.FEATURE_STATUS_AVAILABLE &&
            HealthPermissions.BACKGROUND in granted()
    }.getOrDefault(false)

    override fun store(): HealthStore = object : HealthStore {
        override suspend fun upsert(records: List<Record>) {
            client().insertRecords(records)
        }

        override suspend fun delete(type: KClass<out Record>, clientIds: List<String>) {
            client().deleteRecords(type, emptyList(), clientIds)
        }

        override suspend fun sessions(from: Instant, to: Instant): List<SessionSpan> {
            val out = mutableListOf<SessionSpan>()
            var page: String? = null
            do {
                val reply = client().readRecords(
                    ReadRecordsRequest(
                        ExerciseSessionRecord::class,
                        TimeRangeFilter.between(from, to),
                        pageToken = page,
                    ),
                )
                reply.records.mapTo(out) {
                    SessionSpan(
                        start = it.startTime,
                        end = it.endTime,
                        exerciseType = it.exerciseType,
                        ours = it.metadata.dataOrigin.packageName == app.packageName,
                        clientId = it.metadata.clientRecordId,
                    )
                }
                page = reply.pageToken
            } while (page != null)
            return out
        }

        override suspend fun extrasAllowed(): Set<HealthExtra> = runCatching {
            val granted = client().permissionController.getGrantedPermissions()
            HealthExtra.entries.filter { extra ->
                extra.permission in granted &&
                    (extra.feature == null || client().features.getFeatureStatus(extra.feature) == HealthConnectFeatures.FEATURE_STATUS_AVAILABLE)
            }.toSet()
        }.getOrDefault(emptySet())
    }
}
