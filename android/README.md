# Girens for Android

The same core as the desktop application (`crates/girens-core`, through `crates/girens-bridge`), with an interface in Kotlin and Jetpack Compose. mpv plays, and draws the video itself on a surface of the app.

## Building

```bash
rustup target add aarch64-linux-android
cd android
./gradlew installDebug
```

Gradle first runs `build-core.sh`, which builds the core for Android with the NDK of the SDK in `local.properties` (or `$ANDROID_HOME`) and writes the Kotlin file to call it with. `GIRENS_ABIS="arm64-v8a x86_64"` builds for more than the default, arm64.

libmpv and FFmpeg come ready-made from [libmpv-android](https://github.com/jarnedemeulemeester/libmpv-android).

## How it fits together

- `app/src/main/java/nl/g4d/girens/GirensApplication.kt` starts the core once for the process; `Stores.kt` is where its settings and tokens are kept (the tokens encrypted with a key of the Android Keystore).
- `core/Android.kt` are the few calls that carry Java objects, which the generated bindings cannot: the context, and the surface for the video. Their other side is `crates/girens-bridge/src/android.rs`.
- `ui/AppModel.kt` holds what the screens show and hears the events of the core; the other files in `ui/` are the screens.

A debug build writes the address of a sign-in to the log (`adb logcat -s girens`), to sign in from a computer.
