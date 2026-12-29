package nl.g4d.girens

import android.content.Context
import android.graphics.Bitmap
import android.media.MediaCodecInfo
import android.media.MediaCodecInfo.CodecProfileLevel
import android.media.MediaCodecList
import android.media.MediaFormat
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import android.util.Log
import android.hardware.display.DisplayManager
import android.view.Display
import android.view.Surface
import androidx.annotation.OptIn
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.media3.common.C
import androidx.media3.common.Format
import androidx.media3.common.MediaItem
import androidx.media3.common.MimeTypes
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.TrackGroup
import androidx.media3.common.TrackSelectionOverride
import androidx.media3.common.Tracks
import androidx.media3.common.VideoSize
import androidx.media3.common.text.CueGroup
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.DefaultRenderersFactory
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.datasource.DefaultDataSource
import androidx.media3.exoplayer.analytics.AnalyticsListener
import androidx.media3.exoplayer.audio.AudioCapabilities
import androidx.media3.exoplayer.source.LoadEventInfo
import androidx.media3.exoplayer.source.MediaLoadData
import androidx.media3.exoplayer.video.VideoFrameMetadataListener
import androidx.media3.exoplayer.hls.HlsMediaSource
import androidx.media3.exoplayer.hls.playlist.DefaultHlsPlaylistParserFactory
import androidx.media3.exoplayer.hls.playlist.HlsMediaPlaylist
import androidx.media3.exoplayer.hls.playlist.HlsMultivariantPlaylist
import androidx.media3.exoplayer.hls.playlist.HlsPlaylist
import androidx.media3.exoplayer.hls.playlist.HlsPlaylistParserFactory
import androidx.media3.exoplayer.upstream.ParsingLoadable
import nl.g4d.girens.core.Android
import nl.g4d.girens.core.Bridge
import nl.g4d.girens.core.PagePlayer
import nl.g4d.girens.core.PlayerTold
import nl.g4d.girens.core.PlayerValue
import nl.g4d.girens.ui.isTelevision
import java.io.File
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.URL
import kotlin.concurrent.thread
import kotlin.math.abs

/**
 * The player of Android (Media3), which the core speaks to in the words of
 * mpv when the user chose it instead of mpv (see `PagePlayer` in the
 * bindings, and `ios/Sources/Girens/PlayerEngine.swift` for the same on
 * iOS). It hands the video of the decoder of the device straight to the
 * screen, which is what a television needs for 4K and HDR; it plays what
 * the device can decode or hand on, and the core has mpv play the rest.
 *
 * The core calls from its own thread and wants its answer at once, so what
 * it may ask for is kept beside the player, and the player itself is only
 * touched on the main thread.
 */
@OptIn(UnstableApi::class)
object ExoPage : PagePlayer {
    private const val TAG = "girens"

    /** What is over the video, drawn by the interface. */
    class Line(val text: String?, val picture: Picture?)

    /** A subtitle that is a picture, placed in fractions of the video. */
    class Picture(val bitmap: Bitmap, val left: Float, val top: Float, val width: Float, val height: Float)

    /** The subtitles for now. */
    var lines: List<Line> by mutableStateOf(emptyList())
        private set

    /** Whether this player is the one that plays, and draws the video. */
    var active by mutableStateOf(false)
        private set

    /** Width by height of the video, once that is known. */
    var aspect: Float? by mutableStateOf(null)
        private set

    /** Whether the video fills the screen, losing what does not fit. */
    var fills by mutableStateOf(false)
        private set

    private class Track(
        val type: String,
        val id: Long,
        val title: String?,
        val language: String?,
        val index: Long?,
        val group: TrackGroup? = null,
        val inGroup: Int = 0,
    )

    /** What the core may ask for. */
    private class Known {
        var loaded = false
        var paused = true
        var time = 0.0
        var duration: Double? = null
        var speed = 1.0
        var volume = 100.0
        var muted = false
        var aspect: Double? = null
        var tracks: List<Track> = emptyList()
    }

    private class Cue(val from: Double, val to: Double, val text: String)

    private val known = Known()
    private val main = Handler(Looper.getMainLooper())

    // The rest is for the main thread.
    private lateinit var context: Context
    private var bridge: Bridge? = null
    private var player: ExoPlayer? = null
    private var surface: Surface? = null
    private var size: Pair<Int, Int>? = null

    /** Counts what was loaded, so that what comes late for the last one is dropped. */
    @Volatile private var generation = 0
    private var loaded = false
    private var ready = false
    private var seeking = false
    private var subtitleDelay = 0.0

    /** Where what is loaded next starts, in seconds; told before it is loaded. */
    private var startAt = 0.0

    /** The pictures a second the screen was asked for, or zero. */
    private var rate = 0f

