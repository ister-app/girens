package nl.g4d.girens

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** How a video is shown on this device. Kept on this device only. */
object PlaybackPrefs {
    private lateinit var kept: SharedPreferences
    private var rotates by mutableStateOf(false)
    private var small by mutableStateOf(true)
    private var follows by mutableStateOf(false)

    fun start(context: Context) {
        kept = context.getSharedPreferences("playback", Context.MODE_PRIVATE)
        rotates = kept.getBoolean("videoRotates", false)
        small = kept.getBoolean("smallWindow", true)
        follows = kept.getBoolean("screenFollows", false)
    }

    /** Whether the screen of a television takes the size of the video that plays. */
    var screenFollows: Boolean
        get() = follows
        set(value) {
            follows = value
            kept.edit().putBoolean("screenFollows", value).apply()
        }

    /** Whether a video that plays goes on in a small window when the app is left. */
    var smallWindow: Boolean
        get() = small
        set(value) {
            small = value
            kept.edit().putBoolean("smallWindow", value).apply()
        }

    /** Whether a video turns with the device; it stays on its side when not. */
    var videoRotates: Boolean
        get() = rotates
        set(value) {
            rotates = value
            kept.edit().putBoolean("videoRotates", value).apply()
        }
}
