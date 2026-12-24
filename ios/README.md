# Girens for iOS and macOS

The application for iPhone, iPad and Mac: SwiftUI on `crates/girens-bridge`, as
the Android and Windows applications are built on it. The system plays
(AVPlayer) and stands in for mpv, as the page of a browser does: see
`Sources/Girens/PlayerEngine.swift` and `crates/girens-bridge/src/page.rs`.

It is built without a Mac, with [xtool](https://xtool.sh):

1. Install Swift, xtool and the iOS SDK (`xtool sdk install Xcode.xip`) as
   xtool's documentation says, and `rustup target add aarch64-apple-ios`.
2. `ios/build-core.sh` builds the core as a static library and writes the
   Swift file to call it with. It needs a clang that builds for iOS in
   `$CC_aarch64_apple_ios`; that of the Swift toolchain will do.
3. `cd ios && xtool dev` builds the application, signs it and puts it on
   the iPhone that is connected.

## For the Mac

The same pages make the application for the Mac; what the two name
differently is in `Sources/Girens/Platform.swift`, and what only one of
them has is between `#if os(iOS)` or `#if os(macOS)`. A car and the backup
of the photos of the device are only on the iPhone.

1. `rustup target add aarch64-apple-darwin`, and a clang for it in
   `$CC_aarch64_apple_darwin`.
2. `ios/build-core.sh --macos` builds the core for the Mac.
3. `ios/build-macos.sh` builds `ios/macos/Girens.app`, for a Mac with
   Apple's own processor and macOS 15 or newer. Copy it to the Mac and
   open it. The linker signs it, which is enough to run it there; it is
   not signed by a developer or checked by Apple.

## Texts and screens

The texts are those of the Android app: `ios/make-strings.py` (run by
`build-core.sh`) writes them from `android/app/src/main/res/values*`, and
the few only this app has from `ios/texts`. `L("name")` reads one.

The screens are in `Sources/Girens/Screens`, one folder for each part of
the app and one file for each file of `android/.../ui` it follows.

## For the Apple Watch

The app for the iPhone carries one for the Apple Watch: what plays on the
iPhone and on the other players, to control it, and what there is to go on
with. The watch knows no server and has no core: it asks the app on the
iPhone, which answers from what it knows.

- `WatchLink` is what the two say to each other, and what the watch makes
  of it: plain Swift, with tests that run anywhere
  (`cd ios/WatchLink && swift test`). It also holds made-up phones
  (`Fixture`) to try the pages with.
- `Sources/Girens/WatchHost.swift` answers on the iPhone.
- `Watch` is the app on the watch: its pages (`Pages.swift`), what it knows
  (`Store.swift`) and how it reaches the iPhone (`Phone.swift`). Its texts
  are those named in `Watch/texts`.
- `WatchTests` tries the pages in a simulator.

xtool does not build for a watch: Xcode does, from the project
`make-store-project.py` writes, so the watch gets its app from the App
Store or TestFlight with the one for the iPhone. Without a watch at hand:

- `ci/watch-tests.sh` (on a Mac; the pipeline runs it) tries the pages on a
  made-up iPhone and keeps a picture of each.
- `ci/watch-link-test.sh` has the simulator of a watch talk to Girens in the
  simulator of an iPhone.
- On an iPhone with the probe (`MacProbe.swift`), `watch <question>` asks
  what the watch would ask, of the real server: `watch state`,
  `watch control here pause`.
