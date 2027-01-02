package dev.nanime.android.shell

import android.app.UiModeManager
import android.content.ClipData
import android.content.ClipDescription
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.PixelFormat
import android.os.Build
import android.os.Bundle
import android.os.PersistableBundle
import android.view.Gravity
import android.view.KeyEvent
import android.view.SurfaceView
import android.view.View
import android.widget.FrameLayout
import androidx.activity.ComponentActivity
import androidx.activity.addCallback
import androidx.core.content.edit
import androidx.core.net.toUri
import androidx.core.view.ViewCompat
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.media3.common.util.UnstableApi
import dev.nanime.android.BuildConfig
import dev.nanime.android.update.AppUpdater
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import moe.quill.nativeui.BloodView
import moe.quill.platform.StreamHost
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.nio.ByteBuffer
import java.nio.ByteOrder
import java.security.SecureRandom
import java.text.SimpleDateFormat
import java.util.Base64
import java.util.Calendar
import java.util.Date
import java.util.Locale
import java.util.UUID
import kotlin.math.roundToInt

private val FONTS = listOf("Geist-Regular", "Geist-Medium", "Geist-SemiBold", "Geist-Bold", "Bricolage", "NotoNanime")
private val MEDIA_KEYS = mapOf(
    KeyEvent.KEYCODE_MEDIA_PLAY_PAUSE to "toggle", KeyEvent.KEYCODE_MEDIA_PLAY to "play", KeyEvent.KEYCODE_MEDIA_PAUSE to "pause",
    KeyEvent.KEYCODE_MEDIA_STOP to "stop", KeyEvent.KEYCODE_MEDIA_NEXT to "next", KeyEvent.KEYCODE_MEDIA_PREVIOUS to "previous",
    KeyEvent.KEYCODE_MEDIA_REWIND to "rewind", KeyEvent.KEYCODE_MEDIA_FAST_FORWARD to "forward",
)

/** Holds the Blood window above the video. The app itself is in blood/. */
@UnstableApi
class MainActivity : ComponentActivity() {
    private val preferences by lazy { getSharedPreferences("shell", Context.MODE_PRIVATE) }
    private val store by lazy { PreferencesSessionStore(preferences) }
    private val kept by lazy { KeptReplies(File(filesDir, "kept")) }
    private val locals by lazy { LocalEpisodes(this, preferences, ::tell) }
    private val updater by lazy { AppUpdater(this) }
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private val television by lazy {
        getSystemService(UiModeManager::class.java)?.currentModeType == Configuration.UI_MODE_TYPE_TELEVISION
    }
    private lateinit var view: BloodView
    private lateinit var video: SurfaceView
    private lateinit var subtitles: SurfaceView
    private lateinit var streams: Streams
    private lateinit var player: StreamHost
    private var playerId = -1L
    private var aspect = 16f / 9f
    private var fullscreen = false
    private var offline = false
    private var session: Session? = null
    private var startup: Startup? = null
    private var pairing: LocalPairing? = null
    private var pairingActive = false

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        WindowCompat.setDecorFitsSystemWindows(window, false)
        view = BloodView(this, ::told, true)
        video = SurfaceView(this).apply { visibility = View.GONE }
        subtitles = SurfaceView(this).apply {
            setZOrderMediaOverlay(true)
            holder.setFormat(PixelFormat.TRANSLUCENT)
        }
        streams = Streams(this, { session }, locals::address, subtitles, ::fitVideo) { setFullscreen(!fullscreen) }
        player = StreamHost(video, streams, ::event)
        val root = FrameLayout(this)
        root.addView(video, FrameLayout.LayoutParams(1, 1, Gravity.CENTER))
        // Surfaces on the same level stack in the order they're made, so this one is never hidden and shown again.
        root.addView(subtitles, FrameLayout.LayoutParams(1, 1, Gravity.CENTER))
        root.addView(view)
        root.addOnLayoutChangeListener { _, _, _, _, _, _, _, _, _ -> fitVideo(aspect) }
        ViewCompat.setOnApplyWindowInsetsListener(root) { _, insets ->
            val edge = insets.getInsets(
                WindowInsetsCompat.Type.systemBars() or WindowInsetsCompat.Type.displayCutout() or WindowInsetsCompat.Type.ime(),
            )
            val density = resources.displayMetrics.density.toDouble()
            tell(
                "insets",
                JSONObject().put("top", edge.top / density).put("right", edge.right / density)
                    .put("bottom", edge.bottom / density).put("left", edge.left / density),
            )
            WindowInsetsCompat.CONSUMED
        }
        setContentView(root)
        onBackPressedDispatcher.addCallback(this) { tell("back", true) }
        view.setOnKeyListener { _, key, event ->
            val media = MEDIA_KEYS[key]
            if (media == null || playerId < 0) return@setOnKeyListener false
            if (event.action == KeyEvent.ACTION_DOWN) tell("media", media)
            true
        }
        view.requestFocus()

