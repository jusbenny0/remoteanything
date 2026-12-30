package io.github.jusbenny0.remoteanything

import java.io.File
import java.net.InetAddress
import java.net.URL
import java.security.KeyStore
import java.util.concurrent.atomic.AtomicInteger
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLException
import javax.net.ssl.SSLServerSocket
import kotlin.concurrent.thread
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** Against a real server with a certificate that it made itself. */
class PinnedTest {
    private val password = "password".toCharArray()
    private val file = File.createTempFile("server", ".p12").apply { delete() }
    private val requests = AtomicInteger()
    private val store: KeyStore
    private val server: SSLServerSocket

    init {
        val keytool = File(System.getProperty("java.home"), "bin/keytool").path
        val made = ProcessBuilder(
            keytool, "-genkeypair", "-alias", "a", "-keyalg", "EC", "-dname", "CN=remoteanything.local",
            "-storetype", "PKCS12", "-keystore", file.path, "-storepass", String(password),
        ).redirectErrorStream(true).start()
        check(made.waitFor() == 0) { made.inputStream.reader().readText() }
        store = KeyStore.getInstance("PKCS12").apply { file.inputStream().use { load(it, password) } }
        val keys = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply { init(store, password) }
        val tls = SSLContext.getInstance("TLS").apply { init(keys.keyManagers, null, null) }
        server = tls.serverSocketFactory.createServerSocket(0, 5, InetAddress.getByName("127.0.0.1")) as SSLServerSocket
        thread(isDaemon = true) {
            while (!server.isClosed) runCatching {
                server.accept().use {
                    val lines = it.getInputStream().bufferedReader()
                    if (lines.readLine() == null) return@use
                    requests.incrementAndGet()
                    while (!lines.readLine().isNullOrEmpty()) Unit
                    it.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 2\r\nConnection: close\r\n\r\nok".toByteArray())
                }
            }
        }
    }

    private val own = Fingerprint.of(store.getCertificate("a").encoded)
    private val url = URL("https://127.0.0.1:${server.localPort}/")

    @After
    fun end() {
        server.close()
        file.delete()
    }

    @Test
    fun `the certificate of the computer is accepted`() {
        assertEquals("ok", Pinned.open(url, own).inputStream.reader().readText())
    }

    @Test
    fun `another certificate is refused before anything is sent`() {
        val other = Fingerprint.of(byteArrayOf(1))
        assertThrows(SSLException::class.java) { Pinned.open(url, other).responseCode }
        assertEquals(0, requests.get())
    }

    @Test
    fun `looking shows the certificate and sends nothing`() {
        assertEquals(own, Pinned.look("127.0.0.1", server.localPort))
        assertEquals(0, requests.get())
    }

    @Test
    fun `one changed byte is another certificate`() {
        val certificate = store.getCertificate("a").encoded
        assertTrue(own.fits(certificate))
        certificate[certificate.size - 1] = (certificate.last() + 1).toByte()
        assertFalse(own.fits(certificate))
    }
}
