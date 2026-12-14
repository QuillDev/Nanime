package dev.nanime.rune.preview

import android.os.Handler
import android.os.Looper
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
import java.util.concurrent.TimeUnit

private const val MAX_REPLY = 16L * 1024 * 1024
private val main = Handler(Looper.getMainLooper())

private class SessionCookie : CookieJar {
    @Volatile private var current: Cookie? = null

    override fun saveFromResponse(url: HttpUrl, cookies: List<Cookie>) {
        cookies.lastOrNull { it.name == "nanime_session" }?.let { current = it }
    }

    override fun loadForRequest(url: HttpUrl): List<Cookie> = listOfNotNull(
        current?.takeIf { it.expiresAt > System.currentTimeMillis() && it.matches(url) }
    )
}

internal data class Reply(
    val status: Int = 0,
    val data: ByteArray = byteArrayOf(),
    val headers: Headers = Headers.EMPTY,
)

internal class Session private constructor(val base: HttpUrl, television: Boolean) {
    companion object {
        fun create(origin: String, television: Boolean): Session? {
            val uri = runCatching { java.net.URI(origin) }.getOrNull() ?: return null
            if (uri.rawUserInfo != null || uri.rawPath !in listOf("", "/") ||
                uri.rawQuery != null || uri.rawFragment != null || uri.host == null) return null
            val base = origin.toHttpUrlOrNull() ?: return null
            val local = BuildConfig.DEBUG && base.host in setOf("localhost", "127.0.0.1", "10.0.2.2")
            return if (base.isHttps || local) Session(base, television) else null
        }
    }

    private val agent = (if (television) "NanimeTV/" else "NanimeAndroid/") + BuildConfig.VERSION_NAME

    // ExoPlayer uses this client directly, including for URLs discovered inside playlists.
    val client = OkHttpClient.Builder()
        .cookieJar(SessionCookie())
        .followRedirects(false)
        .readTimeout(60, TimeUnit.SECONDS)
        .addInterceptor { chain ->
            val request = chain.request()
            val url = request.url
            if (url.scheme != base.scheme || url.host != base.host || url.port != base.port ||
                url.username.isNotEmpty() || url.password.isNotEmpty()) throw IOException("Wrong origin")
            chain.proceed(request.newBuilder()
                .header("User-Agent", agent)
                .header("Origin", base.toString().removeSuffix("/"))
                .build())
        }.build()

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
        val call = client.newCall(request)
        call.enqueue(object : Callback {
            override fun onFailure(call: Call, e: IOException) {
                main.post { if (!call.isCanceled()) done(Reply()) }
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
                main.post { if (!call.isCanceled()) done(reply) }
            }
        })
        return call
    }
}
