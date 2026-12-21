package nl.g4d.girens

import android.app.Application
import android.os.Build
import kotlinx.coroutines.channels.BufferOverflow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.SharedFlow
import nl.g4d.girens.core.Android
import nl.g4d.girens.core.Bridge
import nl.g4d.girens.core.Config
import nl.g4d.girens.core.Event
import nl.g4d.girens.core.Listener
import java.util.Locale

/** The core, which lives as long as the process. */
object Core {
    lateinit var bridge: Bridge
        private set

    private val heard = MutableSharedFlow<Event>(
        extraBufferCapacity = 512,
        onBufferOverflow = BufferOverflow.DROP_OLDEST,
    )

    /** What the core reports; it comes from the thread of the core. */
    val events: SharedFlow<Event> = heard

    fun start(application: Application) {
        Android.init(application)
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
            PreferenceSettings(application),
            EncryptedKeys(application),
            Storage(),
            object : Listener {
                override fun event(event: Event) {
                    heard.tryEmit(event)
                }
            },
        )
    }
}

class GirensApplication : Application() {
    override fun onCreate() {
        super.onCreate()
        Core.start(this)
        Playback.start(this)
    }
}
