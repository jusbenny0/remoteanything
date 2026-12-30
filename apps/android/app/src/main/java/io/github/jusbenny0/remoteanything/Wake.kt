package io.github.jusbenny0.remoteanything

import android.annotation.SuppressLint
import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities.TRANSPORT_ETHERNET
import android.net.NetworkCapabilities.TRANSPORT_VPN
import android.net.NetworkCapabilities.TRANSPORT_WIFI
import androidx.core.content.edit
import java.io.IOException
import java.net.DatagramPacket
import java.net.DatagramSocket
import java.net.Inet4Address
import java.net.InetAddress
import org.json.JSONObject

/** The phone is not in the network of the computer. */
class NotAtHome : IOException("this is not the network of the computer")

/** What wakes one computer: its network cards, and where it was seen. */
data class Sleeper(val macs: List<String>, val addresses: List<String>)

/** Turns the computer on (Wake on LAN), with what it told while it was running. */
class Wake(private val context: Context) {
    private val saved = context.getSharedPreferences("wake", Context.MODE_PRIVATE)

    /** `null` if it never told, or if another computer did. */
    fun sleeper(computer: Computer): Sleeper? {
        if (saved.getString("fingerprint", null) != computer.fingerprint.encoded()) return null
        val macs = saved.getString("macs", "")!!.split(" ").filter { parse(it) != null }
        if (macs.isEmpty()) return null
        return Sleeper(macs, computer.places.map { it.address.host })
    }

    /** What the computer calls itself, or `null` until it told. */
    fun name(computer: Computer): String? {
        // Up to 0.2.2 it was kept with the rest only.
        val owner = saved.getString("named", null) ?: saved.getString("fingerprint", null)
        return saved.getString("name", null)?.let(::tidy)?.takeIf { it.isNotEmpty() && owner == computer.fingerprint.encoded() }
    }

    /** The computer said its name. Tells whether that is news. */
    fun called(computer: Computer, said: String): Boolean {
        val name = tidy(said)
        if (name.isEmpty() || name == name(computer)) return false
        saved.edit {
            putString("named", computer.fingerprint.encoded())
            putString("name", name)
        }
        return true
    }

    fun forget() = saved.edit { clear() }

    /** Asks the computer, at most once a day. Waits for the network. */
    fun learn(computer: Computer) {
        val now = System.currentTimeMillis()
        val isKnown = saved.getString("fingerprint", null) == computer.fingerprint.encoded()
        // Nothing else tells whether the computer lets the phone in again.
        if (isKnown && Seen(context).problem == null && now - saved.getLong("at", 0) in 0..DAY) return
        Link.open(context, computer).use { link ->
            val mayWake = "wake" in link.permissions && "wake" in link.features
            val macs = if (mayWake) macs(link.ask("wake.list")) else emptyList()
            saved.edit {
                putString("fingerprint", computer.fingerprint.encoded())
                putString("macs", macs.joinToString(" "))
                putLong("at", now)
            }
        }
    }

    /** Only into the network of the computer: in another one everybody would see its address. */
    fun send(sleeper: Sleeper) {
        val homes = networks().flatMap { (network, own) ->
            own.mapNotNull { (ip, length) -> everybody(ip, length, sleeper.addresses)?.let { network to it } }
        }
        if (homes.isEmpty()) throw NotAtHome()
        val packets = sleeper.macs.mapNotNull(::parse).map(::packet)
        var problem: IOException? = null
        var isSent = false
        // A packet may get lost, and nobody answers.
        repeat(TIMES) { turn ->
            if (turn > 0) Thread.sleep(100)
            for ((network, to) in homes) try {
                DatagramSocket().use { socket ->
                    network.bindSocket(socket)
                    socket.broadcast = true
                    packets.forEach { socket.send(DatagramPacket(it, it.size, to, PORT)) }
                }
                isSent = true
            } catch (error: IOException) {
                problem = error
            }
        }
        if (!isSent) throw problem ?: IOException("nothing was sent")
    }

