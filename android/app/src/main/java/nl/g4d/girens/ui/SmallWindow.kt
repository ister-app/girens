package nl.g4d.girens.ui

import android.app.Activity
import android.app.PendingIntent
import android.app.PictureInPictureParams
import android.app.RemoteAction
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.content.pm.PackageManager
import android.graphics.Rect
import android.graphics.drawable.Icon
import android.os.Build
import android.util.Rational
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.ContextCompat
import kotlinx.coroutines.delay
import nl.g4d.girens.Core
import nl.g4d.girens.ExoPage
import nl.g4d.girens.PlaybackPrefs
import nl.g4d.girens.R
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Item
import nl.g4d.girens.core.Kind
import kotlin.math.roundToInt

/**
 * The small window a video goes on in above other apps (picture in
 * picture): what Android is told of it, and whether leaving the app leads
 * there.
 */
object SmallWindow {
    /** Where on the screen the video is drawn, while the player shows it. */
    var from: Rect? by mutableStateOf(null)

    /** What leaving the app goes small with; nothing when it is not to. */
    var leaving: PictureInPictureParams? = null
        private set

    /** What played last, to show in the window when nothing plays any more. */
    var last: Item? = null

    /** What the buttons in the window ask for; Android sends it back to the app. */
    const val BACK = "nl.g4d.girens.small.BACK"
    const val TOGGLE = "nl.g4d.girens.small.TOGGLE"
    const val FORWARD = "nl.g4d.girens.small.FORWARD"

    /** How far the buttons in the window go, in seconds: as those of the player of sound. */
    const val BACK_BY = 10
    const val FORWARD_BY = 30

    private fun button(context: Context, asks: String, icon: Int, name: Int): RemoteAction {
        val sent = PendingIntent.getBroadcast(
            context, 0, Intent(asks).setPackage(context.packageName), PendingIntent.FLAG_IMMUTABLE,
        )
        val said = context.getString(name)
        return RemoteAction(Icon.createWithResource(context, icon), said, said, sent)
    }

    /**
     * The buttons Android puts over the window: a step back, pausing and a
     * step forward. Without them it shows those of what plays, which go to
     * the previous and the next of the queue: of less use within a film.
     */
    fun buttons(context: Context, paused: Boolean): List<RemoteAction> = listOf(
        button(context, BACK, R.drawable.ic_replay, R.string.back_10),
        if (paused) {
            button(context, TOGGLE, R.drawable.ic_play, R.string.play)
        } else {
            button(context, TOGGLE, R.drawable.ic_pause, R.string.pause)
        },
        button(context, FORWARD, R.drawable.ic_forward, R.string.forward_30),
    )

    /** Not on a television, and not on a device that leaves it out. */
    fun can(activity: Activity, tv: Boolean): Boolean =
        !tv && activity.packageManager.hasSystemFeature(PackageManager.FEATURE_PICTURE_IN_PICTURE)

    /** Android takes no shape that is longer than 2.39 times its other side. */
    private fun shape(aspect: Float?): Rational {
        val within = (aspect ?: (16f / 9f)).coerceIn(0.42f, 2.38f)
        return Rational((within * 1000).roundToInt(), 1000)
    }

    /** The part of [bounds] the video itself takes: the window grows out of that. */
    private fun picture(bounds: Rect, aspect: Float?): Rect {
        if (aspect == null || bounds.isEmpty) return bounds
        val width = minOf(bounds.width().toFloat(), bounds.height() * aspect)
        val height = width / aspect
        val left = bounds.left + (bounds.width() - width) / 2
        val top = bounds.top + (bounds.height() - height) / 2
        return Rect(left.roundToInt(), top.roundToInt(), (left + width).roundToInt(), (top + height).roundToInt())
    }

    private fun params(aspect: Float?, auto: Boolean, from: Rect?): PictureInPictureParams {
        val made = PictureInPictureParams.Builder().setAspectRatio(shape(aspect))
        made.setSourceRectHint(from?.let { picture(it, aspect) })
        made.setActions(buttons)
        if (Build.VERSION.SDK_INT >= 31) {
            made.setAutoEnterEnabled(auto)
            // A video is drawn at every size on the way, without a cross-fade.
            made.setSeamlessResizeEnabled(true)
        }
        return made.build()
    }

    /** The buttons over the window, as Android was last told of them. */
    private var buttons: List<RemoteAction> = emptyList()

