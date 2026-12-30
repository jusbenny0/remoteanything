package io.github.jusbenny0.remoteanything

import java.net.InetAddress
import java.net.URL
import javax.net.ssl.SSLException
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** Against a real server with a certificate that it made itself. */
class PinnedTest {
    private val server = TlsServer()
    private val own = server.fingerprint
    private val url = URL("https://127.0.0.1:${server.port}/")
    private val home = InetAddress.getByName("127.0.0.1")

    @After
    fun end() = server.close()

    @Test
    fun `the certificate of the computer is accepted`() {
        assertEquals("ok", Pinned.open(url, own).inputStream.reader().readText())
    }

    @Test
    fun `another certificate is refused before anything is sent`() {
        val other = Fingerprint.of(byteArrayOf(1))
        assertThrows(SSLException::class.java) { Pinned.open(url, other).responseCode }
        assertEquals(0, server.requests.size)
    }

    @Test
    fun `looking shows the certificate and sends nothing`() {
        assertEquals(own, Pinned.look(home, server.port))
        assertEquals(0, server.requests.size)
    }

    @Test
    fun `one changed byte is another certificate`() {
        val certificate = server.certificate
        assertTrue(own.fits(certificate))
        certificate[certificate.size - 1] = (certificate.last() + 1).toByte()
        assertFalse(own.fits(certificate))
    }
}
