package nl.g4d.girens

import android.app.Application
import android.os.Build
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import nl.g4d.girens.core.Android
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import nl.g4d.girens.core.Bridge
import nl.g4d.girens.core.BridgeException
import nl.g4d.girens.core.Config
import nl.g4d.girens.core.Event
import nl.g4d.girens.core.Listener
import nl.g4d.girens.ui.isTelevision
import java.util.Locale

/** The core, which lives as long as the process. */
object Core {
    lateinit var bridge: Bridge
        private set

    /** Whether this device is a television, which has no browser to sign in with. */
    var tv = false
        private set

    private val heard = MutableSharedFlow<Event>(
        extraBufferCapacity = 512,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    /** One at a time finds out whether a server is connected, and connects. */
    val connecting = Mutex()

    /**
     * Whether a server is connected, after connecting to the one that was
     * used last when none is: for what starts without the app on screen,
     * like a car that browses.
     */
    suspend fun connected(): Boolean = connecting.withLock {
        try {
            if (bridge.server() != null) return true
            bridge.prepare()
            if (bridge.accounts().none { it.active }) return false
            bridge.restoreAccount()
            bridge.connectStoredServer()
        } catch (err: BridgeException) {
            false
        }
    }

    /** What the core reports; it comes from the thread of the core. */
    val events: SharedFlow<Event> = heard

    fun start(application: Application) {
        // For finding out why something does not play: with a file
        // `mpv-log` in the files of the application (`adb shell run-as
        // nl.g4d.girens touch files/mpv-log`) mpv writes what it does to
        // `files/mpv.log`. Addresses with a token are in it.
        if (application.filesDir.resolve("mpv-log").exists()) {
            android.system.Os.setenv("GIRENS_MPV_LOG_FILE", application.filesDir.resolve("mpv.log").path, true)
        }
        SystemNetwork.trust(application)
        Android.init(application)
        SystemNetwork.followProxy(application)
        tv = application.isTelevision()
        val version = application.packageManager.getPackageInfo(application.packageName, 0).versionName
        val languages = buildList {
            val locales = application.resources.configuration.locales
            for (index in 0 until locales.size()) add(locales[index].toLanguageTag())
            if (isEmpty()) add(Locale.getDefault().toLanguageTag())
        }
        bridge = Bridge.start(
            Config(
                configDir = application.filesDir.resolve("config").path,
                cacheDir = (application.getExternalFilesDir(null) ?: application.filesDir).resolve("cache").path,
                version = version ?: "0",
                deviceName = Build.MODEL,
                languages = languages,
            ),
            PreferenceSettings(application, tv),
            EncryptedKeys(application),
            Storage(),
            object : Listener {
                override fun event(event: Event) {
                    heard.tryEmit(event)
                }
            },
        )
        ExoPage.start(application, bridge)
    }
}

class GirensApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        AppearancePrefs.start(this)
        SleepPrefs.start(this)
        PlaybackPrefs.start(this)
        DownloadPrefs.start(this)
        Core.start(this)
        Playback.start(this)
        PhotoBackup.start(this)
    }
}
