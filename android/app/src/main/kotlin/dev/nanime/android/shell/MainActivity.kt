package dev.nanime.android.shell

import android.app.UiModeManager
import android.content.Context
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
import dev.nanime.android.BuildConfig
import dev.nanime.android.update.AppUpdater
import dev.rune.RuneActivity
import dev.rune.RuneClipboard
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONObject
import kotlin.math.roundToInt

/**
 * Hosts the native Rune UI above a Media3 ExoPlayer surface for Android phones
 * and Android TV.
 */
@UnstableApi
class MainActivity : RuneActivity() {
    private external fun bind()
    private external fun unbind()
    private external fun event(json: String)
    private external fun response(id: Int, status: Int, bytes: ByteArray)

    private val store by lazy { PreferencesSessionStore(getSharedPreferences("shell", Context.MODE_PRIVATE)) }
    private val updater by lazy { AppUpdater(this) }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val television by lazy {
        getSystemService(UiModeManager::class.java)?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
    }

    private lateinit var video: SurfaceView
    private lateinit var frost: Frost
    private var aspect = 16f / 9f
    private var session: Session? = null
    private var playback: Playback? = null
    private var fullscreen = false
    private var startup: Startup? = null
    private var stopped = false
    private var pairing: LocalPairing? = null
    private var pairingActive = false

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

