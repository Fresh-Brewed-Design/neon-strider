package com.freshbreweddesign.neonstrider.link

import android.annotation.SuppressLint
import android.bluetooth.BluetoothDevice
import android.bluetooth.BluetoothGatt
import android.bluetooth.BluetoothGattCallback
import android.bluetooth.BluetoothGattCharacteristic
import android.bluetooth.BluetoothGattDescriptor
import android.bluetooth.BluetoothManager
import android.bluetooth.BluetoothProfile
import android.bluetooth.BluetoothStatusCodes
import android.bluetooth.le.ScanCallback
import android.bluetooth.le.ScanFilter
import android.bluetooth.le.ScanResult
import android.bluetooth.le.ScanSettings
import android.content.Context
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.os.ParcelUuid
import android.os.SystemClock
import android.util.Log
import com.freshbreweddesign.neonstrider.core.Deck
import com.freshbreweddesign.neonstrider.core.DeckWriter
import com.freshbreweddesign.neonstrider.core.FoundDeck
import com.freshbreweddesign.neonstrider.core.LinkFailure
import com.freshbreweddesign.neonstrider.core.LinkStep
import java.util.UUID

/**
 * The phone's Bluetooth transport for neon-core's `Deck`: bytes out, bytes
 * in and link events, nothing else. It scans for the FitShow service,
 * connects, asks for a larger MTU, discovers the service, subscribes to the
 * status characteristic (0xFFF1) and writes the engine's packets to the
 * control characteristic (0xFFF2) one at a time ([GattQueue]).
 *
 * It decides nothing: neon-core's tick says when to scan, connect or let go
 * ([execute]), which treadmill, how often to try and in what words a
 * failure reads. No packet is made here; the only bytes written are the
 * engine's, through [write].
 *
 * Every Bluetooth call needs BLUETOOTH_SCAN or BLUETOOTH_CONNECT (location on
 * Android 11 and older): the service runs only once they are granted, and a
 * SecurityException (a permission taken away meanwhile) ends the link.
 */
@SuppressLint("MissingPermission")
class GattTransport(private val context: Context) : DeckWriter {
    /** Set once, right after the deck that owns this writer is made. */
    lateinit var deck: Deck

    private enum class Phase { IDLE, CONNECTING, MTU, DISCOVERING, SUBSCRIBING, LINKED }

    private val main = Handler(Looper.getMainLooper())
    private val manager = context.getSystemService(BluetoothManager::class.java)

    @Volatile private var gatt: BluetoothGatt? = null

    @Volatile private var phase = Phase.IDLE
    private var phaseSince = 0L
    private var deviceId: String? = null
    private var control: BluetoothGattCharacteristic? = null
    private var status: BluetoothGattCharacteristic? = null
    private var subscribeTries = 0
    private var scanCallback: ScanCallback? = null

    private val queue = GattQueue(GattPort(), SystemClock::elapsedRealtime)

    /** The engine's packet. True once it is queued for the control characteristic. */
    override fun write(bytes: ByteArray): Boolean = phase == Phase.LINKED && queue.offer(GattQueue.Op.Write(bytes))

    /** Do what neon-core's tick asked. */
    fun execute(step: LinkStep) {
        when (step) {
            is LinkStep.Wait -> Unit
            is LinkStep.Scan -> scan(step.millis.toLong())
            is LinkStep.Connect -> connect(step.id)
            is LinkStep.Disconnect -> disconnect(null)
        }
    }

    /**
     * Each beat: a step past its time limit fails the try, and a GATT
     * operation with no callback in time means the link is dead.
     */
    @Synchronized
    fun beat() {
        val waited = SystemClock.elapsedRealtime() - phaseSince
        when (phase) {
            Phase.CONNECTING -> if (waited > CONNECT_LIMIT_MS) fail(LinkFailure.BUSY, "connect timed out")
            Phase.MTU -> if (waited > GattQueue.MTU_LIMIT_MS) discoverSoon()
            Phase.DISCOVERING -> if (waited > DISCOVER_LIMIT_MS) fail(LinkFailure.TIMEOUT, "discovery timed out")
            Phase.SUBSCRIBING, Phase.LINKED -> queue.overdue()?.let { fail(LinkFailure.TIMEOUT, "no callback for $it") }
            Phase.IDLE -> Unit
        }
    }

