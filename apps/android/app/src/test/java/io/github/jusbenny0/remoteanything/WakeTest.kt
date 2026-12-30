package io.github.jusbenny0.remoteanything

import java.net.InetAddress
import org.json.JSONObject
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class WakeTest {
    @Test
    fun `a name is one short line`() {
        assertEquals("Desk in the attic", Wake.tidy(" Desk\n in\u0000 the\u202e attic\u2028"))
        assertEquals("", Wake.tidy("\u200b\t"))
        assertEquals("a".repeat(40) + "…", Wake.tidy("a".repeat(300)))
        assertEquals("a".repeat(39) + "…", Wake.tidy("a".repeat(39) + "\ud83d\ude00".repeat(9)))
    }

    private val phone = InetAddress.getByName("192.168.1.20")

    private fun home(vararg addresses: String, own: InetAddress = phone, length: Int = 24) =
        Wake.everybody(own, length, addresses.toList())?.hostAddress

    @Test
    fun `the packet is the address sixteen times after six full bytes`() {
        val packet = Wake.packet(Wake.parse("02:00:00:00:00:aB")!!)
        assertEquals(102, packet.size)
        assertArrayEquals(ByteArray(6) { -1 }, packet.copyOf(6))
        for (i in 6 until 102 step 6) assertArrayEquals(byteArrayOf(2, 0, 0, 0, 0, 0xab.toByte()), packet.copyOfRange(i, i + 6))
    }

    @Test
    fun `only the address of one card is taken`() {
        for (wrong in listOf("", "02:00:00:00:00", "02:00:00:00:00:0g", "ff:ff:ff:ff:ff:ff", "00:00:00:00:00:00", "020000000001")) {
            assertNull(wrong, Wake.parse(wrong))
        }
    }

    @Test
    fun `an answer without network cards is no problem`() {
        for (answer in listOf("{}", """{"wake":{}}""", """{"wake":null}""", """{"wake":{"own":null}}""", """{"wake":{"own":[null,7,"x"]}}""")) {
            assertEquals(answer, emptyList<String>(), Wake.macs(JSONObject(answer)))
        }
        assertEquals(listOf("02:00:00:00:00:01"), Wake.macs(JSONObject("""{"wake":{"own":["02:00:00:00:00:01"]}}""")))
    }

    @Test
    fun `the packet goes to everybody in the network of the computer`() {
        assertEquals("192.168.1.255", home("100.64.0.1", "192.168.1.5"))
        assertEquals("192.168.3.255", home("192.168.2.5", length = 22))
        assertEquals("10.255.255.255", home("10.1.2.3", own = InetAddress.getByName("10.9.9.9"), length = 8))
    }

    @Test
    fun `it goes nowhere from another network`() {
        assertNull(home("192.168.2.5"))
        assertNull(home("100.64.0.1", "desk.example.ts.net", "", "192.168.1.999"))
        assertNull(home("192.168.1.5", length = 32))
        assertNull(home("203.0.113.5", own = InetAddress.getByName("203.0.113.9")))
    }
}
