package nl.g4d.girens

import android.Manifest
import android.content.ActivityNotFoundException
import android.content.pm.PackageManager
import android.os.Build
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.runtime.LaunchedEffect
import android.content.pm.ApplicationInfo
import android.net.Uri
import android.os.Bundle
import android.view.KeyEvent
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

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) model.pressed++
        return super.dispatchKeyEvent(event)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            GirensTheme { App(model, ::openBrowser) }
            // What plays shows in a notification, with which it can also
            // be controlled; Android wants the user to agree to those.
            val plays = model.playing != null
            LaunchedEffect(plays) { if (plays) askForNotifications() }
        }
    }

    private val notifications = registerForActivityResult(ActivityResultContracts.RequestPermission()) {}

    /** Once: whoever says no is not asked again. */
    private fun askForNotifications() {
        if (Build.VERSION.SDK_INT < 33) return
        val preferences = getSharedPreferences("asked", MODE_PRIVATE)
        if (preferences.getBoolean("notifications", false)) return
        if (checkSelfPermission(Manifest.permission.POST_NOTIFICATIONS) == PackageManager.PERMISSION_GRANTED) return
        preferences.edit().putBoolean("notifications", true).apply()
        notifications.launch(Manifest.permission.POST_NOTIFICATIONS)
    }

    override fun onStop() {
        super.onStop()
        // Sound plays on behind the screen; a film nobody sees waits.
        if (model.playing?.video == true && !isChangingConfigurations) {
            model.act { Core.bridge.pause() }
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
