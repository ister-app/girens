# Girens for iOS

The application for iPhone and iPad: SwiftUI on `crates/girens-bridge`, as
the Android and Windows applications are built on it. The system plays
(AVPlayer) and stands in for mpv, as the page of a browser does: see
`Sources/Girens/PlayerEngine.swift` and `crates/girens-bridge/src/ios.rs`.

It is built without a Mac, with [xtool](https://xtool.sh):

1. Install Swift, xtool and the iOS SDK (`xtool sdk install Xcode.xip`) as
   xtool's documentation says, and `rustup target add aarch64-apple-ios`.
2. `ios/build-core.sh` builds the core as a static library and writes the
   Swift file to call it with. It needs a clang that builds for iOS in
   `$CC_aarch64_apple_ios`; that of the Swift toolchain will do.
3. `cd ios && xtool dev` builds the application, signs it and puts it on
   the iPhone that is connected.

The texts are those of the Android app: `ios/make-strings.py` (run by
`build-core.sh`) writes them from `android/app/src/main/res/values*`, and
the few only this app has from `ios/texts`. `L("name")` reads one.

The screens are in `Sources/Girens/Screens`, one folder for each part of
the app and one file for each file of `android/.../ui` it follows.
