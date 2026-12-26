package nl.g4d.girens

import android.os.Handler
import android.os.Looper
import android.util.Log
import android.view.Display
import android.view.Window
import java.lang.ref.WeakReference
import kotlin.math.abs
import kotlin.math.roundToInt

/**
 * Has a television show a video in the size it was made in, so that the
 * television makes it larger and not the device before it: a film of 1080
 * lines goes to a screen of 2160 as 1080 lines. Only for who asked for it
 * (`PlaybackPrefs.screenFollows`), since the screen is black for a moment
 * each time it changes. For the main thread.
 */
object ScreenMode {
    private const val TAG = "girens"

    /** How long the screen stays as it is after a video: the next one often wants the same. */
    private const val LINGERS = 3000L

    private val main = Handler(Looper.getMainLooper())
    private var window = WeakReference<Window>(null)

    /** The way of showing that was asked for, or zero for what the device likes. */
    private var wanted = 0

    /** A size the screen can show, with one of the rates it has for it. */
    class Mode(val id: Int, val width: Int, val height: Int, val rate: Float)

    /** The window of the app, which is what asks the screen: it asks again for what was asked. */
    fun attach(window: Window) {
        this.window = WeakReference(window)
        if (wanted != 0) ask(window, wanted)
    }

    /**
     * A video of `width` by `height` plays, at `rate` pictures a second or
     * zero when that is not known: has the screen take its size, and a rate
     * that goes with it.
     */
    fun follow(width: Int, height: Int, rate: Float) {
        main.removeCallbacks(restoring)
        if (!Core.tv || !PlaybackPrefs.screenFollows) return
        val window = window.get() ?: return
        val display = window.decorView.display ?: return
        val now = display.mode
        val modes = display.supportedModes.map { Mode(it.modeId, it.physicalWidth, it.physicalHeight, it.refreshRate) }
        val chosen = choose(modes, Mode(now.modeId, now.physicalWidth, now.physicalHeight, now.refreshRate), width, height, rate)
        if (chosen == null) {
            Log.i(TAG, "The screen stays as it is for a video of $width by $height, of ${modes.joinToString { "${it.width}x${it.height}@${it.rate}" }}")
            return
        }
        if (chosen.id == wanted) return
        Log.i(TAG, "The screen goes to ${chosen.width} by ${chosen.height} at ${chosen.rate} for a video of $width by $height at $rate")
        wanted = chosen.id
        ask(window, chosen.id)
    }

    /** The video is over: the screen goes back, unless another follows soon. */
    fun restore() {
        main.removeCallbacks(restoring)
        if (wanted != 0) main.postDelayed(restoring, LINGERS)
    }

    private val restoring = Runnable {
        wanted = 0
        window.get()?.let { ask(it, 0) }
    }

    private fun ask(window: Window, id: Int) {
        try {
            window.attributes = window.attributes.apply { preferredDisplayModeId = id }
        } catch (err: RuntimeException) {
            Log.w(TAG, "The screen does not take a size: $err")
        }
    }

    /**
     * What to show a video of `width` by `height` at `rate` in: the smallest
     * size all of it fits in, or the largest there is for one that fits in
     * none, at the rate nearest to a whole number of times that of the video
     * (or to the rate of now, when that of the video is not known). `null`
     * when that is the size of now, which is left to who sets the rate alone.
     */
    fun choose(modes: List<Mode>, now: Mode, width: Int, height: Int, rate: Float): Mode? {
        if (width <= 0 || height <= 0) return null
        // A screen on its side is not for this.
        val lying = modes.filter { it.width >= it.height }
        val fitting = lying.filter { it.width >= width && it.height >= height }
        val size = fitting.minByOrNull { it.width.toLong() * it.height }
            ?: lying.maxByOrNull { it.width.toLong() * it.height }
            ?: return null
        if (size.width == now.width && size.height == now.height) return null
        val sized = lying.filter { it.width == size.width && it.height == size.height }
        if (rate <= 0f) return sized.minByOrNull { abs(it.rate - now.rate) }
        return sized.minWithOrNull(
            compareBy<Mode> {
                val times = (it.rate / rate).roundToInt().coerceAtLeast(1)
                // In hundredths, so that 23.976 and 23.98 are one rate.
                (abs(it.rate - times * rate) * 100 / times).roundToInt()
            }.thenBy { it.rate },
        )
    }
}
