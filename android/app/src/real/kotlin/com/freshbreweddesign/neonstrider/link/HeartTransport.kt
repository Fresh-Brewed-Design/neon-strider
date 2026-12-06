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
import com.freshbreweddesign.neonstrider.core.HeartStep
import com.freshbreweddesign.neonstrider.core.LinkFailure
import java.util.UUID

/**
 * HEART_LINK's Bluetooth transport (#581): a second GATT client beside the
 * treadmill's, for a standard heart rate sensor such as a watch with
 * Broadcast Heart Rate on. It scans for the Heart Rate service (0x180D),
 * finds the picked sensor with a scan filtered to its address (so Android
 * knows its address type before the connect), connects, discovers and
 * subscribes to Heart Rate Measurement (0x2A37), and hands every
 * notification's bytes to neon-core.
 *
 * It decides nothing and decodes nothing: neon-core's tick says when to
 * scan, find, connect or let go ([execute]), how often to try and in what
 * words a failure reads, and `heart_rate.rs` reads the bytes. It never
 * writes to the sensor except the subscription, and nothing here reaches
 * the treadmill.
 *
 * One scan at a time: neon-core holds this transport's scans and finds while
 * the treadmill's scan runs, and the other way round.
 */
@SuppressLint("MissingPermission")
class HeartTransport(private val context: Context) {
    /** Set once, right after the deck is made. */
    lateinit var deck: Deck

    private val main = Handler(Looper.getMainLooper())
    private val manager = context.getSystemService(BluetoothManager::class.java)

    @Volatile private var gatt: BluetoothGatt? = null

    @Volatile private var phase = HeartPhaseStep.IDLE
    private var phaseSince = 0L
    private var findMs = 0L
    private var sensorId: String? = null
    private var measurement: BluetoothGattCharacteristic? = null
    private var subscribeTries = 0

    /**
     * The last try found the sensor but it turned the link away. A Garmin
     * HRM 600 links only with devices it is bonded with, so the next link
     * that is let in (the strap in pairing mode) bonds before discovery.
     */
    private var refused = false
    private var scanCallback: ScanCallback? = null

    private val queue = GattQueue(Port(), SystemClock::elapsedRealtime)

    /** Do what neon-core's tick asked for the sensor. */
    fun execute(step: HeartStep) {
        when (step) {
            is HeartStep.Wait -> Unit
            is HeartStep.Scan -> scan(step.millis.toLong())
            is HeartStep.Connect -> find(step.id, step.findMillis.toLong())
            is HeartStep.Disconnect -> disconnect(null)
        }
    }

    /** Each beat: a step past its time limit fails the try. */
    @Synchronized
    fun beat() {
        val waited = SystemClock.elapsedRealtime() - phaseSince
        val limit = HeartPhaseStep.limitMs(phase, findMs)
        if (limit != null && waited > limit) {
            fail(HeartPhaseStep.failureOnTimeout(phase), "$phase timed out")
            return
        }
        if (phase == HeartPhaseStep.SUBSCRIBING || phase == HeartPhaseStep.LINKED) {
            queue.overdue()?.let { fail(LinkFailure.TIMEOUT, "no callback for $it") }
        }
    }

    /** Bluetooth switched off, or the service ends: let go of everything. */
    @Synchronized
    fun shutDown(failure: LinkFailure?) {
        stopScan()?.let { if (it === pickerScan) deck.heartScanFinished(null) }
        pickerScan = null
        if (phase != HeartPhaseStep.IDLE) disconnect(failure)
    }

    // ---- Scans: the picker's list, and the find before a connect ----

    /** The picker's scan callback while one runs, to tell it from a find. */
    private var pickerScan: ScanCallback? = null

