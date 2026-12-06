package com.freshbreweddesign.neonstrider.update

/** The update check faked: a newer sample release with its APK, and no network. */
class MockUpdateGateway(private val found: Result<UpdateFound> = Result.success(SAMPLE)) : UpdateGateway {
    var checks = 0
        private set

    override fun check(installed: String): Result<UpdateFound> {
        checks++
        return found
    }

    companion object {
        val SAMPLE = UpdateFound(
            version = "9.9.0",
            newer = true,
            apkUrl = "https://github.com/Fresh-Brewed-Design/neon-strider/releases/download/v9.9.0/neon-strider-9.9.0.apk",
            pageUrl = "https://github.com/Fresh-Brewed-Design/neon-strider/releases/tag/v9.9.0",
            line = "UPDATE READY // v9.9.0. Download it, then open it to install.",
        )
    }
}

fun createUpdateGateway(): UpdateGateway = MockUpdateGateway()
