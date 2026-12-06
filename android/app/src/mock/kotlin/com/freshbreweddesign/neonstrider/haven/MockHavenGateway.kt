package com.freshbreweddesign.neonstrider.haven

import android.content.Context
import androidx.health.connect.client.records.ExerciseSessionRecord
import androidx.health.connect.client.records.Record
import com.freshbreweddesign.neonstrider.bio.HealthAvailability
import com.freshbreweddesign.neonstrider.bio.HealthExtra
import com.freshbreweddesign.neonstrider.bio.HealthPermissions
import com.freshbreweddesign.neonstrider.bio.HealthPort
import com.freshbreweddesign.neonstrider.bio.HealthStore
import com.freshbreweddesign.neonstrider.bio.SessionSpan
import com.freshbreweddesign.neonstrider.strava.MockStravaUploads
import java.time.Instant
import kotlin.reflect.KClass

/**
 * DATA_HAVEN with no native library and no network: the Labs switch, a fake
 * Google sign-in, a scanned project and email sign-in (`wrong@example.com`
 * is refused), and [SampleHaven]'s walks after the first sync, marked on
 * Strava once the mock Strava has sent them.
 */
class MockHavenGateway(private val uploads: MockStravaUploads = MockStravaUploads()) : HavenGateway {
    override val fake = true
    override val googleClientId: String = "mock"

    private var s = HavenState.OFF.copy(builtIn = true, project = ProjectKind.BUILT_IN)
    private var synced = false
    private val waiting = mutableListOf<String>()
    private val done = mutableSetOf<String>()

    override fun state(): HavenState = s.copy(
        account = when {
            !s.labsOn -> Account.OFF
            s.email != null -> Account.SIGNED_IN
            else -> Account.SIGNED_OUT
        },
        pulledWalks = if (synced) SampleHaven.walks.count { !it.recordedHere } else 0,
        bioFeedWaiting = waiting.size,
    )

    override fun setLabs(on: Boolean): String? {
        s = s.copy(labsOn = on)
        return null
    }

    override fun useScannedProject(payload: String): String? {
        s = s.copy(project = ProjectKind.OWN, ownProjectId = "my-walks-1234", email = null)
        return null
    }

    override fun useBuiltIn(): String? {
        s = s.copy(project = ProjectKind.BUILT_IN, ownProjectId = null, email = null)
        return null
    }

    override fun signInGoogle(idToken: String): String? = signIn("walker@example.com")

    override fun signInPassword(email: String, password: String): String? =
        if (email.trim() == "wrong@example.com" || password.isEmpty()) {
            "Firebase did not take the email or password."
        } else {
            signIn(email.trim())
        }

    private fun signIn(email: String): String? {
        if (!s.labsOn) return "Switch DATA_HAVEN on in Labs first."
        s = s.copy(email = email, error = null)
        return null
    }

    override fun signOut() {
        s = s.copy(email = null, syncLine = null)
    }

    override fun sync(): String? {
        if (s.email == null) return null
        if (!synced && s.bioFeedOn) waiting += SampleHaven.walks.map { it.cloudId }
        synced = true
        s = s.copy(syncLine = "Synced at 14:05.", walksRev = s.walksRev + 1)
        return null
    }

    override fun walks(): List<WalkEntry> = if (synced) uploads.mark(SampleHaven.walks) else emptyList()

    override fun totals(): HavenTotals = if (synced) SampleHaven.totals else HavenTotals()

    override fun programPicks(limit: Int): List<QuickProgram> = SampleHaven.programs.take(limit)

    /** The PC's reminder after the first sync; MARK SERVICED starts it over and waits for the next. */
    private var belt: BeltService = SampleHaven.belt

    override fun beltService(): BeltService? = if (synced) belt else null

    override fun markServiced(): String? {
        belt = BeltService(due = false, progress = 0f, line = "0 of 200 km · 0 of 90 days", waiting = s.email == null)
        return null
    }

    override fun setBioFeed(on: Boolean): String? {
        s = s.copy(bioFeedOn = on)
        return null
    }

    override fun bioFeedWork(limit: Int): BioFeedWork =
        BioFeedWork(waiting.take(limit).map { SampleHaven.healthWalk(it) }, emptyList())

    override fun bioFeedRange(fromMs: Long, toMs: Long): List<String> =
        walks().filter { it.startMs in fromMs until toMs }.sortedBy { it.startMs }.map { it.cloudId }

    override fun bioFeedWalk(cloudId: String): HealthWalk? =
        walks().firstOrNull { it.cloudId == cloudId }?.let { SampleHaven.healthWalk(cloudId) }

    override fun bioFeedDone(sent: List<String>, deleted: List<String>) {
        waiting.removeAll(sent)
        waiting.removeAll(deleted)
        done += sent
        if (sent.isNotEmpty()) s = s.copy(bioFeedLast = "Last walk sent: NEON STRIDER // 2.41 KM UPLINK, 3 Dec.")
    }
}

/** Health Connect faked: installed, with nothing allowed until ALLOW. */
class FakeHealthPort : HealthPort {
    override val fake = true
    private var allowed = emptySet<String>()
    val records = mutableMapOf<String, Record>()

    override fun availability() = HealthAvailability.AVAILABLE

    override suspend fun granted(): Set<String> = allowed

    override fun grantAll() {
        allowed = HealthPermissions.NEEDED + HealthExtra.entries.map { it.permission }
    }

    override suspend fun optionalMissing(): Boolean =
        allowed.isNotEmpty() && !allowed.containsAll(HealthExtra.entries.map { it.permission })

    override fun store(): HealthStore = object : HealthStore {
        override suspend fun extrasAllowed(): Set<HealthExtra> =
            HealthExtra.entries.filter { it.permission in allowed }.toSet()

        override suspend fun upsert(records: List<Record>) {
            records.forEach { this@FakeHealthPort.records[it.metadata.clientRecordId ?: ""] = it }
        }

        override suspend fun delete(type: KClass<out Record>, clientIds: List<String>) {
            clientIds.forEach { records.remove(it) }
        }

        /** Only the mock's own walks: no watch writes to the fake. */
        override suspend fun sessions(from: Instant, to: Instant): List<SessionSpan> =
            records.values.filterIsInstance<ExerciseSessionRecord>()
                .filter { it.endTime > from && it.startTime < to }
                .map { SessionSpan(it.startTime, it.endTime, it.exerciseType, ours = true, clientId = it.metadata.clientRecordId) }
    }
}

@Suppress("UNUSED_PARAMETER")
fun createHavenGateway(context: Context? = null): HavenGateway = MockHavenGateway(MockStravaUploads.app)

@Suppress("UNUSED_PARAMETER")
fun createHealthPort(context: Context? = null): HealthPort = FakeHealthPort()

/** BIO_FEED's background pass faked (#614): whether it would be scheduled, and each change. */
class FakeBioFeedScheduler : BioFeedScheduler {
    var on = false
        private set
    val calls = mutableListOf<Boolean>()

    override fun set(on: Boolean) {
        this.on = on
        calls += on
    }
}

@Suppress("UNUSED_PARAMETER")
fun createBioFeedScheduler(context: Context? = null): BioFeedScheduler = FakeBioFeedScheduler()