    @Synchronized
    private fun scan(millis: Long) {
        val scanner = manager?.adapter?.takeIf { it.isEnabled }?.bluetoothLeScanner
        if (scanner == null) {
            deck.heartScanFinished(if (manager?.adapter == null) LinkFailure.NO_ADAPTER else LinkFailure.BLUETOOTH_OFF)
            return
        }
        stopScan()
        val callback = object : ScanCallback() {
            override fun onScanResult(callbackType: Int, result: ScanResult) {
                val name = result.scanRecord?.deviceName ?: result.device.name
                deck.heartScanFound(result.device.address, name.orEmpty(), result.rssi)
            }

            override fun onScanFailed(errorCode: Int) {
                Log.w(TAG, "Sensor scan failed: $errorCode")
                synchronized(this@HeartTransport) {
                    if (scanCallback === this) {
                        scanCallback = null
                        pickerScan = null
                        deck.heartScanFinished(LinkFailure.OTHER)
                    }
                }
            }
        }
        // Filtered to the Heart Rate service, as the desktop's scan is.
        val filters = listOf(ScanFilter.Builder().setServiceUuid(ParcelUuid(HR_SERVICE)).build())
        if (!startScan(scanner, filters, callback)) {
            deck.heartScanFinished(LinkFailure.NO_PERMISSION)
            return
        }
        pickerScan = callback
        main.postDelayed({
            synchronized(this) {
                if (scanCallback === callback) {
                    stopScan()
                    pickerScan = null
                    deck.heartScanFinished(null)
                }
            }
        }, millis)
    }

    /** Look for the picked sensor, then connect to what the scan saw. */
    @Synchronized
    private fun find(id: String, millis: Long) {
        val adapter = manager?.adapter
        if (adapter == null) return deck.heartLinkDown(LinkFailure.NO_ADAPTER)
        val scanner = adapter.takeIf { it.isEnabled }?.bluetoothLeScanner
            ?: return deck.heartLinkDown(LinkFailure.BLUETOOTH_OFF)
        closeGatt()
        stopScan()
        if (sensorId != id) refused = false
        sensorId = id
        findMs = millis
        subscribeTries = 0
        setPhase(HeartPhaseStep.FINDING)
        val callback = object : ScanCallback() {
            override fun onScanResult(callbackType: Int, result: ScanResult) {
                synchronized(this@HeartTransport) {
                    if (scanCallback !== this || phase != HeartPhaseStep.FINDING) return
                    stopScan()
                    connect(result.device)
                }
            }

            override fun onScanFailed(errorCode: Int) {
                synchronized(this@HeartTransport) {
                    if (scanCallback === this) {
                        scanCallback = null
                        fail(LinkFailure.OTHER, "find failed: $errorCode")
                    }
                }
            }
        }
        val filters = try {
            listOf(ScanFilter.Builder().setDeviceAddress(id).build())
        } catch (e: IllegalArgumentException) {
            return fail(LinkFailure.OTHER, "not an address")
        }
        if (!startScan(scanner, filters, callback)) fail(LinkFailure.NO_PERMISSION, "find refused")
    }

    private fun startScan(scanner: android.bluetooth.le.BluetoothLeScanner, filters: List<ScanFilter>, callback: ScanCallback): Boolean {
        val settings = ScanSettings.Builder().setScanMode(ScanSettings.SCAN_MODE_LOW_LATENCY).build()
        return try {
            scanner.startScan(filters, settings, callback)
            scanCallback = callback
            true
        } catch (e: SecurityException) {
            false
        }
    }

    /** Stop the scan under way, if any; returns its callback. */
    private fun stopScan(): ScanCallback? {
        val callback = scanCallback ?: return null
        scanCallback = null
        try {
            manager?.adapter?.bluetoothLeScanner?.stopScan(callback)
        } catch (e: SecurityException) {
            Log.w(TAG, "Sensor scan stop refused: ${e.message}")
        }
        return callback
    }

    // ---- The link ----

