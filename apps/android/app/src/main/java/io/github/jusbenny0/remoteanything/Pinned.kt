package io.github.jusbenny0.remoteanything

import android.annotation.SuppressLint
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.Proxy
import java.net.Socket
import java.net.URL
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.X509TrustManager

/** Connections of the app itself. Those of the page are checked in [Client]. */
object Pinned {
    private const val PATIENCE = 8_000
    private val clock = Executors.newSingleThreadScheduledExecutor { Thread(it, "patience").apply { isDaemon = true } }

    /** Accepts one certificate and no other, whoever issued it. */
    @SuppressLint("CustomX509TrustManager")
    private class Only(private val check: (X509Certificate) -> Boolean) : X509TrustManager {
        override fun checkServerTrusted(chain: Array<out X509Certificate>, authType: String) {
            if (chain.isEmpty() || !check(chain[0])) throw CertificateException("another certificate")
        }

        override fun checkClientTrusted(chain: Array<out X509Certificate>, authType: String) =
            throw CertificateException("this is not a server")

        override fun getAcceptedIssuers() = emptyArray<X509Certificate>()
    }

    fun trust(fingerprint: Fingerprint): X509TrustManager = Only { fingerprint.fits(it.encoded) }

    fun factory(trust: X509TrustManager): SSLSocketFactory =
        SSLContext.getInstance("TLS").apply { init(null, arrayOf(trust), null) }.socketFactory

    fun open(url: URL, fingerprint: Fingerprint, way: Proxy = Proxy.NO_PROXY): HttpsURLConnection =
        (url.openConnection(way) as HttpsURLConnection).apply {
            sslSocketFactory = factory(trust(fingerprint))
            // The certificate itself was compared, the name in it says nothing.
            setHostnameVerifier { _, _ -> true }
            instanceFollowRedirects = false
            connectTimeout = PATIENCE
            readTimeout = 30_000
        }

    /**
     * The certificate that is shown at an address, for a person to compare. The
     * connection is refused during the handshake and nothing is sent over it.
     */
    fun look(ip: InetAddress, port: Int, patience: Int = PATIENCE): Fingerprint {
        var seen: Fingerprint? = null
        val sockets = factory(Only { seen = Fingerprint.of(it.encoded); false })
        try {
            (sockets.createSocket() as SSLSocket).use {
                it.soTimeout = patience
                it.connect(InetSocketAddress(ip, port), patience)
                it.startHandshake()
            }
        } catch (error: java.io.IOException) {
            if (seen == null) throw error
        }
        return seen ?: throw java.io.IOException("no certificate")
    }

    /**
     * Whether the computer answers at an address: `false` if it is another one,
     * `null` if it is not known. The handshake is finished, because everybody can
     * show a certificate, but only its owner has the key. Nothing is sent after it.
     */
    fun answers(ip: InetAddress, port: Int, fingerprint: Fingerprint, patience: Int): Boolean? {
        var isOther = false
        val sockets = factory(Only { certificate -> fingerprint.fits(certificate.encoded).also { isOther = !it } })
        val socket = Socket()
        // For all of it together, however slowly the other side goes on.
        val end = clock.schedule({ socket.close() }, patience.toLong(), TimeUnit.MILLISECONDS)
        return try {
            socket.connect(InetSocketAddress(ip, port), patience)
            socket.soTimeout = patience
            (sockets.createSocket(socket, ip.hostAddress, port, true) as SSLSocket).startHandshake()
            true
        } catch (_: java.io.IOException) {
            if (isOther) false else null
        } finally {
            end.cancel(false)
            socket.close()
        }
    }
}
