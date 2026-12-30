package io.github.jusbenny0.remoteanything

import java.net.InetAddress
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

class ComputerTest {
    private val fingerprint = Fingerprint.parse("AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE")!!
    private val home = Address("192.0.2.5", 9797)
    private val away = Address("100.64.0.7", 9797)
    private val computer = Computer(fingerprint, Computer.authorityOf(fingerprint), listOf(Place(home)))
    private fun Computer.addresses() = places.map { it.address }

    @Test
    fun `the origin does not depend on the address`() {
        assertEquals("https://0101010101010101.remoteanything.internal", computer.origin)
        assertFalse(computer.isFixed)
        assertTrue(computer.copy(authority = home.toString()).isFixed)
    }

    @Test
    fun `addresses that the computer tells are added once`() {
        assertEquals(listOf(away, home), computer.learned(listOf(home, away, away)).addresses())
        assertEquals(computer, computer.learned(listOf(home)))
    }

    @Test
    fun `old addresses go, those of a person stay`() {
        val own = Address("desk.example", 1234)
        var now = computer.added(own)
        for (i in 1..20) now = now.learned(listOf(Address("192.0.2.$i", 1), away))
        assertTrue(own in now.addresses() && away in now.addresses() && Address("192.0.2.20", 1) in now.addresses())
        assertEquals(9, now.places.size)
    }

    @Test
    fun `what a person removed does not come back by itself`() {
        val without = computer.learned(listOf(away)).without(away)
        assertEquals(listOf(home), without.learned(listOf(home, away)).addresses())
        assertEquals(listOf(home, away), without.added(away).addresses())
    }

    @Test
    fun `found addresses take the place of found ones only`() {
        val own = Address("desk.example", 1234)
        var now = computer.learned(listOf(home, away)).added(own)
        for (i in 1..20) now = now.found(Address("192.0.2.$i", 1))
        assertTrue(now.addresses().containsAll(listOf(home, away, own, Address("192.0.2.20", 1))))
        assertEquals(5, now.places.size)
        // Told by the computer, it is no longer one of them.
        now = now.learned(listOf(Address("192.0.2.20", 1)))
        for (i in 30..40) now = now.found(Address("192.0.2.$i", 1))
        assertTrue(Address("192.0.2.20", 1) in now.addresses())
        assertEquals(computer.without(home), computer.without(home).found(home))
    }

    @Test
    fun `it is read as it was written`() {
        val all = computer.found(Address("192.0.2.9", 1)).learned(listOf(Address("fd7a:115c:a1e0::7", 9797))).added(away).without(home)
        assertEquals(all, Computer.read(fingerprint, all.authority, all.written()))
    }

    @Test
    fun `addresses of Tailscale`() {
        for (yes in listOf("100.64.0.1", "100.127.255.254", "fd7a:115c:a1e0::1", "desk.example.ts.net")) assertTrue(yes, Address(yes, 1).isTailscale)
        for (no in listOf("100.63.0.1", "100.128.0.1", "192.0.2.5", "fd00::1", "desk", "10.0.0.1")) assertFalse(no, Address(no, 1).isTailscale)
    }

    @Test
    fun `the same network`() {
        fun together(a: String, b: String, prefix: Int) = Whereabouts.isTogether(InetAddress.getByName(a), InetAddress.getByName(b), prefix)
        assertTrue(together("192.168.1.20", "192.168.1.5", 24) && together("10.0.0.1", "10.0.0.1", 32))
        assertFalse(together("192.168.2.20", "192.168.1.5", 24) || together("127.0.0.1", "127.0.0.1", 8) || together("::1", "192.168.1.5", 24))
    }
}