    /** Bluetooth switched off, or the service ends: let go of everything. */
    @Synchronized
    fun shutDown(failure: LinkFailure?) {
        stopScan(report = false)
        if (gatt != null) disconnect(failure)
    }

    // ---- Scan ----

    @Synchronized
    private fun scan(millis: Long) {
        val scanner = manager?.adapter?.takeIf { it.isEnabled }?.bluetoothLeScanner
        if (scanner == null) {
            deck.scanFinished(if (manager?.adapter == null) LinkFailure.NO_ADAPTER else LinkFailure.BLUETOOTH_OFF)
            return
        }
        stopScan(report = false)
        val callback = object : ScanCallback() {
            override fun onScanResult(callbackType: Int, result: ScanResult) {
                val name = result.scanRecord?.deviceName ?: result.device.name
                deck.scanFound(FoundDeck(result.device.address, name.orEmpty(), result.rssi))
            }

            override fun onScanFailed(errorCode: Int) {
                Log.w(TAG, "Scan failed: $errorCode")
                synchronized(this@GattTransport) {
                    if (scanCallback === this) {
                        scanCallback = null
                        deck.scanFinished(LinkFailure.OTHER)
                    }
                }
            }
        }
        // Filtered to the FitShow service, as the desktop's scan is; Android
        // also keeps only filtered scans going with the screen off.
        val filters = listOf(ScanFilter.Builder().setServiceUuid(ParcelUuid(FITSHOW_SERVICE)).build())
        val settings = ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build()
        try {
            scanner.startScan(filters, settings, callback)
        } catch (e: SecurityException) {
            deck.scanFinished(LinkFailure.NO_PERMISSION)
            return
        }
        scanCallback = callback
        // Only this scan's end: a later scan has its own.
        main.postDelayed({ synchronized(this) { if (scanCallback === callback) stopScan(report = true) } }, millis)
    }

    @Synchronized
    private fun stopScan(report: Boolean) {
        val callback = scanCallback ?: return
        scanCallback = null
        try {
            manager?.adapter?.bluetoothLeScanner?.stopScan(callback)
        } catch (e: SecurityException) {
            Log.w(TAG, "Scan stop refused: ${e.message}")
        }
        if (report) deck.scanFinished(null)
    }

    // ---- Connect ----

    @Synchronized
    private fun connect(id: String) {
        val adapter = manager?.adapter
        if (adapter == null) return deck.linkDown(LinkFailure.NO_ADAPTER)
        if (!adapter.isEnabled) return deck.linkDown(LinkFailure.BLUETOOTH_OFF)
        closeGatt()
        val device: BluetoothDevice = try {
            adapter.getRemoteDevice(id)
        } catch (e: IllegalArgumentException) {
            return deck.linkDown(LinkFailure.OTHER)
        }
        deviceId = id
        subscribeTries = 0
        setPhase(Phase.CONNECTING)
        try {
            // autoConnect off: a direct connect, which fails in seconds
            // rather than waiting for the deck for ever; neon-core retries.
            // Deprecated in API 37 with no replacement before it; every
            // supported Android (9 and later) has this overload.
            @Suppress("DEPRECATION")
            gatt = device.connectGatt(context, false, callback, BluetoothDevice.TRANSPORT_LE)
        } catch (e: SecurityException) {
            fail(LinkFailure.NO_PERMISSION, "connect refused")
            return
        }
        if (gatt == null) fail(LinkFailure.OTHER, "connectGatt gave nothing")
    }

    /** Close the link (or the try under way) and tell neon-core. */
    @Synchronized
    private fun disconnect(failure: LinkFailure?) {
        closeGatt()
        deck.linkDown(failure)
    }

    /** A try or a link failed: close it and report why. */
    private fun fail(failure: LinkFailure, why: String) {
        Log.w(TAG, "Treadmill link: $why ($failure)")
        disconnect(failure)
    }

    private fun closeGatt() {
        val g = gatt ?: return
        gatt = null
        setPhase(Phase.IDLE)
        queue.clear()
        control = null
        status = null
        try {
            g.disconnect()
            g.close()
        } catch (e: SecurityException) {
            Log.w(TAG, "Close refused: ${e.message}")
        }
    }

