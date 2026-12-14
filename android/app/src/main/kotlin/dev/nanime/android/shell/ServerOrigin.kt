package dev.nanime.android.shell

import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import java.net.URI
import java.net.URLDecoder
import java.nio.charset.StandardCharsets

/** A validated local-network pairing handoff from `nanime://pair?tv=…&token=…`. */
data class PairingTarget(
    val url: String,
    val token: String,
)

/** The one Nanime server this install talks to, normalized to `scheme://host[:port]`. */
@JvmInline
value class ServerOrigin private constructor(val value: String) {
    val url: String get() = "$value/"

    companion object {
        private val DEVICE_CODE = Regex("[A-Za-z0-9-]{4,20}")
        private val PAIRING_TOKEN = Regex("[A-Za-z0-9_-]{16,64}")

        /** Extracts a validated device sign-in code from `nanime://link?code=…`; null for anything else. */
        fun deviceLinkCode(link: String): String? {
            val uri = runCatching { URI(link) }.getOrNull() ?: return null
            if (uri.scheme != "nanime" || uri.host != "link") {
                return null
            }
            val code = queryParam(uri.rawQuery, "code")
            return code?.takeIf(::isValidDeviceCode)
        }

        internal fun isValidDeviceCode(code: String): Boolean = DEVICE_CODE.matches(code)

        /**
         * Extracts a validated local Wi-Fi pairing target from `nanime://pair?tv=…&token=…`.
         * Only literal private IPv4 `http://<ip>:<port>/pair` endpoints are accepted so a crafted
         * link cannot send the user's server origin to an internet host or loopback service.
         */
        fun pairingTarget(link: String): PairingTarget? {
            val uri = runCatching { URI(link) }.getOrNull() ?: return null
            if (uri.scheme != "nanime" || uri.host != "pair") {
                return null
            }
            val token = queryParam(uri.rawQuery, "token")?.takeIf { PAIRING_TOKEN.matches(it) } ?: return null
            val rawUrl = queryParam(uri.rawQuery, "tv") ?: return null
            val url = rawUrl.toHttpUrlOrNull() ?: return null
            if (url.scheme != "http" ||
                url.encodedPath != "/pair" ||
                url.encodedQuery != null ||
                url.fragment != null ||
                url.username.isNotEmpty() ||
                url.password.isNotEmpty() ||
                !isPrivateLanIpv4(url.host)
            ) {
                return null
            }
            return PairingTarget(url.toString(), token)
        }

        /** True for literal RFC1918 (10/8, 172.16/12, 192.168/16) or CGNAT (100.64/10) IPv4 addresses. */
        internal fun isPrivateLanIpv4(host: String): Boolean {
            val parts = host.split('.')
            if (parts.size != 4) return false
            val octets = IntArray(4) { index ->
                val part = parts[index]
                if (part.isEmpty() || (part.length > 1 && part.startsWith('0'))) return false
                val value = part.toIntOrNull() ?: return false
                if (value !in 0..255) return false
                value
            }
            return when (octets[0]) {
                10 -> true
                172 -> octets[1] in 16..31
                192 -> octets[1] == 168
                100 -> octets[1] in 64..127
                else -> false
            }
        }

        private fun queryParam(rawQuery: String?, name: String): String? {
            val encoded = rawQuery.orEmpty()
                .split('&')
                .firstOrNull { it.startsWith("$name=") }
                ?.removePrefix("$name=")
                ?: return null
            return runCatching { URLDecoder.decode(encoded, StandardCharsets.UTF_8.name()) }.getOrNull()
        }

        /** Accepts `anime.example.com`, `https://anime.example.com/` or `http://10.0.0.5:8096`; null otherwise. */
        fun parse(input: String): ServerOrigin? {
            val trimmed = input.trim().trimEnd('/')
            if (trimmed.isEmpty()) {
                return null
            }
            val withScheme = if ("://" in trimmed) trimmed else "https://$trimmed"
            val uri = runCatching { URI(withScheme) }.getOrNull() ?: return null
            val bare = uri.rawPath.isNullOrEmpty() && uri.rawQuery == null && uri.rawFragment == null && uri.rawUserInfo == null
            return if (bare) originOf(uri)?.let(::ServerOrigin) else null
        }

        private fun originOf(uri: URI): String? {
            val scheme = uri.scheme?.lowercase()
            val host = uri.host?.lowercase()
            if (scheme !in setOf("http", "https") || host.isNullOrEmpty()) {
                return null
            }
            val defaultPort = if (scheme == "https") 443 else 80
            val port = if (uri.port == -1 || uri.port == defaultPort) "" else ":${uri.port}"
            return "$scheme://$host$port"
        }
    }
}
