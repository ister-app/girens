package nl.g4d.girens

import android.content.Context
import android.content.SharedPreferences
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue

/** What the app looks like. Kept on this device only. */
object AppearancePrefs {
    private lateinit var kept: SharedPreferences
    private var dynamic by mutableStateOf(false)

    fun start(context: Context) {
        kept = context.getSharedPreferences("appearance", Context.MODE_PRIVATE)
        dynamic = kept.getBoolean("dynamicColours", false)
    }

    /** Whether the colours are those of the wallpaper, which Android 12 and later can tell. */
    var dynamicColours: Boolean
        get() = dynamic
        set(value) {
            dynamic = value
            kept.edit().putBoolean("dynamicColours", value).apply()
        }
}
