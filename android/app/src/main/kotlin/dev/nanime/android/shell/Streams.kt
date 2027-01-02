package dev.nanime.android.shell

import android.content.Context
import android.media.MediaCodecList
import android.net.Uri
import android.view.SurfaceView
import androidx.core.net.toUri
import androidx.media3.common.MimeTypes
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.AssetDataSource
import androidx.media3.datasource.DataSource
import androidx.media3.datasource.FileDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import moe.quill.platform.StreamHost
import okhttp3.Call
import org.json.JSONObject
import java.util.UUID
import java.util.function.Consumer
import kotlin.math.roundToLong

private val codecs by lazy {
    runCatching {
        MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
            .filterNot { it.isEncoder }.flatMap { it.supportedTypes.asList() }
    }.getOrDefault(emptyList())
}

/** Nanime's side of the shared player: which address an episode has, and its server session. */
@UnstableApi
internal class Streams(
    private val context: Context,
    private val session: () -> Session?,
    private val local: (String) -> Uri,
    private val subtitles: SurfaceView,
    private val resize: (Float) -> Unit,
    private val toggleFullscreen: () -> Unit,
) : StreamHost.App {
    private class Episode(source: String) {
        private val json = JSONObject(source)
        val sample = json.getBoolean("sample")
        val local: String? = if (json.isNull("local")) null else json.getString("local")
        val path = "path=${Uri.encode(json.getString("rel"))}"
        val audio = if (json.isNull("audio")) "" else "&audio=${json.getInt("audio")}"
        val direct = json.getBoolean("direct") && audio.isEmpty()
    }

    // How the current source has to be played after its own file or codec failed here.
    private var source = ""
    private var indirect = false
    private var convert = false
    private var passthrough = false
    private val owner = UUID.randomUUID()

    /** A new player starts from the best choice again. */
    fun reset() {
        source = ""
    }

    override fun data(): DataSource.Factory {
        if (source.isNotEmpty() && Episode(source).local != null && !indirect) return FileDataSource.Factory()
        // The sample never gets the signed-in client.
        val http = session()?.takeUnless { source.isNotEmpty() && Episode(source).sample }
        return if (http == null) DataSource.Factory { AssetDataSource(context) } else OkHttpDataSource.Factory(http.client)
    }

    override fun resolve(source: String, positionMs: Long, answer: StreamHost.Answer): Runnable {
        if (this.source != source) {
            this.source = source
            indirect = false
            convert = false
        }
        passthrough = false
        val episode = Episode(source)
        val server = session()
        var call: Call? = null
        when {
            episode.sample -> answer.found(StreamHost.Found("asset:///sample.mp4".toUri(), false, 0, true, null))
            episode.local != null && !indirect -> answer.found(StreamHost.Found(local(episode.local), false, 0, true, null))
            server == null -> answer.failed(401)
            episode.direct && !indirect ->
                answer.found(StreamHost.Found(address(server, "/stream?${episode.path}"), false, 0, true, null))
            else -> call = open(server, episode, positionMs, answer)
        }
        return Runnable { call?.cancel() }
    }

    private fun address(server: Session, path: String) = server.base.resolve(path).toString().toUri()

    /** Reads the server's timeline before handing the same leased address to the player. */
    private fun open(server: Session, episode: Episode, positionMs: Long, answer: StreamHost.Answer): Call? {
        val key = "player=$owner&lease=${UUID.randomUUID()}"
        val path = buildString {
            append("/hls/index?${episode.path}${episode.audio}&$key&start=${positionMs / 1000.0}")
            if (convert) append("&convert=1") else {
                if (MimeTypes.VIDEO_H265 in codecs) append("&hevc=1")
                if (MimeTypes.VIDEO_AV1 in codecs) append("&av1=1")
            }
        }
        val release = Runnable { server.request("/api/hls/release?$key", "POST") {} }
        val call = server.request(path) { reply ->
            val start = reply.headers["x-nanime-hls-start"]?.toDoubleOrNull()
            if (reply.status != 200 || start == null || !start.isFinite() || start < 0) {
                release.run()
                answer.failed(reply.status)
                return@request
            }
            passthrough = reply.headers["x-nanime-hls-passthrough"] != null
            val complete = String(reply.data).contains("#EXT-X-PLAYLIST-TYPE:VOD")
            answer.found(StreamHost.Found(address(server, path), true, (start * 1000).roundToLong(), complete, release))
        }
        return call
    }

    override fun captions(source: String, track: String, answer: Consumer<ByteArray?>): Runnable {
        val episode = Episode(source)
        val call = if (episode.sample) null else {
            session()?.request("/subtitle?${episode.path}&index=$track") { answer.accept(it.data.takeIf { _ -> it.status == 200 }) }
        }
        return Runnable { call?.cancel() }
    }

    override fun styled(source: String, track: String, answer: Consumer<StreamHost.Drawn?>): Runnable {
        val episode = Episode(source)
        val server = session()
        if (episode.sample || server == null) {
            answer.accept(null)
            return Runnable {}
        }
        return loadStyledSubtitles(server, "${episode.path}&index=", track, subtitles, answer)
    }

    override fun retry(problem: StreamHost.Problem): Long {
        val error = problem.error
        val episode = Episode(problem.source)
        if (episode.sample || problem.reason in setOf(401, 403, 404, 409)) return -1
        if (error != null) {
            if (problem.found?.hls == false) indirect = true
            else if (passthrough && error.errorCode in 4000..4999) convert = true
        }
        return if (problem.attempts >= 2) -1 else if (problem.reason == 429) 2000 else 500
    }

    override fun explain(problem: StreamHost.Problem): String = when (problem.reason) {
        401, 403 -> "Sign in again to play this video."
        429 -> "All streams are busy. Try again shortly."
        else -> "Could not play this video."
    }

    override fun aspect(ratio: Float) = resize(ratio)

    override fun fullscreen() = toggleFullscreen()
}
