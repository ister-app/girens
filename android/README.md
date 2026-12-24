# Girens for Android

The same core as the desktop application (`crates/girens-core`, through `crates/girens-bridge`), with an interface in Kotlin and Jetpack Compose. mpv plays, and draws the video itself on a surface of the app.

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

## On a television

The same app runs on Android TV (`ui/Tv.kt`): it is among the apps there, shows where the remote is, keeps it in the tabs or in the page, and puts it back where it was when a page shows again. Signing in goes without a browser: the page as a QR code for a phone, with a code to type for plex.tv and for Ister (whose provider has to allow the client `ister` the device authorization grant). What needs a finger or a camera is left out there: reading, the backup of photos and adding them.

A debug build writes the address of a sign-in to the log (`adb logcat -s girens`), to sign in from a computer.