    /** Tells Android how the window is to be, and whether leaving the app leads to it. */
    fun tell(activity: Activity, aspect: Float?, auto: Boolean, from: Rect?, buttons: List<RemoteAction>) {
        this.buttons = buttons
        val told = params(aspect, auto, from)
        leaving = told.takeIf { auto }
        try {
            activity.setPictureInPictureParams(told)
        } catch (err: RuntimeException) {
            // A device that says it can, and then cannot.
            leaving = null
        }
    }

    /** Goes small now, at the press of the user. */
    fun enter(activity: Activity, aspect: Float?) {
        try {
            activity.enterPictureInPictureMode(params(aspect, leaving != null, from))
        } catch (err: RuntimeException) {
            // Switched off for this app in the settings of the device.
        }
    }
}

/** Width by height of the video that plays, once it is known; mpv is asked for its own. */
@Composable
fun videoAspect(playing: Playing?): Float? {
    var asked by remember { mutableStateOf<Float?>(null) }
    val video = playing?.video == true && !playing.loading
    val own = ExoPage.active
    LaunchedEffect(playing?.item?.id, video, own) {
        asked = null
        if (!video || own) return@LaunchedEffect
        // It knows after the first picture, which may take a moment.
        repeat(10) {
            asked = try {
                Core.bridge.videoAspect()?.toFloat()
            } catch (err: BridgeException) {
                null
            }
            if (asked != null) return@LaunchedEffect
            delay(500)
        }
    }
    return if (own) ExoPage.aspect else asked
}

/**
 * Keeps Android told of the small window: a video that plays goes on in it
 * when the app is left, if the user has it so; one that is paused does not.
 */
@Composable
fun SmallWindowKeeper(model: AppModel) {
    val activity = LocalContext.current as? Activity ?: return
    if (!SmallWindow.can(activity, LocalTv.current)) return
    val playing = model.playing
    playing?.let { SmallWindow.last = it.item }
    val aspect = videoAspect(playing)
    val video = playing?.video == true
    val paused = playing?.paused == true
    // What a Chromecast shows is not here to go small with.
    val auto = PlaybackPrefs.smallWindow && video && !paused && playing?.loading != true && model.elsewhere() == null
    // Where the video was before the window went small: it grows back to
    // there. While it is small Android is not told of every size the
    // fingers of the user give it.
    val small = model.small
    val before = remember { arrayOfNulls<Rect>(1) }
    if (!small) before[0] = SmallWindow.from
    val hint = before[0]
    LaunchedEffect(aspect, auto, hint, video, paused) {
        val buttons = if (video) SmallWindow.buttons(activity, paused) else emptyList()
        SmallWindow.tell(activity, aspect, auto, hint, buttons)
    }
    DisposableEffect(activity) {
        val pressed = object : BroadcastReceiver() {
            override fun onReceive(context: Context, intent: Intent) {
                when (intent.action) {
                    SmallWindow.BACK -> model.act { Core.bridge.seekBy(-SmallWindow.BACK_BY) }
                    SmallWindow.TOGGLE -> model.act { Core.bridge.playPause() }
                    SmallWindow.FORWARD -> model.act { Core.bridge.seekBy(SmallWindow.FORWARD_BY) }
                }
            }
        }
        val heard = IntentFilter().apply {
            addAction(SmallWindow.BACK)
            addAction(SmallWindow.TOGGLE)
            addAction(SmallWindow.FORWARD)
        }
        ContextCompat.registerReceiver(activity, pressed, heard, ContextCompat.RECEIVER_NOT_EXPORTED)
        onDispose { activity.unregisterReceiver(pressed) }
    }
    // Nothing is left to watch: the window goes, as when the user closes
    // it. Not at once: something else may begin.
    val over = small && playing == null
    LaunchedEffect(over) {
        if (!over) return@LaunchedEffect
        delay(CLOSES_AFTER)
        activity.moveTaskToBack(true)
    }
}

/** How long a small window in which nothing plays any more stays, in milliseconds. */
private const val CLOSES_AFTER = 1500L

/**
 * What the small window shows when no video plays in it: what plays or
 * played last, and never the pages of the app, which can be neither read
 * nor touched there.
 */
@Composable
fun SmallWindowRest(model: AppModel) {
    val item = model.playing?.item ?: SmallWindow.last
    Box(Modifier.fillMaxSize().background(Color.Black)) {
        item?.let { Cover(it, Modifier.fillMaxSize(), art = it.kind == Kind.MOVIE) }
    }
}