    private fun connect(device: BluetoothDevice) {
        setPhase(HeartPhaseStep.CONNECTING)
        try {
            // autoConnect off: a direct connect that fails in seconds; neon-core retries.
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
        if (phase == HeartPhaseStep.FINDING) stopScan()
        closeGatt()
        setPhase(HeartPhaseStep.IDLE)
        deck.heartLinkDown(failure)
    }

    private fun fail(failure: LinkFailure, why: String) {
        Log.w(TAG, "Heart rate link: $why ($failure)")
        if (HeartPhaseStep.turnedAway(phase, failure)) refused = true
        disconnect(failure)
    }

    private fun closeGatt() {
        val g = gatt ?: return
        gatt = null
        queue.clear()
        measurement = null
        try {
            g.disconnect()
            g.close()
        } catch (e: SecurityException) {
            Log.w(TAG, "Sensor close refused: ${e.message}")
        }
    }

    /** Bond with a sensor that turned an earlier try away and is not bonded yet. */
    private fun bondIfTurnedAway(device: BluetoothDevice) {
        if (!refused || device.bondState != BluetoothDevice.BOND_NONE) return
        try {
            Log.i(TAG, "Bonding with the sensor: ${device.createBond()}")
        } catch (e: SecurityException) {
            Log.w(TAG, "Bond refused: ${e.message}")
        }
    }

    private fun setPhase(next: HeartPhaseStep) {
        phase = next
        phaseSince = SystemClock.elapsedRealtime()
    }

    private fun subscribe() {
        if (!queue.offer(GattQueue.Op.Subscribe) && queue.size() == 0) {
            fail(LinkFailure.TIMEOUT, "subscribe refused")
        }
    }

    private val callback = object : BluetoothGattCallback() {
        override fun onConnectionStateChange(g: BluetoothGatt, statusCode: Int, newState: Int) {
            synchronized(this@HeartTransport) {
                if (g !== gatt) return
                if (newState == BluetoothProfile.STATE_CONNECTED && statusCode == BluetoothGatt.GATT_SUCCESS) {
                    setPhase(HeartPhaseStep.DISCOVERING)
                    bondIfTurnedAway(g.device)
                    // The desktop's connect settle, then discovery.
                    main.postDelayed({
                        synchronized(this@HeartTransport) {
                            if (gatt === g && phase == HeartPhaseStep.DISCOVERING && !g.discoverServices()) {
                                fail(LinkFailure.OTHER, "discovery refused")
                            }
                        }
                    }, GattTransport.SETTLE_MS)
                    return
                }
                Log.i(TAG, "Sensor link down in $phase, status $statusCode")
                val failure = HeartPhaseStep.failureOnDrop(phase)
                if (failure != null && HeartPhaseStep.turnedAway(phase, failure)) refused = true
                disconnect(failure)
            }
        }

        override fun onServicesDiscovered(g: BluetoothGatt, statusCode: Int) {
            synchronized(this@HeartTransport) {
                if (g !== gatt || phase != HeartPhaseStep.DISCOVERING) return
                val notify = g.getService(HR_SERVICE)?.getCharacteristic(HR_MEASUREMENT)
                if (statusCode != BluetoothGatt.GATT_SUCCESS || notify == null) {
                    fail(LinkFailure.NO_SERVICE, "no heart rate measurement (status $statusCode)")
                    return
                }
                measurement = notify
                if (!g.setCharacteristicNotification(notify, true)) {
                    fail(LinkFailure.OTHER, "notifications refused")
                    return
                }
                setPhase(HeartPhaseStep.SUBSCRIBING)
                subscribe()
            }
        }

        override fun onDescriptorWrite(g: BluetoothGatt, descriptor: BluetoothGattDescriptor, statusCode: Int) {
            var linkedId: String? = null
            synchronized(this@HeartTransport) {
                if (g !== gatt) return
                queue.complete(statusCode == BluetoothGatt.GATT_SUCCESS)
                if (phase != HeartPhaseStep.SUBSCRIBING) return
                if (statusCode == BluetoothGatt.GATT_SUCCESS) {
                    setPhase(HeartPhaseStep.LINKED)
                    refused = false
                    linkedId = sensorId
                } else if (++subscribeTries < GattTransport.SUBSCRIBE_TRIES) {
                    main.postDelayed(
                        { synchronized(this@HeartTransport) { if (gatt === g) subscribe() } },
                        GattTransport.SUBSCRIBE_RETRY_MS,
                    )
                } else {
                    fail(LinkFailure.OTHER, "subscribe failed $subscribeTries times")
                }
            }
            linkedId?.let { deck.heartLinkUp(it) }
        }

        // Android 13 and later hand the value in; earlier ones keep it on the characteristic.
        override fun onCharacteristicChanged(g: BluetoothGatt, characteristic: BluetoothGattCharacteristic, value: ByteArray) {
            if (g === gatt && characteristic.uuid == HR_MEASUREMENT) deck.heartMeasurement(value)
        }

        @Deprecated("Android 12 and older")
        @Suppress("DEPRECATION")
        override fun onCharacteristicChanged(g: BluetoothGatt, characteristic: BluetoothGattCharacteristic) {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) return
            val value = characteristic.value ?: return
            if (g === gatt && characteristic.uuid == HR_MEASUREMENT) deck.heartMeasurement(value)
        }
    }