        // The app reads this before anything else.
        if (!started) view.send(unpackFonts().toByteArray())
        started = true
        val origin = store.loadOrigin()
        session = origin?.let { Session.create(it, television, store, kept, ::onSessionSaved) }
        startup = Startup(this) { startup = null }
        val fresh = savedInstanceState == null
        tell(
            "androidInit",
            JSONObject().put("origin", origin?.value ?: JSONObject.NULL)
                .put("hasSession", session?.cookieHeader() != null)
                .put("deviceCode", (if (fresh) link(intent)?.let(ServerOrigin::deviceLinkCode) else null) ?: JSONObject.NULL)
                .put("television", television).put("seed", UUID.randomUUID().toString()),
        )
        if (fresh) link(intent)?.let(ServerOrigin::pairingTarget)?.let(::sendServer)
    }

    private fun unpackFonts(): String {
        val folder = File(filesDir, "fonts").apply { mkdirs() }
        for (name in FONTS) {
            assets.open("$name.ttf").use { input -> File(folder, "$name.ttf").outputStream().use(input::copyTo) }
        }
        return folder.path
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        val link = link(intent) ?: return
        val code = ServerOrigin.deviceLinkCode(link)
        if (code != null) tell("deviceLink", code) else ServerOrigin.pairingTarget(link)?.let(::sendServer)
    }

    private fun link(intent: Intent?): String? =
        intent?.takeIf { it.flags and Intent.FLAG_ACTIVITY_LAUNCHED_FROM_HISTORY == 0 }?.dataString

    /** Gives another device this one's server, never its session. */
    private fun sendServer(target: PairingTarget) {
        val origin = session?.origin
        if (origin == null) {
            tell("pairingError", "Sign in to a server on this device first, then scan the QR code again.")
            return
        }
        scope.launch {
            when (val result = withContext(Dispatchers.IO) { LocalPairing.sendOrigin(target, origin) }) {
                is SendOriginResult.Code -> tell("deviceLink", result.userCode)
                is SendOriginResult.Failed -> tell("pairingError", result.message)
            }
        }
    }

    private fun event(json: String) = view.send(("e$json").toByteArray())

    private fun tell(name: String, value: Any) = event(JSONObject().put(name, value).toString())

    private fun reply(id: Int, status: Int, body: ByteArray) {
        val message = ByteBuffer.allocate(9 + body.size).order(ByteOrder.LITTLE_ENDIAN)
        view.send(message.put('r'.code.toByte()).putInt(id).putInt(status).put(body).array())
    }

    private fun told(bytes: ByteArray) {
        if (isDestroyed || bytes.isEmpty()) return
        val json = String(bytes, 1, bytes.size - 1)
        if (bytes[0] == 'p'.code.toByte()) order(json) else command(JSONObject(json))
    }

    private fun order(json: String) {
        val order = JSONObject(json)
        val id = order.getLong("id")
        when (order.getString("op")) {
            "open" -> {
                if (id != playerId) streams.reset()
                playerId = id
                video.visibility = View.VISIBLE
                event(JSONObject().put("id", id).put("fullscreen", fullscreen).toString())
            }
            "close" -> if (id == playerId) {
                playerId = -1
                video.visibility = View.GONE
                if (fullscreen) setFullscreen(false)
            }
        }
        player.order(json)
    }

    private fun command(message: JSONObject) {
        val user = message.optLong("user")
        when (message.getString("op")) {
            "http" -> request(message)
            "art" -> art(message)
            "origin" -> {
                pairingActive = false
                stopPairing()
                session = Session.create(message.getString("url"), television, store, kept, ::onSessionSaved)
                session?.let { store.saveOrigin(it.origin) }
            }
            "clearSession" -> session?.clear()
            "startPairing" -> { pairingActive = true; startPairing() }
            "stopPairing" -> { pairingActive = false; stopPairing() }
            "leave" -> moveTaskToBack(true)
            "copyInvite" -> tell("copiedInvite", copy(message.getString("url")))
            "copyText" -> event(
                JSONObject().put("copiedText", message.getString("tag")).put("ok", copy(message.getString("text"))).toString(),
            )
            "recall" -> event(
                JSONObject().put("recalled", user).put("items", preferences.getString("saves:$user", null) ?: JSONObject.NULL).toString(),
            )
            "keep" -> preferences.edit { putString("saves:$user", if (message.isNull("items")) null else message.getString("items")) }
            "recallLocals" -> locals.recall(user)
            "keepLocals" -> locals.keep(user, if (message.isNull("items")) null else message.getString("items"))
            "fetchLocal" -> session?.let {
                locals.fetch(it, message.getString("key"), message.getString("path"), message.getLong("size"), message.getString("title"))
            }
            "dropLocal" -> locals.drop(message.getString("key"))
            "stock" -> session?.stock(paths(message))
            "unstock" -> session?.unstock(paths(message))
            // A party lasts as long as the app does, as it did before.
            "partyRecall" -> tell("party", JSONObject().put("saved", JSONObject.NULL).put("invite", JSONObject.NULL).put("ticket", ticket()))
            "partyTicket" -> tell("ticket", ticket())
            "when" -> message.getJSONArray("times").let { times -> tell("when", JSONArray((0 until times.length()).map { moment(times.getLong(it)) })) }
            "visit" -> message.getString("url").takeIf { it.startsWith("https://") }?.let {
                runCatching { startActivity(Intent(Intent.ACTION_VIEW, it.toUri())) }
            }
        }
    }

    private fun paths(message: JSONObject) = message.getJSONArray("paths").let { all -> (0 until all.length()).map(all::getString) }

    private fun request(message: JSONObject) {
        val id = message.getInt("id")
        val server = session ?: return reply(id, 0, byteArrayOf())
        server.request(message.getString("path"), message.getString("method"), if (message.isNull("body")) null else message.getString("body")) {
            if (!isDestroyed && server === session) {
                // A failed request says nothing new, since what was kept may just not cover it.
                if (it.status != 0 && it.kept != offline) {
                    offline = it.kept
                    tell("offline", offline)
                }
                reply(id, it.status, it.data)
            }
            startup?.ready = true
        }
    }

    private fun art(message: JSONObject) {
        val density = resources.displayMetrics.density
        session?.request(message.getString("path")) { reply ->
            if (reply.status != 200) return@request
            scope.launch {
                val picture = withContext(Dispatchers.Default) {
                    cropArt(reply.data, message.getString("key"), message.getInt("w"), message.getInt("h"), density)
                }
                picture?.let(view::send)
            }
        }
    }

    private fun copy(text: String): Boolean = text.isNotBlank() && runCatching {
        val clip = ClipData.newPlainText("secret", text)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            clip.description.extras = PersistableBundle().apply { putBoolean(ClipDescription.EXTRA_IS_SENSITIVE, true) }
        }
        getSystemService(ClipboardManager::class.java).setPrimaryClip(clip)
    }.isSuccess

    private fun ticket(): JSONObject {
        val secret = ByteArray(32).also(SecureRandom()::nextBytes)
        return JSONObject().put("memberToken", Base64.getUrlEncoder().withoutPadding().encodeToString(secret))
            .put("connectionId", UUID.randomUUID().toString()).put("incarnation", 1)
    }

    /** A moment as people here would say it, such as Today or Dec 4. */
    private fun moment(at: Long): JSONObject {
        fun day(offset: Int) = Calendar.getInstance().apply { add(Calendar.DATE, offset) }
        val then = Calendar.getInstance().apply { timeInMillis = at }
        fun same(other: Calendar) =
            then[Calendar.YEAR] == other[Calendar.YEAR] && then[Calendar.DAY_OF_YEAR] == other[Calendar.DAY_OF_YEAR]
        val said = when {
            same(day(0)) -> "Today"
            same(day(-1)) -> "Yesterday"
            then[Calendar.YEAR] == day(0)[Calendar.YEAR] -> SimpleDateFormat("MMM d", Locale.US).format(Date(at))
            else -> SimpleDateFormat("MMM d, yyyy", Locale.US).format(Date(at))
        }
        return JSONObject().put("at", at).put("day", said).put("time", SimpleDateFormat("h:mm a", Locale.US).format(Date(at)))
    }

    private fun fitVideo(ratio: Float) {
        aspect = ratio
        val w = minOf(view.width, (view.height * ratio).roundToInt())
        val h = minOf(view.height, (view.width / ratio).roundToInt())
        val params = video.layoutParams
        if (params.width == w && params.height == h) return
        params.width = w
        params.height = h
        video.post {
            video.layoutParams = params
            subtitles.layoutParams = FrameLayout.LayoutParams(w, h, Gravity.CENTER)
        }
    }

    private fun setFullscreen(on: Boolean) {
        fullscreen = on
        val bars = WindowCompat.getInsetsController(window, view)
        if (on) {
            bars.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            bars.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            bars.show(WindowInsetsCompat.Type.systemBars())
        }
        if (playerId >= 0) event(JSONObject().put("id", playerId).put("fullscreen", on).toString())
    }

    private fun onSessionSaved() {
        view.post { if (!isDestroyed) checkForUpdate() }
    }

    private fun checkForUpdate() {
        val current = session ?: return
        val cookie = current.cookieHeader() ?: return
        scope.launch { updater.checkAndInstall(current.origin, cookie, this@MainActivity) }
    }

    private fun startPairing() {
        stopPairing()
        val host = LocalPairing.localLanAddress()
        val created = host?.let {
            runCatching { LocalPairing(it, television, BuildConfig.APPLICATION_ID, ::completePairing) }.getOrNull()
        }
        if (created == null) {
            pairingActive = false
            tell(
                "pairingError",
                if (host == null) "Connect to Wi-Fi to sign in with a QR code, or enter your server address."
                else "Could not start QR code sign-in. Enter your server address.",
            )
            return
        }
        pairing = created
        tell("pairingReady", created.pairingUrl)
    }

    private fun stopPairing() {
        pairing?.close()
        pairing = null
    }

    /** Runs on the pairing server's own thread. */
    private fun completePairing(origin: ServerOrigin): PairResult {
        if (isDestroyed) return PairResult.Failed("Pairing was cancelled.")
        val candidate = Session.create(origin, television, store, kept, ::onSessionSaved)
            ?: return PairResult.Failed("Enter a server address like https://anime.example.com")
        val request = Request.Builder().url("${origin.url}api/auth/device").post(byteArrayOf().toRequestBody()).build()
        val payload = try {
            candidate.client.newCall(request).execute().use { response ->
                if (!response.isSuccessful) return PairResult.Failed("Could not reach that Nanime server.")
                JSONObject(if (response.body.source().request(65536L + 1)) "" else response.body.string())
            }
        } catch (_: Exception) {
            return PairResult.Failed("Could not reach that Nanime server. Check the address and try again.")
        }
        val deviceCode = payload.optString("deviceCode")
        val userCode = payload.optString("userCode")
        val interval = payload.optDouble("interval", 2.0).takeIf { it.isFinite() && it > 0.0 } ?: 2.0
        if (deviceCode.isBlank() || !ServerOrigin.isValidDeviceCode(userCode)) {
            return PairResult.Failed("That address does not look like a Nanime server.")
        }
        view.post {
            if (isDestroyed || !pairingActive) return@post
            pairingActive = false
            pairing = null
            store.saveOrigin(origin)
            session = candidate
            tell(
                "pairingComplete",
                JSONObject().put("origin", origin.value).put("deviceCode", deviceCode).put("userCode", userCode).put("interval", interval),
            )
        }
        return PairResult.Paired(userCode)
    }

    override fun onStart() {
        super.onStart()
        startup?.start()
        player.start()
        if (pairingActive && pairing == null) startPairing()
    }

    override fun onResume() {
        super.onResume()
        tell("hidden", false)
        tell("online", true)
        // Without a server nothing is asked for, so there is nothing to wait for.
        if (session?.cookieHeader() == null) startup?.ready = true
        checkForUpdate()
    }

    override fun onPause() {
        tell("hidden", true)
        super.onPause()
    }

    override fun onStop() {
        startup?.pause()
        player.stop()
        stopPairing()
        super.onStop()
    }

    override fun onDestroy() {
        scope.cancel()
        pairingActive = false
        stopPairing()
        player.close()
        locals.close()
        startup?.dismiss()
        super.onDestroy()
    }

    private companion object {
        /** The app's thread outlives the activity. */
        var started = false
    }
}
