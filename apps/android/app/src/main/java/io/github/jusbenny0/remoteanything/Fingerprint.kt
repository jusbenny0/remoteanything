package io.github.jusbenny0.remoteanything

import java.security.MessageDigest
import java.util.Base64

/** SHA-256 of the certificate of one computer. */
class Fingerprint private constructor(private val bytes: ByteArray) {
    fun fits(certificate: ByteArray): Boolean = MessageDigest.isEqual(bytes, sha256(certificate))

    /** As in the code and in the protocol. */
    fun encoded(): String = encode(bytes)

    /** As `ractl pair` prints it. */
    fun readable(): String = bytes.joinToString(":") { "%02X".format(it) }

    /** What the agent calls its server id. */
    val id = bytes.take(8).joinToString("") { "%02x".format(it) }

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

private fun encode(bytes: ByteArray) = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

/** base64url without padding, of exactly this length and written the one right way. */
private fun decode(text: String, length: Int): ByteArray? =
    try {
        Base64.getUrlDecoder().decode(text).takeIf { it.size == length && encode(it) == text }
    } catch (_: IllegalArgumentException) {
        null
    }
