package dev.nanime.android.shell

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.BufferedInputStream
import java.io.ByteArrayOutputStream
import java.io.IOException
import java.net.Inet4Address
import java.net.InetAddress
import java.net.NetworkInterface
import java.net.ServerSocket
import java.net.Socket
import java.net.URLDecoder
import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import java.security.MessageDigest
import java.security.SecureRandom
import java.util.Base64
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean

private const val MAX_HEADER_BYTES = 8192
private const val MAX_BODY_BYTES = 4096
private const val MAX_REPLY_BYTES = 65536
private const val SOCKET_TIMEOUT_MS = 5000

internal sealed interface PairResult {
    data class Paired(val userCode: String) : PairResult
    data class Failed(val message: String) : PairResult
}

internal sealed interface SendOriginResult {
    data class Code(val userCode: String) : SendOriginResult
    data class Failed(val message: String) : SendOriginResult
}

/**
 * Temporary local-network HTTP server used when signing in a fresh TV or phone
 * that has no saved server address yet. A signed-in phone scans the QR code and
 * sends only the server origin (never cookies or passwords); this device then
 * requests a standard RFC 8628 device code from that server over HTTPS and
 * hands back the short confirmation code.
 */
internal class LocalPairing(
    private val host: String,
    private val television: Boolean,
    private val applicationId: String,
    private val onOrigin: (ServerOrigin) -> PairResult,
    bindAddress: InetAddress? = null,
) : AutoCloseable {
    private val token: String = randomToken()
    private val server: ServerSocket = if (bindAddress != null) {
        ServerSocket(0, 8, bindAddress)
    } else {
        ServerSocket(0, 8)
    }
    private val closed = AtomicBoolean(false)
    private val paired = AtomicBoolean(false)
    private val pairLock = Any()
    private val workers = Executors.newCachedThreadPool { runnable ->
        Thread(runnable, "nanime-pair-worker").apply { isDaemon = true }
    }
    private val acceptor = Thread(::acceptLoop, "nanime-pair-accept").apply {
        isDaemon = true
        start()
    }

    val port: Int get() = server.localPort
    val endpointUrl: String get() = "http://$host:$port/pair"
    val pairingUrl: String get() = "$endpointUrl?token=$token"

    override fun close() {
        if (!closed.compareAndSet(false, true)) return
        runCatching { server.close() }
        workers.shutdownNow()
    }

    private fun acceptLoop() {
        while (!closed.get()) {
            val socket = try {
                server.accept()
            } catch (_: IOException) {
                break
            }
            if (closed.get()) {
                runCatching { socket.close() }
                break
            }
            runCatching { workers.execute { handle(socket) } }
                .onFailure { runCatching { socket.close() } }
        }
    }

    private fun handle(socket: Socket) {
        var shouldCloseServer = false
        try {
            socket.soTimeout = SOCKET_TIMEOUT_MS
            val input = BufferedInputStream(socket.getInputStream())
            val req = readRequest(input)
            if (req == null) {
                writeResponse(socket, 400, "Bad Request", "text/plain; charset=utf-8", "Bad request")
                return
            }
            val (path, query) = splitTarget(req.target)
            if (path != "/pair") {
                writeResponse(socket, 404, "Not Found", "text/plain; charset=utf-8", "Not found")
                return
            }
            when (req.method) {
                "GET" -> handleGet(socket, query, req.headers["user-agent"].orEmpty())
                "POST" -> shouldCloseServer = handlePost(socket, req)
                else -> writeResponse(socket, 405, "Method Not Allowed", "text/plain; charset=utf-8", "Method not allowed")
            }
        } catch (_: IOException) {
            // Client disconnected or timed out.
        } finally {
            runCatching { socket.close() }
            if (shouldCloseServer) {
                close()
            }
        }
    }

    private fun handleGet(socket: Socket, query: String, userAgent: String) {
        val provided = parseForm(query)["token"].orEmpty()
        if (!tokensMatch(provided)) {
            writeResponse(socket, 403, "Forbidden", "text/plain; charset=utf-8", "Invalid pairing link")
            return
        }
        val html = renderPage(userAgent = userAgent, originValue = "", error = null)
        writeResponse(socket, 200, "OK", "text/html; charset=utf-8", html)
    }

    private fun handlePost(socket: Socket, req: HttpRequest): Boolean {
        val contentType = req.headers["content-type"].orEmpty()
        val userAgent = req.headers["user-agent"].orEmpty()
        val isJson = contentType.substringBefore(';').trim().equals("application/json", ignoreCase = true)
        val (providedToken, rawOrigin) = if (isJson) {
            val json = runCatching { Json.parseToJsonElement(req.body).jsonObject }.getOrNull()
            if (json == null) {
                writeJson(socket, 400, "Bad Request", buildJsonObject { put("error", "Invalid JSON") })
                return false
            }
            jsonString(json, "token") to jsonString(json, "origin")
        } else {
            val form = parseForm(req.body)
            form["token"].orEmpty() to form["origin"].orEmpty()
        }

        if (!tokensMatch(providedToken)) {
            if (isJson) {
                writeJson(socket, 403, "Forbidden", buildJsonObject { put("error", "Invalid pairing token") })
            } else {
                writeResponse(socket, 403, "Forbidden", "text/plain; charset=utf-8", "Invalid pairing link")
            }
            return false
        }

        val parsed = ServerOrigin.parse(rawOrigin)
        if (parsed == null) {
            val message = "Enter a server address like https://anime.example.com"
            if (isJson) {
                writeJson(socket, 400, "Bad Request", buildJsonObject { put("error", message) })
            } else {
                val html = renderPage(userAgent = userAgent, originValue = rawOrigin, error = message)
                writeResponse(socket, 400, "Bad Request", "text/html; charset=utf-8", html)
            }
            return false
        }

        val result = synchronized(pairLock) {
            if (paired.get()) {
                PairResult.Failed("This device was already paired.")
            } else {
                val outcome = onOrigin(parsed)
                if (outcome is PairResult.Paired) {
                    paired.set(true)
                }
                outcome
            }
        }

        return when (result) {
            is PairResult.Paired -> {
                if (isJson) {
                    writeJson(socket, 200, "OK", buildJsonObject { put("userCode", result.userCode) })
                } else {
                    val redirect = "${parsed.value}/link?code=${urlEncode(result.userCode)}"
                    writeRedirect(socket, redirect)
                }
                true
            }
            is PairResult.Failed -> {
                val status = if (paired.get()) 409 else 502
                val reason = if (status == 409) "Conflict" else "Bad Gateway"
                if (isJson) {
                    writeJson(socket, status, reason, buildJsonObject { put("error", result.message) })
                } else {
                    val html = renderPage(userAgent = userAgent, originValue = rawOrigin, error = result.message)
                    writeResponse(socket, status, reason, "text/html; charset=utf-8", html)
                }
                false
            }
        }
    }

    private fun tokensMatch(provided: String): Boolean =
        provided.isNotEmpty() && MessageDigest.isEqual(
            provided.toByteArray(StandardCharsets.UTF_8),
            token.toByteArray(StandardCharsets.UTF_8),
        )

    private fun renderPage(userAgent: String, originValue: String, error: String?): String {
        val deviceNoun = if (television) "TV" else "device"
        val showAppButton = userAgent.contains("Android") && !userAgent.contains("NanimeAndroid/")
        val appIntent = "intent://pair?tv=${urlEncode(endpointUrl)}&token=${urlEncode(token)}" +
            "#Intent;scheme=nanime;package=$applicationId;S.browser_fallback_url=${urlEncode(pairingUrl)};end"
        val appSection = if (showAppButton) {
            """
            <a class="btn primary" href="${htmlEscape(appIntent)}">Open in the Nanime app</a>
            <div class="divider"><span>or continue in your browser</span></div>
            """.trimIndent()
        } else {
            ""
        }
        val errorBlock = if (error != null) {
            """<p class="error">${htmlEscape(error)}</p>"""
        } else {
            ""
        }
        val submitClass = if (showAppButton) "btn secondary" else "btn primary"
        return """<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>Sign in your $deviceNoun — Nanime</title>
<style>
*{box-sizing:border-box}
body{margin:0;min-height:100vh;display:flex;align-items:center;justify-content:center;padding:24px;background:#09090b;color:#fafafa;font-family:system-ui,-apple-system,sans-serif}
main{width:100%;max-width:360px}
.brand{font-size:28px;font-weight:800;letter-spacing:-0.03em;margin:0 0 18px}.brand span{color:#ec4899}
h1{font-size:22px;font-weight:700;margin:0 0 8px}
p{margin:0 0 18px;color:#adadb7;font-size:14px;line-height:1.45}
label{display:block;font-size:13px;color:#d4d4d8;margin-bottom:6px}
input[type=text]{width:100%;height:44px;padding:0 12px;border-radius:10px;border:1px solid #27272a;background:#18181b;color:#fafafa;font-size:16px;margin-bottom:14px}
input[type=text]:focus{outline:2px solid #ec4899;border-color:transparent}
.btn{display:block;width:100%;text-align:center;text-decoration:none;border:0;border-radius:10px;padding:13px 16px;font-size:15px;font-weight:600;cursor:pointer}
.primary{background:#ec4899;color:#09090b}
.secondary{background:#27272a;color:#fafafa}
.divider{display:flex;align-items:center;gap:12px;margin:18px 0;color:#71717a;font-size:12px}
.divider::before,.divider::after{content:"";flex:1;height:1px;background:#27272a}
.error{color:#fb7185;margin-top:12px;margin-bottom:0}
</style>
</head>
<body>
<main>
<div class="brand"><span>な</span>nime</div>
<h1>Sign in your $deviceNoun</h1>
<p>Send your Nanime server address to this $deviceNoun, then confirm sign-in with your account.</p>
$appSection
<form method="post" action="/pair">
<input type="hidden" name="token" value="${htmlEscape(token)}">
<label for="origin">Server address</label>
<input id="origin" name="origin" type="text" inputmode="url" autocomplete="url" autocapitalize="off" autocorrect="off" spellcheck="false" required placeholder="tv.example.com" value="${htmlEscape(originValue)}">
<button class="$submitClass" type="submit">Continue in browser</button>
</form>
$errorBlock
</main>
</body>
</html>"""
    }

    private data class HttpRequest(
        val method: String,
        val target: String,
        val headers: Map<String, String>,
        val body: String,
    )

    private fun readRequest(input: BufferedInputStream): HttpRequest? {
        val headerBytes = ByteArrayOutputStream()
        var matched = 0
        while (headerBytes.size() < MAX_HEADER_BYTES) {
            val next = input.read()
            if (next == -1) return null
            headerBytes.write(next)
            matched = when {
                (matched == 0 || matched == 2) && next == '\r'.code -> matched + 1
                (matched == 1 || matched == 3) && next == '\n'.code -> matched + 1
                next == '\r'.code -> 1
                else -> 0
            }
            if (matched == 4) break
        }
        if (matched != 4) return null
        val headerText = headerBytes.toString(StandardCharsets.ISO_8859_1.name())
        val lines = headerText.split("\r\n").filter { it.isNotEmpty() }
        if (lines.isEmpty()) return null
        val requestLine = lines[0].split(' ')
        if (requestLine.size < 2) return null
        val method = requestLine[0]
        val target = requestLine[1]
        val headers = LinkedHashMap<String, String>()
        for (index in 1 until lines.size) {
            val colon = lines[index].indexOf(':')
            if (colon <= 0) continue
            val name = lines[index].substring(0, colon).trim().lowercase()
            val value = lines[index].substring(colon + 1).trim()
            headers[name] = value
        }
        if (headers.containsKey("transfer-encoding")) return null
        val contentLength = when (val rawLength = headers["content-length"]) {
            null -> 0
            else -> rawLength.toIntOrNull() ?: return null
        }
        if (contentLength < 0 || contentLength > MAX_BODY_BYTES) return null
        val bodyBytes = ByteArray(contentLength)
        var read = 0
        while (read < contentLength) {
            val count = input.read(bodyBytes, read, contentLength - read)
            if (count == -1) return null
            read += count
        }
        return HttpRequest(method, target, headers, String(bodyBytes, StandardCharsets.UTF_8))
    }

    private fun writeJson(socket: Socket, status: Int, reason: String, body: JsonObject) {
        writeResponse(socket, status, reason, "application/json; charset=utf-8", body.toString())
    }

    private fun writeRedirect(socket: Socket, location: String) {
        val headers = buildString {
            append("HTTP/1.1 303 See Other\r\n")
            append("Location: ").append(location).append("\r\n")
            append("Cache-Control: no-store\r\n")
            append("Content-Length: 0\r\n")
            append("Connection: close\r\n\r\n")
        }
        val out = socket.getOutputStream()
        out.write(headers.toByteArray(StandardCharsets.ISO_8859_1))
        out.flush()
    }

    private fun writeResponse(socket: Socket, status: Int, reason: String, contentType: String, body: String) {
        val bytes = body.toByteArray(StandardCharsets.UTF_8)
        val headers = buildString {
            append("HTTP/1.1 ").append(status).append(' ').append(reason).append("\r\n")
            append("Content-Type: ").append(contentType).append("\r\n")
            append("Cache-Control: no-store\r\n")
            append("X-Content-Type-Options: nosniff\r\n")
            append("Content-Length: ").append(bytes.size).append("\r\n")
            append("Connection: close\r\n\r\n")
        }
        val out = socket.getOutputStream()
        out.write(headers.toByteArray(StandardCharsets.ISO_8859_1))
        out.write(bytes)
        out.flush()
    }

    companion object {
        private val pairingClient: OkHttpClient by lazy {
            OkHttpClient.Builder()
                .followRedirects(false)
                .connectTimeout(5, TimeUnit.SECONDS)
                .readTimeout(15, TimeUnit.SECONDS)
                .build()
        }

        private fun randomToken(): String {
            val bytes = ByteArray(16)
            SecureRandom().nextBytes(bytes)
            return Base64.getUrlEncoder().withoutPadding().encodeToString(bytes)
        }

        private fun splitTarget(target: String): Pair<String, String> {
            val index = target.indexOf('?')
            return if (index == -1) target to "" else target.substring(0, index) to target.substring(index + 1)
        }

        private fun parseForm(encoded: String): Map<String, String> {
            if (encoded.isEmpty()) return emptyMap()
            val out = LinkedHashMap<String, String>()
            for (part in encoded.split('&')) {
                val eq = part.indexOf('=')
                if (eq <= 0) continue
                val key = runCatching { URLDecoder.decode(part.substring(0, eq), StandardCharsets.UTF_8.name()) }.getOrNull() ?: continue
                val value = runCatching { URLDecoder.decode(part.substring(eq + 1), StandardCharsets.UTF_8.name()) }.getOrNull() ?: continue
                out[key] = value
            }
            return out
        }

        private fun urlEncode(value: String): String =
            URLEncoder.encode(value, StandardCharsets.UTF_8.name())

        private fun htmlEscape(value: String): String = buildString(value.length) {
            for (ch in value) {
                when (ch) {
                    '&' -> append("&amp;")
                    '<' -> append("&lt;")
                    '>' -> append("&gt;")
                    '"' -> append("&quot;")
                    '\'' -> append("&#39;")
                    else -> append(ch)
                }
            }
        }

        /** Finds a local private IPv4 address reachable from another device on the same LAN. */
        fun localLanAddress(): String? {
            val interfaces = runCatching { NetworkInterface.getNetworkInterfaces() }.getOrNull() ?: return null
            var best: Pair<Int, String>? = null
            while (interfaces.hasMoreElements()) {
                val iface = interfaces.nextElement()
                val usable = runCatching { iface.isUp && !iface.isLoopback }.getOrDefault(false)
                if (!usable) continue
                val p2p = runCatching { iface.isPointToPoint }.getOrDefault(false)
                val addresses = iface.inetAddresses
                while (addresses.hasMoreElements()) {
                    val addr = addresses.nextElement()
                    if (addr !is Inet4Address || addr.isLoopbackAddress || addr.isLinkLocalAddress) continue
                    val host = addr.hostAddress ?: continue
                    if (!ServerOrigin.isPrivateLanIpv4(host)) continue
                    val isRfc1918 = !host.startsWith("100.")
                    val score = when {
                        isRfc1918 && !p2p -> 3
                        isRfc1918 -> 2
                        else -> 1
                    }
                    if (best == null || score > best.first) {
                        best = score to host
                    }
                }
            }
            return best?.second
        }

        private fun jsonString(obj: JsonObject, key: String): String =
            runCatching { obj[key]?.jsonPrimitive?.contentOrNull }.getOrNull().orEmpty()

        /** Sends this phone's saved server origin to a waiting device over the local Wi-Fi pairing URL. */
        fun sendOrigin(
            target: PairingTarget,
            origin: ServerOrigin,
            client: OkHttpClient = pairingClient,
        ): SendOriginResult {
            val payload = buildJsonObject {
                put("token", target.token)
                put("origin", origin.value)
            }.toString()
            val request = Request.Builder()
                .url(target.url)
                .post(payload.toRequestBody("application/json; charset=utf-8".toMediaType()))
                .build()
            return try {
                client.newCall(request).execute().use { response ->
                    val raw = if (response.body.source().request(MAX_REPLY_BYTES.toLong() + 1)) {
                        ""
                    } else {
                        response.body.string()
                    }
                    val json = runCatching { Json.parseToJsonElement(raw).jsonObject }.getOrNull()
                    if (response.isSuccessful) {
                        val code = json?.let { jsonString(it, "userCode") }.orEmpty()
                        if (ServerOrigin.isValidDeviceCode(code)) {
                            SendOriginResult.Code(code)
                        } else {
                            SendOriginResult.Failed("The other device returned an invalid sign-in code.")
                        }
                    } else {
                        val message = json?.let { jsonString(it, "error") }.orEmpty().ifBlank {
                            "Could not pair with the other device."
                        }
                        SendOriginResult.Failed(message)
                    }
                }
            } catch (_: IOException) {
                SendOriginResult.Failed("Could not reach the other device. Make sure both are on the same Wi-Fi.")
            }
        }
    }
}
