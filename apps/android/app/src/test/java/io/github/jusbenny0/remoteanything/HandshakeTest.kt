package io.github.jusbenny0.remoteanything

import org.junit.Assert.assertEquals
import org.junit.Test

/** The values are those at the end of docs/PROTOCOL.md. */
class HandshakeTest {
    private fun bytes(value: Int) = ByteArray(32) { value.toByte() }

    @Test
    fun `it is the maths of the protocol`() {
        val id = Handshake.deviceId(bytes(2))
        assertEquals("2191ffc9c7ebbe77897f3abbb0740919", id)
        assertEquals(
            "c7437620c45a821fd40c5f1c385d238937bd4647335114b99474343d952c418f",
            Handshake.auth(bytes(1), bytes(4), id).joinToString("") { "%02x".format(it) },
        )
    }
}
