package dev.nanime.rune.preview

import android.app.UiModeManager
import android.content.Intent
import android.content.res.Configuration
import android.os.Bundle
import android.view.Gravity
import android.view.KeyEvent
import android.view.SurfaceView
import android.view.View
import android.widget.FrameLayout
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.media3.common.util.UnstableApi
import dev.rune.RuneActivity
import dev.rune.RuneClipboard
import org.json.JSONObject
import kotlin.math.roundToInt

@UnstableApi
class PreviewActivity : RuneActivity() {
    private external fun bind()
    private external fun unbind()
    private external fun event(json: String)
    private external fun response(id: Int, status: Int, bytes: ByteArray)

    private lateinit var video: SurfaceView
    private lateinit var frost: Frost
    private var aspect = 16f / 9f
    private var session: Session? = null
    private var playback: Playback? = null
    private var fullscreen = false
    private var startup: Startup? = null
    private var stopped = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        bind()
        video = SurfaceView(this).apply { visibility = View.GONE }
        val root = findViewById<FrameLayout>(android.R.id.content)
        root.addView(video, 0, FrameLayout.LayoutParams(1, 1, Gravity.CENTER))
        // Both SurfaceViews normally sit behind the window. Keep only video below
        // the window so the blurred copy never covers Rune's translucent controls.
        frost = Frost(video)
        root.addView(frost, 1)
        runeView.setZOrderOnTop(true)
        runeView.setSurfaceTranslucent(true)
        runeView.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> fitVideo(aspect) }
        runeView.requestFocus()
        if (lastNonConfigurationInstance == null) {
            startup = Startup(this) { startup = null }
        }
    }

    override fun dispatchViewIntent(intent: Intent?) = false

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.keyCode != KeyEvent.KEYCODE_DPAD_CENTER) return super.dispatchKeyEvent(event)
        return super.dispatchKeyEvent(KeyEvent(event.downTime, event.eventTime, event.action,
            KeyEvent.KEYCODE_ENTER, event.repeatCount, event.metaState, event.deviceId,
            event.scanCode, event.flags, event.source))
    }

    private fun fitVideo(ratio: Float) {
        aspect = ratio
        val width = runeView.width
        val height = runeView.height
        val params = video.layoutParams
        val w = minOf(width, (height * ratio).roundToInt())
        val h = minOf(height, (width / ratio).roundToInt())
        if (params.width != w || params.height != h) {
            params.width = w
            params.height = h
            video.layoutParams = params
        }
    }

    private fun setFullscreen(on: Boolean) {
        fullscreen = on
        val bars = WindowCompat.getInsetsController(window, runeView)
        if (on) {
            bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            bars.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            bars.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    // Enqueue commands so Media3 callbacks never re-enter Rune during a frame.
    fun command(json: String) {
        runeView.post { if (!isDestroyed) dispatch(JSONObject(json)) }
    }

    private fun dispatch(message: JSONObject) {
        val op = message.getString("op")
        val server = session
        val id = message.optLong("id")
        when (op) {
            "ready" -> startup?.ready = true
            "frost" -> frost.fraction = message.optDouble("fraction", 0.0).toFloat().coerceIn(0f, 1f)
            "copyInvite" -> {
                val url = message.optString("url")
                val copied = url.isNotBlank() && RuneClipboard.getOrCreate(this).writeText(url, sensitive = true) == null
                event(JSONObject().put("copiedInvite", copied).toString())
            }
            "close" -> if (playback == null || id == playback?.id) close()
            "origin" -> {
                close()
                val tv = getSystemService(UiModeManager::class.java)?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
                session = Session.create(message.getString("url"), tv)
            }
            "http" -> {
                val body = if (message.isNull("body")) null else message.getString("body")
                if (server == null) response(id.toInt(), 0, byteArrayOf())
                else server.request(message.getString("path"), message.getString("method"), body) {
                    if (!isDestroyed && server === session) response(id.toInt(), it.status, it.data)
                }
            }
            "open" -> {
                playback?.close()
                playback = null
                val sample = message.optBoolean("sample")
                if (!sample && server == null) {
                    event(JSONObject().put("id", id).put("error", "Sign in to play this video.").toString())
                    return
                }
                event(JSONObject().put("id", id).put("fullscreen", fullscreen).toString())
                video.visibility = View.VISIBLE
                val source = if (sample) null else server
                playback = Playback(source, video, frost, message, ::fitVideo, ::event).also {
                    if (!stopped) it.start()
                }
            }
            else -> if (id == playback?.id) when (op) {
                "fullscreen" -> {
                    setFullscreen(!fullscreen)
                    event(JSONObject().put("id", id).put("fullscreen", fullscreen).toString())
                }
                else -> playback?.command(message)
            }
        }
    }

    private fun close() {
        frost.fraction = 0f
        playback?.close()
        playback = null
        video.visibility = View.GONE
        if (fullscreen) setFullscreen(false)
    }

    override fun onStart() {
        super.onStart()
        stopped = false
        startup?.start()
        playback?.start()
    }

    override fun onStop() {
        stopped = true
        startup?.pause()
        playback?.stop()
        super.onStop()
    }

    override fun onDestroy() {
        close()
        startup?.dismiss()
        session = null
        unbind()
        super.onDestroy()
    }
}
