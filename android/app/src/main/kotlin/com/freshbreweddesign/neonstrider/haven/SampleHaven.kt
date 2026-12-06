package com.freshbreweddesign.neonstrider.haven

/** Fake DATA_HAVEN states and walks for the previews and the mock flavor. */
object SampleHaven {
    /** 3 Dec 2026, 09:00 UTC. */
    private const val DAY_MS = 86_400_000L
    private const val BASE_MS = 1_796_288_400_000L

    val walks: List<WalkEntry> = listOf(
        WalkEntry("w5", BASE_MS + 8 * 3_600_000, 1_210, 1_160.0, 1_580.0, 71.0, "", recordedHere = true, strava = StravaMark.WAITING, avgSpeedKmh = 3.5),
        WalkEntry("w4", BASE_MS + 5 * 3_600_000, 1_930, 2_410.0, 3_120.0, 142.0, "Desk PC", strava = StravaMark.UPLOADED, avgSpeedKmh = 4.5, climbM = 36.2),
        WalkEntry("w3", BASE_MS, 2_700, 3_350.0, 4_380.0, 198.0, "Desk PC", avgSpeedKmh = 4.5, climbM = 8.6),
        WalkEntry("w2", BASE_MS - DAY_MS, 1_200, 1_480.0, 1_960.0, 88.0, "", avgSpeedKmh = 4.4),
        WalkEntry("w1", BASE_MS - 3 * DAY_MS, 3_600, 4_600.0, 5_990.0, 270.0, "Desk PC", avgSpeedKmh = 4.6, climbM = 61.0),
    )

    /** BELT_SERVICE 73 % of the PC's 200 km in. */
    val belt = BeltService(due = false, progress = 0.73f, line = "146 of 200 km · 41 of 90 days")

    val beltDue = BeltService(due = true, progress = 1.04f, line = "208 of 200 km · 63 of 90 days")

    val totals = HavenTotals(todayM = 5_760.0, todayS = 4_630, weekM = 11_840.0, weekS = 9_430, weekWalks = 4, lifetimeM = 412_600.0,
        daysM = listOf(2_410.0, 0.0, 3_350.0, 1_480.0, 0.0, 4_600.0, 5_760.0), quotaKm = 8.0)

    val programs = listOf(
        QuickProgram(2, "Workday", lastRun = true, detail = "5 min every 30 min · 3.0 km/h · 0.0% · ≈0.3 km a cycle",
            walks = 12, meters = 31_000.0, lastEndMs = System.currentTimeMillis() - 2 * 3_600_000L),
        QuickProgram(1, "Brisk", lastRun = false, detail = "30 min · 3 steps · ≈2.3 km",
            walks = 3, meters = 6_900.0, lastEndMs = System.currentTimeMillis() - 3 * 86_400_000L),
        QuickProgram(3, "VO2 max", lastRun = false, detail = "32 min · 9 steps · ≈2.6 km · heart zone · pulse end"),
    )

    val signedIn = HavenState.OFF.copy(
        account = Account.SIGNED_IN,
        project = ProjectKind.BUILT_IN,
        builtIn = true,
        email = "walker@example.com",
        syncLine = "Synced at 14:05.",
        pulledWalks = walks.count { !it.recordedHere },
        bioFeedOn = true,
        bioFeedLast = "Last walk sent: NEON STRIDER // 2.41 KM UPLINK, 3 Dec.",
    )

    val signedOut = HavenState.OFF.copy(account = Account.SIGNED_OUT, project = ProjectKind.BUILT_IN, builtIn = true)

    val ownSignedOut = HavenState.OFF.copy(
        account = Account.SIGNED_OUT,
        project = ProjectKind.OWN,
        builtIn = true,
        ownProjectId = "my-walks-1234",
    )

    val notConfigured = HavenState.OFF.copy(account = Account.NOT_CONFIGURED)

    /** A walk as BIO_FEED sends it, with a minute of heart rate. */
    fun healthWalk(cloudId: String = "w4", version: Long = 10) = HealthWalk(
        cloudId = cloudId,
        version = version,
        startMs = BASE_MS,
        endMs = BASE_MS + 1_930_000,
        title = "NEON STRIDER // 2.41 KM UPLINK",
        distanceM = 2_410.0,
        steps = 3_120,
        calories = 142.0,
        heart = (0 until 60).map { HeartPoint(BASE_MS + it * 1_000L, 110L + it % 5) },
        active = listOf(
            ActiveSpan(BASE_MS + 60_000, BASE_MS + 240_000, vigorous = false),
            ActiveSpan(BASE_MS + 240_000, BASE_MS + 300_000, vigorous = true),
        ),
        speed = (0 until 60).map { SpeedPoint(BASE_MS + it * 1_000L, if (it < 50) 4.5 else 0.0) },
        climbs = listOf(ClimbSpan(BASE_MS + 240_000, BASE_MS + 300_000, metres = 6.5)),
        parts = listOf(
            WalkPart(BASE_MS, BASE_MS + 1_900_000, paused = false),
            WalkPart(BASE_MS + 1_900_000, BASE_MS + 1_930_000, paused = true),
        ),
        notes = "Treadmill walk recorded by Neon Strider. Program: VO2 max.",
    )
}