    /** The subscription is the only GATT operation: nothing is written to the sensor. */
    private inner class Port : GattQueue.Port {
        override fun write(bytes: ByteArray): Boolean = false

        override fun subscribe(): Boolean {
            val g = gatt ?: return false
            val c = measurement ?: return false
            val cccd = c.getDescriptor(GattTransport.CLIENT_CONFIG) ?: return false
            return try {
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                    g.writeDescriptor(cccd, BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE) == BluetoothStatusCodes.SUCCESS
                } else {
                    @Suppress("DEPRECATION")
                    cccd.value = BluetoothGattDescriptor.ENABLE_NOTIFICATION_VALUE
                    @Suppress("DEPRECATION")
                    g.writeDescriptor(cccd)
                }
            } catch (e: SecurityException) {
                false
            }
        }
    }

    companion object {
        private const val TAG = "NeonStriderHeart"

        /** The standard Heart Rate service and its Heart Rate Measurement (notify) characteristic. */
        val HR_SERVICE: UUID = UUID.fromString("0000180d-0000-1000-8000-00805f9b34fb")
        val HR_MEASUREMENT: UUID = UUID.fromString("00002a37-0000-1000-8000-00805f9b34fb")
    }
}

/**
 * Where a sensor try stands, with its time limits and what a drop or a
 * timeout in each step reports to neon-core. Pure, so it is unit tested.
 */
enum class HeartPhaseStep {
    IDLE,
    FINDING,
    CONNECTING,
    DISCOVERING,
    SUBSCRIBING,
    LINKED,
    ;

    companion object {
        /**
         * How long [phase] may last before the try fails: the find as long as
         * neon-core asked ([findMs]), the connect and discovery the treadmill
         * transport's limits (the desktop's), the subscription the queue's own.
         */
        fun limitMs(phase: HeartPhaseStep, findMs: Long): Long? = when (phase) {
            FINDING -> findMs
            CONNECTING -> GattTransport.CONNECT_LIMIT_MS
            DISCOVERING -> GattTransport.SETTLE_MS + GattTransport.DISCOVER_LIMIT_MS
            IDLE, SUBSCRIBING, LINKED -> null
        }

        /**
         * A step that ran out of time: a sensor never seen, or one that never
         * took the link, is a watch not broadcasting (neon-core waits); a
         * stall after that is a timeout.
         */
        fun failureOnTimeout(phase: HeartPhaseStep): LinkFailure = when (phase) {
            FINDING -> LinkFailure.NOT_FOUND
            CONNECTING -> LinkFailure.BUSY
            else -> LinkFailure.TIMEOUT
        }

        /**
         * The link dropped in [phase]: a linked sensor that went away is no
         * failure (it stopped broadcasting); a connect that never took is
         * [LinkFailure.BUSY]; a drop mid set-up is a timeout.
         */
        /**
         * A try that failed in [phase] with [failure] reached the sensor and
         * was turned away (connect, discovery or subscribe), so the next link
         * bonds first. A sensor never seen, or one without heart rate, is not.
         */
        fun turnedAway(phase: HeartPhaseStep, failure: LinkFailure): Boolean =
            failure != LinkFailure.NO_SERVICE &&
                (phase == CONNECTING || phase == DISCOVERING || phase == SUBSCRIBING)

        fun failureOnDrop(phase: HeartPhaseStep): LinkFailure? = when (phase) {
            LINKED, IDLE -> null
            FINDING, CONNECTING -> LinkFailure.BUSY
            DISCOVERING, SUBSCRIBING -> LinkFailure.TIMEOUT
        }
    }
}
