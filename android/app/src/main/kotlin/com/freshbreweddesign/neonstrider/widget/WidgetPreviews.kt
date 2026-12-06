package com.freshbreweddesign.neonstrider.widget

import android.content.Context
import android.os.Build
import androidx.glance.appwidget.GlanceAppWidgetManager

/**
 * The widget picker's previews drawn from the phone's own numbers (Android
 * 15 and later; earlier versions keep the preview layouts in
 * `res/layout/widget_preview_*.xml`). Android limits how often an app may
 * set them, so they go up at most once every [EVERY_MS], from [Widgets.refresh].
 */
object WidgetPreviews {
    /** Android allows about two a hour; the numbers they show change about daily. */
    const val EVERY_MS = 6 * 60 * 60 * 1000L

    private const val PREFS = "widget_previews"
    private const val KEY_AT = "published_at_ms"

    /** Whether previews set at [lastMs] are due again at [nowMs]. Pure, tested on the JVM. */
    fun due(lastMs: Long?, nowMs: Long): Boolean = lastMs == null || nowMs - lastMs >= EVERY_MS || nowMs < lastMs

    suspend fun publishIfDue(context: Context, nowMs: Long = System.currentTimeMillis()) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.VANILLA_ICE_CREAM) return
        val prefs = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
        val last = prefs.getLong(KEY_AT, -1L).takeIf { it >= 0 }
        if (!due(last, nowMs)) return
        prefs.edit().putLong(KEY_AT, nowMs).apply()
        val manager = GlanceAppWidgetManager(context)
        manager.setWidgetPreviews(DailyWidgetReceiver::class)
        manager.setWidgetPreviews(WeekWidgetReceiver::class)
        manager.setWidgetPreviews(LiveWidgetReceiver::class)
        manager.setWidgetPreviews(ProgramWidgetReceiver::class)
    }
}
