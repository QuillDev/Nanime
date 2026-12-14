package dev.nanime.android.shell

import okhttp3.Cookie
import okhttp3.HttpUrl.Companion.toHttpUrl
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

private class MemorySessionStore : SessionStore {
    var origin: ServerOrigin? = null
    var cookie: SavedCookie? = null

    override fun loadOrigin(): ServerOrigin? = origin
    override fun saveOrigin(origin: ServerOrigin) {
        this.origin = origin
    }

    override fun loadCookie(origin: ServerOrigin): SavedCookie? =
        cookie?.takeIf { it.origin == origin.value }

    override fun saveCookie(cookie: SavedCookie) {
        this.cookie = cookie
    }

    override fun clearCookie() {
        cookie = null
    }
}

class SessionCookieJarTest {
    private val origin = ServerOrigin.parse("https://anime.example.com")!!
    private val base = origin.url.toHttpUrl()

    @Test
    fun persistsAndRestoresSessionAcrossRestartsForTheSameOrigin() {
        val store = MemorySessionStore()
        var now = 1_000L
        var savedCalls = 0
        val first = SessionCookieJar(origin, base, store, onSaved = { savedCalls++ }, clock = { now })

        val cookie = Cookie.parse(base, "nanime_session=token123; Path=/; HttpOnly; Secure; Max-Age=3600")!!
        first.saveFromResponse(base, listOf(cookie))

        assertEquals(1, savedCalls)
        assertEquals("nanime_session=token123", first.cookieHeader())

        val restored = SessionCookieJar(origin, base, store, clock = { now })
        assertEquals("nanime_session=token123", restored.cookieHeader())
        assertEquals(listOf("token123"), restored.loadForRequest(base.resolve("/api/auth/me")!!).map { it.value })

        val other = ServerOrigin.parse("https://other.example.com")!!
        val otherJar = SessionCookieJar(other, other.url.toHttpUrl(), store, clock = { now })
        assertNull(otherJar.cookieHeader())
    }

    @Test
    fun clearsExpiredAndSignedOutSessions() {
        val store = MemorySessionStore()
        var now = 1_000L
        val jar = SessionCookieJar(origin, base, store, clock = { now })

        val active = Cookie.Builder()
            .name("nanime_session")
            .value("token123")
            .expiresAt(5_000L)
            .hostOnlyDomain("anime.example.com")
            .path("/")
            .httpOnly()
            .secure()
            .build()
        jar.saveFromResponse(base, listOf(active))
        assertEquals("nanime_session=token123", jar.cookieHeader())

        now = 6_000L
        assertNull(jar.cookieHeader())
        assertNull(SessionCookieJar(origin, base, store, clock = { now }).cookieHeader())
        assertNull(store.cookie)

        now = 1_000L
        jar.saveFromResponse(base, listOf(active))
        val cleared = Cookie.Builder()
            .name("nanime_session")
            .value("")
            .expiresAt(0L)
            .hostOnlyDomain("anime.example.com")
            .path("/")
            .build()
        jar.saveFromResponse(base, listOf(cleared))
        assertNull(jar.cookieHeader())
        assertNull(store.cookie)
    }

    @Test
    fun ignoresSessionCookiesFromOtherOrigins() {
        val store = MemorySessionStore()
        val jar = SessionCookieJar(origin, base, store, clock = { 1_000L })
        val foreignUrl = "https://evil.example.com/".toHttpUrl()
        val foreignCookie = Cookie.parse(foreignUrl, "nanime_session=bad; Path=/; Secure; Max-Age=3600")!!

        jar.saveFromResponse(foreignUrl, listOf(foreignCookie))

        assertNull(jar.cookieHeader())
        assertNull(store.cookie)
    }
}
