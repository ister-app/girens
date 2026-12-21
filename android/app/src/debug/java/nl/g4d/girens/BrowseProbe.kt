package nl.g4d.girens

import android.content.BroadcastReceiver
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.media.browse.MediaBrowser
import android.media.session.MediaController
import android.util.Log

/**
 * Browses what a car would, without a car, in a debug build only:
 *
 *     adb shell am broadcast -n nl.g4d.girens/.BrowseProbe --es id root
 *     adb shell am broadcast -n nl.g4d.girens/.BrowseProbe --es play play:track-…
 *     adb shell am broadcast -n nl.g4d.girens/.BrowseProbe --es say "some words"
 *
 * What it finds is logged under `girens-probe`.
 */
class BrowseProbe : BroadcastReceiver() {
    override fun onReceive(context: Context, intent: Intent) {
        val app = context.applicationContext
        val pending = goAsync()
        lateinit var browser: MediaBrowser
        fun done() {
            browser.disconnect()
            pending.finish()
        }
        browser = MediaBrowser(
            app,
            ComponentName(app, BrowseService::class.java),
            object : MediaBrowser.ConnectionCallback() {
                override fun onConnected() {
                    val controls = MediaController(app, browser.sessionToken).transportControls
                    intent.getStringExtra("play")?.let {
                        Log.i(TAG, "plays $it")
                        controls.playFromMediaId(it, null)
                        return done()
                    }
                    intent.getStringExtra("say")?.let {
                        Log.i(TAG, "plays what matches \"$it\"")
                        controls.playFromSearch(it, null)
                        return done()
                    }
                    val id = intent.getStringExtra("id")?.takeIf { it != "root" } ?: browser.root
                    browser.subscribe(id, object : MediaBrowser.SubscriptionCallback() {
                        override fun onChildrenLoaded(parent: String, children: List<MediaBrowser.MediaItem>) {
                            Log.i(TAG, "$parent holds ${children.size}")
                            for (child in children) {
                                val about = child.description
                                Log.i(TAG, "  ${if (child.isPlayable) "plays" else "opens"} ${child.mediaId} | ${about.title} | ${about.subtitle} | ${about.iconUri}")
                            }
                            done()
                        }

                        override fun onError(parent: String) {
                            Log.i(TAG, "$parent cannot be browsed")
                            done()
                        }
                    })
                }

                override fun onConnectionFailed() {
                    Log.i(TAG, "the shelves refuse")
                    pending.finish()
                }
            },
            null,
        )
        browser.connect()
    }

    private companion object {
        const val TAG = "girens-probe"
    }
}
