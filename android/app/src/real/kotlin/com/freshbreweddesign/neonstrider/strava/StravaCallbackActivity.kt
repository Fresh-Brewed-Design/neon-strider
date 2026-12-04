package com.freshbreweddesign.neonstrider.strava

import android.app.Activity
import android.content.Intent
import android.os.Bundle
import com.freshbreweddesign.neonstrider.MainActivity

/**
 * Strava's redirect after its sign-in (`neonstrider://localhost/strava`):
 * hands the address to the STRAVA panel and brings the app back. neon-core
 * checks its `state` before anything is traded, so a stray link does nothing.
 */
class StravaCallbackActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        intent?.data?.toString()?.let(StravaRedirects::post)
        startActivity(
            Intent(this, MainActivity::class.java)
                .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP or Intent.FLAG_ACTIVITY_SINGLE_TOP),
        )
        finish()
    }
}
