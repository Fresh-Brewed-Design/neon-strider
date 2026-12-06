package com.freshbreweddesign.neonstrider.haven

/**
 * The door between the UI and DATA_HAVEN (#556) and BIO_FEED (#557). The
 * `real` flavor implements it over neon-core's `Haven` (UniFFI): the
 * account, the pull of every device's walks into the phone's database,
 * History's totals and the walks for Health Connect all live in Rust. The
 * `mock` flavor fakes it in Kotlin, so the screens run with no native
 * library. Each flavor's `createHavenGateway()` picks its own.
 *
 * Calls that wait on the network ([signInGoogle], [signInPassword], [sync])
 * block: call them off the main thread.
 */
interface HavenGateway {
    /** The flavor fakes the account, the walks and Google: no Credential Manager or scanner. */
    val fake: Boolean

    /** The built-in project's Web OAuth client for Credential Manager, or null without one. */
    val googleClientId: String?

    fun state(): HavenState

    /** A code scanned from the PC's SHOW QR. Null when taken, else why not in words. */
    fun useScannedProject(payload: String): String?

    /** USE BUILT-IN. Null when done, else why not in words. */
    fun useBuiltIn(): String?

    /** Firebase sign-in with Credential Manager's Google ID token. Null when signed in. */
    fun signInGoogle(idToken: String): String?

    /** Email and password sign-in to your own project. Null when signed in. */
    fun signInPassword(email: String, password: String): String?

    fun signOut()

    /** One pass: the phone's walks go up, then the pull. Null when it went through, else why not in words. */
    fun sync(): String?

    /** History: the walks on the phone, newest first. */
    fun walks(): List<WalkEntry>

    fun totals(): HavenTotals

    /** The quick start widget's programs: the one run last first, at most [limit]. */
    fun programPicks(limit: Int): List<QuickProgram>

    /** The PC's belt reminder over every walk here (#561), or null until DATA_HAVEN brought its service date. */
    fun beltService(): BeltService?

    /** MARK SERVICED: the service date is now, here and, after the next sync, on the PC. Null when saved. */
    fun markServiced(): String?

    /** BIO_FEED's switch. Null when saved, else why not in words. */
    fun setBioFeed(on: Boolean): String?

    fun bioFeedWork(limit: Int): BioFeedWork

    /** The walks that started in `[fromMs, toMs)`, oldest first. */
    fun bioFeedRange(fromMs: Long, toMs: Long): List<String>

    fun bioFeedWalk(cloudId: String): HealthWalk?

    /** Health Connect took these sends and deletes. */
    fun bioFeedDone(sent: List<String>, deleted: List<String>)
}

/** Where the account stands: neon-core's `HavenAccount`. */
enum class Account { NOT_CONFIGURED, SIGNED_OUT, SIGNED_IN }

/** Which project is in use: neon-core's `HavenProject`. */
enum class ProjectKind { NONE, BUILT_IN, OWN }

/** DATA_HAVEN and BIO_FEED as neon-core words them (`HavenView`). */
data class HavenState(
    val account: Account,
    val project: ProjectKind,
    /** The build carries the built-in project. */
    val builtIn: Boolean,
    val ownProjectId: String?,
    val email: String?,
    val syncing: Boolean,
    val syncLine: String?,
    val error: String?,
    val pulledWalks: Int,
    /** The phone's walks waiting to upload (#559). */
    val uploadWaiting: Int = 0,
    /** Changes whenever a pull changed the walks (History reloads). */
    val walksRev: Int,
    val bioFeedOn: Boolean,
    val bioFeedWaiting: Int,
    val bioFeedLast: String?,
) {
    companion object {
        val OFF = HavenState(
            account = Account.SIGNED_OUT,
            project = ProjectKind.NONE,
            builtIn = false,
            ownProjectId = null,
            email = null,
            syncing = false,
            syncLine = null,
            error = null,
            pulledWalks = 0,
            walksRev = 0,
            bioFeedOn = false,
            bioFeedWaiting = 0,
            bioFeedLast = null,
        )
    }
}

