package com.freshbreweddesign.neonstrider.link

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.bluetooth.BluetoothAdapter
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.os.PowerManager
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.ServiceCompat
import androidx.core.content.ContextCompat
import com.freshbreweddesign.neonstrider.MainActivity
import com.freshbreweddesign.neonstrider.R
import com.freshbreweddesign.neonstrider.core.CoreException
import com.freshbreweddesign.neonstrider.core.LinkFailure
import com.freshbreweddesign.neonstrider.deck.DeckPress
import com.freshbreweddesign.neonstrider.deck.DeckSnapshot
import com.freshbreweddesign.neonstrider.deck.toCore
import com.freshbreweddesign.neonstrider.haven.createHavenGateway
import com.freshbreweddesign.neonstrider.ui.LiveProgress
import com.freshbreweddesign.neonstrider.ui.NotificationWords
import com.freshbreweddesign.neonstrider.widget.Widgets
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch

/**
 * The foreground service (type connectedDevice) that keeps the treadmill
 * link and the walk going with the screen off. It drives neon-core's tick:
 * each beat runs the engine, writes its packet, does the link step the core
 * asks for, and waits as long as the core says. It stops itself once the
 * core has nothing to keep (no link, no try, nothing remembered).
 *
 * HEART_LINK's sensor rides the same beat (`TickPlan.heart`), through
 * [HeartTransport].
 *
 * Its notification shows the link and, during a walk, the time and
 * distance, or the running program's step. On Android 16 it asks to be a
 * Live Update (#565): a status bar chip ([NotificationWords.chip]) and a
 * bar of the program's steps or today's km against DAILY_QUOTA
 * ([NotificationWords.progress]); earlier versions show it as before. It
 * shows in full on the lock screen, where GO and NEXT, which may start the
 * belt, ask for the phone to be unlocked. Its buttons ([NotificationWords])
 * pause or stop the belt on a manual walk; while a program runs they are
 * HOLD or GO, NEXT and END (#560), and GO is the user's own tap. Programs
 * keep running with the screen off because the engine ticks on this beat.
 */
