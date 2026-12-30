package io.github.jusbenny0.remoteanything

import java.io.IOException
import java.security.KeyPairGenerator
import java.security.Signature
import java.util.concurrent.CompletableFuture
import java.util.concurrent.TimeUnit
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import okhttp3.tls.HandshakeCertificates
import okhttp3.tls.HeldCertificate
import org.json.JSONArray
import org.json.JSONObject
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

/** Against a server that checks the signature as the agent does. */
class LinkTest {
    private val certificate = HeldCertificate.Builder().commonName("remoteanything.local").build()
    private val pair = KeyPairGenerator.getInstance("Ed25519").generateKeyPair()
    private val key = pair.public.encoded.takeLast(32).toByteArray()
    private val nonce = ByteArray(32) { 4 }
    private var isKnown = true
    private val server = MockWebServer().apply {
        useHttps(HandshakeCertificates.Builder().heldCertificate(certificate).build().sslSocketFactory())
        start()
    }

    private val agent = object : WebSocketListener() {
        override fun onOpen(webSocket: WebSocket, response: Response) {
            webSocket.send("""{"type":"hello","protocol":2,"server_id":"s","server_name":"desk","fingerprint":"a lie","nonce":"${Handshake.encode(nonce)}"}""")
        }

        override fun onMessage(webSocket: WebSocket, text: String) {
            val message = JSONObject(text)
            when (message.getString("type")) {
                "auth" -> webSocket.send(if (isRight(message)) WELCOME else """{"type":"error","code":"unauthorized","message":""}""")
                "volume.get" -> {
                    webSocket.send("""{"type":"event","data":{"volume":{"level":0.5,"muted":false}}}""")
                    webSocket.send("""{"type":"result","id":${message.getInt("id")},"data":{"volume":{"level":0.4,"muted":false}}}""")
                }
                "power" -> webSocket.send("""{"type":"error","id":${message.getInt("id")},"code":"forbidden","message":""}""")
                "media.control" -> webSocket.close(1000, null)
            }
        }

        override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
            webSocket.close(code, null)
        }
    }

    private fun isRight(auth: JSONObject): Boolean {
        val print = Handshake.decode(own.encoded())
        return isKnown && auth.getString("device_id") == Handshake.deviceId(key) && Signature.getInstance("Ed25519").run {
            initVerify(pair.public)
            update(Handshake.auth(print, nonce, Handshake.deviceId(key)))
            verify(Handshake.decode(auth.getString("signature")))
        }
    }

    private val own = Fingerprint.of(certificate.certificate.encoded)
    private val authority = Computer.authorityOf(own)
    private val dead = Place(Address("127.0.0.1", 1))
    private val places by lazy { listOf(dead, Place(Address("127.0.0.1", server.port))) }
    private var signed = 0

    private fun open(fingerprint: Fingerprint = own, on: Link.Events = object : Link.Events {}, called: (String) -> Unit = {}): Link {
        server.enqueue(MockResponse.Builder().webSocketUpgrade(agent).build())
        return Link.open(Computer(fingerprint, authority, places), { message ->
            signed++
            Signature.getInstance("Ed25519").run {
                initSign(pair.private)
                update(message(key))
                sign()
            }
        }, on, called)
    }

    @After
    fun end() = server.close()

    @Test
    fun `it signs in with the key of the phone and asks`() {
        val event = CompletableFuture<JSONObject>()
        open(on = object : Link.Events { override fun event(data: JSONObject) { event.complete(data) } }).use { link ->
            assertEquals(setOf("audio", "wake"), link.permissions)
            assertEquals(0.4, link.ask("volume.get").getJSONObject("volume").getDouble("level"), 0.0)
            assertEquals(0.5, event.get(5, TimeUnit.SECONDS).getJSONObject("volume").getDouble("level"), 0.0)
        }
        // The first address is dead, and the name is the one at every address.
        assertEquals(authority.removeSuffix(":443"), server.takeRequest().headers["Host"])
    }

    @Test
    fun `a missing permission is told`() {
        open().use { link ->
            assertEquals("forbidden", assertThrows(Refused::class.java) { link.ask("power", "action" to "lock") }.code)
        }
    }

    @Test
    fun `the name is told also to a phone that may not sign in`() {
        isKnown = false
        val names = mutableListOf<String>()
        assertThrows(Refused::class.java) { open(called = names::add) }
        assertEquals(listOf("desk"), names)
    }

    @Test
    fun `another certificate is refused before anything is signed`() {
        assertThrows(IOException::class.java) { open(Fingerprint.of(byteArrayOf(1))) }
        assertEquals(0, signed)
    }

    @Test
    fun `a removed phone is refused`() {
        isKnown = false
        assertEquals("unauthorized", assertThrows(Refused::class.java) { open() }.code)
    }

    @Test
    fun `an end is told and nothing waits for it`() {
        val ended = CompletableFuture<Unit>()
        val link = open(on = object : Link.Events { override fun ended() { ended.complete(Unit) } })
        val begin = System.nanoTime()
        assertThrows(IOException::class.java) { link.ask("media.control", "command" to "play") }
        assertThrows(IOException::class.java) { link.ask("volume.get") }
        ended.get(5, TimeUnit.SECONDS)
        assertTrue(System.nanoTime() - begin < 4_000_000_000)
    }

    private companion object {
        val WELCOME = JSONObject().put("type", "auth.ok").put("device_id", "x")
            .put("permissions", JSONArray(listOf("audio", "wake"))).put("features", JSONArray(listOf("wake")))
            .put("addresses", JSONArray(listOf("192.0.2.5:9797"))).toString()
    }
}
