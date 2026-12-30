package io.github.jusbenny0.remoteanything

import java.io.IOException
import java.net.InetAddress
import java.net.Socket
import java.net.URL
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** The computer has several addresses here, all of them of this one machine. */
class TunnelTest {
    private val told = LinkedBlockingQueue<String>()
    private val tunnel = Tunnel(object : Tunnel.Events {
        override fun found(address: Address) { told += "found $address" }
        override fun lost(isForged: Boolean) { told += "lost $isForged" }
    })
    private val servers = mutableListOf<TlsServer>()
    private fun server(make: () -> TlsServer) = make().also { servers += it }
    private val own = server { TlsServer() }
    private val authority = Computer.authorityOf(own.fingerprint)

    @After
    fun end() {
        tunnel.close()
        servers.forEach { it.close() }
    }

    private fun TlsServer.at(host: String = "127.0.0.1") = Address(host, port)
    private fun use(vararg addresses: Address) {
        tunnel.computer = Computer(own.fingerprint, authority, addresses.map(::Place))
    }

    private fun page(fingerprint: Fingerprint = own.fingerprint) =
        Pinned.open(URL("https://" + authority.removeSuffix(":443") + "/"), fingerprint, tunnel.proxy).inputStream.reader().readText()
    private fun next() = told.poll(8, TimeUnit.SECONDS)

    @Test
    fun `the page is reached by its fixed name`() {
        use(own.at())
        assertEquals("ok", page())
        assertEquals("found ${own.at()}", next())
        assertEquals(authority.removeSuffix(":443"), own.requests.single())
    }

    @Test
    fun `another computer at a known address is passed over`() {
        val other = server { TlsServer() }
        use(other.at(), own.at())
        assertEquals("ok", page())
        assertEquals(own.at(), tunnel.current)
        assertEquals(0, other.requests.size)
    }

    @Test
    fun `only another computer answers`() {
        val other = server { TlsServer() }
        use(other.at())
        assertThrows(IOException::class.java) { page() }
        assertEquals("lost true", next())
        assertEquals(0, other.requests.size)
    }

    @Test
    fun `nothing answers`() {
        val port = own.port
        own.close()
        use(Address("127.0.0.1", port))
        assertThrows(IOException::class.java) { page() }
        assertEquals("lost false", next())
        assertNull(tunnel.current)
    }

    @Test
    fun `it goes over to an address that works`() {
        val second = server { own.again("127.0.0.2", 0) }
        use(own.at(), second.at("127.0.0.2"))
        page()
        servers.first { it !== if (tunnel.current == own.at()) second else own }.close()
        assertEquals("ok", page())
    }

    @Test
    fun `an open connection ends when the way changes`() {
        val other = server { own.again("127.0.0.2", 0) }
        use(own.at())
        val socket = connect(authority)
        assertTrue(socket.second.startsWith("HTTP/1.1 200"))
        use(other.at("127.0.0.2"))
        assertEquals(-1, socket.first.getInputStream().read())
        assertEquals("ok", page())
    }

    @Test
    fun `a replaced computer is refused by whoever opens the connection`() {
        use(own.at())
        page()
        val port = own.port
        own.close()
        val forger = server { TlsServer(port = port) }
        // The way is known, so the tunnel leads there, but the certificate is wrong.
        assertThrows(IOException::class.java) { page() }
        assertEquals(0, forger.requests.size)
    }

    @Test
    fun `it leads nowhere else`() {
        use(own.at())
        for (target in listOf("example.org:443", "127.0.0.1:${own.port}", authority.replace("443", "80"), "x.$authority"))
            assertTrue(target, connect(target).second.startsWith("HTTP/1.1 403"))
        tunnel.computer = null
        assertTrue(connect(authority).second.startsWith("HTTP/1.1 403"))
    }

    private fun connect(target: String): Pair<Socket, String> {
        val socket = Socket(InetAddress.getByName("127.0.0.1"), tunnel.port).apply { soTimeout = 8_000 }
        socket.getOutputStream().write("CONNECT $target HTTP/1.1\r\nHost: $target\r\n\r\n".toByteArray())
        val answer = StringBuilder()
        while (!answer.endsWith("\r\n\r\n")) answer.append(socket.getInputStream().read().also { check(it >= 0) }.toChar())
        return socket to answer.toString()
    }
}
