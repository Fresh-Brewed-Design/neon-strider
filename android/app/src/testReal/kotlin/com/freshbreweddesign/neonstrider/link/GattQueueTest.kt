package com.freshbreweddesign.neonstrider.link

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertSame
import org.junit.Assert.assertTrue
import org.junit.Test

/** One GATT operation at a time, in order, with a cap and time limits. */
class GattQueueTest {
    /** Records what was started on the "link"; [accept] says whether the stack takes it. */
    private class FakePort : GattQueue.Port {
        val started = mutableListOf<String>()
        var accept = true

        override fun write(bytes: ByteArray): Boolean {
            started += "write ${bytes.size}"
            return accept
        }

        override fun subscribe(): Boolean {
            started += "subscribe"
            return accept
        }
    }

    private var now = 0L
    private val port = FakePort()
    private val queue = GattQueue(port) { now }

    private fun write(size: Int) = GattQueue.Op.Write(ByteArray(size))

    @Test
    fun oneOperationRunsAtATimeInOrder() {
        assertTrue(queue.offer(GattQueue.Op.Subscribe))
        assertTrue(queue.offer(write(15)))
        assertTrue(queue.offer(write(5)))
        assertEquals(listOf("subscribe"), port.started)
        assertSame(GattQueue.Op.Subscribe, queue.complete(true))
        assertEquals(listOf("subscribe", "write 15"), port.started)
        queue.complete(true)
        assertEquals(listOf("subscribe", "write 15", "write 5"), port.started)
        queue.complete(true)
        assertEquals(0, queue.size())
        assertNull("nothing was running", queue.complete(true))
    }

    @Test
    fun aBacklogOfWritesIsRefusedSoTheEngineSendsAgainLater() {
        queue.offer(write(5)) // running
        repeat(GattQueue.MAX_WRITES) { assertTrue(queue.offer(write(5))) }
        assertFalse(queue.offer(write(5)))
        queue.complete(true)
        assertTrue(queue.offer(write(5)))
    }

    @Test
    fun aWriteLongerThanTheLinkTakesIsRefused() {
        assertFalse(queue.offer(write(21)))
        assertTrue(queue.offer(write(20)))
        queue.mtuChanged(64)
        assertTrue(queue.offer(write(61)))
        assertFalse(queue.offer(write(62)))
        queue.clear()
        assertEquals(20, queue.payloadLimit)
    }

    @Test
    fun anOperationTheStackRefusesAtOnceIsSkipped() {
        port.accept = false
        queue.offer(write(5))
        assertEquals(0, queue.size())
        port.accept = true
        queue.offer(write(6))
        assertEquals(1, queue.size())
    }

    @Test
    fun aCallbackPastItsLimitIsOverdue() {
        queue.offer(write(5))
        now += GattQueue.WRITE_LIMIT_MS
        assertNull(queue.overdue())
        now += 1
        assertTrue(queue.overdue() is GattQueue.Op.Write)
        queue.clear()
        assertNull(queue.overdue())
    }

    @Test
    fun failedWritesAreCounted() {
        queue.offer(write(5))
        queue.complete(false)
        assertEquals(1, queue.failedWrites)
    }
}
