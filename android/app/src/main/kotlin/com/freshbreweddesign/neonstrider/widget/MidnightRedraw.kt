package com.freshbreweddesign.neonstrider.widget

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import java.time.Duration
import java.time.ZonedDateTime

/**
 * Redraws the widgets just after local midnight, so DAILY_TOTAL and LAST 7
 * DAYS start the new day at 0 instead of keeping yesterday's numbers until
 * the next walk or sync. One inexact alarm, set again by each [Widgets]
 * load (every widget draw in a new process, every refresh), so a reboot or
 * a killed process loses nothing: the launcher's first draw sets it again.
 * A change of the clock or the time zone redraws at once.
 */
object MidnightRedraw {
    /** A minute past midnight, so the day has turned in neon-core's local clock too. */
    val AFTER_MIDNIGHT: Duration = Duration.ofMinutes(1)

    /** The next redraw after [now]: the coming local midnight plus [AFTER_MIDNIGHT]. Pure, tested on the JVM. */
    fun nextAt(now: ZonedDateTime): ZonedDateTime {
        val today = now.toLocalDate().atStartOfDay(now.zone).plus(AFTER_MIDNIGHT)
        return if (now.isBefore(today)) today else now.toLocalDate().plusDays(1).atStartOfDay(now.zone).plus(AFTER_MIDNIGHT)
    }

    fun schedule(context: Context, now: ZonedDateTime = ZonedDateTime.now()) {
        val app = context.applicationContext
        val alarms = app.getSystemService(AlarmManager::class.java) ?: return
        // Inexact and allowed while idle: a few minutes late is fine, and it needs no exact-alarm permission.
        alarms.setAndAllowWhileIdle(AlarmManager.RTC, nextAt(now).toInstant().toEpochMilli(), pending(app))
    }

    private fun pending(context: Context): PendingIntent = PendingIntent.getBroadcast(
        context,
        0,
        Intent(context, MidnightRedrawReceiver::class.java).setAction(ACTION),
        PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
    )

    const val ACTION = "com.freshbreweddesign.neonstrider.widget.MIDNIGHT"
}

/** The midnight alarm, or the clock or time zone changing: redraw every widget, which sets the next alarm. */
class MidnightRedrawReceiver : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext
        val done = goAsync()
        scope.launch {
            try {
                runCatching { Widgets.refresh(app) }
            } finally {
                done.finish()
            }
        }
    }

    private companion object {
        val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    }
}
