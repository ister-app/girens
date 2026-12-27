# Girens for Windows

The same core as the desktop application (`crates/girens-core`, through `crates/girens-bridge`), with an interface in C# and WinUI 3 (Windows App SDK). mpv plays, and draws the video itself with Direct3D on a swap chain the interface shows in a `SwapChainPanel`, so the controls lie over it.

For Windows 10 (version 2004) and later, on x64.

## Building

On Windows, with:

- the [.NET SDK](https://dotnet.microsoft.com/download) 11 or later,
- [Rust](https://rustup.rs) for the `x86_64-pc-windows-msvc` target,
- the C++ build tools of Visual Studio 2022 ("Desktop development with C++"), for the linker and `lib.exe`.

```powershell
cd windows\Girens
dotnet build -c Debug
bin\Debug\net11.0-windows10.0.26100.0\win-x64\Girens.exe
```

The build first runs `build-core.ps1`, which fetches libmpv, builds the core for Windows and writes the C# file to call it with (`Girens\Generated\girens_bridge.cs`, by [uniffi-bindgen-cs](https://github.com/NordSecurity/uniffi-bindgen-cs)). `-p:SkipCore=true` skips that when only the interface changed.

libmpv and FFmpeg come ready-made from the [mpv builds for Windows](https://github.com/shinchiro/mpv-winbuild-cmake) of shinchiro.

`package.ps1` makes what is handed out: the release build with .NET and the Windows App SDK in it, as a folder and a zip in `windows\dist`. Nothing needs to be installed to run it.

It also makes the package for the Microsoft Store, `windows\dist\store\Girens_<version>.0_x64.msixupload`, which is uploaded in [Partner Center](https://partner.microsoft.com/dashboard). `Girens\Package.appxmanifest` says what Windows is told about it; its version follows `Cargo.toml`, and its pictures in `Girens\Assets` are drawn from the icon by `logos.sh`. The package is not signed, as the Store does that. To try it before it is uploaded, sign the `.msix` in the `_Test` folder next to it with a certificate of your own that has the publisher of the manifest as its subject and that the computer trusts (`New-SelfSignedCertificate`, `signtool sign /fd SHA256`), and install it with `Add-AppxPackage`.

## How it fits together

- `Hub.cs` starts the core once for the process; `Stores.cs` is where its settings and tokens are kept (the tokens encrypted for the Windows account, with DPAPI). All of it is in `%LOCALAPPDATA%\Girens`, in the folder of the package (`%LOCALAPPDATA%\Packages\GerbenDroogers.Girens_…\LocalState`) when installed from the Store, or in `GIRENS_DATA_DIR`.
- `AppModel.cs` holds what the pages show and hears the events of the core; the files in `Views\` are the pages. The interface is written in C#, not in XAML.
- `Mpv.cs` and `Views\VideoSurface.cs` are the few calls to mpv itself, by the handle the core hands over: where to draw the video. mpv has no window there to find the screen by, so with "HDR output" in the settings `VideoSurface.cs` asks Windows what the screen shows and has mpv make a swap chain of ten bits with the curve of HDR10 for one that is set to HDR. `girens.log` then tells what the screen said and what mpv made.
- `Texts.cs` reads the texts. Most are those of the Android app (`android/app/src/main/res/values*/strings.xml`, built in as they are); what only Windows says is in `Girens\Strings`.
- `MediaKeys.cs` tells Windows what plays, for the media keys and the volume flyout; `Taskbar.cs` shows downloads on the taskbar button.

What goes wrong is written to `girens.log` in the data folder.

## Trying things out

A debug build does what `GIRENS_DEBUG_DO` says, as `step@seconds;…`, for example `size 1180x760@1;go library 2@5;play-newest 2 1@8`: see `Debugging.cs` for the steps. `GIRENS_DEBUG_ERRORS=1` writes every error to the log, also the ones that are dealt with, and `GIRENS_LANGUAGE=nl` shows the app in another language than Windows is in.

`GIRENS_DEBUG_HDR=1000` has a debug build take the screen for one that shows HDR up to 1000 nits, and `GIRENS_DEBUG_MPV_LOG=<file>` writes the log of mpv to that file.

## Not there yet

- HDR output is on trial: it was only tried on a screen without HDR, where mpv does make the swap chain as asked.

- A package for winget; there is the zip, and the package for the Store.
- Reading an e-book aloud with the sound that comes with it.
- Backing up the photos of the computer by itself.
