package com.freshbreweddesign.neonstrider.bio

import android.content.Context
import android.os.Build
import androidx.health.connect.client.HealthConnectClient
import androidx.health.connect.client.HealthConnectFeatures
import androidx.health.connect.client.permission.HealthPermission
import androidx.health.connect.client.records.ActivityIntensityRecord
import androidx.health.connect.client.records.DistanceRecord
import androidx.health.connect.client.records.ExerciseSessionRecord
import androidx.health.connect.client.records.HeartRateRecord
import androidx.health.connect.client.records.Record
import androidx.health.connect.client.records.StepsRecord
import androidx.health.connect.client.records.TotalCaloriesBurnedRecord
import com.freshbreweddesign.neonstrider.haven.HealthWalk
import java.time.ZoneId
import kotlin.reflect.KClass

/** Where Health Connect stands on the phone. */
enum class HealthAvailability { AVAILABLE, NOT_INSTALLED, UPDATE_NEEDED, NOT_SUPPORTED }

/** The records BIO_FEED writes. It reads nothing. */
object HealthPermissions {
    val WRITE: Set<String> = setOf(
        HealthPermission.getWritePermission(ExerciseSessionRecord::class),
        HealthPermission.getWritePermission(DistanceRecord::class),
        HealthPermission.getWritePermission(StepsRecord::class),
        HealthPermission.getWritePermission(TotalCaloriesBurnedRecord::class),
        HealthPermission.getWritePermission(HeartRateRecord::class),
    )

    /**
     * Activity intensity, asked for with [WRITE] where Health Connect has it
     * (Android 14 and later with a recent Health Connect). Optional: BIO_FEED
     * sends the rest without it.
     */
    val INTENSITY: String = HealthPermission.getWritePermission(ActivityIntensityRecord::class)

    /** What ALLOW asks for: [WRITE], and [INTENSITY] where this Health Connect has it. */
    fun toAsk(context: Context): Set<String> {
        val intensity = runCatching {
            HealthConnectClient.getOrCreate(context.applicationContext).features
                .getFeatureStatus(HealthConnectFeatures.FEATURE_ACTIVITY_INTENSITY) ==
                HealthConnectFeatures.FEATURE_STATUS_AVAILABLE
        }.getOrDefault(false)
        return if (intensity) WRITE + INTENSITY else WRITE
    }

    /** Health Connect's app, for the Play Store link on Android 13 and older. */
    const val PROVIDER = "com.google.android.apps.healthdata"
}

/** Where BIO_FEED's records go: Health Connect, or a fake in tests and the mock. */
interface HealthStore {
    /** Insert, or replace the records with the same clientRecordId and a lower version. */
    suspend fun upsert(records: List<Record>)

    suspend fun delete(type: KClass<out Record>, clientIds: List<String>)

    /** Whether activity intensity records can be written here: supported and allowed. */
    suspend fun intensityAllowed(): Boolean = false
}

/** Health Connect for BIO_FEED: availability, the permissions held, and the store. */
interface HealthPort {
    /** Fake Health Connect (the mock flavor): ALLOW grants at once. */
    val fake: Boolean

    fun availability(): HealthAvailability

    suspend fun granted(): Set<String>

    fun store(): HealthStore

    /** The mock's ALLOW. */
    fun grantAll() = Unit
}

/** Sends a walk's records, or deletes them all. */
class BioFeedSender(private val store: HealthStore, private val zone: ZoneId) {
    suspend fun send(walk: HealthWalk) {
        val records = HealthRecords.build(walk, zone, intensity = store.intensityAllowed())
        if (records.isNotEmpty()) store.upsert(records)
    }

    suspend fun delete(cloudId: String) {
        HealthRecords.idsByType(cloudId, intensity = store.intensityAllowed())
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

    override fun store(): HealthStore = object : HealthStore {
        override suspend fun upsert(records: List<Record>) {
            client().insertRecords(records)
        }

        override suspend fun delete(type: KClass<out Record>, clientIds: List<String>) {
            client().deleteRecords(type, emptyList(), clientIds)
        }

        override suspend fun intensityAllowed(): Boolean = runCatching {
            client().features.getFeatureStatus(HealthConnectFeatures.FEATURE_ACTIVITY_INTENSITY) ==
                HealthConnectFeatures.FEATURE_STATUS_AVAILABLE &&
                HealthPermissions.INTENSITY in client().permissionController.getGrantedPermissions()
        }.getOrDefault(false)
    }
}
