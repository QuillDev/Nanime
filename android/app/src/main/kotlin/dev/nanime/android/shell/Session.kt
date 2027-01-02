package dev.nanime.android.shell

import android.content.SharedPreferences
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import androidx.core.content.edit
import dev.nanime.android.BuildConfig
import okhttp3.Call
import okhttp3.Callback
import okhttp3.Cookie
import okhttp3.CookieJar
import okhttp3.Headers
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

private const val MAX_REPLY = 16L * 1024 * 1024
private const val SESSION_COOKIE = "nanime_session"
private val keeper = Executors.newSingleThreadExecutor()
private const val AWAY_MS = 30_000L
private val main = Handler(Looper.getMainLooper())

internal data class SavedCookie(
    val origin: String,
    val value: String,
    val expiresAt: Long,
    val secure: Boolean,
)

internal interface SessionStore {
    fun loadOrigin(): ServerOrigin?
    fun saveOrigin(origin: ServerOrigin)
    fun loadCookie(origin: ServerOrigin): SavedCookie?
    fun saveCookie(cookie: SavedCookie)
    fun clearCookie()
}

internal class PreferencesSessionStore(private val preferences: SharedPreferences) : SessionStore {
    override fun loadOrigin(): ServerOrigin? =
        preferences.getString(KEY_ORIGIN, null)?.let(ServerOrigin::parse)

    override fun saveOrigin(origin: ServerOrigin) {
        preferences.edit { putString(KEY_ORIGIN, origin.value) }
    }

    override fun loadCookie(origin: ServerOrigin): SavedCookie? {
        val savedOrigin = preferences.getString(KEY_SESSION_ORIGIN, null) ?: return null
        if (savedOrigin != origin.value) {
            return null
        }
        val token = preferences.getString(KEY_SESSION_TOKEN, null)?.takeIf { it.isNotEmpty() } ?: return null
        val expiresAt = preferences.getLong(KEY_SESSION_EXPIRES_AT, 0L)
        val secure = preferences.getBoolean(KEY_SESSION_SECURE, origin.value.startsWith("https://"))
        return SavedCookie(savedOrigin, token, expiresAt, secure)
    }

    override fun saveCookie(cookie: SavedCookie) {
        preferences.edit {
            putString(KEY_SESSION_ORIGIN, cookie.origin)
            putString(KEY_SESSION_TOKEN, cookie.value)
            putLong(KEY_SESSION_EXPIRES_AT, cookie.expiresAt)
            putBoolean(KEY_SESSION_SECURE, cookie.secure)
        }
    }

    override fun clearCookie() {
        preferences.edit {
            remove(KEY_SESSION_ORIGIN)
            remove(KEY_SESSION_TOKEN)
            remove(KEY_SESSION_EXPIRES_AT)
            remove(KEY_SESSION_SECURE)
        }
    }

    companion object {
        // Keep the "origin" key from the previous shell so upgrades retain the server address.
        private const val KEY_ORIGIN = "origin"
        private const val KEY_SESSION_ORIGIN = "session_origin"
        private const val KEY_SESSION_TOKEN = "session_token"
        private const val KEY_SESSION_EXPIRES_AT = "session_expires_at"
        private const val KEY_SESSION_SECURE = "session_secure"
    }
}

internal class SessionCookieJar(
    private val origin: ServerOrigin,
    private val base: HttpUrl,
    private val store: SessionStore,
    private val onSaved: () -> Unit = {},
    private val clock: () -> Long = System::currentTimeMillis,
) : CookieJar {
    @Volatile
    private var current: Cookie? = restore()

    private fun restore(): Cookie? {
        val saved = store.loadCookie(origin) ?: return null
        if (saved.expiresAt <= clock()) {
            store.clearCookie()
            return null
        }
        val builder = Cookie.Builder()
            .name(SESSION_COOKIE)
            .value(saved.value)
            .expiresAt(saved.expiresAt)
            .hostOnlyDomain(base.host)
            .path("/")
            .httpOnly()
        if (saved.secure) {
            builder.secure()
        }
        val cookie = builder.build()
        return cookie.takeIf { it.matches(base) }
    }

    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        if (url.scheme != base.scheme || url.host != base.host || url.port != base.port) {
            return
        }
        val cookie = cookies.lastOrNull { it.name == SESSION_COOKIE } ?: return
        if (cookie.value.isEmpty() || cookie.expiresAt <= clock()) {
            current = null
            store.clearCookie()
            return
        }
        current = cookie
        store.saveCookie(SavedCookie(origin.value, cookie.value, cookie.expiresAt, cookie.secure))
        onSaved()
    }

    override fun loadForRequest(url: HttpUrl): List<Cookie> = listOfNotNull(
        current?.takeIf { it.expiresAt > clock() && it.matches(url) },
    )

    fun cookieHeader(): String? =
        current?.takeIf { it.expiresAt > clock() && it.matches(base) }?.let { "${it.name}=${it.value}" }

    fun clear() {
        current = null
        store.clearCookie()
    }
}

internal data class Reply(
    val status: Int = 0,
    val data: ByteArray = byteArrayOf(),
    val headers: Headers = Headers.EMPTY,
    /** The server couldn't be reached, so this is what it said before. */
    val kept: Boolean = false,
)

