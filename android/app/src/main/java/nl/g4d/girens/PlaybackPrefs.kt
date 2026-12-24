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

    fun start(context: Context) {
        kept = context.getSharedPreferences("playback", Context.MODE_PRIVATE)
        rotates = kept.getBoolean("videoRotates", false)
    }

    /** Whether a video turns with the device; it stays on its side when not. */
    var videoRotates: Boolean
        get() = rotates
        set(value) {
            rotates = value
            kept.edit().putBoolean("videoRotates", value).apply()
        }
}
