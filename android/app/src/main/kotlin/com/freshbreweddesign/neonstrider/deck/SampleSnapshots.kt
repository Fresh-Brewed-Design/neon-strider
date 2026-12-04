package com.freshbreweddesign.neonstrider.deck

/**
 * Fake snapshots: what the mock flavor starts from and what the Compose
 * previews show. Kept in `main` so previews work in either flavor.
 */
object SampleSnapshots {
    private val stillBelt = BeltState(
        status = BeltStatus.STOPPED,
        speedKmh = 0f,
        inclineLevel = 0,
        inclinePct = 0f,
        holdAutoStart = true,
        startRefusal = null,
    )
    private val noWalk = WalkState(active = false, durationS = 0, distanceM = 0.0, steps = 0.0)

    /** No treadmill linked: what the real flavor shows until Bluetooth lands. */
    val offline = DeckSnapshot(
        link = LinkState(connected = false, awaitingFirstFrame = false),
        belt = stillBelt,
        walk = noWalk,
        program = null,
        heartBpm = null,
        programMessage = null,
    )

    /** Linked, belt still, no walk. */
    val idle = offline.copy(link = LinkState(connected = true, awaitingFirstFrame = false))

    /** A manual walk 23 minutes in. */
    val walking = idle.copy(
        belt = stillBelt.copy(
            status = BeltStatus.RUNNING,
            speedKmh = 3.5f,
            inclineLevel = 2,
            inclinePct = 2f,
            holdAutoStart = false,
            keepScreenOn = true,
        ),
        walk = WalkState(active = true, durationS = 23 * 60 + 41L, distanceM = 1384.0, steps = 2412.0),
        heartBpm = 104,
    )

    /** Brisk on its second step, 3:12 left in it. */
    val programRunning = walking.copy(
        belt = walking.belt.copy(speedKmh = 5.0f, inclineLevel = 0, inclinePct = 0f),
        program = ProgramState(
            id = 5,
            name = "Brisk",
            stepIndex = 1,
            stepCount = 3,
            secondsRemaining = 192,
            paused = false,
            waiting = false,
            resting = false,
            speedKmh = 5.0f,
            inclinePct = 0f,
        ),
        heartBpm = 121,
    )

    /** Interval walk paused until GO: its next step would start a still belt. */
    val programWaiting = programRunning.copy(
        belt = programRunning.belt.copy(status = BeltStatus.PAUSED, speedKmh = 0f, holdAutoStart = true, keepScreenOn = false),
        program = programRunning.program?.copy(
            id = 7,
            name = "Interval walk",
            stepIndex = 2,
            stepCount = 11,
            secondsRemaining = null,
            paused = true,
            waiting = true,
            speedKmh = 6.0f,
        ),
        // neon-core's own words for the wait (`ProgramWait::headline`).
        programMessage = "BELT STILL // PRESS GO",
    )

    /** The treadmills a fake scan hears. */
    val foundDecks = listOf(
        FoundDeck(id = "C0:FF:EE:00:11:22", name = "FS-ARES", rssi = -58),
        FoundDeck(id = "C0:FF:EE:00:33:44", name = "FitShow treadmill", rssi = -81),
    )

    /**
     * The phone link in each state, in neon-core's words (`pocket.rs`), for
     * the previews and the mock.
     */
    object Links {
        val idle = PhoneLink.OFF.copy(labsOn = true, phase = PhoneLinkPhase.IDLE)
        val scanning = idle.copy(
            phase = PhoneLinkPhase.SCANNING,
            word = "SCANNING",
            plain = "looking for treadmills",
            found = foundDecks.take(1),
            busy = true,
        )
        val found = idle.copy(found = foundDecks)
        val linked = idle.copy(
            phase = PhoneLinkPhase.LINKED,
            word = "LINKED",
            plain = null,
            remembered = foundDecks[0],
            found = foundDecks,
            activeId = foundDecks[0].id,
        )
        val relinkBusy = idle.copy(
            phase = PhoneLinkPhase.RELINK,
            word = "RELINK 30S",
            plain = "treadmill offline",
            problem = listOf(
                "Your treadmill did not take the link.",
                "Your treadmill takes one link at a time.",
                "Close Neon Strider on your PC and try again.",
            ),
            remembered = foundDecks[0],
        )
        val bluetoothOff = idle.copy(
            phase = PhoneLinkPhase.BLUETOOTH_OFF,
            word = "BT OFF",
            plain = "phone Bluetooth off",
            problem = listOf("Bluetooth is off.", "Turn on Bluetooth in Android settings."),
            remembered = foundDecks[0],
        )
        val noPermission = idle.copy(
            phase = PhoneLinkPhase.NO_PERMISSION,
            plain = "Nearby devices not allowed",
            problem = listOf(
                "Nearby devices is off for Neon Strider.",
                "Allow Nearby devices in Android settings.",
            ),
        )
    }

    /** The desktop's seeded programs, by name. */
    val programs = listOf(
        ProgramEntry(1, "Workday"),
        ProgramEntry(3, "Focus"),
        ProgramEntry(5, "Brisk"),
        ProgramEntry(6, "VO2 max"),
        ProgramEntry(7, "Interval walk"),
    )
}
