package io.github.jusbenny0.remoteanything

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.BitmapShader
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Shader
import androidx.core.graphics.createBitmap
import androidx.core.graphics.scale

/** The picture of what plays, small and with round corners: a widget cannot cut them itself. */
object Art {
    private const val SIDE = 256
    private const val CORNER = 28f

    fun read(bytes: ByteArray): Bitmap? {
        val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
        BitmapFactory.decodeByteArray(bytes, 0, bytes.size, size)
        val shorter = minOf(size.outWidth, size.outHeight)
        if (shorter <= 0) return null
        val options = BitmapFactory.Options().apply { inSampleSize = Integer.highestOneBit(maxOf(1, shorter / SIDE)) }
        val whole = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, options) ?: return null
        val side = minOf(whole.width, whole.height)
        val square = Bitmap.createBitmap(whole, (whole.width - side) / 2, (whole.height - side) / 2, side, side).scale(SIDE, SIDE)
        return createBitmap(SIDE, SIDE).also { round ->
            val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply { shader = BitmapShader(square, Shader.TileMode.CLAMP, Shader.TileMode.CLAMP) }
            Canvas(round).drawRoundRect(0f, 0f, SIDE.toFloat(), SIDE.toFloat(), CORNER, CORNER, paint)
        }
    }
}