/** One walk in History. */
data class WalkEntry(
    val cloudId: String,
    val startMs: Long,
    val durationS: Long,
    val distanceM: Double,
    val steps: Double,
    val calories: Double,
    /** The device that recorded it; empty while its name is unknown. */
    val fromDevice: String,
    /** Recorded on the phone itself (#559). */
    val recordedHere: Boolean = false,
    /** On Strava, waiting for the phone's auto-sync, or neither (#582). */
    val strava: StravaMark = StravaMark.NONE,
    /** Average speed, km/h; 0 when unknown. */
    val avgSpeedKmh: Double = 0.0,
    /** ALTITUDE_GAIN: metres climbed. */
    val climbM: Double = 0.0,
)

/** A walk's Strava state: neon-core's `WalkStrava`. */
enum class StravaMark { NONE, WAITING, UPLOADED }

/** DAILY_TOTAL and this week, from neon-core. */
data class HavenTotals(
    val todayM: Double = 0.0,
    val todayS: Long = 0,
    val weekM: Double = 0.0,
    val weekS: Long = 0,
    val weekWalks: Int = 0,
    /** LIFETIME_ODOMETER: every walk here, metres. */
    val lifetimeM: Double = 0.0,
    /** The last 7 local days, oldest first and today last, metres each (the week widget, #564). */
    val daysM: List<Double> = emptyList(),
    /** DAILY_QUOTA's km target from the PC, null while off. */
    val quotaKm: Double? = null,
)

/** A program on the quick start widget (#564): neon-core's `ProgramPick`. */
data class QuickProgram(
    val id: Int,
    val name: String,
    val lastRun: Boolean,
    /** The Programs row's line: "45 min · 4 steps · ≈3.1 km". */
    val detail: String = "",
    /** PROGRAM_TALLY (#583): joined walks that ran it, counted as the PC counts them. */
    val walks: Int = 0,
    val meters: Double = 0.0,
    /** End of the newest of those walks; null for a program never run. */
    val lastEndMs: Long? = null,
)

/** BELT_SERVICE: neon-core's `BeltReminder`, the PC's belt reminder. */
data class BeltService(
    val due: Boolean,
    /** The larger of the usage and time shares; 1 or more is due. */
    val progress: Float,
    /** Rust's line: what counts against what, "142 of 200 km · 41 of 90 days". */
    val line: String,
    /** MARK SERVICED pressed here, waiting for the next sync. */
    val waiting: Boolean = false,
)

data class HeartPoint(val atMs: Long, val bpm: Long)

/** A moderate (3+ METs) or vigorous (6+) stretch of a walk: neon-core's `IntensitySpan`. */
data class ActiveSpan(val startMs: Long, val endMs: Long, val vigorous: Boolean)

/** One belt speed reading, calibrated km/h: neon-core's `SpeedReading`. */
data class SpeedPoint(val atMs: Long, val kmh: Double)

/** A stretch of a walk that climbed, with the metres it rose: neon-core's `ClimbSpan`. */
data class ClimbSpan(val startMs: Long, val endMs: Long, val metres: Double)

/** A walking or belt-still part of a walk: neon-core's `WalkSegment`. */
data class WalkPart(val startMs: Long, val endMs: Long, val paused: Boolean)

/** A walk as BIO_FEED sends it: neon-core's `WalkExport`. */
data class HealthWalk(
    val cloudId: String,
    /** The walk's `updatedAtMs` in the cloud: the records' clientRecordVersion. */
    val version: Long,
    val startMs: Long,
    val endMs: Long,
    val title: String,
    val distanceM: Double,
    val steps: Long,
    val calories: Double,
    val heart: List<HeartPoint>,
    /** Its moderate and vigorous stretches, for Health Connect's activity intensity. */
    val active: List<ActiveSpan> = emptyList(),
    /** The belt's speed through the walk, for Health Connect's speed series. */
    val speed: List<SpeedPoint> = emptyList(),
    /** Its climbing stretches, for Health Connect's elevation gained. */
    val climbs: List<ClimbSpan> = emptyList(),
    /** Walking and belt-still parts, end to end: the session's segments. */
    val parts: List<WalkPart> = emptyList(),
    /** The session's notes: the programs it ran and its climb, in plain words. */
    val notes: String = "",
)

data class BioFeedWork(val send: List<HealthWalk>, val delete: List<String>)
