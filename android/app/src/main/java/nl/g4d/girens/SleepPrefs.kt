package nl.g4d.girens

import android.content.Context
import android.content.SharedPreferences
import java.util.Calendar

/**
 * How the sleep timer starts by itself: between which times of the day,
 * and after how long or how many items playback then pauses. Kept on
 * this device only.
 */
object SleepPrefs {
    private lateinit var kept: SharedPreferences
    private lateinit var context: Context

    fun start(context: Context) {
        this.context = context.applicationContext
        kept = context.getSharedPreferences("sleep", Context.MODE_PRIVATE)
    }

    /** Whether the timer starts by itself when playback begins at night. */
    var auto: Boolean
        get() = kept.getBoolean("auto", false)
        set(value) = kept.edit().putBoolean("auto", value).apply()

    /** From when, in minutes of the day. */
    var from: Int
        get() = kept.getInt("from", 22 * 60)
        set(value) = kept.edit().putInt("from", value).apply()

    /** Until when, in minutes of the day; before [from] it is the next morning. */
    var until: Int
        get() = kept.getInt("until", 6 * 60)
        set(value) = kept.edit().putInt("until", value).apply()

    /** Whether the timer counts items, and not minutes. */
    var countsItems: Boolean
        get() = kept.getBoolean("countsItems", false)
        set(value) = kept.edit().putBoolean("countsItems", value).apply()

    var minutes: Int
        get() = kept.getInt("minutes", 30)
        set(value) = kept.edit().putInt("minutes", value).apply()

    var items: Int
        get() = kept.getInt("items", 2)
        set(value) = kept.edit().putInt("items", value).apply()

    /** Whether it is now between [from] and [until]. */
    fun isNight(): Boolean {
        val now = Calendar.getInstance().let { it.get(Calendar.HOUR_OF_DAY) * 60 + it.get(Calendar.MINUTE) }
        return within(now, from, until)
    }

    /** Whether `now` lies from `from` up to `until`, which may be past midnight. */
    fun within(now: Int, from: Int, until: Int): Boolean = when {
        from == until -> false
        from < until -> now in from until until
        else -> now >= from || now < until
    }

    /** A text of the app, for what is said without a page to say it on. */
    fun text(id: Int, vararg values: Any): String = context.getString(id, *values)

    /** A text of the app that depends on a number. */
    fun plural(id: Int, count: Int): String = context.resources.getQuantityString(id, count, count)
}
