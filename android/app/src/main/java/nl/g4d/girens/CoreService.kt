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

/**
 * Keeps the app awake while it is not on screen but has work to do. Android
 * freezes an app that shows nothing, and then the core cannot hear the
 * browser come back from a sign-in.
 */
class CoreService : Service() {
    override fun onBind(intent: Intent?): IBinder? = null

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        val manager = getSystemService(NotificationManager::class.java)
        manager.createNotificationChannel(
            NotificationChannel(CHANNEL, getString(R.string.channel_working), NotificationManager.IMPORTANCE_LOW)
        )
        val open = PendingIntent.getActivity(
            this, 0, Intent(this, MainActivity::class.java), PendingIntent.FLAG_IMMUTABLE,
        )
        val notification = Notification.Builder(this, CHANNEL)
            .setSmallIcon(R.drawable.ic_play)
            .setContentTitle(getString(R.string.notification_sign_in))
            .setContentIntent(open)
            .setOngoing(true)
            .build()
        if (Build.VERSION.SDK_INT >= 29) {
            startForeground(SIGN_IN, notification, ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC)
        } else {
            startForeground(SIGN_IN, notification)
        }
        return START_NOT_STICKY
    }

    companion object {
        private const val CHANNEL = "working"
        private const val SIGN_IN = 1

        /** For as long as a sign-in waits for the browser. */
        fun waitForSignIn(context: Context) {
            context.startForegroundService(Intent(context, CoreService::class.java))
        }

        fun done(context: Context) {
            context.stopService(Intent(context, CoreService::class.java))
        }
    }
}
