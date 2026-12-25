package nl.g4d.girens.ui

import android.app.Activity
import android.app.PictureInPictureParams
import android.content.pm.PackageManager
import android.graphics.Rect
import android.os.Build
import android.util.Rational
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import kotlinx.coroutines.delay
import nl.g4d.girens.Core
import nl.g4d.girens.ExoPage
import nl.g4d.girens.PlaybackPrefs
import nl.g4d.girens.core.BridgeException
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
        if (Build.VERSION.SDK_INT >= 31) {
            made.setAutoEnterEnabled(auto)
            // A video is drawn at every size on the way, without a cross-fade.
            made.setSeamlessResizeEnabled(true)
        }
        return made.build()
    }

    /** Tells Android how the window is to be, and whether leaving the app leads to it. */
    fun tell(activity: Activity, aspect: Float?, auto: Boolean, from: Rect?) {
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
    val aspect = videoAspect(playing)
    val auto = PlaybackPrefs.smallWindow && playing?.video == true && !playing.paused && !playing.loading
    // Also while it is small: the window grows back from where the video is in it.
    val hint = SmallWindow.from
    LaunchedEffect(aspect, auto, hint) { SmallWindow.tell(activity, aspect, auto, hint) }
}