    private fun setPhase(next: Phase) {
        phase = next
        phaseSince = SystemClock.elapsedRealtime()
    }

    /** Service discovery, after a short settle (the desktop's `CONNECT_SETTLE`). */
    private fun discoverSoon() {
        val g = gatt ?: return
        setPhase(Phase.DISCOVERING)
        main.postDelayed({
            synchronized(this) {
                if (gatt === g && phase == Phase.DISCOVERING && !g.discoverServices()) {
                    fail(LinkFailure.OTHER, "discovery refused")
                }
            }
        }, SETTLE_MS)
    }

    private fun subscribe() {
        if (!queue.offer(GattQueue.Op.Subscribe) && queue.size() == 0) {
            fail(LinkFailure.TIMEOUT, "subscribe refused")
        }
    }

    private val callback = object : BluetoothGattCallback() {
        override fun onConnectionStateChange(g: BluetoothGatt, statusCode: Int, newState: Int) {
            synchronized(this@GattTransport) {
                if (g !== gatt) return
                if (newState == BluetoothProfile.STATE_CONNECTED && statusCode == BluetoothGatt.GATT_SUCCESS) {
                    setPhase(Phase.MTU)
                    if (!g.requestMtu(GattQueue.WANTED_MTU)) discoverSoon()
                    return
                }
                val failure = when (phase) {
                    // Status 133 (GATT_ERROR) and 147 (connection timeout):
                    // the deck never took the link, as one held by a PC does.
                    Phase.CONNECTING -> LinkFailure.BUSY
                    Phase.LINKED -> null
                    else -> LinkFailure.TIMEOUT
                }
                Log.i(TAG, "Link down in $phase, status $statusCode")
                disconnect(failure)
            }
        }

        override fun onMtuChanged(g: BluetoothGatt, mtu: Int, statusCode: Int) {
            synchronized(this@GattTransport) {
                if (g !== gatt || phase != Phase.MTU) return
                if (statusCode == BluetoothGatt.GATT_SUCCESS) queue.mtuChanged(mtu)
                discoverSoon()
            }
        }

        override fun onServicesDiscovered(g: BluetoothGatt, statusCode: Int) {
            synchronized(this@GattTransport) {
                if (g !== gatt || phase != Phase.DISCOVERING) return
                val service = g.getService(FITSHOW_SERVICE)
                val notify = service?.getCharacteristic(STATUS_CHARACTERISTIC)
                val write = service?.getCharacteristic(CONTROL_CHARACTERISTIC)
                if (statusCode != BluetoothGatt.GATT_SUCCESS || notify == null || write == null) {
                    fail(LinkFailure.NO_SERVICE, "no FitShow service (status $statusCode)")
                    return
                }
                status = notify
                control = write
                if (!g.setCharacteristicNotification(notify, true)) {
                    fail(LinkFailure.TIMEOUT, "notifications refused")
                    return
                }
                setPhase(Phase.SUBSCRIBING)
                subscribe()
            }
        }

        override fun onDescriptorWrite(g: BluetoothGatt, descriptor: BluetoothGattDescriptor, statusCode: Int) {
            var linkedId: String? = null
            synchronized(this@GattTransport) {
                if (g !== gatt) return
                queue.complete(statusCode == BluetoothGatt.GATT_SUCCESS)
                if (phase != Phase.SUBSCRIBING) return
                if (statusCode == BluetoothGatt.GATT_SUCCESS) {
                    setPhase(Phase.LINKED)
                    linkedId = deviceId
                } else if (++subscribeTries < SUBSCRIBE_TRIES) {
                    // The desktop's rule: a subscribe that fails right after
                    // discovery usually works on the next try.
                    main.postDelayed({ synchronized(this@GattTransport) { if (gatt === g) subscribe() } }, SUBSCRIBE_RETRY_MS)
                } else {
                    fail(LinkFailure.TIMEOUT, "subscribe failed $subscribeTries times")
                }
            }
            linkedId?.let { deck.linkUp(it) }
        }

        override fun onCharacteristicWrite(g: BluetoothGatt, characteristic: BluetoothGattCharacteristic, statusCode: Int) {
            if (g !== gatt) return
            queue.complete(statusCode == BluetoothGatt.GATT_SUCCESS)
        }

        // Android 13 and later hand the value in; earlier ones keep it on the characteristic.
        override fun onCharacteristicChanged(g: BluetoothGatt, characteristic: BluetoothGattCharacteristic, value: ByteArray) {
            if (g === gatt && characteristic.uuid == STATUS_CHARACTERISTIC) deck.onNotification(value)
        }

        @Deprecated("Android 12 and older")
        @Suppress("DEPRECATION")
        override fun onCharacteristicChanged(g: BluetoothGatt, characteristic: BluetoothGattCharacteristic) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) return
            val value = characteristic.value ?: return
            if (g === gatt && characteristic.uuid == STATUS_CHARACTERISTIC) deck.onNotification(value)
        }
    }

    /** Starts the queue's operations on the live `BluetoothGatt`. */
    private inner class GattPort : GattQueue.Port {
        override fun write(bytes: ByteArray): Boolean {
            val g = gatt ?: return false
            val c = control ?: return false
            // With a response where the characteristic takes one, without
            // where that is all it offers: the desktop's `control_write_type`.
            val props = c.properties
            val type = if (props and BluetoothGattCharacteristic.PROPERTY_WRITE != 0 ||
                props and BluetoothGattCharacteristic.PROPERTY_WRITE_NO_RESPONSE == 0
            ) {
                BluetoothGattCharacteristic.WRITE_TYPE_DEFAULT
            } else {
                BluetoothGattCharacteristic.WRITE_TYPE_NO_RESPONSE
            }
            return try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    g.writeCharacteristic(c, bytes, type) == BluetoothStatusCodes.SUCCESS
                } else {
                    @Suppress("DEPRECATION")
                    c.writeType = type
                    @Suppress("DEPRECATION")
                    c.value = bytes
                    @Suppress("DEPRECATION")
                    g.writeCharacteristic(c)
                }
            } catch (e: SecurityException) {
                false
            }
        }

        override fun subscribe(): Boolean {
            val g = gatt ?: return false
            val c = status ?: return false
            val cccd = c.getDescriptor(CLIENT_CONFIG) ?: return false
            val value = if (c.properties and BluetoothGattCharacteristic.PROPERTY_NOTIFY != 0) {
                BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
            } else {
                BluetoothGattDescriptor.ENABLE_INDICATION_VALUE
            }
            return try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    g.writeDescriptor(cccd, value) == BluetoothStatusCodes.SUCCESS
                } else {
                    @Suppress("DEPRECATION")
                    cccd.value = value
                    @Suppress("DEPRECATION")
                    g.writeDescriptor(cccd)
                }
            } catch (e: SecurityException) {
                false
            }
        }
    }

    companion object {
        private const val TAG = "NeonStriderLink"

        /** The FitShow GATT service and its status (notify) and control (write) characteristics. */
        val FITSHOW_SERVICE: UUID = UUID.fromString("0000fff0-0000-1000-8000-00805f9b34fb")
        val STATUS_CHARACTERISTIC: UUID = UUID.fromString("0000fff1-0000-1000-8000-00805f9b34fb")
        val CONTROL_CHARACTERISTIC: UUID = UUID.fromString("0000fff2-0000-1000-8000-00805f9b34fb")

        /** The Client Characteristic Configuration descriptor that switches notifications on. */
        val CLIENT_CONFIG: UUID = UUID.fromString("00002902-0000-1000-8000-00805f9b34fb")

        /**
         * One connect try: the desktop's `CONNECT_TIMEOUT`. An awake deck in
         * range links in a second or two; 15 s is well past that and well
         * under Android's own 30 s direct-connect limit.
         */
        const val CONNECT_LIMIT_MS = 15_000L

        /** Service discovery: the desktop's `DISCOVER_TIMEOUT`, a few uncached round trips. */
        const val DISCOVER_LIMIT_MS = 5_000L

        /**
         * After the connect and the MTU exchange, before discovery: the
         * desktop's `CONNECT_SETTLE`. Half a second lets the link finish its
         * parameter exchange.
         */
        const val SETTLE_MS = 500L

        /** Subscribe tries and the wait between: the desktop's `SUBSCRIBE_TRIES` and `SUBSCRIBE_RETRY`. */
        const val SUBSCRIBE_TRIES = 3
        const val SUBSCRIBE_RETRY_MS = 200L
    }
}
