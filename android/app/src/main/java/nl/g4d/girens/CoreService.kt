package nl.g4d.girens

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.Context
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.IBinder
import android.util.Log

/**
 * Keeps the app awake while it is not on screen but has work to do: it
 * plays, or a sign-in waits for the browser. Android freezes an app that
 * shows nothing, and then the core can neither play on nor hear the browser
 * come back.
 */
class CoreService : Service() {
    private var playing = false
    private var signingIn = false

    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            PLAY -> {
                playing = true
                foreground(PLAYING, Playback.notification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK)
            }
            PLAYED -> {
                playing = false
                getSystemService(NotificationManager::class.java).cancel(PLAYING)
            }
            SIGN_IN -> {
                signingIn = true
                if (!playing) foreground(SIGNING_IN, signInNotification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
            }
            SIGNED_IN -> {
                signingIn = false
                getSystemService(NotificationManager::class.java).cancel(SIGNING_IN)
            }
        }
        if (!playing && !signingIn) {
            stopForeground(STOP_FOREGROUND_REMOVE)
            stopSelf()
        } else if (!playing) {
            // Playback is over while a sign-in still waits.
            foreground(SIGNING_IN, signInNotification(), ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        }
        return START_NOT_STICKY
    }

    private fun foreground(id: Int, notification: Notification, type: Int) {
        if (Build.VERSION.SDK_INT >= 29) startForeground(id, notification, type) else startForeground(id, notification)
    }

    private fun signInNotification(): Notification {
        getSystemService(NotificationManager::class.java).createNotificationChannel(
            NotificationChannel(WORKING, getString(R.string.channel_working), NotificationManager.IMPORTANCE_LOW)
        )
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        return Notification.Builder(this, WORKING)
            .setSmallIcon(R.drawable.ic_play)
            .setContentTitle(getString(R.string.notification_sign_in))
            .setContentIntent(open)
            .setOngoing(true)
            .build()
    }

    companion object {
        private const val WORKING = "working"
        const val PLAYING = 1
        private const val SIGNING_IN = 2
        private const val PLAY = "play"
        private const val PLAYED = "played"
        private const val SIGN_IN = "sign-in"
        private const val SIGNED_IN = "signed-in"

        private fun send(context: Context, action: String, starts: Boolean): Boolean = try {
            val intent = Intent(context, CoreService::class.java).setAction(action)
            if (starts) context.startForegroundService(intent) else context.startService(intent)
            true
        } catch (err: IllegalStateException) {
            // Android lets an app that is not on screen start nothing: what
            // another device asked to play here plays for as long as Android
            // leaves the app alone.
            Log.w("girens", "The service could not be told $action: ${err.message}")
            false
        }

        /** Whether something plays; `false` back when Android refused. */
        fun playing(context: Context, playing: Boolean): Boolean =
            send(context, if (playing) PLAY else PLAYED, playing)

        /** For as long as a sign-in waits for the browser. */
        fun waitForSignIn(context: Context) {
            send(context, SIGN_IN, true)
        }

        fun done(context: Context) {
            send(context, SIGNED_IN, false)
        }
    }
}
