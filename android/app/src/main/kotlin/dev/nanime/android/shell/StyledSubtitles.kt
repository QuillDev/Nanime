package dev.nanime.android.shell

import android.graphics.Color
import android.graphics.PorterDuff
import android.os.Handler
import android.os.HandlerThread
import android.system.Os
import android.view.SurfaceView
import androidx.media3.common.util.UnstableApi
import io.github.peerless2012.ass.Ass
import io.github.peerless2012.ass.AssTexType
import moe.quill.platform.StreamHost
import okhttp3.Call
import org.json.JSONArray
import java.util.concurrent.atomic.AtomicLong
import java.util.function.Consumer

/** Draws one ASS track on its own thread, between the video and the app. */
@UnstableApi
private class StyledSubtitles(private val surface: SurfaceView, text: ByteArray, fonts: List<ByteArray>) : StreamHost.Drawn {
    private val thread = HandlerThread("Subtitles").apply { start() }
    private val worker = Handler(thread.looper)
    private val wanted = AtomicLong(-1)
    private val ass = Ass()
    private val track by lazy { ass.createTrack() }
    private val render by lazy { ass.createRender() }
    private var width = 0
    private var height = 0
    private var shown = false

    init {
        // Reading every system font is slow, so fontconfig keeps what it found here.
        Os.setenv("XDG_CACHE_HOME", surface.context.cacheDir.path, true)
        worker.post {
            fonts.forEachIndexed { index, font -> ass.addFont("font-$index", font) }
            track.readBuffer(text, 0, text.size)
            render.setTrack(track)
        }
    }

    /** Only the newest time is drawn when drawing falls behind. */
    override fun at(positionMs: Long) {
        if (wanted.getAndSet(positionMs) < 0) worker.post { draw(wanted.getAndSet(-1)) }
    }

    private fun draw(time: Long) {
        val frame = surface.holder.surfaceFrame
        val resized = frame.width() != width || frame.height() != height
        if (resized) {
            width = frame.width()
            height = frame.height()
            render.setFrameSize(width, height)
        }
        val picture = render.renderFrame(time, AssTexType.BITMAP_RGBA)
        // libass sends no pictures when they are the same as last time.
        if (picture == null && !shown || picture != null && picture.changed == 0) return
        val canvas = surface.holder.lockHardwareCanvas() ?: return
        try {
            canvas.drawColor(Color.TRANSPARENT, PorterDuff.Mode.CLEAR)
            picture?.images?.forEach { image -> image.bitmap?.let { canvas.drawBitmap(it, image.x.toFloat(), image.y.toFloat(), null) } }
        } finally {
            surface.holder.unlockCanvasAndPost(canvas)
        }
        shown = picture != null
    }

    override fun close() {
        worker.removeCallbacksAndMessages(null)
        worker.post {
            surface.holder.lockHardwareCanvas()?.let {
                it.drawColor(Color.TRANSPARENT, PorterDuff.Mode.CLEAR)
                surface.holder.unlockCanvasAndPost(it)
            }
            render.release()
            track.release()
            ass.release()
        }
        thread.quitSafely()
    }
}

/** Gets a track and the fonts it uses. Answers null when it has no styling. A font that can't be read is left out. */
@UnstableApi
internal fun loadStyledSubtitles(
    server: Session, query: String, track: String, surface: SurfaceView, answer: Consumer<StreamHost.Drawn?>,
): Runnable {
    val calls = mutableListOf<Call?>()
    calls += server.request("/subtitle/styled?$query$track") { subtitle ->
        if (subtitle.status != 200) return@request answer.accept(null)
        calls += server.request("/subtitle/fonts?$query$track") { list ->
            val indexes = if (list.status == 200) JSONArray(String(list.data)) else JSONArray()
            val fonts = mutableListOf<ByteArray>()
            var left = indexes.length()
            fun finish() = answer.accept(StyledSubtitles(surface, subtitle.data, fonts))
            if (left == 0) finish()
            for (at in 0 until indexes.length()) {
                calls += server.request("/subtitle/font?$query${indexes.getInt(at)}") { font ->
                    if (font.status == 200) fonts += font.data
                    if (--left == 0) finish()
                }
            }
        }
    }
    return Runnable { calls.forEach { it?.cancel() } }
}