internal class Session private constructor(
    val origin: ServerOrigin,
    val base: HttpUrl,
    television: Boolean,
    store: SessionStore,
    private val kept: KeptReplies,
    onSessionSaved: () -> Unit,
) {
    companion object {
        fun create(
            origin: String,
            television: Boolean,
            store: SessionStore,
            kept: KeptReplies,
            onSessionSaved: () -> Unit = {},
        ): Session? = ServerOrigin.parse(origin)?.let { create(it, television, store, kept, onSessionSaved) }

        fun create(
            origin: ServerOrigin,
            television: Boolean,
            store: SessionStore,
            kept: KeptReplies,
            onSessionSaved: () -> Unit = {},
        ): Session? {
            val base = origin.url.toHttpUrlOrNull() ?: return null
            return Session(origin, base, television, store, kept, onSessionSaved)
        }
    }

    private val cookieJar = SessionCookieJar(origin, base, store, onSessionSaved)
    /** When the server last couldn't be reached, or 0. */
    @Volatile
    private var awayAt = 0L
    val agent = buildString {
        append("NanimeAndroid/").append(BuildConfig.VERSION_NAME)
        if (television) {
            append(" NanimeTV/").append(BuildConfig.VERSION_NAME)
        }
    }

    // ExoPlayer uses this client directly, including for URLs discovered inside playlists.
    val client = OkHttpClient.Builder()
        .cookieJar(cookieJar)
        .followRedirects(false)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(60, TimeUnit.SECONDS)
        .addInterceptor { chain ->
            val request = chain.request()
            val url = request.url
            if (url.scheme != base.scheme || url.host != base.host || url.port != base.port ||
                url.username.isNotEmpty() || url.password.isNotEmpty()
            ) {
                throw IOException("Wrong origin")
            }
            chain.proceed(
                request.newBuilder()
                    .header("User-Agent", agent)
                    .header("Origin", origin.value)
                    .build(),
            )
        }.build()

    fun cookieHeader(): String? = cookieJar.cookieHeader()

    fun clear() = cookieJar.clear()

    fun request(path: String, method: String = "GET", body: String? = null, done: (Reply) -> Unit): Call? {
        if (!path.startsWith('/') || path.startsWith("//") || '\\' in path || path.any(Char::isISOControl)) {
            done(Reply())
            return null
        }
        val request = runCatching {
            val payload = when {
                body != null -> body.toRequestBody("application/json".toMediaType())
                method == "POST" || method == "PUT" || method == "PATCH" -> byteArrayOf().toRequestBody()
                else -> null
            }
            Request.Builder().url(base.resolve(path)!!).method(method, payload).build()
        }.getOrNull()
        if (request == null) {
            done(Reply())
            return null
        }
        val keeps = method == "GET" && kept.has(request.url)
        val call = client.newCall(request)
        // Every request would otherwise wait for its own timeout.
        if (keeps && awayAt > 0 && SystemClock.elapsedRealtime() - awayAt < AWAY_MS) {
            client.dispatcher.executorService.execute {
                val reply = remembered(request)
                main.post { if (!call.isCanceled()) done(reply) }
            }
            return call
        }
        call.enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) {
                if (!call.isCanceled()) awayAt = SystemClock.elapsedRealtime()
                val reply = if (keeps) remembered(request) else Reply()
                main.post { if (!call.isCanceled()) done(reply) }
            }

            override fun onResponse(call: Call, response: Response) {
                val reply = response.use {
                    try {
                        if (it.body.source().request(MAX_REPLY + 1)) Reply()
                        else Reply(it.code, it.body.bytes(), it.headers)
                    } catch (_: IOException) {
                        Reply()
                    }
                }
                val answer = if (keeps) settle(request, reply) else reply
                if (!answer.kept) awayAt = 0
                main.post { if (!call.isCanceled()) done(answer) }
            }
        })
        return call
    }

    private fun remembered(request: Request): Reply = kept.read(request.url)?.let { Reply(200, it, kept = true) } ?: Reply()

    /** Keeps the newer reply, or falls back to the old one when a proxy answers for a server that is down. */
    private fun settle(request: Request, reply: Reply): Reply {
        when (reply.status) {
            200 -> kept.write(request.url, reply.data)
            401 -> kept.remove(request.url)
            0, 502, 503, 504 -> return remembered(request).takeIf(Reply::kept) ?: reply
        }
        return reply
    }

    /** Keeps replies that aren't kept yet, one after the other. */
    fun stock(paths: List<String>) = keeper.execute {
        for (path in paths) {
            val url = base.resolve(path)?.takeUnless(kept::has) ?: continue
            try {
                client.newCall(Request.Builder().url(url).build()).execute().use {
                    if (it.code == 200 && !it.body.source().request(MAX_REPLY + 1)) kept.write(url, it.body.bytes())
                }
            } catch (_: IOException) {
                // The next time the app opens it is asked for again.
            }
        }
    }

    fun unstock(paths: List<String>) = keeper.execute {
        for (path in paths) base.resolve(path)?.let(kept::remove)
    }
}
