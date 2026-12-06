package com.freshbreweddesign.neonstrider.bio

import androidx.health.connect.client.records.ExerciseSessionRecord
import java.time.Duration
import java.time.Instant

/** One exercise session in Health Connect, reduced to what [SameWalk] reads. */
data class SessionSpan(
    val start: Instant,
    val end: Instant,
    val exerciseType: Int,
    /** Written by Neon Strider itself (its package is the record's data origin). */
    val ours: Boolean,
    val clientId: String? = null,
)

/**
 * Whether another app already put a walk in Health Connect: a watch that
 * recorded the same treadmill walk (Garmin Connect writes its activities
 * there) makes a second session of the same minutes. BIO_FEED leaves the walk
 * to that app rather than add a duplicate, and takes its own copy back when
 * the other app's arrives later. A pure function of the sessions, so the JVM
 * tests run it; the Strava side has the same rule in neon-core's
 * `strava_plan::find_duplicate`.
 */
object SameWalk {
    /**
     * Another app's session covering at least this share of the walk's time
     * is the same walk, wherever it starts. Half, so two walks back to back
     * stay two.
     */
    const val OVERLAP = 0.5

    /** How far around a walk the read looks, so a long watch recording that began well before it is found. */
    val READ_PAD: Duration = Duration.ofHours(12)

    /** How far back each BIO_FEED pass looks for a walk another app sent after BIO_FEED did. */
    val LOOK_BACK: Duration = Duration.ofDays(3)

    /** On foot, or a workout another app could not name: a session over a treadmill walk is that walk. */
    val ON_FOOT = setOf(
        ExerciseSessionRecord.EXERCISE_TYPE_WALKING,
        ExerciseSessionRecord.EXERCISE_TYPE_RUNNING,
        ExerciseSessionRecord.EXERCISE_TYPE_RUNNING_TREADMILL,
        ExerciseSessionRecord.EXERCISE_TYPE_HIKING,
        ExerciseSessionRecord.EXERCISE_TYPE_OTHER_WORKOUT,
    )

    /** The share of [start]..[end] that [other] covers, 0 to 1. */
    fun coveredShare(other: SessionSpan, start: Instant, end: Instant): Double {
        val length = Duration.between(start, end).toMillis()
        if (length <= 0) return 0.0
        val from = maxOf(other.start, start)
        val to = minOf(other.end, end)
        return maxOf(0L, Duration.between(from, to).toMillis()).toDouble() / length
    }

    /** Another app's session that is this walk, or null. */
    fun recordedElsewhere(start: Instant, end: Instant, sessions: List<SessionSpan>): SessionSpan? =
        sessions.firstOrNull { !it.ours && it.exerciseType in ON_FOOT && coveredShare(it, start, end) >= OVERLAP }

    /** The cloud id in a walk session's clientRecordId (`neon-strider:<cloud_id>:session`), or null. */
    fun cloudId(clientId: String?): String? {
        val prefix = "neon-strider:"
        val suffix = ":" + HealthRecords.Kind.SESSION.tag
        if (clientId == null || !clientId.startsWith(prefix) || !clientId.endsWith(suffix)) return null
        return clientId.substring(prefix.length, clientId.length - suffix.length).takeIf { it.isNotEmpty() }
    }

    /** The cloud ids of Neon Strider's walks in [sessions] that another app's session also holds. */
    fun walksToTakeBack(sessions: List<SessionSpan>): List<String> =
        sessions
            .filter { it.ours && recordedElsewhere(it.start, it.end, sessions) != null }
            .mapNotNull { cloudId(it.clientId) }
            .distinct()
}
