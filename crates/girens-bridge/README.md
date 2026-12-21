# girens-bridge

`girens-core` holds everything of Girens that is not interface, but it lives on one thread and speaks Rust. This crate puts it on a thread of its own and gives it a face other languages can call from any thread: a `Bridge` with `async` calls, plain records for what it returns, and events for what happens by itself. [UniFFI](https://mozilla.github.io/uniffi-rs/) turns that into Swift, and [uniffi-bindgen-cs](https://github.com/NordSecurity/uniffi-bindgen-cs) into C#.

## What the application brings

`Bridge.start` takes four things the core cannot know by itself:

- `SettingsStore`: reads and writes settings as text (UserDefaults, the registry). The keys and their defaults are those of `data/nl.g4d.Girens.gschema.xml`; a key that was never written reads as its default.
- `KeyStore`: keeps the tokens of the servers (Keychain, Credential Locker). Tokens never come out of the bridge in any other way.
- `Device`: how much room a disk has left.
- `Listener`: hears the events. They come on the thread of the core: hand them to the main thread before touching the interface.

There is one `Bridge` in a process. Call `prepare` once after `start`, and `shutdown` before leaving.

## Video

Sound plays by itself. For the picture the player hands over mpv in `PlayerEvent.MpvCreated`: an `mpv_handle *` on which the application makes a render context (`mpv_render_context_create`) for its own view, as `src/player/render.rs` does for GTK.

## Trying it

`examples/cli.rs` is a player without windows that reads commands from standard input; its head lists them.

```bash
cargo run -p girens-bridge --example cli
```

## Bindings for Swift

```bash
build-aux/swift-bindings.sh            # into bindings/swift
```

That writes the Swift file, the C header and the module map, and has Swift check them together with `examples/swift/Example.swift` when a Swift compiler is installed. An application links them with the library that `cargo build -p girens-bridge --release` makes.