        val savedOrigin = store.loadOrigin()
        if (savedOrigin != null) {
            session = Session.create(savedOrigin, television, store, ::onSessionSaved)
        }
        @Suppress("DEPRECATION")
        if (lastNonConfigurationInstance == null) {
            startup = Startup(this) { startup = null }
            val deviceCode = if (savedInstanceState == null) deviceLinkCode(intent) else null
            val init = JSONObject()
                .put("origin", savedOrigin?.value ?: JSONObject.NULL)
                .put("hasSession", session?.cookieHeader() != null)
                .put("deviceCode", deviceCode ?: JSONObject.NULL)
                .put("television", television)
            event(JSONObject().put("androidInit", init).toString())
            val pairTarget = if (savedInstanceState == null) pairingTarget(intent) else null
            if (pairTarget != null) {
                handlePairingTarget(pairTarget)
            }
        }
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val code = deviceLinkCode(intent)
        if (code != null) {
            event(JSONObject().put("deviceLink", code).toString())
            return
        }
        val pairTarget = pairingTarget(intent) ?: return
        handlePairingTarget(pairTarget)
    }

    override fun dispatchViewIntent(intent: Intent?) = false

    private fun deviceLinkCode(intent: Intent?): String? {
        if (intent == null || (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) {
            return null
        }
        return intent.dataString?.let(ServerOrigin::deviceLinkCode)
    }

    private fun pairingTarget(intent: Intent?): PairingTarget? {
        if (intent == null || (intent.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY) != 0) {
            return null
        }
        return intent.dataString?.let(ServerOrigin::pairingTarget)
    }

    private fun handlePairingTarget(target: PairingTarget) {
        val origin = session?.origin ?: store.loadOrigin()
        if (origin == null) {
            event(
                JSONObject()
                    .put("pairingError", "Sign in to a server on this device first, then scan the QR code again.")
                    .toString(),
            )
            return
        }
        scope.launch(Dispatchers.IO) {
            val result = LocalPairing.sendOrigin(target, origin)
            runeView.post {
                if (isDestroyed) return@post
                when (result) {
                    is SendOriginResult.Code -> event(JSONObject().put("deviceLink", result.userCode).toString())
                    is SendOriginResult.Failed -> event(JSONObject().put("pairingError", result.message).toString())
                }
            }
        }
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.keyCode != KeyEvent.KEYCODE_DPAD_CENTER) return super.dispatchKeyEvent(event)
        return super.dispatchKeyEvent(
            KeyEvent(
                event.downTime,
                event.eventTime,
                event.action,
                KeyEvent.KEYCODE_ENTER,
                event.repeatCount,
                event.metaState,
                event.deviceId,
                event.scanCode,
                event.flags,
                event.source,
            ),
        )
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

    private fun onSessionSaved() {
        runeView.post { if (!isDestroyed) checkForUpdate() }
    }

    private fun checkForUpdate() {
        val current = session ?: return
        val cookie = current.cookieHeader() ?: return
        scope.launch { updater.checkAndInstall(current.origin, cookie, this@MainActivity) }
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
            "copyText" -> {
                val tag = message.optString("tag")
                val text = message.optString("text")
                val copied = text.isNotBlank() && RuneClipboard.getOrCreate(this).writeText(text, sensitive = true) == null
                event(JSONObject().put("copiedText", tag).put("ok", copied).toString())
            }
            "close" -> if (playback == null || id == playback?.id) close()
            "startPairing" -> {
                pairingActive = true
                startPairingServer()
            }
            "stopPairing" -> {
                pairingActive = false
                stopPairingServer()
            }
            "origin" -> {
                close()
                pairingActive = false
                stopPairingServer()
                val created = Session.create(message.getString("url"), television, store, ::onSessionSaved)
                if (created != null) {
                    store.saveOrigin(created.origin)
                }
                session = created
            }
            "clearSession" -> session?.clear()
            "http" -> {
                val body = if (message.isNull("body")) null else message.getString("body")
                if (server == null) {
                    response(id.toInt(), 0, byteArrayOf())
                } else {
                    server.request(message.getString("path"), message.getString("method"), body) {
                        if (!isDestroyed && server === session) response(id.toInt(), it.status, it.data)
                    }
                }
            }
            "open" -> {
                playback?.close()
                playback = null
                val sample = message.optBoolean("sample")
                if (sample && !BuildConfig.DEBUG) {
                    event(JSONObject().put("id", id).put("error", "Sample playback is unavailable in release builds.").toString())
                    return
                }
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
            else -> if (id == playback?.id) {
                when (op) {
                    "fullscreen" -> {
                        setFullscreen(!fullscreen)
                        event(JSONObject().put("id", id).put("fullscreen", fullscreen).toString())
                    }
                    else -> playback?.command(message)
                }
            }
        }
    }

    private fun startPairingServer() {
        stopPairingServer()
        val host = LocalPairing.localLanAddress()
        if (host == null) {
            pairingActive = false
            event(
                JSONObject()
                    .put("pairingError", "Connect to Wi-Fi to sign in with a QR code, or enter your server address.")
                    .toString(),
            )
            return
        }
        val created = runCatching {
            LocalPairing(host, television, BuildConfig.APPLICATION_ID, ::completePairing)
        }.getOrNull()
        if (created == null) {
            pairingActive = false
            event(JSONObject().put("pairingError", "Could not start QR code sign-in. Enter your server address.").toString())
            return
        }
        pairing = created
        event(JSONObject().put("pairingReady", JSONObject().put("url", created.pairingUrl)).toString())
    }

    private fun stopPairingServer() {
        pairing?.close()
        pairing = null
    }

    private fun completePairing(origin: ServerOrigin): PairResult {
        if (isDestroyed) {
            return PairResult.Failed("Pairing was cancelled.")
        }
        val candidate = Session.create(origin, television, store, ::onSessionSaved)
            ?: return PairResult.Failed("Enter a server address like https://anime.example.com")
        val request = Request.Builder()
            .url("${origin.url}api/auth/device")
            .post(byteArrayOf().toRequestBody())
            .build()
        val payload = try {
            candidate.client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) {
                    return PairResult.Failed("Could not reach that Nanime server.")
                }
                val raw = if (response.body.source().request(65536L + 1)) "" else response.body.string()
                JSONObject(raw)
            }
        } catch (_: Exception) {
            return PairResult.Failed("Could not reach that Nanime server. Check the address and try again.")
        }
        val deviceCode = payload.optString("deviceCode")
        val userCode = payload.optString("userCode")
        val rawInterval = payload.optDouble("interval", 2.0)
        val interval = if (rawInterval.isFinite() && rawInterval > 0.0) rawInterval else 2.0
        if (deviceCode.isBlank() || !ServerOrigin.isValidDeviceCode(userCode)) {
            return PairResult.Failed("That address does not look like a Nanime server.")
        }
        runeView.post {
            if (isDestroyed || !pairingActive) return@post
            pairingActive = false
            pairing = null
            store.saveOrigin(origin)
            session = candidate
            val complete = JSONObject()
                .put("origin", origin.value)
                .put("deviceCode", deviceCode)
                .put("userCode", userCode)
                .put("interval", interval)
            event(JSONObject().put("pairingComplete", complete).toString())
        }
        return PairResult.Paired(userCode)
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
        if (pairingActive && pairing == null) {
            startPairingServer()
        }
    }

    override fun onResume() {
        super.onResume()
        checkForUpdate()
    }

    override fun onStop() {
        stopped = true
        startup?.pause()
        playback?.stop()
        stopPairingServer()
        super.onStop()
    }

    override fun onDestroy() {
        scope.cancel()
        pairingActive = false
        stopPairingServer()
        close()
        startup?.dismiss()
        session = null
        unbind()
        super.onDestroy()
    }
}
