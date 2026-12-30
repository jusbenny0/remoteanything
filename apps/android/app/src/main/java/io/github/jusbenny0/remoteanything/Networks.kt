package io.github.jusbenny0.remoteanything

import android.content.Context
import android.net.ConnectivityManager
import android.net.Network
import android.net.NetworkCapabilities
import android.net.NetworkRequest
import android.net.nsd.NsdManager
import android.net.nsd.NsdServiceInfo
import android.os.Handler
import android.os.Looper
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface

/** Tells when a network comes or goes, a VPN too. */
class Networks(context: Context, private val changed: () -> Unit) {
    private val manager = context.getSystemService(ConnectivityManager::class.java)
    private val known = mutableSetOf<Network>()
    private val request = NetworkRequest.Builder()
        .addCapability(NetworkCapabilities.NET_CAPABILITY_INTERNET)
        .removeCapability(NetworkCapabilities.NET_CAPABILITY_NOT_VPN)
        .build()
    private val main = Handler(Looper.getMainLooper())
    /** Several come at once, at the start all there are. */
    private fun tell() {
        main.removeCallbacksAndMessages(null)
        main.postDelayed(changed, 300)
    }

    private val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onAvailable(network: Network) {
            if (known.add(network)) tell()
        }

        override fun onLost(network: Network) {
            known.remove(network)
            tell()
        }
    }

    fun start() = manager.registerNetworkCallback(request, callback, main)

    fun stop() {
        manager.unregisterNetworkCallback(callback)
        main.removeCallbacksAndMessages(null)
        known.clear()
    }
}

/** What the addresses of the phone say about where it is. */
object Whereabouts {
    private fun all() = try {
        NetworkInterface.getNetworkInterfaces().toList().filter { it.isUp }
    } catch (_: java.net.SocketException) {
        emptyList()
    }

    /** Mobile networks use the same range, but only a VPN has such an interface. */
    fun hasTailscale() = all().any { it.name.startsWith("tun") && it.inetAddresses.toList().any { ip -> Address.isTailscale(ip.hostAddress ?: "") } }

    /** Whether the phone is in a network that one of these local addresses would belong to. */
    fun isNear(addresses: List<Address>): Boolean {
        val here = all().filter { !it.name.startsWith("tun") }.flatMap { it.interfaceAddresses }
        return addresses.filter { !it.isTailscale && it.host.matches(Regex("[0-9.]+")) }.any { address ->
            val ip = InetAddress.getByName(address.host)
            here.any { isTogether(it.address, ip, it.networkPrefixLength.toInt()) }
        }
    }

    internal fun isTogether(a: InetAddress, b: InetAddress, prefix: Int): Boolean {
        if (a !is Inet4Address || b !is Inet4Address || a.isLoopbackAddress || prefix !in 1..32) return false
        fun InetAddress.number() = address.fold(0) { all, byte -> (all shl 8) or (byte.toInt() and 0xff) }
        return (a.number() xor b.number()) ushr (32 - prefix) == 0
    }
}

/**
 * Looks for the computer in the network it is in, by its fingerprint and never
 * by its name. What it finds is only an address to try: anybody can announce
 * anything, and the certificate is checked there as everywhere.
 */
class Finder(context: Context, private val found: (Address) -> Unit) {
    private val manager = context.getSystemService(NsdManager::class.java)
    private val waiting = ArrayDeque<NsdServiceInfo>()
    private var isAsking = false
    private var fingerprint: String? = null
    private var search: NsdManager.DiscoveryListener? = null
    private val main = Handler(Looper.getMainLooper())

    fun start(wanted: Fingerprint) {
        if (search != null) return
        fingerprint = wanted.encoded()
        val listener = object : NsdManager.DiscoveryListener {
            override fun onServiceFound(service: NsdServiceInfo) {
                main.post {
                    if (search !== this || waiting.size >= 32) return@post
                    waiting += service
                    ask()
                }
            }

            override fun onStartDiscoveryFailed(type: String, code: Int) {
                main.post { if (search === this) search = null }
            }

            override fun onServiceLost(service: NsdServiceInfo) = Unit
            override fun onDiscoveryStarted(type: String) = Unit
            override fun onDiscoveryStopped(type: String) = Unit
            override fun onStopDiscoveryFailed(type: String, code: Int) = Unit
        }
        search = listener
        manager.discoverServices("_remoteanything._tcp", NsdManager.PROTOCOL_DNS_SD, listener)
    }

    fun stop() {
        val listener = search ?: return
        search = null
        waiting.clear()
        try {
            manager.stopServiceDiscovery(listener)
        } catch (_: IllegalArgumentException) {
            // It did not get to start.
        }
    }

    /** One after another, older phones refuse more. */
    @Suppress("DEPRECATION")
    private fun ask() {
        if (isAsking) return
        val next = waiting.removeFirstOrNull() ?: return
        isAsking = true
        manager.resolveService(next, object : NsdManager.ResolveListener {
            override fun onServiceResolved(service: NsdServiceInfo) {
                val host = service.host
                val isOurs = service.attributes["fp"]?.toString(Charsets.US_ASCII) == fingerprint
                main.post {
                    if (search != null && isOurs && host != null && !host.isLinkLocalAddress) {
                        host.hostAddress?.let { found(Address(it.substringBefore('%'), service.port)) }
                    }
                    done()
                }
            }

            override fun onResolveFailed(service: NsdServiceInfo, code: Int) {
                main.post(::done)
            }

            private fun done() {
                isAsking = false
                ask()
            }
        })
    }
}
