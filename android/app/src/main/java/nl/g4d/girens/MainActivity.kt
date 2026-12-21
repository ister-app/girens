package nl.g4d.girens

import android.content.ActivityNotFoundException
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.os.Bundle
import android.util.Log
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.viewModels
import androidx.browser.customtabs.CustomTabsIntent
import nl.g4d.girens.ui.App
import nl.g4d.girens.ui.AppModel
import nl.g4d.girens.ui.GirensTheme

class MainActivity : ComponentActivity() {
    private val model: AppModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            GirensTheme { App(model, ::openBrowser) }
        }
    }

    private fun openBrowser(url: String) {
        // For whoever tries a build from a computer; a released app keeps
        // the address, which is good for one sign-in, to itself.
        if (applicationInfo.flags and ApplicationInfo.FLAG_DEBUGGABLE != 0) Log.i("girens", "sign in at $url")
        try {
            CustomTabsIntent.Builder().build().launchUrl(this, Uri.parse(url))
        } catch (err: ActivityNotFoundException) {
            model.messages.tryEmit(url)
        }
    }
}
