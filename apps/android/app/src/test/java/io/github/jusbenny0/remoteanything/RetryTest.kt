package io.github.jusbenny0.remoteanything

import org.junit.Assert.assertEquals
import org.junit.Test

class RetryTest {
    private var tries = 0
    private val waiting = mutableListOf<Runnable>()
    private val retry = Retry({ task, _ -> waiting += task }, { waiting -= it }, { tries++ })
    private fun pass() = waiting.toList().also { waiting.clear() }.forEach { it.run() }

    @Test
    fun `there is one next try at most`() {
        retry.shown()
        tries = 0
        retry.later()
        retry.later()
        assertEquals(1, waiting.size)
        pass()
        assertEquals(1, tries)
        retry.later()
        retry.now()
        pass()
        assertEquals(2, tries)
    }

    @Test
    fun `nothing is tried while nobody sees the app`() {
        retry.shown()
        retry.later()
        tries = 0
        retry.hidden()
        assertEquals(0, waiting.size)
        // An answer that was still on its way.
        retry.later()
        retry.now()
        assertEquals(0, waiting.size)
        pass()
        assertEquals(0, tries)
    }

    @Test
    fun `it is tried at once when the app is seen again`() {
        retry.shown()
        retry.hidden()
        retry.later()
        tries = 0
        retry.shown()
        assertEquals(1, tries)
        assertEquals(0, waiting.size)
    }
}
