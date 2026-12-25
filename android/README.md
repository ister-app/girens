# Girens for Android

The same core as the desktop application (`crates/girens-core`, through `crates/girens-bridge`), with an interface in Kotlin and Jetpack Compose. mpv plays, and draws the video itself on a surface of the app; or the player of Android does, when that one is chosen (see below).

## Building

```bash
rustup target add aarch64-linux-android
cd android
./gradlew installDebug
```

Gradle first runs `build-core.sh`, which builds the core for Android with the NDK of the SDK in `local.properties` (or `$ANDROID_HOME`) and writes the Kotlin file to call it with. `GIRENS_ABIS="arm64-v8a x86_64"` builds for more than the default, arm64. For `armeabi-v7a`, which many a television runs its apps as, add the target `armv7-linux-androideabi`; the bindings of libmpv are then made on the spot, which needs libclang.

libmpv and FFmpeg come ready-made from [libmpv-android](https://github.com/jarnedemeulemeester/libmpv-android).

## How it fits together

- `app/src/main/java/nl/g4d/girens/GirensApplication.kt` starts the core once for the process; `Stores.kt` is where its settings and tokens are kept (the tokens encrypted with a key of the Android Keystore).
- `core/Android.kt` are the few calls that carry Java objects, which the generated bindings cannot: the context, and the surface for the video. Their other side is `crates/girens-bridge/src/android.rs`.
- `ui/AppModel.kt` holds what the screens show and hears the events of the core; the other files in `ui/` are the screens.

## Two players

Beside mpv there is the player of Android (Media3, `ExoPage.kt`), which the core speaks to in the words of mpv, as it does to the player of iOS (`crates/girens-core/src/player/engine.rs`). Which of the two plays is chosen for every item (`player/motor.rs`), by the setting `system-player`: "Play with the player of Android" under Playback. A television starts with it, a phone with mpv.

The player of Android hands the video of the decoder of the device straight to the screen, where mpv copies every picture back to draw it itself: a television needs that for 4K and HDR. It plays what the device can decode or hand on to a receiver, and says which formats of sound those are: other sound an Ister server converts, apart from the video. What it still cannot start, mpv plays. It shows the subtitles in text itself (`PlayerSubtitles` in `ui/Player.kt`).

A video that plays goes on in a small window above other apps (picture in picture) when the app is left, or at the press of the button for it in the player; not on a television. `ui/SmallWindow.kt` tells Android the shape of the video and where it is on the screen, and whether leaving the app leads to the window: only while a video plays, and while the user has it so (the setting `smallWindow`, on this device). In the window the app shows the video and its subtitles alone; the buttons over it are those Android makes from the media session.

`adb logcat -s girens` tells what it loads, which tracks it found and which it chose.

A swipe back from the edge of the screen shows where it leads before it is let go (`Shell` in `ui/App.kt`): the page shrinks under the finger over the one behind it, which is why the pages lie in layers there, each under its own bar. A book, a photo and the player of what sounds shrink the same way; a film does not.

## On a television

The same app runs on Android TV (`ui/Tv.kt`): it is among the apps there, shows where the remote is, keeps it in the tabs or in the page, and puts it back where it was when a page shows again. Signing in goes without a browser: the page as a QR code for a phone, with a code to type for plex.tv and for Ister (whose provider has to allow the client `ister` the device authorization grant). What needs a finger or a camera is left out there: reading, the backup of photos and adding them.

A debug build writes the address of a sign-in to the log (`adb logcat -s girens`), to sign in from a computer.
