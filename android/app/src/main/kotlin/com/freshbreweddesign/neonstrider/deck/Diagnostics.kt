package com.freshbreweddesign.neonstrider.deck

/**
 * Diagnostics on the phone (#561): the app's copy of neon-core's
 * `DeckProfileView` and `TrafficSnapshot`.
 */
data class Diagnostics(
    val deckProfile: DeckProfileUi,
    val traffic: TrafficUi,
) {
    companion object {
        val NONE = Diagnostics(DeckProfileUi.NONE, TrafficUi.NONE)
    }
}

/** DECK_PROFILE: what the linked treadmill taught about the speeds and levels it runs. */
data class DeckProfileUi(
    /** Speeds the deck has answered a target at. */
    val learned: Int,
    /** The deck's slowest and fastest speed, km/h, once seen. */
    val floorKmh: Float?,
    val ceilingKmh: Float?,
    /** Speeds asked that the deck changed or refused, km/h. */
    val skippedKmh: List<Float>,
    /** Incline levels the deck has answered a target at. */
    val learnedLevels: Int,
    /** The deck's top incline level, once seen. */
    val ceilingLevel: Int?,
    /** Incline levels asked that the deck changed or refused. */
    val skippedLevels: List<Int>,
    /** A treadmill is linked, so FORGET has one to forget. */
    val linked: Boolean,
) {
    companion object {
        val NONE = DeckProfileUi(0, null, null, emptyList(), 0, null, emptyList(), linked = false)
    }
}

/** The traffic recorder: the current or last recording. */
data class TrafficUi(
    val recording: Boolean,
    val fileName: String?,
    val filePath: String?,
    /** Packets sent plus frames received. */
    val packets: Int,
    val bytes: Long,
    val elapsedS: Int,
    /** Why the last recording stopped by itself or failed; null when the user stopped it. */
    val stopReason: String?,
) {
    companion object {
        val NONE = TrafficUi(false, null, null, 0, 0, 0, null)
    }
}

/** Sample Diagnostics for previews and the mock. */
object SampleDiagnostics {
    val learned = Diagnostics(
        deckProfile = DeckProfileUi(
            learned = 18,
            floorKmh = 0.6f,
            ceilingKmh = 4.0f,
            skippedKmh = listOf(1.5f),
            learnedLevels = 6,
            ceilingLevel = 12,
            skippedLevels = listOf(7),
            linked = true,
        ),
        traffic = TrafficUi.NONE,
    )

    val recording = learned.copy(
        traffic = TrafficUi(
            recording = true,
            fileName = "traffic-2026-12-06_09-14-02.jsonl",
            filePath = "/storage/emulated/0/Android/data/com.freshbreweddesign.neonstrider/files/traffic/traffic-2026-12-06_09-14-02.jsonl",
            packets = 812,
            bytes = 96_400,
            elapsedS = 64,
            stopReason = null,
        ),
    )
}