    /** Width and height of the video that plays, once that is known. */
    private var pixels: Pair<Int, Int>? = null

    /** Subtitles that were added beside the stream. */
    private class Added(val id: Long, val title: String?, val cues: List<Cue>)

    private var added: List<Added> = emptyList()
    private var selectedAdded: Long? = null
    private var embedded: List<Line> = emptyList()

    /** Has the core hear what the player does. Once, when the core started. */
    fun start(context: Context, bridge: Bridge) {
        this.context = context.applicationContext
        this.bridge = bridge
        bridge.setPagePlayer(this)
    }

    // What the core asks

    override fun set(name: String, value: PlayerValue) {
        synchronized(known) {
            when {
                name == "pause" && value is PlayerValue.Flag -> known.paused = value.value
                name == "speed" -> number(value)?.let { known.speed = it }
                name == "volume" -> number(value)?.let { known.volume = it }
                name == "mute" && value is PlayerValue.Flag -> known.muted = value.value
                name == "playback-time" || name == "time-pos" ->
                    if (known.loaded) number(value)?.let { known.time = it }
            }
        }
        main.post { apply(name, value) }
    }

    override fun get(name: String): PlayerValue? {
        if (name == "played-sound") {
            return PlayerValue.Text(playedSound().also { Log.i(TAG, "The device plays the sound of: $it") })
        }
        when (name) {
            "played-video" ->
                return PlayerValue.Text(playedVideo().also { Log.i(TAG, "The device plays the video of: $it") })
            "played-containers" -> return PlayerValue.Text("mp4,mkv,webm,ts")
            // On a phone mpv plays what this does not; on a television it is
            // too slow for a large picture.
            "converts-rather" -> return PlayerValue.Flag(context.isTelevision())
        }
        synchronized(known) {
            when (name) {
                "pause" -> return PlayerValue.Flag(known.paused)
                "time-pos", "playback-time" ->
                    return if (known.loaded) PlayerValue.Double(known.time) else null
                "duration" -> return known.duration?.let { PlayerValue.Double(it) }
                "speed" -> return PlayerValue.Double(known.speed)
                "volume" -> return PlayerValue.Double(known.volume)
                "mute" -> return PlayerValue.Flag(known.muted)
                "video-params/aspect" -> return known.aspect?.let { PlayerValue.Double(it) }
                "track-list/count" -> return PlayerValue.Int(known.tracks.size.toLong())
            }
            // `track-list/<index>/<what>`
            val parts = name.split("/")
            if (parts.size != 3 || parts[0] != "track-list") return null
            val track = parts[1].toIntOrNull()?.let { known.tracks.getOrNull(it) } ?: return null
            return when (parts[2]) {
                "type" -> PlayerValue.Text(track.type)
                "id" -> PlayerValue.Int(track.id)
                "title" -> track.title?.let { PlayerValue.Text(it) }
                "lang" -> track.language?.let { PlayerValue.Text(it) }
                "ff-index" -> track.index?.let { PlayerValue.Int(it) }
                else -> null
            }
        }
    }

    override fun command(name: String, args: List<String>): String? {
        when (name) {
            "loadfile" -> {
                val address = args.firstOrNull() ?: return "no address to load"
                synchronized(known) {
                    known.loaded = true
                    known.paused = true
                    known.time = 0.0
                    known.duration = null
                    known.aspect = null
                    known.tracks = emptyList()
                }
                main.post { load(address) }
            }
            "stop" -> {
                synchronized(known) { known.loaded = false }
                main.post { stop() }
            }
            "sub-add" -> {
                val address = args.firstOrNull() ?: return "no subtitles to add"
                val select = args.getOrNull(1) == "select"
                val title = args.getOrNull(2)
                main.post { addSubtitles(address, select, title) }
            }
            "seek" -> {
                // So many seconds from where it is: on, or back when negative.
                val seconds = args.firstOrNull()?.toDoubleOrNull() ?: return "no time to seek by"
                main.post {
                    val player = player ?: return@post
                    if (!loaded) return@post
                    var to = (player.currentPosition / 1000.0 + seconds).coerceAtLeast(0.0)
                    val length = player.duration
                    if (length != C.TIME_UNSET) to = to.coerceAtMost((length / 1000.0 - 1).coerceAtLeast(0.0))
                    seek(to)
                }
            }
        }
        return null
    }

    private fun number(value: PlayerValue): Double? = when (value) {
        is PlayerValue.Double -> value.value
        is PlayerValue.Int -> value.value.toDouble()
        else -> null
    }

