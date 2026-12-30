package io.github.jusbenny0.remoteanything

import android.content.Context
import java.io.IOException
import java.util.concurrent.CompletableFuture
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutionException
import java.util.concurrent.TimeUnit
import java.util.concurrent.TimeoutException
import java.util.concurrent.atomic.AtomicInteger
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.json.JSONException
import org.json.JSONObject

/** The computer said no. [code] is one of those in docs/PROTOCOL.md. */
class Refused(val code: String) : IOException(code)

/**
 * A connection of the app itself, for what is done while the page is closed. It
 * is the same device for the computer: the same key, the same certificate and
 * the permissions that a person gave this phone. It also finds the way there as
 * the page does, through a [Tunnel] of its own.
 *
 * Everything here waits for the network, so it is not for the main thread.
 */
class Link private constructor(private val computer: Computer, private val on: Events) : WebSocketListener(), AutoCloseable {
    interface Events {
        fun event(data: JSONObject) {}
        /** The connection is gone, also after [close]. */
        fun ended() {}
    }

    private val numbers = AtomicInteger()
    private val waiting = ConcurrentHashMap<Int, CompletableFuture<JSONObject>>()
    private val hello = CompletableFuture<JSONObject>()
    private val welcome = CompletableFuture<JSONObject>()
    private val tunnel = Tunnel(object : Tunnel.Events {
        override fun found(address: Address) = Unit
        override fun lost(isForged: Boolean) = Unit
    })
    private lateinit var socket: WebSocket
    private lateinit var client: OkHttpClient
    @Volatile var isOver = false
        private set

    lateinit var permissions: Set<String>
        private set
    lateinit var features: Set<String>
        private set

    /** The `data` of the answer, or an empty object if there is nothing to tell. */
    fun ask(type: String, vararg fields: Pair<String, Any>): JSONObject {
        val id = numbers.incrementAndGet()
        val answer = CompletableFuture<JSONObject>()
        waiting[id] = answer
        try {
            tell(JSONObject(mapOf("id" to id, "type" to type, *fields)))
            return answer.await()
        } finally {
            waiting.remove(id)
        }
    }

    /** Large data that an answer named by its [path], or `null` if it is not there or too large. */
    fun fetch(path: String): ByteArray? {
        if (!path.startsWith("/t/")) return null
        val call = client.newCall(Request.Builder().url("${computer.origin}$path").build())
        call.timeout().timeout(PATIENCE, TimeUnit.SECONDS)
        call.execute().use { answer ->
            if (!answer.isSuccessful) return null
            val source = answer.body.source()
            return if (source.request(LARGEST + 1)) null else source.readByteArray()
        }
    }

    override fun close() {
        socket.close(1000, null)
        end(IOException("closed"))
    }

    private fun tell(message: JSONObject) {
        if (isOver || !socket.send(message.toString())) throw IOException("the connection has ended")
    }

    /** After the network changed. The connection ends if there is a better way, and stays otherwise. */
    fun refresh() = tunnel.refresh()

    private fun greet(sign: Sign, called: (String) -> Unit) {
        // It says its name first, so that is known also if the rest fails.
        called(hello.await().optString("server_name"))
        val nonce = hello.await().run {
            if (getInt("protocol") != Handshake.PROTOCOL) throw Refused("unsupported_protocol")
            Handshake.decode(getString("nonce"))
        }
        val fingerprint = Handshake.decode(computer.fingerprint.encoded())
        var id = ""
        val signature = sign.sign { key ->
            id = Handshake.deviceId(key)
            Handshake.auth(fingerprint, nonce, id)
        }
        tell(
            JSONObject().put("type", "auth").put("protocol", Handshake.PROTOCOL)
                .put("device_id", id).put("signature", Handshake.encode(signature)),
        )
        val answer = welcome.await()
        permissions = answer.texts("permissions").toSet()
        features = answer.texts("features").toSet()
    }

    override fun onMessage(webSocket: WebSocket, text: String) {
        try {
            val message = JSONObject(text)
            when (message.getString("type")) {
                "hello" -> hello.complete(message)
                "auth.ok" -> welcome.complete(message)
                "result" -> waiting[message.getInt("id")]?.complete(message.optJSONObject("data") ?: JSONObject())
                "event" -> on.event(message.getJSONObject("data"))
                "error" -> {
                    val error = Refused(message.getString("code"))
                    if (message.has("id")) waiting[message.getInt("id")]?.completeExceptionally(error)
                    else listOf(hello, welcome).forEach { it.completeExceptionally(error) }
                }
            }
        } catch (error: JSONException) {
            end(IOException(error))
            webSocket.cancel()
        }
    }

    override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
        webSocket.close(1000, null)
        end(IOException("closed by the computer"))
    }

    override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) = end(t as? IOException ?: IOException(t))

    private fun end(why: IOException) {
        synchronized(this) {
            if (isOver) return
            isOver = true
        }
        (waiting.values + hello + welcome).forEach { it.completeExceptionally(why) }
        tunnel.close()
        on.ended()
    }

    /** Signs what the function makes of the public key. */
    fun interface Sign {
        fun sign(message: (publicKey: ByteArray) -> ByteArray): ByteArray
    }

    companion object {
        private const val PATIENCE = 8L
        private const val LARGEST = 4L * 1024 * 1024
        private val QUIET = object : Events {}

        fun open(context: Context, computer: Computer, on: Events = QUIET): Link =
            open(computer, Signer(context, computer)::sign, on) { name ->
                if (Wake(context).called(computer, name)) Widgets.tell(context)
            }

        internal fun open(computer: Computer, sign: Sign, on: Events = QUIET, called: (name: String) -> Unit = {}): Link {
            val link = Link(computer, on)
            link.tunnel.computer = computer
            val trust = Pinned.trust(computer.fingerprint)
            link.client = OkHttpClient.Builder()
                .sslSocketFactory(Pinned.factory(trust), trust)
                // The certificate itself was compared, the name in it says nothing.
                .hostnameVerifier { _, _ -> true }
                .proxy(link.tunnel.proxy)
                .followRedirects(false)
                .connectTimeout(PATIENCE, TimeUnit.SECONDS)
                .pingInterval(20, TimeUnit.SECONDS)
                .build()
            link.socket = link.client.newWebSocket(Request.Builder().url("${computer.origin}/").build(), link)
            try {
                link.greet(sign, called)
                return link
            } catch (error: Exception) {
                link.close()
                throw error as? IOException ?: IOException(error)
            }
        }

        private fun CompletableFuture<JSONObject>.await(): JSONObject =
            try {
                get(PATIENCE, TimeUnit.SECONDS)
            } catch (error: ExecutionException) {
                throw error.cause as? IOException ?: IOException(error.cause)
            } catch (error: TimeoutException) {
                throw IOException("no answer", error)
            }

        private fun JSONObject.texts(name: String): List<String> =
            optJSONArray(name)?.let { list -> List(list.length()) { list.getString(it) } } ?: emptyList()
    }
}
