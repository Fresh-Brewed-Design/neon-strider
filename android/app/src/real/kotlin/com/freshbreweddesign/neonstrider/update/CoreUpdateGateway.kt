package com.freshbreweddesign.neonstrider.update

import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.core.checkPhoneUpdate

/** The update check over neon-core's `check_phone_update`: GitHub's newest release (#562). */
class CoreUpdateGateway : UpdateGateway {
    override fun check(installed: String): Result<UpdateFound> = try {
        val u = checkPhoneUpdate(installed)
        Result.success(UpdateFound(u.version, u.newer, u.apkUrl, u.pageUrl, u.line))
    } catch (e: CoreException.Refused) {
        Result.failure(IllegalStateException(e.reason))
    }
}

fun createUpdateGateway(): UpdateGateway = CoreUpdateGateway()