    /**
     * The formats of sound this device plays, as the servers name them:
     * what it has a decoder for, and what the output it is connected to
     * takes as it is. Other sound the server converts, or mpv plays.
     */
    private fun playedSound(): String {
        val decoded = decoders
        val output = try {
            AudioCapabilities.getCapabilities(context, androidx.media3.common.AudioAttributes.DEFAULT, null)
        } catch (err: RuntimeException) {
            AudioCapabilities.DEFAULT_AUDIO_CAPABILITIES
        }
        return SOUND.filter { (_, format) ->
            format.mime in decoded || format.encodings.any { output.supportsEncoding(it) }
        }.keys.joinToString(",")
    }

    /**
     * The formats of video this device has a decoder for, as the servers name
     * them, each with the most bits a colour and the largest picture, and the
     * kinds of HDR its screen shows (see `Plays::told` in the core).
     */
    private fun playedVideo(): String = formats + if (showsDolby()) ",dovi" else ""

    private class Video(val mime: String, val deep: Set<Int>)

    private val VIDEO = mapOf(
        "h264" to Video(MimeTypes.VIDEO_H264, setOf(CodecProfileLevel.AVCProfileHigh10)),
        "hevc" to Video(
            MimeTypes.VIDEO_H265,
            setOf(
                CodecProfileLevel.HEVCProfileMain10,
                CodecProfileLevel.HEVCProfileMain10HDR10,
                CodecProfileLevel.HEVCProfileMain10HDR10Plus,
            ),
        ),
        "vp9" to Video(
            MimeTypes.VIDEO_VP9,
            setOf(CodecProfileLevel.VP9Profile2, CodecProfileLevel.VP9Profile2HDR, CodecProfileLevel.VP9Profile2HDR10Plus),
        ),
        "av1" to Video(
            MimeTypes.VIDEO_AV1,
            setOf(
                CodecProfileLevel.AV1ProfileMain10,
                CodecProfileLevel.AV1ProfileMain10HDR10,
                CodecProfileLevel.AV1ProfileMain10HDR10Plus,
            ),
        ),
        "vp8" to Video(MimeTypes.VIDEO_VP8, emptySet()),
        "mpeg2video" to Video(MimeTypes.VIDEO_MPEG2, emptySet()),
    )

    /** The sizes a decoder is asked for, from the largest. */
    private val SIZES = listOf(
        7680 to 4320, 4096 to 2304, 4096 to 2160, 3840 to 2160, 2560 to 1440, 1920 to 1080, 1280 to 720, 720 to 576,
    )

