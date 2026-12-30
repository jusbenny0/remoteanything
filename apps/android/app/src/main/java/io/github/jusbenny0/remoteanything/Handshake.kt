package io.github.jusbenny0.remoteanything

import java.nio.ByteBuffer
import java.security.MessageDigest
import java.util.Base64

/** What the app says when it connects by itself. The maths is in docs/PROTOCOL.md. */
object Handshake {
    const val PROTOCOL = 2

    /** SHA-256 over the label and all fields, each preceded by its length. */
    private fun hash(label: String, vararg fields: ByteArray): ByteArray {
        val digest = MessageDigest.getInstance("SHA-256")
        for (field in arrayOf(label.toByteArray(), *fields)) {
            digest.update(ByteBuffer.allocate(4).putInt(field.size).array())
            digest.update(field)
        }
        return digest.digest()
    }

    fun deviceId(publicKey: ByteArray): String =
        hash("remoteanything/1 device", publicKey).take(16).joinToString("") { "%02x".format(it) }

    /** To be signed. [fingerprint] is that of the certificate that was accepted, never one that was told. */
    fun auth(fingerprint: ByteArray, nonce: ByteArray, deviceId: String): ByteArray =
        hash("remoteanything/1 auth", fingerprint, nonce, deviceId.toByteArray())

    fun encode(bytes: ByteArray): String = Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)

    fun decode(text: String): ByteArray = Base64.getUrlDecoder().decode(text)
}
