package com.freshbreweddesign.neonstrider.deck

import com.freshbreweddesign.neonstrider.core.DeckProfileView
import com.freshbreweddesign.neonstrider.core.TrafficSnapshot

/** DECK_PROFILE in the app's own types. */
fun DeckProfileView.toApp(): DeckProfileUi = DeckProfileUi(
    learned = learned.toInt(),
    floorKmh = floorKmh,
    ceilingKmh = ceilingKmh,
    skippedKmh = skippedKmh,
    learnedLevels = learnedLevels.toInt(),
    ceilingLevel = ceilingLevel?.toInt(),
    skippedLevels = skippedLevels.map { it.toInt() and 0xFF },
    linked = linked,
)

/** The traffic recorder in the app's own types. */
fun TrafficSnapshot.toApp(): TrafficUi = TrafficUi(
    recording = recording,
    fileName = fileName,
    filePath = filePath,
    packets = packets.toInt(),
    bytes = bytes.toLong(),
    elapsedS = elapsedS.toInt(),
    stopReason = stopReason,
)