class LinkService : Service() {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Default)
    private var loop: Job? = null

    @Volatile private var lastStartId = 0
    private var shown: Pair<String, String?>? = null
    private var shownActions: List<String> = emptyList()
    private var shownLive: Pair<String?, LiveProgress?>? = null

    /** Today's metres walked before this walk, and DAILY_QUOTA, read as a walk begins. */
    @Volatile private var todayBeforeM: Double? = null

    @Volatile private var quotaKm: Double? = null
    private var walking = false
    private lateinit var runtime: CoreRuntime
    private lateinit var wakeLock: PowerManager.WakeLock

    private val bluetoothState = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            val state = intent.getIntExtra(BluetoothAdapter.EXTRA_STATE, BluetoothAdapter.ERROR)
            if (state == BluetoothAdapter.STATE_TURNING_OFF || state == BluetoothAdapter.STATE_OFF) {
                // The link is gone with the radio; say so before the stack does.
                runtime.transport.shutDown(LinkFailure.BLUETOOTH_OFF)
                runtime.heart.shutDown(LinkFailure.BLUETOOTH_OFF)
            }
            runtime.checkRadio()
        }
    }

    override fun onCreate() {
        super.onCreate()
        runtime = CoreRuntime.get(this)
        wakeLock = getSystemService(PowerManager::class.java)
            .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "NeonStrider:link")
            .apply { setReferenceCounted(false) }
        ContextCompat.registerReceiver(
            this,
            bluetoothState,
            IntentFilter(BluetoothAdapter.ACTION_STATE_CHANGED),
            ContextCompat.RECEIVER_NOT_EXPORTED,
        )
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        lastStartId = startId
        // Within 5 s of the start, as Android requires of a foreground service.
        startInForeground()
        intent?.action?.let(::onAction)
        if (loop?.isActive != true) loop = scope.launch { run() }
        // Not restarted by Android after the process dies: the next app start
        // reconnects, and a moving belt is adopted then.
        return START_NOT_STICKY
    }

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onDestroy() {
        scope.cancel()
        unregisterReceiver(bluetoothState)
        if (wakeLock.isHeld) wakeLock.release()
        super.onDestroy()
    }

    /** The beat, on a background thread, until the core has nothing to keep. */
    private suspend fun run() {
        while (scope.isActive) {
            runtime.transport.beat()
            runtime.heart.beat()
            val plan = runtime.deck.tick()
            runtime.transport.execute(plan.step)
            runtime.heart.execute(plan.heart)
            runtime.refresh()
            holdWake(runtime.snapshot.value.link.connected || runtime.snapshot.value.link.phone.busy)
            // Stops only if no start came in since the last one (a press
            // that wants the link again keeps the service).
            if (!plan.keepAlive && stopSelfResult(lastStartId)) {
                Log.i(TAG, "Nothing to keep linked; the link service stops.")
                ServiceCompat.stopForeground(this, ServiceCompat.STOP_FOREGROUND_REMOVE)
                return
            }
            noticeWalk()
            updateNotification()
            Widgets.deckChanged(this, runtime.snapshot.value)
            delay(plan.nextTickMs.toLong())
        }
    }

    /**
     * The deck answers only the engine's polls, so the polls must keep going
     * with the screen off: a partial wake lock while linked or linking. Each
     * beat renews it for [WAKE_SPAN_MS], so a lock never outlives a service
     * that stopped beating.
     */
    private fun holdWake(wanted: Boolean) {
        if (wanted) {
            wakeLock.acquire(WAKE_SPAN_MS)
        } else if (wakeLock.isHeld) {
            wakeLock.release()
        }
    }

    /**
     * As a walk begins, today's km so far and DAILY_QUOTA, for the Live
     * Update's bar. The walk's own row may already hold a few metres of it,
     * so they come off.
     */
    private fun noticeWalk() {
        val now = runtime.snapshot.value.walk.active
        if (now == walking) return
        walking = now
        todayBeforeM = null
        if (!now || Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA) return
        scope.launch(Dispatchers.IO) {
            runCatching { createHavenGateway(this@LinkService).totals() }.onSuccess { t ->
                quotaKm = t.quotaKm
                todayBeforeM = (t.todayM - runtime.snapshot.value.walk.distanceM).coerceAtLeast(0.0)
            }
        }
    }

    private fun onAction(action: String) {
        val press = when (action) {
            ACTION_PAUSE -> DeckPress.Pause
            ACTION_HOLD -> DeckPress.ProgramPause
            ACTION_DUMP -> DeckPress.Stop
            ACTION_GO -> DeckPress.ToggleStart
            ACTION_NEXT -> DeckPress.ProgramSkip
            ACTION_END -> DeckPress.ProgramEnd
            else -> return
        }
        try {
            runtime.deck.dispatch(press.toCore())
        } catch (e: CoreException.Refused) {
            Log.i(TAG, "Notification press refused: ${e.reason}")
        }
        runtime.refresh()
    }

    private fun startInForeground() {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, "Treadmill link", NotificationManager.IMPORTANCE_LOW).apply {
                description = "Shows the treadmill link and your walk with the screen off."
                setShowBadge(false)
            },
        )
        shown = null
        ServiceCompat.startForeground(
            this,
            NOTIFICATION_ID,
            build(),
            ServiceInfo.FOREGROUND_SERVICE_TYPE_CONNECTED_DEVICE,
        )
    }

    private fun updateNotification() {
        val s = runtime.snapshot.value
        val words = NotificationWords.title(s) to NotificationWords.text(s)
        val actions = NotificationWords.actions(s).map { it.word }
        val live = liveParts(s)
        // Only when the words change: about once a second during a walk.
        if (words == shown && actions == shownActions && live == shownLive) return
        getSystemService(NotificationManager::class.java).notify(NOTIFICATION_ID, build())
    }

    private fun build(): Notification {
        val s = runtime.snapshot.value
        val title = NotificationWords.title(s)
        val text = NotificationWords.text(s)
        val actions = NotificationWords.actions(s)
        shown = title to text
        shownActions = actions.map { it.word }
        val live = liveParts(s)
        shownLive = live
        val open = PendingIntent.getActivity(
            this,
            0,
            Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP),
            PendingIntent.FLAG_IMMUTABLE,
        )
        val builder = NotificationCompat.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_stat_link)
            .setContentTitle(title)
            .setContentText(text)
            .setContentIntent(open)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .setSilent(true)
            .setCategory(NotificationCompat.CATEGORY_SERVICE)
            .setForegroundServiceBehavior(NotificationCompat.FOREGROUND_SERVICE_IMMEDIATE)
            // The walk shows on the lock screen; its starts still need an unlock (below).
            .setVisibility(NotificationCompat.VISIBILITY_PUBLIC)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.BAKLAVA) {
            builder.setRequestPromotedOngoing(true)
            live.first?.let { builder.setShortCriticalText(it) }
            live.second?.let { builder.setStyle(progressStyle(it)) }
        }
        actions.forEachIndexed { i, a ->
            val action = when (a.press) {
                DeckPress.Pause -> ACTION_PAUSE
                DeckPress.ProgramPause -> ACTION_HOLD
                DeckPress.Stop -> ACTION_DUMP
                // GO on a paused or waiting program: the user's tap, as GO on Live.
                DeckPress.ToggleStart -> ACTION_GO
                DeckPress.ProgramSkip -> ACTION_NEXT
                DeckPress.ProgramEnd -> ACTION_END
                // NotificationWords offers no other press.
                else -> return@forEachIndexed
            }
            val pending = PendingIntent.getService(
                this,
                i + 1,
                Intent(this, LinkService::class.java).setAction(action),
                PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
            )
            builder.addAction(
                NotificationCompat.Action.Builder(0, a.word, pending)
                    .setAuthenticationRequired(a.needsUnlock)
                    .build(),
            )
        }
        return builder.build()
    }

    /** The Live Update's chip and bar; none before Android 16. */
    private fun liveParts(s: DeckSnapshot): Pair<String?, LiveProgress?> =
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.BAKLAVA) {
            null to null
        } else {
            NotificationWords.chip(s) to NotificationWords.progress(s, todayBeforeM, quotaKm)
        }

    private fun progressStyle(p: LiveProgress): NotificationCompat.ProgressStyle =
        NotificationCompat.ProgressStyle()
            .setProgressSegments(p.segments.map { NotificationCompat.ProgressStyle.Segment(it).setColor(SEGMENT) })
            .setProgress(p.progress)

    companion object {
        /** NEON's cyan, for the Live Update's segments. */
        private const val SEGMENT = 0xFF00F3FF.toInt()

        private const val TAG = "NeonStriderLink"
        private const val CHANNEL = "treadmill_link"
        private const val NOTIFICATION_ID = 558

        private const val ACTION_PAUSE = "com.freshbreweddesign.neonstrider.link.PAUSE"
        private const val ACTION_HOLD = "com.freshbreweddesign.neonstrider.link.HOLD"
        private const val ACTION_DUMP = "com.freshbreweddesign.neonstrider.link.DUMP"
        private const val ACTION_GO = "com.freshbreweddesign.neonstrider.link.GO"
        private const val ACTION_NEXT = "com.freshbreweddesign.neonstrider.link.NEXT"
        private const val ACTION_END = "com.freshbreweddesign.neonstrider.link.END"

        /**
         * How long one renewal of the wake lock lasts. Beats come every 50 to
         * 200 ms, so a minute is never reached while the service runs, and a
         * lock left behind lapses within it.
         */
        private const val WAKE_SPAN_MS = 60_000L

        /**
         * Start the service, or wake a running one (its loop carries on). Only
         * from the app on screen: Android refuses a foreground service start
         * from the background.
         */
        fun start(context: Context) {
            ContextCompat.startForegroundService(context, Intent(context, LinkService::class.java))
        }
    }
}
