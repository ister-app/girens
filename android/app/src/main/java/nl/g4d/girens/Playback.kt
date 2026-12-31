package nl.g4d.girens

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.BitmapFactory
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.media.MediaDescription
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.Bundle
import android.os.SystemClock
import android.util.Log
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Event
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.PlayerEvent
import kotlin.math.abs

/**
 * What plays, as Android knows it: a media session, which the lock screen,
 * a headset and a watch show and control, and a notification that keeps the
 * app playing when it is not on screen.
 */
object Playback {
    private val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    private lateinit var context: Context
    private lateinit var session: MediaSession
    private lateinit var audio: AudioManager

    private var item: Item? = null
    private var paused = false
    /** Between asking for an item and its first sound. */
    private var loading = false
    private var positionMs = 0L
    private var hasNext = false
    private var queueIndex = -1L
    /** The position the session was last told, and when. */
    private var told = 0L
    private var toldAt = 0L
    private var shown = false
    /** Paused because another app took the sound for a moment. */
    private var interrupted = false

    private val focus by lazy {
        AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(
                AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_MEDIA)
                    .setContentType(AudioAttributes.CONTENT_TYPE_MUSIC)
                    .build()
            )
            .setOnAudioFocusChangeListener { change ->
                when (change) {
                    AudioManager.AUDIOFOCUS_LOSS -> act { Core.bridge.pause() }
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT,
                    AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> if (item != null && !paused) {
                        interrupted = true
                        act { Core.bridge.pause() }
                    }
                    AudioManager.AUDIOFOCUS_GAIN -> if (interrupted) {
                        interrupted = false
                        act { Core.bridge.resume() }
                    }
                }
            }
            .build()
    }

    /** The headphones were pulled out: not on through the speaker. */
    private val noisy = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            act { Core.bridge.pause() }
        }
    }

    private fun act(work: suspend () -> Unit) {
        scope.launch {
            try {
                work()
            } catch (err: BridgeException) {
                Log.w("girens", "${err.javaClass.simpleName}: ${err.message}")
            }
        }
    }

    fun start(application: Context) {
        context = application
        audio = application.getSystemService(AudioManager::class.java)
        session = MediaSession(application, "Girens").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() = act { Core.bridge.resume() }
                override fun onPause() = act { Core.bridge.pause() }
                override fun onSkipToNext() = act { Core.bridge.next() }
                override fun onSkipToPrevious() = act { Core.bridge.previous() }
                override fun onSeekTo(position: Long) = act { Core.bridge.seekTo(position.toULong()) }
                override fun onStop() = act { Core.bridge.stop() }
                override fun onPlayFromMediaId(mediaId: String, extras: Bundle?) = act { Shelf.play(mediaId) }
                override fun onPlayFromSearch(query: String?, extras: Bundle?) = act { Shelf.playSearched(query) }
                override fun onSkipToQueueItem(id: Long) = act { Core.bridge.playIndex(id.toUInt()) }
            })
            setSessionActivity(openApp())
            // Before anything plays a car asks what the session can do.
            setPlaybackState(PlaybackState.Builder().setActions(ALWAYS).setState(PlaybackState.STATE_NONE, 0, 0f).build())
        }
        application.getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(CHANNEL, application.getString(R.string.channel_playing), NotificationManager.IMPORTANCE_LOW)
        )
        scope.launch {
            Core.events.collect { event -> if (event is Event.Player) hear(event.event) }
        }
    }

    /** What a browser of media controls the session by. */
    val token: MediaSession.Token get() = session.sessionToken

    /** Tells whoever browses that there is nothing to play before the user signed in. */
    fun needsSignIn() {
        if (item != null) return
        session.setPlaybackState(
            PlaybackState.Builder()
                .setActions(ALWAYS)
                .setState(PlaybackState.STATE_ERROR, 0, 0f)
                .setErrorMessage(context.getString(R.string.sign_in_on_phone))
                .build()
        )
    }

    private fun openApp(): PendingIntent = PendingIntent.getActivity(
        context, 0, Intent(context, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
    )

    private suspend fun hear(event: PlayerEvent) {
        when (event) {
            is PlayerEvent.Loading -> {
                loading = true
                begin(event.item)
                // Android brings back media controls it hid when playback starts
                // again: without this a next item is one unbroken playing to it.
                tell()
            }
            is PlayerEvent.Started -> {
                loading = false
                begin(event.item)
                paused = false
                queue()
                tell()
                picture(event.item)
            }
            is PlayerEvent.Paused -> {
                paused = event.paused
                if (!paused) audio.requestAudioFocus(focus)
                tell()
                if (!paused) show()
            }
            is PlayerEvent.Position -> {
                positionMs = event.positionMs.toLong()
                // The session counts on by itself; it only has to hear of a jump.
                val expected = if (paused || loading) told else told + SystemClock.elapsedRealtime() - toldAt
                if (abs(positionMs - expected) > 1500) tell()
            }
            is PlayerEvent.QueueChanged -> {
                queue()
                tell()
            }
            is PlayerEvent.Stopped -> end()
            else -> {}
        }
    }

    /** What is after what plays, also for a car to show and pick from. */
    private suspend fun queue() {
        val state = try {
            Core.bridge.playerState()
        } catch (err: BridgeException) {
            null
        }
        hasNext = state?.hasNext == true
        queueIndex = state?.queueIndex?.toLong() ?: -1
        val queued = state?.queue.orEmpty()
        // A long queue does not fit in the message that carries it: what is around what plays does.
        val from = (queueIndex.toInt() - 20).coerceAtLeast(0)
        session.setQueue(
            queued.drop(from).take(120).mapIndexed { index, queued ->
                MediaSession.QueueItem(
                    MediaDescription.Builder()
                        .setMediaId("play:${queued.id}")
                        .setTitle(queued.title)
                        .setSubtitle(queued.performers ?: queued.grandparentTitle ?: queued.parentTitle)
                        .build(),
                    (from + index).toLong(),
                )
            }
        )
    }

    private fun begin(playing: Item) {
        if (item == null) {
            audio.requestAudioFocus(focus)
            context.registerReceiver(noisy, IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY))
            session.isActive = true
        }
        if (item?.id != playing.id) {
            positionMs = 0
            describe(playing, null)
        }
        item = playing
        show()
    }

    private fun end() {
        if (item == null) return
        item = null
        interrupted = false
        loading = false
        paused = false
        session.isActive = false
        session.setQueue(null)
        session.setPlaybackState(PlaybackState.Builder().setActions(ALWAYS).setState(PlaybackState.STATE_STOPPED, 0, 0f).build())
        audio.abandonAudioFocusRequest(focus)
        context.unregisterReceiver(noisy)
        shown = false
        CoreService.playing(context, false)
    }

    private fun describe(playing: Item, picture: android.graphics.Bitmap?) {
        session.setMetadata(
            MediaMetadata.Builder()
                .putString(MediaMetadata.METADATA_KEY_TITLE, playing.title)
                .putString(MediaMetadata.METADATA_KEY_ARTIST, playing.performers ?: playing.grandparentTitle ?: playing.parentTitle)
                .putString(MediaMetadata.METADATA_KEY_ALBUM, playing.parentTitle)
                .putLong(MediaMetadata.METADATA_KEY_DURATION, playing.durationMs?.toLong() ?: -1)
                .apply { if (picture != null) putBitmap(MediaMetadata.METADATA_KEY_ART, picture) }
                .build()
        )
    }

    private suspend fun picture(playing: Item) {
        val key = playing.cover ?: return
        val bitmap = try {
            Core.bridge.cover(playing.id, key, 640u, 640u)?.let { file ->
                withContext(Dispatchers.IO) { BitmapFactory.decodeFile(file) }
            }
        } catch (err: BridgeException) {
            null
        } ?: return
        if (item?.id == playing.id) {
            describe(playing, bitmap)
            show()
        }
    }

    /** Tells the session where playback is. */
    private fun tell() {
        if (item == null) return
        told = positionMs
        toldAt = SystemClock.elapsedRealtime()
        var actions = ALWAYS or PlaybackState.ACTION_SKIP_TO_QUEUE_ITEM or
            PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or
            PlaybackState.ACTION_SEEK_TO or PlaybackState.ACTION_STOP or PlaybackState.ACTION_SKIP_TO_PREVIOUS
        if (hasNext) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT
        session.setPlaybackState(
            PlaybackState.Builder()
                .setActions(actions)
                .setActiveQueueItemId(queueIndex)
                .setState(
                    when {
                        paused -> PlaybackState.STATE_PAUSED
                        loading -> PlaybackState.STATE_BUFFERING
                        else -> PlaybackState.STATE_PLAYING
                    },
                    positionMs,
                    if (paused || loading) 0f else 1f,
                    toldAt,
                )
                .build()
        )
    }

    /** The notification of what plays; Android fills in the buttons from the session. */
    fun notification(): Notification = Notification.Builder(context, CHANNEL)
        .setSmallIcon(R.drawable.ic_play)
        .setContentTitle(item?.title)
        .setContentText(item?.performers ?: item?.grandparentTitle ?: item?.parentTitle)
        .setContentIntent(openApp())
        .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken))
        .setVisibility(Notification.VISIBILITY_PUBLIC)
        .setOngoing(true)
        .build()

    private fun show() {
        val notifications = context.getSystemService(NotificationManager::class.java)
        // Android ends the service of a session that was paused for ten minutes
        // and takes its notification away: playing on then needs both again.
        if (shown && notifications.activeNotifications.any { it.id == CoreService.PLAYING }) {
            notifications.notify(CoreService.PLAYING, notification())
        } else {
            shown = CoreService.playing(context, true)
        }
    }

    const val CHANNEL = "playing"

    /** What can be asked of the session whether or not something plays. */
    private const val ALWAYS = PlaybackState.ACTION_PLAY_FROM_MEDIA_ID or PlaybackState.ACTION_PLAY_FROM_SEARCH
}
