package io.github.jusbenny0.remoteanything

import java.io.File
import java.net.InetAddress
import java.net.Socket
import java.security.KeyPairGenerator
import java.security.KeyStore
import java.util.Collections
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLServerSocket
import kotlin.concurrent.thread

/** A computer with a certificate that it made itself. It answers `ok` and remembers the `Host` of each request. */
class TlsServer(address: String = "127.0.0.1", port: Int = 0, private val keys: KeyStore = newKeys()) : AutoCloseable {
    val requests: MutableList<String> = Collections.synchronizedList(mutableListOf())
    private val open = Collections.synchronizedList(mutableListOf<Socket>())
    private val server: SSLServerSocket
    val port get() = server.localPort
    val certificate: ByteArray get() = keys.getCertificate("a").encoded
    val fingerprint = Fingerprint.of(certificate)

    init {
        val managers = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm()).apply { init(keys, PASSWORD) }
        val tls = SSLContext.getInstance("TLS").apply { init(managers.keyManagers, null, null) }
        server = tls.serverSocketFactory.createServerSocket(port, 20, InetAddress.getByName(address)) as SSLServerSocket
        thread(isDaemon = true) {
            while (!server.isClosed) runCatching {
                val client = server.accept()
                open += client
                thread(isDaemon = true) { runCatching { client.use(::answer) } }
            }
        }
    }

    /** `/stay` keeps the connection, as a WebSocket does. */
    private fun answer(client: Socket) {
        val lines = client.getInputStream().bufferedReader()
        while (true) {
            val first = lines.readLine() ?: return
            val head = generateSequence { lines.readLine()?.ifEmpty { null } }.toList()
            requests += head.first { it.startsWith("Host: ") }.removePrefix("Host: ")
            client.getOutputStream().write("HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\nok".toByteArray())
            if ("/stay" !in first) return
        }
    }

    override fun close() {
        server.close()
        open.toList().forEach { runCatching { it.close() } }
    }

    fun again(address: String, port: Int) = TlsServer(address, port, keys)

    /** Shows the certificate of this one, but has only a key of its own. */
    fun copied(port: Int = 0): TlsServer {
        val other = KeyPairGenerator.getInstance("EC").apply { initialize(256) }.generateKeyPair().private
        return TlsServer(port = port, keys = KeyStore.getInstance("PKCS12").apply {
            load(null, PASSWORD)
            setKeyEntry("a", other, PASSWORD, arrayOf(keys.getCertificate("a")))
        })
    }

    companion object {
        private val PASSWORD = "password".toCharArray()

        private fun newKeys(): KeyStore {
            val file = File.createTempFile("server", ".p12").apply { delete() }
            try {
                val made = ProcessBuilder(
                    File(System.getProperty("java.home"), "bin/keytool").path, "-genkeypair", "-alias", "a", "-keyalg", "EC",
                    "-dname", "CN=remoteanything.local", "-storetype", "PKCS12", "-keystore", file.path, "-storepass", String(PASSWORD),
                ).redirectErrorStream(true).start()
                check(made.waitFor() == 0) { made.inputStream.reader().readText() }
                return KeyStore.getInstance("PKCS12").apply { file.inputStream().use { load(it, PASSWORD) } }
            } finally {
                file.delete()
            }
        }
    }
}
