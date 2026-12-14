package dev.nanime.android.shell

import android.app.Activity
import android.app.Dialog
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Rect
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import android.os.SystemClock
import android.view.View
import android.view.WindowManager
import kotlin.math.roundToInt

// A separate window keeps the sign above Rune's on-top SurfaceView, including on TV.
internal class Startup(activity: Activity, private val finished: () -> Unit) :
    Dialog(activity, android.R.style.Theme_Translucent_NoTitleBar_Fullscreen) {
    var ready = false
    private val atlas = activity.assets.open("sign.webp").use { BitmapFactory.decodeStream(it) }
    private val audio = runCatching { loadSound(activity) }.getOrNull()
    private var elapsed = 0L
    private var started: Long? = null
    private var active = false
    private val sign = object : View(activity) {
        private val src = Rect()
        private val dst = Rect()
        private val paint = Paint(Paint.FILTER_BITMAP_FLAG)

        override fun onDraw(canvas: Canvas) {
            if (!active) return
            val now = SystemClock.uptimeMillis()
            if (started == null) {
                started = now
                audio?.play()
            }
            val ms = elapsed + now - (started ?: now)
            if (ms >= 2000 && ready) {
                post { dismiss() }
                return
            }
            val frame = (ms / 40).toInt()
            val index = if (frame < 100) frame else 50 + frame % 50
            val x = index % 10 * 320
            val y = index / 10 * 224
            src.set(x, y, x + 320, y + 224)
            val density = resources.displayMetrics.density
            val size = if (width < 640 * density) 274 else 360
            val w = minOf(width * .9f, height * 1.15f, size * density).roundToInt()
            val h = (w * .7f).roundToInt()
            dst.set(0, 0, w, h)
            dst.offset((width - w) / 2, (height - h) / 2)
            atlas?.let { canvas.drawBitmap(it, src, dst, paint) }
            postInvalidateDelayed(40 - ms % 40)
        }
    }

    init {
        setCancelable(false)
        sign.setBackgroundColor(Color.BLACK)
        sign.contentDescription = "Loading Nanime"
        setContentView(sign)
        window?.setLayout(WindowManager.LayoutParams.MATCH_PARENT, WindowManager.LayoutParams.MATCH_PARENT)
    }

    fun start() {
        show()
        active = true
        sign.invalidate()
    }

    fun pause() {
        active = false
        started?.let { elapsed += SystemClock.uptimeMillis() - it }
        started = null
        if (audio?.playState == AudioTrack.PLAYSTATE_PLAYING) audio.pause()
    }

    override fun dismiss() {
        active = false
        audio?.release()
        super.dismiss()
        finished()
    }

    private fun loadSound(activity: Activity): AudioTrack {
        // The bundled WAV is canonical 24 kHz stereo PCM16 with a 44-byte header.
        val wav = activity.assets.open("sign.wav").use { it.readBytes() }
        val bytes = wav.size - 44
        val track = AudioTrack.Builder()
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).build())
            .setAudioFormat(
                AudioFormat.Builder().setSampleRate(24000)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_STEREO).setEncoding(AudioFormat.ENCODING_PCM_16BIT).build(),
            )
            .setTransferMode(AudioTrack.MODE_STATIC).setBufferSizeInBytes(bytes).build()
        if (track.write(wav, 44, bytes) != bytes || track.setLoopPoints(48000, 96000, -1) != AudioTrack.SUCCESS) {
            track.release()
            error("Cannot loop startup sound")
        }
        return track
    }
}
