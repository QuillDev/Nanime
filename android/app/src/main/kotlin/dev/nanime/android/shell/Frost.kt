package dev.nanime.android.shell

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import androidx.core.graphics.createBitmap
import android.os.Handler
import android.os.Looper
import android.view.PixelCopy
import android.view.SurfaceView
import android.view.View
import android.view.WindowManager
import java.util.concurrent.ForkJoinPool
import kotlin.math.roundToInt

internal class Frost(private val video: SurfaceView) : View(video.context) {
    private val main = Handler(Looper.getMainLooper())
    private val paint = Paint(Paint.FILTER_BITMAP_FLAG)
    private val bounds = Rect()
    private val tick = Runnable { capture() }
    private var picture: Bitmap? = null
    private var ready = false
    private var playing = false
    @Volatile private var generation = 0

    var fraction = 0f
        set(value) {
            if (field == value) return
            val opening = field == 0f
            field = value
            if (value == 0f) reset()
            else if (opening) refresh()
            else invalidate()
        }

    init {
        video.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> refresh() }
    }

    fun frame(moving: Boolean, first: Boolean) {
        if (!first && moving == playing) return
        playing = moving
        if (first) ready = true
        refresh()
    }

    fun clear() {
        ready = false
        playing = false
        reset()
    }

    private fun reset() {
        generation++
        main.removeCallbacks(tick)
        if (picture != null) {
            picture = null
            invalidate()
        }
    }

    private fun refresh() {
        if (!ready || fraction == 0f) return
        generation++
        main.removeCallbacks(tick)
        main.post(tick)
    }

    private fun capture() {
        val flags = (rootView.layoutParams as? WindowManager.LayoutParams)?.flags ?: return
        val surface = video.holder.surface
        if (!surface.isValid || !video.isShown || (flags and WindowManager.LayoutParams.FLAG_SECURE) != 0) {
            reset()
            return
        }
        // Two 5-tap box passes per axis give a sigma of two samples, about 24dp.
        val step = maxOf(12f * resources.displayMetrics.density, maxOf(video.width, video.height) / 200f)
        val w = (video.width / step).roundToInt().coerceAtLeast(1)
        val h = (video.height / step).roundToInt().coerceAtLeast(1)
        val token = generation
        // On older Android versions even the request can block on the decoder.
        ForkJoinPool.commonPool().execute {
            if (token != generation) return@execute
            val image = createBitmap(w, h)
            try {
                PixelCopy.request(surface, image, { result ->
                    if (token == generation) copied(image, result, token)
                }, main)
            } catch (_: IllegalArgumentException) {
                // The video surface was destroyed before PixelCopy acquired it.
                main.post { if (token == generation) reset() }
            }
        }
    }

    private fun copied(image: Bitmap, result: Int, token: Int) {
        if (result != PixelCopy.SUCCESS) {
            // Never fall back to a window capture for a protected surface.
            reset()
            if (result == PixelCopy.ERROR_SOURCE_NO_DATA && playing) main.postDelayed(tick, 100)
            return
        }
        ForkJoinPool.commonPool().execute {
            if (token != generation) return@execute
            blur(image)
            main.post {
                if (token != generation) return@post
                picture = image
                invalidate()
                if (playing) main.postDelayed(tick, 66)
            }
        }
    }

    override fun onDraw(canvas: Canvas) {
        val image = picture ?: return
        video.getHitRect(bounds)
        canvas.clipRect(width * (1f - fraction), 0f, width.toFloat(), height.toFloat())
        canvas.drawBitmap(image, null, bounds, paint)
    }
}

private fun blur(image: Bitmap) {
    val w = image.width
    val h = image.height
    val pixels = IntArray(w * h)
    val scratch = IntArray(w * h)
    image.getPixels(pixels, 0, w, 0, 0, w, h)
    repeat(2) {
        blurRows(pixels, scratch, w, h)
        blurRows(scratch, pixels, h, w)
    }
    image.setPixels(pixels, 0, w, 0, 0, w, h)
}

// Transpose the output so the next pass blurs the other axis.
private fun blurRows(src: IntArray, dst: IntArray, width: Int, height: Int) {
    for (y in 0 until height) for (x in 0 until width) {
        var r = 0
        var g = 0
        var b = 0
        for (dx in -2..2) {
            val color = src[y * width + (x + dx).coerceIn(0, width - 1)]
            r += Color.red(color)
            g += Color.green(color)
            b += Color.blue(color)
        }
        dst[x * height + y] = Color.rgb(r / 5, g / 5, b / 5)
    }
}