    private fun inHardware(codec: MediaCodecInfo): Boolean =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            codec.isHardwareAccelerated
        } else {
            !codec.name.startsWith("OMX.google.") && !codec.name.startsWith("c2.android.")
        }

    private val formats: String by lazy {
        val all = MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos.filter { !it.isEncoder }
        VIDEO.mapNotNull { (name, format) ->
            val able = all.filter { one -> one.supportedTypes.any { it.equals(format.mime, ignoreCase = true) } }
            // One in software keeps up with a picture of 1080 lines, not with four times that.
            val hardware = able.filter(::inHardware)
            val asked = hardware.ifEmpty { able }.map { it.getCapabilitiesForType(format.mime) }
            if (asked.isEmpty()) return@mapNotNull null
            val deep = asked.any { one -> one.profileLevels.any { it.profile in format.deep } }
            // Asked by the sizes video comes in: the widest a decoder takes may
            // leave less height than a common picture has.
            val sizes = asked.mapNotNull { it.videoCapabilities }
            val (width, height) = SIZES
                .filter { (width, _) -> hardware.isNotEmpty() || width <= 1920 }
                .firstOrNull { (width, height) -> sizes.any { it.isSizeSupported(width, height) } }
                ?: SIZES.last()
            "$name:${if (deep) 10 else 8}:${width}x$height"
        }.joinToString(",")
    }

    private class Sound(val mime: String, vararg val encodings: Int)

    private val SOUND = mapOf(
        "aac" to Sound(MimeTypes.AUDIO_AAC),
        "mp3" to Sound(MimeTypes.AUDIO_MPEG),
        "mp2" to Sound(MimeTypes.AUDIO_MPEG_L2),
        "flac" to Sound(MimeTypes.AUDIO_FLAC),
        "opus" to Sound(MimeTypes.AUDIO_OPUS),
        "vorbis" to Sound(MimeTypes.AUDIO_VORBIS),
        "alac" to Sound(MimeTypes.AUDIO_ALAC),
        "ac3" to Sound(MimeTypes.AUDIO_AC3, C.ENCODING_AC3),
        "eac3" to Sound(MimeTypes.AUDIO_E_AC3, C.ENCODING_E_AC3, C.ENCODING_E_AC3_JOC),
        "dts" to Sound(MimeTypes.AUDIO_DTS, C.ENCODING_DTS),
        "truehd" to Sound(MimeTypes.AUDIO_TRUEHD, C.ENCODING_DOLBY_TRUEHD),
        "pcm" to Sound(MimeTypes.AUDIO_RAW, C.ENCODING_PCM_16BIT),
        "pcm_s16le" to Sound(MimeTypes.AUDIO_RAW, C.ENCODING_PCM_16BIT),
        "pcm_s24le" to Sound(MimeTypes.AUDIO_RAW, C.ENCODING_PCM_16BIT),
    )

    /** What the device has a decoder for. */
    private val decoders: Set<String> by lazy {
        MediaCodecList(MediaCodecList.REGULAR_CODECS).codecInfos
            .filter { !it.isEncoder }
            .flatMap { it.supportedTypes.asList() }
            .map { it.lowercase() }
            .toSet()
    }

    // On the main thread

    private fun tell(told: PlayerTold) {
        bridge?.playerTold(told)
    }

    private fun player(): ExoPlayer {
        player?.let { return it }
        val renderers = DefaultRenderersFactory(context).setEnableDecoderFallback(true)
        val made = ExoPlayer.Builder(context, renderers).build()
        // The subtitles are chosen by the core, never by the player itself.
        made.trackSelectionParameters = made.trackSelectionParameters.buildUpon()
            .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
            .build()
        made.addListener(Listener)
        made.addAnalyticsListener(Loads)
        // The player asks for the rate of the video only where the screen follows without a
        // blink; whether it may blink is for who watches to say, so it is asked for here.
        made.videoChangeFrameRateStrategy = C.VIDEO_CHANGE_FRAME_RATE_STRATEGY_OFF
        made.setVideoFrameMetadataListener(Frames)
        player = made
        return made
    }

    private fun apply(name: String, value: PlayerValue) {
        when {
            name == "active" && value is PlayerValue.Flag -> {
                active = value.value
                route()
                if (!active) ScreenMode.restore()
            }
            name == "pause" && value is PlayerValue.Flag -> player?.playWhenReady = !value.value
            name == "playback-time" || name == "time-pos" -> number(value)?.let { if (loaded) seek(it) }
            name == "speed" -> number(value)?.let { player?.setPlaybackSpeed(it.toFloat()) }
            name == "volume" || name == "mute" -> volume()
            name == "loop-file" && value is PlayerValue.Text ->
                player?.repeatMode = if (value.value == "inf") Player.REPEAT_MODE_ONE else Player.REPEAT_MODE_OFF
            name == "sub-delay" -> number(value)?.let { subtitleDelay = it }
            // Seconds, or `none` for the beginning.
            name == "start" && value is PlayerValue.Text ->
                startAt = value.value.toDoubleOrNull()?.coerceAtLeast(0.0) ?: 0.0
            name == "panscan" -> number(value)?.let { fills = it > 0.5 }
            name == "aid" -> number(value)?.let { select("audio", it.toLong()) }
            name == "sid" -> {
                val id = number(value)?.toLong()
                if (id == null) noSubtitles() else if (id >= ADDED) selectAdded(id) else select("sub", id)
            }
        }
    }

    private fun volume() {
        val (volume, muted) = synchronized(known) { known.volume to known.muted }
        player?.volume = if (muted) 0f else (volume / 100).coerceIn(0.0, 1.0).toFloat()
    }

    private fun seek(seconds: Double) {
        val player = player ?: return
        seeking = true
        player.seekTo((seconds * 1000).toLong())
    }

    /** Whether the screen this plays on shows Dolby Vision. */
    private fun showsDolby(): Boolean = try {
        val screen = context.getSystemService(DisplayManager::class.java)?.getDisplay(Display.DEFAULT_DISPLAY)
        @Suppress("DEPRECATION")
        screen?.hdrCapabilities?.supportedHdrTypes?.contains(Display.HdrCapabilities.HDR_TYPE_DOLBY_VISION) == true
    } catch (err: RuntimeException) {
        false
    }

    /** Gives what the video is drawn on to this player, or to mpv. */
    private fun route() {
        if (active) {
            Android.setSurface(null)
            player?.setVideoSurface(surface)
        } else {
            player?.clearVideoSurface()
            Android.setSurface(surface)
            size?.let { (width, height) -> Android.setSurfaceSize(width, height) }
        }
    }

    /** The surface the video is drawn on, or `null` before it is destroyed. */
    fun setSurface(surface: Surface?) {
        this.surface = surface
        if (surface == null) size = null
        if (active) player?.setVideoSurface(surface) else Android.setSurface(surface)
        if (active && rate > 0f) screen(rate)
    }

    /**
     * Asks the screen to show `rate` pictures a second, or what it likes with
     * zero. Android follows as far as the settings of the device let it: a
     * television that has to blink to change does so only when told it may.
     */
    private fun screen(rate: Float) {
        val surface = surface?.takeIf { it.isValid } ?: return
        try {
            val fixed = if (rate > 0f) Surface.FRAME_RATE_COMPATIBILITY_FIXED_SOURCE else Surface.FRAME_RATE_COMPATIBILITY_DEFAULT
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                surface.setFrameRate(rate, fixed, Surface.CHANGE_FRAME_RATE_ALWAYS)
            } else if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                surface.setFrameRate(rate, fixed)
            }
        } catch (err: RuntimeException) {
            Log.w(TAG, "The screen does not take a rate: $err")
        }
    }

    /** The video shows `found` pictures a second: have the screen follow. */
    private fun paced(found: Float, of: Int) {
        if (of != generation || !loaded || !active) return
        rate = found
        Log.i(TAG, "The video shows $found pictures a second")
        screen(found)
        sized()
    }

    /** Has the screen take the size of the video, for who asked for that. */
    private fun sized() {
        main.removeCallbacks(unpaced)
        val (width, height) = pixels ?: return
        if (loaded && active) ScreenMode.follow(width, height, rate)
    }

    /** The rate of the video did not come: the screen takes its size without. */
    private val unpaced = Runnable { sized() }

    /**
     * Finds how many pictures a second the video shows: what the file says, or
     * else what lies between the first pictures, which a stream in MPEG-TS has
     * to go by.
     */
    private object Frames : VideoFrameMetadataListener {
        private val times = ArrayList<Long>()
        private var of = -1

        override fun onVideoFrameAboutToBeRendered(
            presentationTimeUs: Long,
            releaseTimeNs: Long,
            format: Format,
            mediaFormat: MediaFormat?,
        ) {
            val now = generation
            if (of != now) {
                of = now
                times.clear()
                found = false
            }
            if (found) return
            if (format.frameRate > 0f) {
                found = true
                main.post { paced(format.frameRate, now) }
                return
            }
            times.add(presentationTimeUs)
            if (times.size < COUNTED) return
            found = true
            val between = times.sorted().zipWithNext { a, b -> b - a }.filter { it > 0 }
            if (between.isEmpty()) return
            // Over all of them, counting the pictures that were left out: a
            // file may give its times in whole milliseconds, which is too
            // coarse between two pictures.
            val usual = between.sorted()[between.size / 2]
            val pictures = between.sumOf { ((it + usual / 2) / usual).coerceAtLeast(1) }
            val measured = 1_000_000f * pictures / between.sum()
            val rate = USUAL.minByOrNull { abs(it - measured) }?.takeIf { abs(it - measured) < 0.5f } ?: measured
            main.post { paced(rate, now) }
        }

        @Volatile private var found = false
        private const val COUNTED = 24
        private val USUAL = floatArrayOf(23.976f, 24f, 25f, 29.97f, 30f, 48f, 50f, 59.94f, 60f)
    }

    fun setSurfaceSize(width: Int, height: Int) {
        size = width to height
        if (!active) Android.setSurfaceSize(width, height)
    }

    private fun release() {
        added = emptyList()
        selectedAdded = null
        embedded = emptyList()
        lines = emptyList()
        aspect = null
        ready = false
        seeking = false
        if (rate > 0f) {
            rate = 0f
            screen(0f)
        }
        pixels = null
        main.removeCallbacks(unpaced)
        ScreenMode.restore()
        main.removeCallbacks(ticking)
        player?.let {
            it.stop()
            it.clearMediaItems()
            it.trackSelectionParameters = it.trackSelectionParameters.buildUpon()
                .clearOverrides()
                .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
                .build()
        }
    }

    /**
     * The address of a stream of Ister with the file as it is, asking for the video in fragmented
     * MP4 on a screen that shows Dolby Vision. MP4 has a place for what Dolby Vision tells, where
     * MPEG-TS leaves it to the player to find it between the pictures. A server that does not
     * know the question, or a file it cannot give that way, answers with MPEG-TS as before.
     */
    private fun inMp4(address: String, dolbyScreen: Boolean): String {
        val asked = address.substringAfter('?', "").split('&')
        return if (dolbyScreen && address.substringBefore('?').endsWith("/master.m3u8") &&
            "/hls/" in address && "direct=true" in asked && asked.none { it.startsWith("fmp4=") }
        ) "$address&fmp4=true" else address
    }

    private fun load(address: String) {
        generation++
        if (loaded) {
            release()
            tell(PlayerTold.EndFile)
        }
        loaded = true
        val player = player()
        if (active) player.setVideoSurface(surface)
        val dolbyScreen = showsDolby()
        val address = inMp4(address, dolbyScreen)
        val uri = if (address.startsWith("/")) Uri.fromFile(File(address)) else Uri.parse(address)
        // Without what follows the question mark: the token is in it.
        Log.i(TAG, "The player of Android loads ${address.substringBefore('?')}?${
            address.substringAfter('?', "").split('&').filter { !it.startsWith("token=") && !it.startsWith("api_key=") && !it.startsWith("X-Plex-Token=") }.joinToString("&")
        }")
        // Started where it is to play: the beginning is then not fetched first.
        val from = if (startAt > 0) (startAt * 1000).toLong() else C.TIME_UNSET
        if (address.substringBefore('?').endsWith(".m3u8")) {
            Streams.dolby = null
            Streams.dolbyScreen = dolbyScreen
            player.setMediaSource(
                HlsMediaSource.Factory(DefaultDataSource.Factory(context))
                    .setPlaylistParserFactory(Playlists)
                    .setExtractorFactory(Streams)
                    .setAllowChunklessPreparation(false)
                    .createMediaSource(MediaItem.fromUri(uri)),
                from,
            )
        } else {
            player.setMediaItem(MediaItem.fromUri(uri), from)
        }
        val (speed, paused) = synchronized(known) { known.speed to known.paused }
        player.setPlaybackSpeed(speed.toFloat())
        volume()
        player.playWhenReady = !paused
        player.prepare()
        main.postDelayed(ticking, TICK)
    }

    private fun stop() {
        if (!loaded) return
        generation++
        loaded = false
        release()
        tell(PlayerTold.EndFile)
    }

    private fun failed(reason: String) {
        if (!loaded) return
        Log.w(TAG, "The player of Android failed: $reason")
        generation++
        loaded = false
        synchronized(known) { known.loaded = false }
        release()
        tell(PlayerTold.Failed(reason))
    }

    private val ticking = object : Runnable {
        override fun run() {
            val player = player ?: return
            if (!loaded) return
            if (ready) {
                val time = player.currentPosition / 1000.0
                synchronized(known) { known.time = time }
                tell(PlayerTold.Property("time-pos", PlayerValue.Double(time)))
                show(time)
            }
            main.postDelayed(this, TICK)
        }
    }

    /** Tells the log how fast what it plays arrives, which is where to look when it halts. */
    private object Loads : AnalyticsListener {
        override fun onLoadCompleted(time: AnalyticsListener.EventTime, load: LoadEventInfo, data: MediaLoadData) {
            if (data.dataType != C.DATA_TYPE_MEDIA) return
            val kind = when (data.trackType) {
                C.TRACK_TYPE_VIDEO -> "video"
                C.TRACK_TYPE_AUDIO -> "audio"
                else -> "both"
            }
            Log.d(
                TAG,
                "Loaded $kind ${data.mediaStartTimeMs / 1000}-${data.mediaEndTimeMs / 1000} s: " +
                    "${load.bytesLoaded / 1024} kB in ${load.loadDurationMs} ms, " +
                    "${time.totalBufferedDurationMs} ms ahead",
            )
        }
    }

    private object Listener : Player.Listener {
        override fun onPlaybackStateChanged(state: Int) {
            if (!loaded) return
            if (state == Player.STATE_BUFFERING && ready && !seeking) {
                Log.i(TAG, "The player of Android waits for more at ${(player?.currentPosition ?: 0) / 1000} s")
            }
            when (state) {
                Player.STATE_READY -> {
                    val player = player ?: return
                    val length = player.duration
                    synchronized(known) {
                        known.duration = if (length == C.TIME_UNSET) null else length / 1000.0
                        // The core asks where it started, before the first tick.
                        if (!ready) known.time = player.currentPosition / 1000.0
                    }
                    if (!ready || seeking) {
                        ready = true
                        seeking = false
                        tell(PlayerTold.PlaybackRestart)
                    }
                }
                Player.STATE_ENDED ->
                    tell(PlayerTold.Property("eof-reached", PlayerValue.Flag(true)))
                else -> {}
            }
        }

        override fun onPositionDiscontinuity(
            old: Player.PositionInfo,
            new: Player.PositionInfo,
            reason: Int,
        ) {
            // A jump within what was loaded already leaves the player ready.
            if (reason == Player.DISCONTINUITY_REASON_SEEK && seeking &&
                player?.playbackState == Player.STATE_READY
            ) {
                seeking = false
                tell(PlayerTold.PlaybackRestart)
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (!loaded) return
            // Also when the core asked for it: it waits to hear that it happened.
            synchronized(known) { known.paused = !playWhenReady }
            tell(PlayerTold.Property("pause", PlayerValue.Flag(!playWhenReady)))
        }

        override fun onPlayerError(error: PlaybackException) {
            failed("${error.errorCodeName}: ${error.cause?.message ?: error.message.orEmpty()}")
        }

        override fun onTracksChanged(tracks: Tracks) {
            if (!loaded) return
            tracksChanged(tracks)
            // The player plays on with what is left when the device cannot decode the video or
            // the sound: a black screen, or silence. That is for mpv to play.
            for (type in intArrayOf(C.TRACK_TYPE_VIDEO, C.TRACK_TYPE_AUDIO)) {
                if (!tracks.containsType(type) || tracks.isTypeSupported(type, true)) continue
                val formats = tracks.groups.filter { it.type == type }
                    .flatMap { group -> (0 until group.length).map { group.getTrackFormat(it).sampleMimeType } }
                    .filterNotNull().distinct().joinToString()
                failed("the device does not play $formats")
                return
            }
        }

        override fun onVideoSizeChanged(size: VideoSize) {
            if (size.width == 0 || size.height == 0) return
            val ratio = size.width * size.pixelWidthHeightRatio / size.height
            aspect = ratio
            synchronized(known) { known.aspect = ratio.toDouble() }
            // One change of the screen for size and rate: the rate comes with
            // the first pictures, or a moment later when it has to be counted.
            pixels = size.width to size.height
            if (rate > 0f) sized() else {
                main.removeCallbacks(unpaced)
                main.postDelayed(unpaced, 2500)
            }
        }

        override fun onCues(cues: CueGroup) {
            embedded = cues.cues.mapNotNull { cue ->
                val bitmap = cue.bitmap
                when {
                    bitmap != null && cue.size > 0 -> {
                        val height = if (cue.bitmapHeight > 0) {
                            cue.bitmapHeight
                        } else {
                            cue.size * bitmap.height / bitmap.width
                        }
                        Line(null, Picture(bitmap, cue.position, cue.line, cue.size, height))
                    }
                    cue.text != null -> Line(cue.text.toString(), null)
                    else -> null
                }
            }
            if (selectedAdded == null) lines = embedded
        }
    }

    /** Tells the core which tracks there are now. */
    private fun tracksChanged(found: Tracks? = player?.currentTracks) {
        val tracks = mutableListOf<Track>()
        var audio = 0L
        var text = 0L
        for (group in found?.groups.orEmpty()) {
            val type = when (group.type) {
                C.TRACK_TYPE_AUDIO -> "audio"
                C.TRACK_TYPE_TEXT -> "sub"
                else -> continue
            }
            for (at in 0 until group.length) {
                val format = group.getTrackFormat(at)
                val id = if (type == "audio") ++audio else ++text
                tracks += Track(
                    type,
                    id,
                    format.label,
                    format.language,
                    // A file numbers its tracks from one, FFmpeg from nought.
                    format.id?.toLongOrNull()?.minus(1),
                    group.mediaTrackGroup,
                    at,
                )
            }
        }
        Log.i(TAG, "Of the stream: " + found?.groups.orEmpty().joinToString { group ->
            (0 until group.length).joinToString("/", "[", "]") {
                val format = group.getTrackFormat(it)
                "${format.id} ${format.sampleMimeType ?: format.containerMimeType} ${format.codecs ?: ""} ${format.language ?: ""} ${format.label ?: ""}${if (group.isTrackSelected(it)) " *" else ""}"
            }
        })
        for (subtitles in added) tracks += Track("sub", subtitles.id, subtitles.title, null, null)
        synchronized(known) { known.tracks = tracks }
        Log.i(TAG, "Tracks: " + tracks.joinToString { "${it.type} ${it.id} ${it.language ?: "-"} ${it.title ?: "-"}" })
        tell(PlayerTold.Property("track-list/count", PlayerValue.Int(tracks.size.toLong())))
    }

    private fun select(type: String, id: Long) {
        val player = player ?: return
        val track = synchronized(known) { known.tracks }.firstOrNull { it.type == type && it.id == id }
        val group = track?.group ?: return
        Log.i(TAG, "Chosen: $type $id (${track.language ?: "-"})")
        val kind = if (type == "audio") C.TRACK_TYPE_AUDIO else C.TRACK_TYPE_TEXT
        if (type == "sub") {
            selectedAdded = null
            lines = embedded
        }
        player.trackSelectionParameters = player.trackSelectionParameters.buildUpon()
            .setTrackTypeDisabled(kind, false)
            .setOverrideForType(TrackSelectionOverride(group, track.inGroup))
            .build()
    }

    private fun selectAdded(id: Long) {
        selectedAdded = id
        lines = emptyList()
        player?.let {
            it.trackSelectionParameters = it.trackSelectionParameters.buildUpon()
                .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
                .build()
        }
    }

    private fun noSubtitles() {
        selectedAdded = null
        embedded = emptyList()
        lines = emptyList()
        player?.let {
            it.trackSelectionParameters = it.trackSelectionParameters.buildUpon()
                .setTrackTypeDisabled(C.TRACK_TYPE_TEXT, true)
                .build()
        }
    }

    /** Shows the line of the added subtitles that belongs to `time`. */
    private fun show(time: Double) {
        val selected = selectedAdded ?: return
        val subtitles = added.firstOrNull { it.id == selected } ?: return
        val at = time - subtitleDelay
        val text = subtitles.cues.firstOrNull { it.from <= at && at < it.to }?.text
        if (lines.firstOrNull()?.text != text) {
            lines = if (text == null) emptyList() else listOf(Line(text, null))
        }
    }

    // Subtitles beside the stream

    private fun addSubtitles(address: String, select: Boolean, title: String?) {
        val of = generation
        thread(name = "girens-subtitles") {
            val text = try {
                if (address.startsWith("/")) {
                    File(address).readText()
                } else {
                    val connection = URL(address).openConnection() as HttpURLConnection
                    connection.connectTimeout = 15_000
                    connection.readTimeout = 30_000
                    try {
                        connection.inputStream.bufferedReader().use { it.readText() }
                    } finally {
                        connection.disconnect()
                    }
                }
            } catch (err: Exception) {
                Log.w(TAG, "Could not load subtitles: $err")
                return@thread
            }
            val cues = cues(text)
            main.post {
                if (of != generation || !loaded) return@post
                val id = ADDED + added.size
                added = added + Added(id, title, cues)
                if (select) selectAdded(id)
                tracksChanged()
            }
        }
    }

    /** `00:01:02.500` or `01:02,500` as seconds. */
    private fun seconds(stamp: String): Double =
        stamp.replace(',', '.').split(":").fold(0.0) { sum, part -> sum * 60 + (part.toDoubleOrNull() ?: 0.0) }

    private val STYLING = Regex("<[^>]*>|\\{[^}]*\\}")

    /** The lines of subtitles in SubRip or WebVTT, with when they show. */
    private fun cues(text: String): List<Cue> {
        val cues = mutableListOf<Cue>()
        var from = 0.0
        var to = 0.0
        var open: StringBuilder? = null
        fun close() {
            val line = open?.toString()?.trim().orEmpty()
            if (line.isNotEmpty()) cues += Cue(from, to, line)
            open = null
        }
        for (line in text.replace("\r", "").split("\n")) {
            val arrow = line.indexOf("-->")
            when {
                arrow >= 0 -> {
                    close()
                    from = seconds(line.substring(0, arrow).trim())
                    // What follows the end is where WebVTT places the line.
                    to = seconds(line.substring(arrow + 3).trim().substringBefore(' '))
                    open = StringBuilder()
                }
                line.isEmpty() -> close()
                else -> open?.let {
                    // Without what styles the line: `<i>`, `{\an8}`.
                    if (it.isNotEmpty()) it.append('\n')
                    it.append(line.replace(STYLING, ""))
                }
            }
        }
        close()
        return cues.sortedBy { it.from }
    }

    /** Milliseconds between two times the core hears where playback is. */
    private const val TICK = 250L

    /** Where the ids of subtitles beside the stream start. */
    private const val ADDED = 1000L
}

