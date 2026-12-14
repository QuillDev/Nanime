package dev.nanime.android.shell

import okhttp3.FormBody
import okhttp3.OkHttpClient
import okhttp3.Request
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.net.InetAddress
import java.util.concurrent.atomic.AtomicReference

class LocalPairingTest {
    private val client = OkHttpClient.Builder().followRedirects(false).build()

    @Test
    fun rejectsMissingAndWrongTokens() {
        val seen = AtomicReference<ServerOrigin?>(null)
        LocalPairing(
            host = "127.0.0.1",
            television = true,
            applicationId = "dev.nanime.android",
            onOrigin = {
                seen.set(it)
                PairResult.Paired("ACDEFGHJ")
            },
            bindAddress = InetAddress.getLoopbackAddress(),
        ).use { server ->
            client.newCall(Request.Builder().url(server.endpointUrl).get().build()).execute().use { res ->
                assertEquals(403, res.code)
            }
            val form = FormBody.Builder()
                .add("token", "wrong-token-value-1234")
                .add("origin", "https://anime.example.com")
                .build()
            client.newCall(Request.Builder().url(server.endpointUrl).post(form).build()).execute().use { res ->
                assertEquals(403, res.code)
            }
            assertEquals(null, seen.get())
        }
    }

    @Test
    fun browserFormValidatesRetriesAndRedirectsToServerLinkPage() {
        val seen = AtomicReference<ServerOrigin?>(null)
        LocalPairing(
            host = "127.0.0.1",
            television = true,
            applicationId = "dev.nanime.android",
            onOrigin = {
                seen.set(it)
                PairResult.Paired("ACDEFGHJ")
            },
            bindAddress = InetAddress.getLoopbackAddress(),
        ).use { server ->
            val token = server.pairingUrl.substringAfter("token=")

            val androidGet = Request.Builder()
                .url(server.pairingUrl)
                .header("User-Agent", "Mozilla/5.0 (Linux; Android 14) Chrome/120.0")
                .get()
                .build()
            client.newCall(androidGet).execute().use { res ->
                assertEquals(200, res.code)
                val html = res.body.string()
                assertTrue(html.contains("Open in the Nanime app"))
                assertTrue(html.contains("intent://pair?"))
            }

            val iosGet = Request.Builder()
                .url(server.pairingUrl)
                .header("User-Agent", "Mozilla/5.0 (iPhone; CPU iPhone OS 18_0)")
                .get()
                .build()
            client.newCall(iosGet).execute().use { res ->
                assertEquals(200, res.code)
                val html = res.body.string()
                assertFalse(html.contains("intent://pair?"))
            }

            val badPost = FormBody.Builder()
                .add("token", token)
                .add("origin", "https://anime.example.com/has-path")
                .build()
            client.newCall(Request.Builder().url(server.endpointUrl).post(badPost).build()).execute().use { res ->
                assertEquals(400, res.code)
                assertEquals(null, seen.get())
            }

            val goodPost = FormBody.Builder()
                .add("token", token)
                .add("origin", "anime.example.com")
                .build()
            client.newCall(Request.Builder().url(server.endpointUrl).post(goodPost).build()).execute().use { res ->
                assertEquals(303, res.code)
                assertEquals("https://anime.example.com/link?code=ACDEFGHJ", res.header("Location"))
            }
            assertEquals("https://anime.example.com", seen.get()?.value)
        }
    }

    @Test
    fun mobileAppSendsSavedOriginAndReceivesUserCode() {
        val seen = AtomicReference<ServerOrigin?>(null)
        LocalPairing(
            host = "127.0.0.1",
            television = false,
            applicationId = "dev.nanime.android",
            onOrigin = {
                seen.set(it)
                PairResult.Paired("KD7MWQ4R")
            },
            bindAddress = InetAddress.getLoopbackAddress(),
        ).use { server ->
            val token = server.pairingUrl.substringAfter("token=")
            val target = PairingTarget(server.endpointUrl, token)
            val origin = ServerOrigin.parse("https://anime.example.com")!!
            val result = LocalPairing.sendOrigin(target, origin, client)
            assertEquals(SendOriginResult.Code("KD7MWQ4R"), result)
            assertEquals("https://anime.example.com", seen.get()?.value)
        }
    }
}
