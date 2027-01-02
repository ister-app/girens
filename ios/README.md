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

Only the Mac runs a server of its own ("I have no server" where a server
is added) and lends one elsewhere its processor ("Help the Server
Transcode" in the settings): `Screens/Settings/LocalServer.swift`. Both
only show in an app that came with an Ister server program. On a Mac
`build-server.sh` builds it from the commit in `ci/pins.env`, fetches
PostgreSQL and builds FFmpeg from source, into `ios/.server`; run it before
`build-macos.sh`, which puts that folder in the application as
`Contents/Helpers`. An application built on Linux goes without, and so does
the one for the Mac App Store, which may not start a database of its own.
`GIRENS_ISTER_SERVER=<path of the program>` has the app use another one.
While the server runs, or the Mac helps one, an item in the menu bar
(`MacBackground` in `MacWindows.swift`) tells that Girens still runs after
its window was closed, opens the window again and quits.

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

Its first pages lie side by side and are turned with a finger: what there
is to go on with, what plays, and the library, with what the watch has
downloaded first in it. The page of an album, a book or a list has a
button to play all of it and one to put it on the watch.

The watch also walks through the library (`browse` in `Messages.swift`,
answered by `WatchHost`): what is found there plays on the iPhone, on
another player, or on the watch itself.

The watch also plays by itself, with the iPhone out of reach, what the
iPhone sent along: an album, a book, a list of music, a talk. A watch may
open no connection of its own to a server (only the requests of the system
for HTTP work there, not the sockets the core is built on), so the iPhone
does the fetching:

- `Sources/Girens/WatchCarrier.swift` keeps a copy on the iPhone as it does
  for the iPhone itself, makes one file of it, and hands that to the system
  to bring to the watch. A server that only streams gives a copy as a
  folder of short files; `AudioCopy` in `WatchLink` takes the sound out of
  them and writes it as one file, without converting it.
- `Watch/Carrier.swift` keeps the files (`Trunk`), plays them (`SoundPlayer`)
  and notes how far the user got; `Luggage` in `WatchLink` is what the
  watch knows of them. The iPhone is told when it is near again, and tells
  the server.

A newer watch reaches the server without the iPhone. These are the
watches that are `arm64` (Series 9 and later, Ultra 2 and later, SE 3, with
watchOS 26 or later); an older one asks the iPhone everything, as above.

- `build-core.sh --watch` builds the core of Girens for them, and
  `make-store-project.py --watch` puts it in the part of the app those
  watches run (`CORE` is set there, and nowhere else).
- A watch lets an application open no connection of its own: only what
  goes through `URLSession` reaches a server. So the core hands every
  request to the application (`girens_model::http`, `http.rs` in the
  bridge), and `SystemHttp.swift` makes them. `build-core.sh --system-http`
  builds the core for an iPhone the same way, to try it there.
- `Watch/WatchCore.swift` starts the core. Who the user is it has from the
  iPhone, once (`Passport` in `WatchLink`, `watch passport` in the probe):
  nobody signs in on a watch.
- `DirectPhone` in `Watch/Phone.swift` stands where the iPhone stood: it
  asks the iPhone while it is near, and the core when it is not. What is
  downloaded comes from the server directly (`WatchCore.carry`), and what
  is played without a copy the core plays (`Watch/WatchPlayer.swift`), as
  it does on the iPhone.
- What does not work without the iPhone: the other players, and what a
  server tells by itself over a connection that stays open, which a watch
  does not allow.

xtool does not build for a watch: Xcode does, from the project
`make-store-project.py` writes, so the watch gets its app from the App
Store or TestFlight with the one for the iPhone. Without a watch at hand:

- `ci/watch-tests.sh` (on a Mac; the pipeline runs it) tries the pages on a
  made-up iPhone and keeps a picture of each.
- `ci/watch-link-test.sh` has the simulator of a watch talk to Girens in the
  simulator of an iPhone.
- On an iPhone with the probe (`MacProbe.swift`), `watch <question>` asks
  what the watch would ask, of the real server: `watch state`,
  `watch control here pause`, `watch shelf`, `watch passport`, `watch browse [<item> [<from>]]`. `watch pack <item>` makes the
  file a watch would get of an item the iPhone has a copy of, and leaves
  it with the answers of the probe.
