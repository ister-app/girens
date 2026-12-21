package nl.g4d.girens.core

import android.content.Context
import android.view.Surface

/**
 * What the core needs of Android and the generated bindings cannot carry:
 * Java objects. The other side is `crates/girens-bridge/src/android.rs`.
 */
object Android {
    init {
        // mpv first: the core is linked against it.
        System.loadLibrary("mpv")
        System.loadLibrary("girens_bridge")
    }

    /** Once, before the bridge starts. */
    external fun init(context: Context)

    /** The surface to draw the video on, or `null` before it is destroyed. */
    external fun setSurface(surface: Surface?)

    external fun setSurfaceSize(width: Int, height: Int)
}
