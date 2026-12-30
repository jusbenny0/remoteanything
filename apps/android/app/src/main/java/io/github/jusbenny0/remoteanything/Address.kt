package io.github.jusbenny0.remoteanything

import java.security.MessageDigest
import java.util.Base64

/** Where a computer answers, as somebody wrote it: a name or an address, and a port. */
data class Address(val host: String, val port: Int) {
    override fun toString() = "$host:$port"

    companion object {
        private const val PORT = 9797
        private val HOST = Regex("[A-Za-z0-9]([A-Za-z0-9.-]{0,251}[A-Za-z0-9])?")

        /** `null` if there is no address in it, or one without encryption. */
        fun parse(written: String): Address? {
            val rest = written.trim().replace(Regex("^https://", RegexOption.IGNORE_CASE), "")
            if ("://" in rest) return null
            return split(rest.replace(Regex("[/?#].*$"), ""), PORT)
        }

        internal fun split(text: String, usual: Int?): Address? {
            val parts = text.split(":")
            val port = when (parts.size) {
                1 -> usual
                2 -> parts[1].takeIf { it.matches(Regex("[0-9]{1,5}")) }?.toInt()
                else -> null
            }
            if (port == null || port !in 1..65535 || !parts[0].matches(HOST)) return null
            return Address(parts[0], port)
        }
    }
}

/** SHA-256 of the certificate of one computer. */
class Fingerprint private constructor(private val bytes: ByteArray) {
    fun fits(certificate: ByteArray): Boolean = MessageDigest.isEqual(bytes, sha256(certificate))

    /** As in the code and in the protocol. */
    fun encoded(): String = encode(bytes)

    /** As `ractl pair` prints it. */
    fun readable(): String = bytes.joinToString(":") { "%02X".format(it) }

    override fun equals(other: Any?) = other is Fingerprint && bytes.contentEquals(other.bytes)
    override fun hashCode() = bytes.contentHashCode()

    companion object {
        fun of(certificate: ByteArray) = Fingerprint(sha256(certificate))
        fun parse(encoded: String): Fingerprint? = decode(encoded, 32)?.let(::Fingerprint)

        private fun sha256(bytes: ByteArray) = MessageDigest.getInstance("SHA-256").digest(bytes)
    }
}

/** What the QR code of `ractl pair` says. */
class Invitation private constructor(val address: Address, val fingerprint: Fingerprint, private val secret: String) {
    /** For the client. Made anew, so that nothing else from the code gets there. */
    fun fragment() = "#pair?v=1&fp=${fingerprint.encoded()}&s=$secret"

    companion object {
        private val LINK = Regex("""https://([^\s/?#@\\]+)/#pair\?([^\s#]+)""")

        /** Finds the link also in the middle of a text that was shared. */
        fun parse(text: String): Invitation? {
            val (host, query) = LINK.find(text)?.destructured ?: return null
            val pairs = query.split("&").map { it.substringBefore("=") to it.substringAfter("=", "") }
            val fields = pairs.toMap()
            if (fields.size != pairs.size || fields["v"] != "1") return null
            return Invitation(
                Address.split(host, null) ?: return null,
                Fingerprint.parse(fields["fp"] ?: "") ?: return null,
                fields["s"]?.takeIf { decode(it, 16) != null } ?: return null,
            )
        }
    }
}

/** The one computer that this app talks to. */
data class Computer(val ip: String, val port: Int, val name: String, val fingerprint: Fingerprint) {
    /** As a browser writes it, without the usual port. */
    val origin = if (port == 443) "https://$ip" else "https://$ip:$port"

    fun owns(url: String) = url == origin || url.startsWith("$origin/")
}

private fun encode(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

/** base64url without padding, of exactly this length and written the one right way. */
private fun decode(text: String, length: Int): ByteArray? =
    try {
        Base64.getUrlDecoder().decode(text).takeIf { it.size == length && encode(it) == text }
    } catch (_: IllegalArgumentException) {
        null
    }
