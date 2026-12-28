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
import nl.g4d.girens.ui.elsewhere
import nl.g4d.girens.ui.CastVolume
import nl.g4d.girens.ui.GirensTheme
import nl.g4d.girens.ui.SmallWindow
import nl.g4d.girens.ui.SmallWindowKeeper
import android.content.res.Configuration

class MainActivity : ComponentActivity() {
    private val model: AppModel by viewModels()

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) model.pressed++
        // While a Chromecast or another player plays, the buttons on the side are for its sound.
        val volume = event.keyCode == KeyEvent.KEYCODE_VOLUME_UP || event.keyCode == KeyEvent.KEYCODE_VOLUME_DOWN
        if (volume && model.elsewhere() != null) {
            if (event.action == KeyEvent.ACTION_DOWN) {
                model.stepCastVolume(event.keyCode == KeyEvent.KEYCODE_VOLUME_UP)
                model.castVolumeShown++
            }
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        ScreenMode.attach(window)
        setContent {
            GirensTheme { App(model, ::openBrowser) }
            GirensTheme { CastVolume(model) }
            SmallWindowKeeper(model)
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

    override fun onPictureInPictureModeChanged(isInPictureInPictureMode: Boolean, newConfig: Configuration) {
        super.onPictureInPictureModeChanged(isInPictureInPictureMode, newConfig)
        model.small = isInPictureInPictureMode
    }

    /** Before Android 12 the app goes small itself when it is left; later Android does it. */
    override fun onUserLeaveHint() {
        super.onUserLeaveHint()
        if (Build.VERSION.SDK_INT >= 31) return
        val leaving = SmallWindow.leaving ?: return
        try {
            enterPictureInPictureMode(leaving)
        } catch (err: RuntimeException) {
            // Switched off for this app in the settings of the device.
        }
    }

    override fun onStop() {
        super.onStop()
        // Sound plays on behind the screen; a film nobody sees waits. One in
        // a small window is seen: the app is not stopped then, until the
        // window is closed. What a Chromecast shows is seen on its screen.
        if (model.playing?.video == true && model.elsewhere() == null && !isChangingConfigurations) {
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
