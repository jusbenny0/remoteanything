package io.github.jusbenny0.remoteanything

import android.content.ContentResolver
import android.content.ContentValues
import android.provider.MediaStore.Downloads
import android.provider.MediaStore.MediaColumns
import java.io.IOException
import java.net.Proxy
import java.net.URL

/** Puts a file of the computer among the downloads of the phone. */
fun save(resolver: ContentResolver, url: String, name: String, fingerprint: Fingerprint, way: Proxy) {
    val about = ContentValues().apply {
        put(MediaColumns.DISPLAY_NAME, name.replace(Regex("[/\\\\\\p{Cntrl}]"), "_").ifBlank { "file" })
        put(MediaColumns.IS_PENDING, 1)
    }
    val connection = Pinned.open(URL(url), fingerprint, way)
    try {
        if (connection.responseCode != 200) throw IOException("answer ${connection.responseCode}")
        val file = resolver.insert(Downloads.EXTERNAL_CONTENT_URI, about) ?: throw IOException("no place")
        try {
            val output = resolver.openOutputStream(file) ?: throw IOException("no place")
            output.use { connection.inputStream.copyTo(it, 64 * 1024) }
            resolver.update(file, ContentValues().apply { put(MediaColumns.IS_PENDING, 0) }, null, null)
        } catch (error: Exception) {
            resolver.delete(file, null, null)
            throw error
        }
    } finally {
        connection.disconnect()
    }
}
