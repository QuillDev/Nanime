package dev.nanime.android.shell

import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Matrix
import android.graphics.Paint
import java.nio.ByteBuffer
import java.nio.ByteOrder
import kotlin.math.max
import kotlin.math.roundToInt

/** The picture filling [w] by [h] points, with whatever sticks out cut off, as the app's `a` message. */
internal fun cropArt(data: ByteArray, key: String, w: Int, h: Int, density: Float): ByteArray? {
    val ratio = density.coerceAtMost(2f)
    val width = (w * ratio).roundToInt()
    val height = (h * ratio).roundToInt()
    if (width !in 1..4096 || height !in 1..4096) return null
    val size = BitmapFactory.Options().apply { inJustDecodeBounds = true }
    BitmapFactory.decodeByteArray(data, 0, data.size, size)
    if (size.outWidth <= 0 || size.outHeight <= 0) return null
    var sample = 1
    while (size.outWidth / (sample * 2) >= width && size.outHeight / (sample * 2) >= height) sample *= 2
    val picture = BitmapFactory.decodeByteArray(data, 0, data.size, BitmapFactory.Options().apply { inSampleSize = sample })
        ?: return null
    val out = Bitmap.createBitmap(width, height, Bitmap.Config.ARGB_8888)
    val scale = max(width / picture.width.toFloat(), height / picture.height.toFloat())
    val place = Matrix().apply {
        setScale(scale, scale)
        postTranslate((width - picture.width * scale) / 2, (height - picture.height * scale) / 2)
    }
    Canvas(out).drawBitmap(picture, place, Paint(Paint.FILTER_BITMAP_FLAG))
    picture.recycle()
    val name = key.toByteArray()
    val message = ByteBuffer.allocate(13 + name.size + out.byteCount).order(ByteOrder.LITTLE_ENDIAN)
    message.put('a'.code.toByte()).putInt(width).putInt(height).putInt(name.size).put(name)
    out.copyPixelsToBuffer(message)
    out.recycle()
    return message.array()
}
