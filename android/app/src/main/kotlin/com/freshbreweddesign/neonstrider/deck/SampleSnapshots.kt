package com.freshbreweddesign.neonstrider.deck

/**
 * Fake snapshots: what the mock flavor starts from and what the Compose
 * previews show. Kept in `main` so previews work in either flavor.
 */
object SampleSnapshots {
    /** The heart rate sensors a fake scan hears; declared first, since the walk samples read them. */
    val foundSensors = listOf(
        HeartSensor(id = "D1:5E:A5:E0:00:01", name = "Forerunner 265"),
        HeartSensor(id = "D1:5E:A5:E0:00:02", name = "Heart rate sensor"),
    )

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
        programMessage = null,
    )

    /** Linked, belt still, no walk. */
    val idle = offline.copy(
        link = LinkState(connected = true, awaitingFirstFrame = false),
        calibration = SampleCalibration.ready,
        diagnostics = SampleDiagnostics.learned,
    )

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
        walk = WalkState(
            active = true,
            durationS = 23 * 60 + 41L,
            distanceM = 1384.0,
            steps = 2412.0,
            climbM = 18.4,
            calories = 96.0,
            cadenceSpm = 102,
        ),
        heart = Hearts.reading(104),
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
        heart = Hearts.reading(121),
    )

    /** Post-meal in its only step, 6:12 left. */
    val programOneStep = programRunning.copy(
        belt = programRunning.belt.copy(speedKmh = 4.0f, inclineLevel = 5, inclinePct = 5f),
        program = programRunning.program?.copy(
            id = 1,
            name = "Post-meal",
            stepIndex = 0,
            stepCount = 1,
            secondsRemaining = 372,
            programSecondsRemaining = 372,
            speedKmh = 4.0f,
            inclinePct = 5f,
            kindLabel = "WALK",
        ),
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
        val idle = PhoneLink.OFF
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

    /** HEART_LINK in each state, in neon-core's words (`pocket_heart.rs`). */
    object Hearts {
        val idle = HeartLink.OFF
        val found = idle.copy(found = foundSensors)
        val waiting = idle.copy(
            phase = HeartPhase.WAITING,
            word = "WAITING",
            message = listOf("Waiting for heart rate.", "On a Garmin watch, start an activity or turn on Broadcast Heart Rate."),
            sensor = foundSensors[0],
        )
        val nothingFound = idle.copy(
            problem = listOf("No heart rate sensor found.", "On a watch, switch on Broadcast Heart Rate."),
        )

        /** Linked to the watch and reading [bpm], with a maximum synced from the PC. */
        fun reading(bpm: Int) = idle.copy(
            phase = HeartPhase.CONNECTED,
            word = "LINKED",
            message = listOf("Reading heart rate from the sensor."),
            sensor = foundSensors[0],
            found = foundSensors,
            bpm = bpm,
            maxBpm = 185,
        )
    }

    /** The desktop's seeded programs, by name. */
    val programs = listOf(
        ProgramEntry(
            1,
            "Workday",
            "5\u00a0min every 20\u00a0min · 3.0\u00a0km/h · 5.0% · ≈0.3\u00a0km a cycle",
            "Five easy minutes every 20 keep your body online.",
            lastRun = true,
        ),
        ProgramEntry(3, "Focus", "Continuous · 2.0\u00a0km/h · 0.0%", "A slow, flat walk keeps typing and thinking steady."),
        ProgramEntry(
            5,
            "Brisk",
            "30\u00a0min · 5.0\u00a0km/h · 0.0% · ≈2.5\u00a0km",
            "Thirty brisk minutes count toward a weekly 150 of moderate activity.",
        ),
        ProgramEntry(
            6,
            "VO2 max",
            "36\u00a0min · 10\u00a0steps · ≈2.9\u00a0km · heart zone · pulse end",
            "Four hard climbs train VO2 max and heart rate ends the walk.",
        ),
        ProgramEntry(
            7,
            "Interval walk",
            "35\u00a0min · 11\u00a0steps · ≈2.7\u00a0km",
            "Five rounds alternate three brisk minutes with three easy ones.",
        ),
        ProgramEntry(
            8,
            "Zone 2",
            "50\u00a0min · 3\u00a0steps · ≈3.6\u00a0km · heart zone · pulse end",
            "Speed and incline follow your pulse to hold zone 2 for 40 minutes.",
        ),
    )

    /** The desktop's seeded programs as saved (`seed_programs`), for the mock's editor. */
    val plans: List<ProgramPlan> = run {
        val walk = { minutes: Float?, kmh: Float, pct: Float -> PlanStep(minutes, kmh, pct, kind = StepKind.WALK) }
        val climbZone = HeartZone(85f, 95f)
        val vo2 = buildList {
            add(PlanStep(5f, 4.5f, 0f, kind = StepKind.WARM_UP))
            repeat(4) {
                add(PlanStep(4f, 6.0f, 10f, zone = climbZone, kind = StepKind.INTERVAL))
                add(PlanStep(3f, 4.0f, 0f, kind = StepKind.REST))
            }
            add(PlanStep(3f, 3.0f, 0f, kind = StepKind.COOL_DOWN, pulseEndPct = 60f))
        }
        val interval = buildList {
            add(PlanStep(5f, 4.0f, 0f, kind = StepKind.WARM_UP))
            repeat(5) {
                add(PlanStep(3f, 6.0f, 5f, kind = StepKind.INTERVAL))
                add(PlanStep(3f, 3.5f, 0f, kind = StepKind.REST))
            }
        }
        val zone2 = listOf(
            PlanStep(5f, 4.5f, 0f, kind = StepKind.WARM_UP),
            PlanStep(40f, 4.5f, 4f, zone = HeartZone(70f, 75f, ZoneTrim.BOTH, ZoneReach.FULL), kind = StepKind.WALK),
            PlanStep(5f, 3.0f, 0f, kind = StepKind.COOL_DOWN, pulseEndPct = 60f),
        )
        listOf(
            ProgramPlan(1, "Workday", listOf(walk(5f, 3.0f, 5f)), 20f, programs[0].note),
            ProgramPlan(3, "Focus", listOf(walk(null, 2.0f, 0f)), null, programs[1].note),
            ProgramPlan(5, "Brisk", listOf(walk(30f, 5.0f, 0f)), null, programs[2].note),
            ProgramPlan(6, "VO2 max", vo2, null, programs[3].note),
            ProgramPlan(7, "Interval walk", interval, null, programs[4].note),
            ProgramPlan(8, "Zone 2", zone2, null, programs[5].note),
        )
    }
}
