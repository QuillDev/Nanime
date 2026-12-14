package dev.nanime.android.shell

import android.media.MediaCodecList
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.view.SurfaceView
import androidx.media3.common.AudioAttributes
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.VideoSize
import androidx.media3.common.util.UnstableApi
import androidx.media3.datasource.AssetDataSource
import androidx.media3.datasource.okhttp.OkHttpDataSource
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.source.ProgressiveMediaSource
import androidx.media3.extractor.text.Subtitle
import androidx.media3.extractor.text.webvtt.WebvttParser
import okhttp3.Call
import org.json.JSONObject
import java.util.UUID
import java.util.concurrent.Executors
import kotlin.math.roundToLong

private fun JSONObject.position() = (getDouble("position") * 1000).roundToLong().coerceAtLeast(0)
private fun JSONObject.subtitle() = if (isNull("subtitle")) null else getInt("subtitle")
private val subtitleWorker = Executors.newSingleThreadExecutor()
private val codecs by lazy {
    runCatching {
        MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
            .filterNot { it.isEncoder }.flatMap { it.supportedTypes.asList() }
    }.getOrDefault(emptyList())
}

@UnstableApi
internal class Playback(
    // The sample deliberately receives no client, even when already signed in.
    private val server: Session?,
    private val video: SurfaceView,
    private val frost: Frost,
    open: JSONObject,
    private val resize: (Float) -> Unit,
    private val event: (String) -> Unit,
) : Player.Listener {
    val id = open.getLong("id")
    private val path = "path=${Uri.encode(open.getString("rel"))}"
    private val audio = if (open.isNull("audio")) "" else "&audio=${open.getInt("audio")}"
    private var direct = server == null || (open.getBoolean("direct") && audio.isEmpty())
    private val owner = UUID.randomUUID()
    private var lease: String? = null
    private var manifest: Call? = null
    private var offset = 0L
    private var vod = false
    private var passthrough = false
    private var convert = false
    private var retries = 0
    private var position = open.position()
    private var playing = open.getBoolean("playing")
    private var speed = open.getDouble("rate").toFloat()
    private var volume = 1f
    private var ended = false
    private var active = false
    private var player: ExoPlayer? = null
    private val main = Handler(Looper.getMainLooper())
    private var subtitle = open.subtitle()
    private var cues: Subtitle? = null
    private var captions: Call? = null
    private var info: Call? = null

    fun start() {
        if (active) return
        active = true
        if (ended) return
        load()
        if (server == null) return
        loadCaptions()
        // EVENT playlists report only the part produced so far, not episode duration.
        info = server.request("/api/media-info?$path") { reply ->
            val duration = runCatching { JSONObject(String(reply.data)).getDouble("duration") }.getOrNull()
            if (duration != null && duration.isFinite() && duration > 0) {
                emit(JSONObject().put("duration", duration))
            }
        }
    }

    fun command(message: JSONObject) {
        when (message.getString("op")) {
            "seek" -> seek(message.position())
            "play", "pause" -> {
                playing = message.getString("op") == "play" && active
                if (ended && playing) seek(0)
                player?.playWhenReady = playing
            }
            "rate" -> {
                speed = message.getDouble("rate").toFloat()
                player?.setPlaybackSpeed(speed)
            }
            "volume" -> {
                volume = message.getDouble("volume").toFloat().coerceIn(0f, 1f)
                player?.volume = volume
            }
            "subtitle" -> {
                subtitle = message.subtitle()
                if (active) loadCaptions()
            }
        }
        report()
    }

    private fun seek(target: Long) {
        val current = player
        position = target
        ended = false
        retries = 0
        if (!active) return
        val local = target - offset
        if (current != null && (direct || vod || local in 0 until current.duration)) {
            current.seekTo(local)
        } else {
            load()
        }
    }

    private fun load() {
        detach()
        report()
        if (server == null) {
            attach("asset:///sample.mp4")
            return
        }
        if (direct) {
            attach("/stream?$path")
            return
        }
        val key = "player=$owner&lease=${UUID.randomUUID()}"
        lease = key
        val url = buildString {
            append("/hls/index?$path$audio&$key&start=${position / 1000.0}")
            if (convert) append("&convert=1") else {
                if (MimeTypes.VIDEO_H265 in codecs) append("&hevc=1")
                if (MimeTypes.VIDEO_AV1 in codecs) append("&av1=1")
            }
        }
        // Read the server's timeline before handing the same leased URL to Media3.
        manifest = server.request(url) { reply ->
            if (lease != key) return@request
            val start = reply.headers["x-nanime-hls-start"]?.toDoubleOrNull()
            if (reply.status != 200 || start == null || !start.isFinite() || start < 0) {
                retry(reply.status)
                return@request
            }
            offset = (start * 1000).roundToLong()
            vod = String(reply.data).contains("#EXT-X-PLAYLIST-TYPE:VOD")
            passthrough = reply.headers["x-nanime-hls-passthrough"] != null
            attach(url)
        }
    }

    private fun attach(path: String) {
        val uri = if (server == null) path else server.base.resolve(path).toString()
        val item = MediaItem.Builder().setUri(uri)
            .setLiveConfiguration(
                MediaItem.LiveConfiguration.Builder()
                    .setMinPlaybackSpeed(1f).setMaxPlaybackSpeed(1f).build(),
            ).build()
        val source = if (server == null) {
            ProgressiveMediaSource.Factory { AssetDataSource(video.context) }.createMediaSource(item)
        } else {
            val http = OkHttpDataSource.Factory(server.client)
            if (direct) ProgressiveMediaSource.Factory(http).createMediaSource(item)
            else HlsMediaSource.Factory(http).createMediaSource(item)
        }
        val exo = ExoPlayer.Builder(video.context).build()
        player = exo
        exo.setVideoSurfaceView(video)
        exo.setAudioAttributes(AudioAttributes.DEFAULT, true)
        exo.setHandleAudioBecomingNoisy(true)
        exo.setPlaybackSpeed(speed)
        exo.volume = volume
        exo.setMediaSource(source, (position - offset).coerceAtLeast(0))
        exo.playWhenReady = playing
        exo.addListener(this)
        exo.prepare()
    }

    private fun loadCaptions() {
        if (server == null) return
        captions?.cancel()
        cues = null
        emit(JSONObject().put("caption", ""))
        val index = subtitle ?: return
        captions = server.request("/subtitle?$path&index=$index") { reply ->
            if (reply.status != 200) return@request
            subtitleWorker.execute {
                val parsed = runCatching {
                    WebvttParser().parseToLegacySubtitle(reply.data, 0, reply.data.size)
                }.getOrNull()
                main.post {
                    if (active && subtitle == index) {
                        cues = parsed
                        report()
                    }
                }
            }
        }
    }

    override fun onVideoSizeChanged(videoSize: VideoSize) {
        if (videoSize.width > 0 && videoSize.height > 0) {
            resize(videoSize.width * videoSize.pixelWidthHeightRatio / videoSize.height)
        }
    }

    override fun onEvents(current: Player, events: Player.Events) {
        if (current !== player || current.playerError != null) return
        if (player?.videoFormat?.drmInitData != null) frost.clear()
        else frost.frame(current.isPlaying, events.contains(Player.EVENT_RENDERED_FIRST_FRAME))
        playing = current.playWhenReady
        if (current.playbackState == Player.STATE_ENDED) {
            position = offset + current.currentPosition
            playing = false
            ended = true
            detach()
        }
        report()
    }

    override fun onPlayerError(error: PlaybackException) {
        val failed = player ?: return
        position = offset + failed.currentPosition
        main.post {
            if (failed !== player) return@post
            if (server != null && direct) direct = false
            else if (passthrough && error.errorCode in 4000..4999) convert = true
            retry(0)
        }
    }

    private fun retry(status: Int) {
        detach()
        if (server != null && status !in setOf(401, 403, 404, 409) && retries++ < 2) {
            main.postDelayed(reload, if (status == 429) 2000L else 500L)
            report()
        } else {
            playing = false
            active = false
            report()
            emit(
                JSONObject().put(
                    "error",
                    when (status) {
                        401, 403 -> "Sign in again to play this video."
                        429 -> "All streams are busy. Try again shortly."
                        else -> "Could not play this video."
                    },
                ),
            )
        }
    }

    private val tick = Runnable { report() }
    private val reload = Runnable { load() }

    private fun report() {
        main.removeCallbacks(tick)
        val current = player
        val buffering = active && !ended && (current == null || current.playbackState != Player.STATE_READY)
        if (current != null) position = offset + current.currentPosition
        val caption = cues?.getCues(position * 1000)?.joinToString("\n") { it.text?.toString().orEmpty() }
        val status = JSONObject().put("position", position / 1000.0).put("playing", playing)
            .put("buffering", buffering).put("ended", ended).put("caption", caption.orEmpty())
        if (current != null && !current.isCurrentMediaItemLive && current.duration > 0) {
            status.put("duration", (current.duration + offset) / 1000.0)
        }
        video.keepScreenOn = playing && active
        emit(status)
        if (current?.isPlaying == true) main.postDelayed(tick, 250)
    }

    private fun emit(status: JSONObject) = event(status.put("id", id).toString())

    private fun detach() {
        frost.clear()
        main.removeCallbacks(tick)
        main.removeCallbacks(reload)
        manifest?.cancel()
        player?.removeListener(this)
        player?.release()
        player = null
        video.keepScreenOn = false
        lease?.let { server?.request("/api/hls/release?$it", "POST") {} }
        lease = null
        offset = 0L
    }

    fun stop() {
        player?.let { position = offset + it.currentPosition }
        playing = false
        close()
        report()
    }

    fun close() {
        active = false
        info?.cancel()
        captions?.cancel()
        detach()
    }
}
