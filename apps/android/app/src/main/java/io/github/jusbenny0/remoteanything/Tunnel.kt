package io.github.jusbenny0.remoteanything

import java.io.IOException
import java.io.InputStream
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.NetworkInterface
import java.net.Proxy
import java.net.ServerSocket
import java.net.Socket
import java.util.concurrent.ConcurrentHashMap
import java.util.concurrent.ExecutorCompletionService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

/**
 * The way from the page to the computer, whichever of its addresses works now.
 * The WebView uses it as its proxy, so the page keeps one origin.
 *
 * It only passes bytes on. The encryption goes from the page to the computer,
 * and the certificate is checked at both: here to find the right address, and
 * in [Client] for every connection.
 */
class Tunnel(private val on: Events) {
    interface Events {
        /** The computer answers there. */
        fun found(address: Address)
        /** It answers nowhere. [isForged]: something else did, with another certificate. */
        fun lost(isForged: Boolean)
    }

    private class Way(val address: Address, val target: InetSocketAddress)

    private val workers = Executors.newCachedThreadPool { Thread(it, "tunnel").apply { isDaemon = true } }
    private val door = ServerSocket(0, 50, InetAddress.getByName("127.0.0.1"))
    private val open = ConcurrentHashMap.newKeySet<Socket>()
    private val searching = Any()
    @Volatile private var way: Way? = null
    /** When the last search ended with nothing. */
    @Volatile private var failedAt = 0L

    /** Whose page may use the tunnel, and where to look for it. */
    @Volatile var computer: Computer? = null
        set(value) {
            val isOther = value?.fingerprint != field?.fingerprint || value?.authority != field?.authority
            val isGone = value?.places?.none { it.address == way?.address } != false
            field = value
            failedAt = 0
            if (isOther || isGone) leave()
        }

    val port get() = door.localPort
    val proxy get() = Proxy(Proxy.Type.HTTP, InetSocketAddress("127.0.0.1", port))
    /** Where the connection leads now. */
    val current get() = way?.address

    init {
        workers.execute {
            while (true) {
                val client = try { door.accept() } catch (_: IOException) { break }
                if (open.size >= 2 * LIMIT) client.close() else workers.execute { serve(client) }
            }
        }
    }

    /** Looks for the best way again, after the network changed. Connections stay if theirs is still the best. */
    fun refresh() = workers.execute {
        for (socket in open) if (isStranded(socket)) shut(socket)
        synchronized(searching) {
            val before = way
            val now = search() ?: return@synchronized
            if (before?.target != now.target) leave()
            way = now
        }
    }

    fun close() {
        door.close()
        leave()
        workers.shutdownNow()
    }

    private fun leave() {
        way = null
        open.forEach(::shut)
    }

    private fun serve(client: Socket) {
        open += client
        try {
            client.tcpNoDelay = true
            client.soTimeout = PATIENCE
            val output = client.getOutputStream()
            val asked = Regex("CONNECT ([^ ]+) HTTP/1\\.[01]").matchEntire(head(client.getInputStream()))?.groupValues?.get(1)
            if (asked == null || asked != computer?.authority) {
                output.write("HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                return shut(client)
            }
            val server = connect()
            if (server == null) {
                output.write("HTTP/1.1 502 Bad Gateway\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".toByteArray())
                return shut(client)
            }
            open += server
            client.soTimeout = 0
            output.write("HTTP/1.1 200 OK\r\n\r\n".toByteArray())
            workers.execute { pass(server, client) }
            pass(client, server)
        } catch (_: IOException) {
            shut(client)
        }
    }

    /** The first line. The rest is read too, or it would get to the computer. */
    private fun head(input: InputStream): String {
        val bytes = StringBuilder()
        while (!bytes.endsWith("\r\n\r\n")) {
            val next = input.read()
            if (next < 0 || bytes.length > 8192) throw IOException("not a request")
            bytes.append(next.toChar())
        }
        return bytes.lineSequence().first()
    }

    private fun pass(from: Socket, to: Socket) {
        try {
            val (input, output) = from.getInputStream() to to.getOutputStream()
            val bytes = ByteArray(32 * 1024)
            while (true) {
                val count = input.read(bytes)
                if (count < 0) break
                output.write(bytes, 0, count)
            }
        } catch (_: IOException) {
            // Either end is gone, so both are.
        }
        shut(from)
        shut(to)
    }

    private fun shut(socket: Socket) {
        open -= socket
        try { socket.close() } catch (_: IOException) {}
    }

    /** Whether the network that it goes through is gone. */
    private fun isStranded(socket: Socket): Boolean =
        !socket.inetAddress.isLoopbackAddress &&
            try { NetworkInterface.getByInetAddress(socket.localAddress) == null } catch (_: IOException) { true }

    private fun connect(): Socket? {
        way?.let { known -> dial(known)?.let { return it } }
        return synchronized(searching) {
            // Somebody else may have found it, or found nothing, while this one waited.
            way?.let { known -> dial(known)?.let { return@synchronized it } }
            if (System.nanoTime() - failedAt < TimeUnit.SECONDS.toNanos(1) && failedAt != 0L) return@synchronized null
            way = search()
            way?.let(::dial)
        }
    }

    private fun dial(way: Way): Socket? {
        val socket = Socket()
        return try {
            socket.tcpNoDelay = true
            socket.connect(way.target, 2_000)
            socket
        } catch (_: IOException) {
            shut(socket)
            null
        }
    }

    /** Tries all addresses at once and takes the first that shows the right certificate, a local one if it can. */
    private fun search(): Way? {
        val computer = computer ?: return null
        val race = ExecutorCompletionService<Way?>(workers)
        val isForged = AtomicBoolean()
        val tries = computer.places.map { (address) ->
            race.submit {
                if (address.isTailscale && computer.places.any { !it.address.isTailscale }) Thread.sleep(HEAD_START)
                InetAddress.getAllByName(address.host).take(3).firstNotNullOfOrNull { ip ->
                    val seen = try { Pinned.look(ip, address.port, PATIENCE) } catch (_: IOException) { null }
                    if (seen != null && seen != computer.fingerprint) isForged.set(true)
                    if (seen == computer.fingerprint) Way(address, InetSocketAddress(ip, address.port)) else null
                }
            }
        }
        val end = System.nanoTime() + TimeUnit.MILLISECONDS.toNanos(PATIENCE + HEAD_START)
        var found: Way? = null
        for (ignored in tries) {
            val done = race.poll(end - System.nanoTime(), TimeUnit.NANOSECONDS) ?: break
            found = try { done.get() } catch (_: java.util.concurrent.ExecutionException) { null }
            if (found != null) break
        }
        tries.forEach { it.cancel(true) }
        // A person chose another computer meanwhile.
        if (computer.fingerprint != this.computer?.fingerprint) return null
        failedAt = if (found == null) System.nanoTime() else 0
        if (found == null) on.lost(isForged.get()) else on.found(found.address)
        return found
    }

    private companion object {
        const val LIMIT = 32
        const val PATIENCE = 3_000
        /** For local addresses, which are faster and work without Tailscale. */
        const val HEAD_START = 300L
    }
}