    /** Local networks of the phone, with its addresses in them. A VPN goes past them. */
    @SuppressLint("MissingPermission")
    private fun networks(): List<Pair<Network, List<Pair<Inet4Address, Int>>>> {
        val manager = context.getSystemService(ConnectivityManager::class.java)
        @Suppress("DEPRECATION")
        return manager.allNetworks.mapNotNull { network ->
            val can = manager.getNetworkCapabilities(network) ?: return@mapNotNull null
            val isLocal = can.hasTransport(TRANSPORT_WIFI) || can.hasTransport(TRANSPORT_ETHERNET)
            if (!isLocal || can.hasTransport(TRANSPORT_VPN)) return@mapNotNull null
            val own = manager.getLinkProperties(network)?.linkAddresses.orEmpty()
            network to own.mapNotNull { link -> (link.address as? Inet4Address)?.let { it to link.prefixLength } }
        }
    }

    companion object {
        /** Longer than any name that a person can read in a widget. */
        private const val LONGEST = 40
        private val HIDDEN = Regex("""[\p{Cc}\p{Cf}\p{Zl}\p{Zp}\s]+""")

        /** A name in one line, without characters that nobody sees. */
        internal fun tidy(name: String, longest: Int = LONGEST): String {
            val seen = name.replace(HIDDEN, " ").trim()
            if (seen.length <= longest) return seen
            return seen.take(longest).dropLastWhile(Char::isHighSurrogate).trim() + "…"
        }

        /** The network cards in the answer, or none if it does not tell them. */
        internal fun macs(answer: JSONObject): List<String> {
            val own = answer.optJSONObject("wake")?.optJSONArray("own") ?: return emptyList()
            return List(own.length()) { own.optString(it) }.filter { parse(it) != null }
        }

        /** The usual port for it. Nobody listens there, the network card reads along. */
        private const val PORT = 9
        private const val TIMES = 3
        private const val DAY = 24 * 60 * 60 * 1000L
        private val NUMBERS = Regex("""(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})""")

        /** Reads `02:00:00:00:00:01`. Not zero, and not the address of a group or of everybody. */
        internal fun parse(mac: String): ByteArray? {
            if (!mac.matches(Regex("[0-9a-fA-F]{2}(:[0-9a-fA-F]{2}){5}"))) return null
            val bytes = mac.split(":").map { it.toInt(16).toByte() }.toByteArray()
            return bytes.takeIf { bytes.any { it != 0.toByte() } && bytes[0].toInt() and 1 == 0 }
        }

        internal fun packet(mac: ByteArray) = ByteArray(6) { -1 } + ByteArray(16 * 6) { mac[it % 6] }

        /**
         * The address of everybody in the network of the phone, `null` if none of
         * [addresses] is in it. Only private ones count, so nothing goes to the internet.
         */
        internal fun everybody(own: InetAddress, length: Int, addresses: List<String>): InetAddress? {
            if (length !in 8..30 || !own.isSiteLocalAddress) return null
            val mask = -1 shl (32 - length)
            val home = number(own.address)
            if (addresses.none { address -> read(address)?.let { it and mask == home and mask } == true }) return null
            val all = home or mask.inv()
            return InetAddress.getByAddress(ByteArray(4) { (all ushr (24 - 8 * it)).toByte() })
        }

        private fun number(bytes: ByteArray) = bytes.fold(0) { all, byte -> (all shl 8) or (byte.toInt() and 0xff) }

        /** A number only. A name would be looked up somewhere. */
        private fun read(address: String): Int? {
            val parts = NUMBERS.matchEntire(address)?.groupValues?.drop(1)?.map { it.toInt() } ?: return null
            return if (parts.any { it > 255 }) null else parts.fold(0) { all, part -> (all shl 8) or part }
        }
    }
}
