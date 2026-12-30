package io.github.jusbenny0.remoteanything

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class AddressTest {
    private val fp = "AQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQEBAQE"
    private val secret = "BQUFBQUFBQUFBQUFBQUFBQ"
    private val link = "https://192.0.2.5:9797/#pair?v=1&fp=$fp&s=$secret"

    @Test
    fun `a code is read`() {
        val invitation = Invitation.parse(link)!!
        assertEquals(Address("192.0.2.5", 9797), invitation.address)
        assertEquals("01:".repeat(31) + "01", invitation.fingerprint.readable())
        assertEquals("#pair?v=1&fp=$fp&s=$secret", invitation.fragment())
    }

    @Test
    fun `a link is found in a shared text`() {
        assertNotNull(Invitation.parse("Look: $link\nbye"))
        assertEquals("desk.example.ts.net", Invitation.parse(link.replace("192.0.2.5", "desk.example.ts.net"))!!.address.host)
    }

    @Test
    fun `unknown fields do not get to the page`() {
        assertEquals("#pair?v=1&fp=$fp&s=$secret", Invitation.parse("$link&x=1")!!.fragment())
    }

    @Test
    fun `other codes are refused`() {
        for (bad in listOf(
            "", "https://example.org/", link.replace("https", "http"), link.replace("v=1", "v=2"),
            link.replace(fp, fp.dropLast(1)), link.replace(fp, fp.dropLast(1) + "F"), link.replace("&fp=$fp", ""),
            link.replace(secret, ""), link.replace(secret, secret + "BQ"), "$link&fp=$fp", link.replace(":9797", ""),
            link.replace(":9797", ":99999"), link.replace("192", "somebody@192"), link.replace("/#", "/x#"),
        )) assertNull(bad, Invitation.parse(bad))
    }

    @Test
    fun `addresses as people write them`() {
        val usual = Address("192.0.2.5", 9797)
        for (written in listOf("192.0.2.5", " 192.0.2.5:9797 ", "https://192.0.2.5:9797/#mouse", "HTTPS://192.0.2.5/"))
            assertEquals(written, usual, Address.parse(written))
        assertEquals(Address("desk", 443), Address.parse("desk:443"))
        assertEquals(Address("fd7a:115c:a1e0::7", 9797), Address.parse("[fd7a:115c:a1e0::7]"))
        for (written in listOf("[fd7a:115c:a1e0::7]:9797", "192.0.2.5:9797")) assertEquals(written, Address.parse(written).toString())
        for (bad in listOf("", "http://192.0.2.5", "a b", "x@y", "desk:", "desk:0", "desk:70000", "a:1:2", "-desk", "[desk]", "[::1", "fd00::5"))
            assertNull(bad, Address.parse(bad))
    }

    @Test
    fun `only its own origin belongs to a computer`() {
        val computer = Computer(Fingerprint.parse(fp)!!, "192.0.2.5:9797", emptyList())
        assertTrue(computer.owns("https://192.0.2.5:9797/t/abc") && computer.owns("https://192.0.2.5:9797"))
        for (other in listOf(
            "http://192.0.2.5:9797/", "https://192.0.2.5/", "https://192.0.2.5:97970/", "https://192.0.2.5:9797@example.org/",
            "https://192.0.2.5:9797.example.org/", "https://example.org/", "file:///", "intent://x", "about:blank",
        )) assertFalse(other, computer.owns(other))
        assertEquals("https://192.0.2.5", computer.copy(authority = "192.0.2.5:443").origin)
    }
}
