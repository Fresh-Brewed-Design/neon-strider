package com.freshbreweddesign.neonstrider.haven

import android.content.Context
import com.freshbreweddesign.neonstrider.BuildConfig
import com.freshbreweddesign.neonstrider.bio.HealthConnectPort
import com.freshbreweddesign.neonstrider.bio.HealthPort
import com.freshbreweddesign.neonstrider.core.BuiltInProject
import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.core.Haven
import com.freshbreweddesign.neonstrider.core.HavenAccount
import com.freshbreweddesign.neonstrider.core.HavenProject
import com.freshbreweddesign.neonstrider.core.HavenView
import com.freshbreweddesign.neonstrider.core.WalkExport
import com.freshbreweddesign.neonstrider.core.WalkStrava

/**
 * DATA_HAVEN and BIO_FEED over neon-core's `Haven` (UniFFI): the account,
 * the pull into the phone's database (the one `Deck` opens) and the walks
 * for Health Connect are Rust's. The stored sign-in goes to
 * [KeystoreSecrets]. The built-in project comes from the build config
 * (docs/android.md); without it only your own project is offered.
 */
class CoreHavenGateway(context: Context) : HavenGateway {
    private val haven: Haven = Haven(context.applicationContext.filesDir.path, builtIn(), KeystoreSecrets(context))

    override val fake = false

    override val googleClientId: String? =
        BuildConfig.GOOGLE_WEB_CLIENT_ID.takeIf { it.isNotBlank() && builtIn() != null }

    override fun state(): HavenState = haven.view().toApp()

    override fun setLabs(on: Boolean): String? = act { haven.setLabs(on) }

    override fun useScannedProject(payload: String): String? = act { haven.useScannedProject(payload) }

    override fun useBuiltIn(): String? = act { haven.useBuiltIn() }

    override fun signInGoogle(idToken: String): String? = act { haven.signInGoogle(idToken) }

    override fun signInPassword(email: String, password: String): String? =
        act { haven.signInPassword(email, password) }

    override fun signOut() = haven.signOut()

    override fun sync(): String? = act { haven.sync() }

    override fun walks(): List<WalkEntry> = haven.walks().map {
        WalkEntry(
            it.cloudId,
            it.startMs,
            it.durationS,
            it.distanceM,
            it.steps,
            it.calories,
            it.fromDevice,
            it.recordedHere,
            when (it.strava) {
                WalkStrava.NONE -> StravaMark.NONE
                WalkStrava.WAITING -> StravaMark.WAITING
                WalkStrava.UPLOADED -> StravaMark.UPLOADED
            },
            avgSpeedKmh = it.avgSpeedKmh,
            climbM = it.climbM,
        )
    }

    override fun totals(): HavenTotals = haven.totals().let {
        HavenTotals(it.todayM, it.todayS, it.weekM, it.weekS, it.weekWalks.toInt(), it.lifetimeM, it.daysM, it.quotaKm)
    }

    override fun programPicks(limit: Int): List<QuickProgram> =
        haven.programPicks(limit.toUInt()).map { QuickProgram(it.id.toInt(), it.name, it.lastRun) }

    override fun beltService(): BeltService? = haven.beltReminder()?.let {
        BeltService(due = it.due, progress = it.progress, line = it.line, waiting = it.waiting)
    }

    override fun markServiced(): String? = act { haven.beltMarkServiced() }

    override fun setBioFeed(on: Boolean): String? = act { haven.setBioFeed(on) }

    override fun bioFeedWork(limit: Int): BioFeedWork = haven.bioFeedWork(limit.toUInt()).let { w ->
        BioFeedWork(w.send.map { it.toApp() }, w.delete)
    }

    override fun bioFeedRange(fromMs: Long, toMs: Long): List<String> = haven.bioFeedRange(fromMs, toMs)

    override fun bioFeedWalk(cloudId: String): HealthWalk? = haven.bioFeedWalk(cloudId)?.toApp()

    override fun bioFeedDone(sent: List<String>, deleted: List<String>) = haven.bioFeedDone(sent, deleted)

    /** Run [call]; null when the core took it, else its refusal in words. */
    private fun act(call: () -> Unit): String? =
        try {
            call()
            null
        } catch (e: CoreException.Refused) {
            e.reason
        }

    private companion object {
        fun builtIn(): BuiltInProject? =
            if (BuildConfig.FIREBASE_PROJECT_ID.isBlank() || BuildConfig.FIREBASE_API_KEY.isBlank()) {
                null
            } else {
                BuiltInProject(BuildConfig.FIREBASE_PROJECT_ID, BuildConfig.FIREBASE_API_KEY, BuildConfig.FIRESTORE_DATABASE_ID)
            }
    }
}

internal fun HavenView.toApp() = HavenState(
    labsOn = labsOn,
    account = when (account) {
        HavenAccount.OFF -> Account.OFF
        HavenAccount.NOT_CONFIGURED -> Account.NOT_CONFIGURED
        HavenAccount.SIGNED_OUT -> Account.SIGNED_OUT
        HavenAccount.SIGNED_IN -> Account.SIGNED_IN
    },
    project = when (project) {
        HavenProject.NONE -> ProjectKind.NONE
        HavenProject.BUILT_IN -> ProjectKind.BUILT_IN
        HavenProject.OWN -> ProjectKind.OWN
    },
    builtIn = builtIn,
    ownProjectId = ownProjectId,
    email = email,
    syncing = syncing,
    syncLine = syncLine,
    error = error,
    pulledWalks = pulledWalks.toInt(),
    uploadWaiting = uploadWaiting.toInt(),
    walksRev = walksRev.toInt(),
    bioFeedOn = bioFeedOn,
    bioFeedWaiting = bioFeedWaiting.toInt(),
    bioFeedLast = bioFeedLast,
)

internal fun WalkExport.toApp() = HealthWalk(
    cloudId = cloudId,
    version = version,
    startMs = startMs,
    endMs = endMs,
    title = title,
    distanceM = distanceM,
    steps = steps,
    calories = calories,
    heart = heart.map { HeartPoint(it.atMs, it.bpm.toLong()) },
    active = active.map { ActiveSpan(it.startMs, it.endMs, it.vigorous) },
    speed = speed.map { SpeedPoint(it.atMs, it.kmh) },
    climbs = climbs.map { ClimbSpan(it.startMs, it.endMs, it.metres) },
    parts = segments.map { WalkPart(it.startMs, it.endMs, it.paused) },
    notes = notes,
)

/**
 * One gateway, and so one `Haven`, per process: the screens and BIO_FEED's
 * background pass (#614) share its one-pass-at-a-time lock and read budget.
 */
fun createHavenGateway(context: Context): HavenGateway = synchronized(SharedHaven) {
    SharedHaven.gateway ?: CoreHavenGateway(context.applicationContext).also { SharedHaven.gateway = it }
}

private object SharedHaven {
    var gateway: CoreHavenGateway? = null
}

fun createHealthPort(context: Context): HealthPort = HealthConnectPort(context)

fun createBioFeedScheduler(context: Context): BioFeedScheduler = WorkBioFeedScheduler(context)
