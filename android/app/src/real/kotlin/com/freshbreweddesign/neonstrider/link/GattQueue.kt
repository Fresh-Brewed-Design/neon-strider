package com.freshbreweddesign.neonstrider.link

/**
 * One GATT operation at a time. Android's `BluetoothGatt` takes a new
 * operation only once the one before has its callback, and quietly fails
 * any other, so every write and the subscription go through here in
 * order. The MTU request comes first, before either, while the link is
 * still being set up (`GattTransport`).
 *
 * Pure Kotlin: [Port] starts each operation on the real `BluetoothGatt`
 * (or a fake in tests); the transport calls [complete] from the matching
 * callback and [overdue] on each beat. The lock is never held while calling
 * back into neon-core.
 */
class GattQueue(private val port: Port, private val clock: () -> Long) {
    /** Starts an operation on the link. False when the stack refused it at once. */
    interface Port {
        fun write(bytes: ByteArray): Boolean
        fun subscribe(): Boolean
    }

    sealed interface Op {
        /** How long its callback may take before the link counts as dead. */
        val limitMs: Long

        class Write(val bytes: ByteArray) : Op {
            override val limitMs = WRITE_LIMIT_MS
        }

        data object Subscribe : Op {
            override val limitMs = SUBSCRIBE_LIMIT_MS
        }
    }

    private val waiting = ArrayDeque<Op>()
    private var running: Op? = null
    private var startedAt = 0L

    /** Writes whose callback reported a failure, for the log. */
    @get:Synchronized
    var failedWrites = 0
        private set

    /** The longest write the link takes now: the MTU less the ATT header. */
    @get:Synchronized
    var payloadLimit = DEFAULT_MTU - ATT_HEADER
        private set

    /**
     * Queue [op]. A write is refused (false, so the engine sends it again
     * later) when it is longer than the link takes or [MAX_WRITES] writes
     * already wait: the deck's 150 ms command gap means a backlog is a link
     * that stopped answering, and old polls are worth nothing.
     */
    @Synchronized
    fun offer(op: Op): Boolean {
        if (op is Op.Write) {
            if (op.bytes.size > payloadLimit) return false
            if (waiting.count { it is Op.Write } >= MAX_WRITES) return false
        }
        waiting.addLast(op)
        if (running == null) startNext()
        return true
    }

    /** The running operation's callback came: [ok] says how it went. Returns it, then starts the next. */
    @Synchronized
    fun complete(ok: Boolean): Op? {
        val done = running ?: return null
        running = null
        if (!ok && done is Op.Write) failedWrites++
        startNext()
        return done
    }

    /** The MTU the link settled on, from `onMtuChanged`. */
    @Synchronized
    fun mtuChanged(mtu: Int) {
        payloadLimit = (mtu - ATT_HEADER).coerceAtLeast(DEFAULT_MTU - ATT_HEADER)
    }

    /** The running operation, if its callback is past its limit. */
    @Synchronized
    fun overdue(): Op? {
        val op = running ?: return null
        return op.takeIf { clock() - startedAt > it.limitMs }
    }

    /** Operations waiting or running. */
    @Synchronized
    fun size(): Int = waiting.size + if (running == null) 0 else 1

    /** The link is gone: nothing waits any more. */
    @Synchronized
    fun clear() {
        waiting.clear()
        running = null
        payloadLimit = DEFAULT_MTU - ATT_HEADER
    }

    private fun startNext() {
        while (running == null) {
            val op = waiting.removeFirstOrNull() ?: return
            val started = when (op) {
                is Op.Write -> port.write(op.bytes)
                Op.Subscribe -> port.subscribe()
            }
            if (started) {
                running = op
                startedAt = clock()
            }
            // Refused at once: the next one goes; the engine resends what matters.
        }
    }

    companion object {
        /** BLE's default ATT MTU, which every link starts at. */
        const val DEFAULT_MTU = 23

        /** The ATT header in each packet: opcode and handle. */
        const val ATT_HEADER = 3

        /**
         * The MTU asked for after connecting. FitShow packets fit the default
         * (control 15 bytes, status frames under 20), so a refusal costs
         * nothing; 64 leaves room for a model with longer frames.
         */
        const val WANTED_MTU = 64

        /** Writes that may wait: two poll gaps of backlog is already a dead link. */
        const val MAX_WRITES = 4

        /**
         * A write's callback: the desktop's `WRITE_TIMEOUT`. One round trip
         * of a few connection intervals (tens of ms); 2 s is far past that
         * on a live link.
         */
        const val WRITE_LIMIT_MS = 2_000L

        /** Subscribing writes one descriptor: the desktop's `SUBSCRIBE_TIMEOUT`, one round trip. */
        const val SUBSCRIBE_LIMIT_MS = 3_000L

        /** The MTU exchange is one round trip, like a write (`GattTransport`). */
        const val MTU_LIMIT_MS = 2_000L
    }
}
