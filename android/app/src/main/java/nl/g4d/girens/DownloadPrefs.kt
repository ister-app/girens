package nl.g4d.girens

import android.content.Context
import android.content.SharedPreferences
import android.net.ConnectivityManager
import android.net.NetworkCapabilities

/** How copies for offline are fetched. Kept on this device only. */
object DownloadPrefs {
    private lateinit var kept: SharedPreferences
    private lateinit var context: Context

    fun start(context: Context) {
        this.context = context.applicationContext
        kept = context.getSharedPreferences("downloads", Context.MODE_PRIVATE)
    }

    /** Whether downloads that start by themselves wait for a network that is not metered. */
    var wifiOnly: Boolean
        get() = kept.getBoolean("wifiOnly", false)
        set(value) = kept.edit().putBoolean("wifiOnly", value).apply()

    /** Whether what is kept from now on is fetched as a smaller copy. */
    var smaller: Boolean
        get() = kept.getBoolean("smaller", false)
        set(value) = kept.edit().putBoolean("smaller", value).apply()

    /** Whether a download may start by itself now. */
    fun mayRun(): Boolean {
        if (!wifiOnly) return true
        val network = context.getSystemService(ConnectivityManager::class.java)
        val abilities = network.getNetworkCapabilities(network.activeNetwork) ?: return false
        return abilities.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED)
    }
}