/**
 * Reads a playlist without the codecs it names. A server that hands a file on
 * as it is may name other codecs than the file has (Ister names H.264 and AAC
 * for all of them), and the player would hold the stream to them and fail: now
 * it looks at the stream itself.
 */
@OptIn(UnstableApi::class)
private object Playlists : HlsPlaylistParserFactory {
    private val usual = DefaultHlsPlaylistParserFactory()
    private val codecs = Regex(""",?(?<![-A-Z])CODECS="[^"]*"""")

    override fun createPlaylistParser(): ParsingLoadable.Parser<HlsPlaylist> = without(usual.createPlaylistParser())

    override fun createPlaylistParser(
        multivariantPlaylist: HlsMultivariantPlaylist,
        previousMediaPlaylist: HlsMediaPlaylist?,
    ): ParsingLoadable.Parser<HlsPlaylist> =
        without(usual.createPlaylistParser(multivariantPlaylist, previousMediaPlaylist))

    private fun without(parser: ParsingLoadable.Parser<HlsPlaylist>) =
        ParsingLoadable.Parser<HlsPlaylist> { uri: Uri, input: InputStream ->
            val text = input.readBytes().toString(Charsets.UTF_8).replace(codecs, "")
            parser.parse(uri, text.byteInputStream())
        }
}
