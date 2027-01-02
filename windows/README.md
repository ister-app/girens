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

It also makes the package for the Microsoft Store, `windows\dist\store\Girens_<version>.0_x64.msixupload`, which a release hands to the Store (see below). `Girens\Package.appxmanifest` says what Windows is told about it; its version follows `Cargo.toml`, and its pictures in `Girens\Assets` are drawn from the icon by `logos.sh`. The package is not signed, as the Store does that. To try it before it is handed in, sign the `.msix` in the `_Test` folder next to it with a certificate of your own that has the publisher of the manifest as its subject and that the computer trusts (`New-SelfSignedCertificate`, `signtool sign /fd SHA256`), and install it with `Add-AppxPackage`.

## The Microsoft Store

A release hands the package to the Store by itself (the job `msstore` of `.github/workflows/deliver.yml`, with `ci/msstore.py`): one submission with the package, the page and what is new in the version, which comes out once it is certified. Age rating, price and where it is for sale stay as they were set in [Partner Center](https://partner.microsoft.com/dashboard).

The page is `windows\store\<language>\`: `description.txt`, `features.txt` and `keywords.txt` (a line each for the last two, at most 20 and 7), and the screenshots, `*.png` of 1366 by 768 or larger, at most 10, in the order of their names. What is not there stays as it is in the Store: a language without pictures keeps its screenshots. `pictures.ps1` takes the pictures: a debug build walks through a few pages in each language and writes its window to that folder (the steps `inside` and `shot` of `Debugging.cs`), with what the server shows that Girens is signed in to on that computer. The ones that are there were taken against the server of `ci/ister-stack`, whose media were made for it.

`ci/msstore.py show` prints the page as the Store has it, and `ci/msstore.py check` tells whether the Store takes the key. Run Deliver by hand with `msstore-check` for the same from the pipeline, with `msstore-listing` to bring only the page up to date, and with a tag and `msstore` to hand in the package of that release again.

What the pipeline reaches the Store with:

- In Partner Center, Account settings, Tenants: a Microsoft Entra tenant, tied to the account.
- In Partner Center, Account settings, User management, Microsoft Entra applications: an application with the role Manager, and a key for it ("Add new key"), which is shown once.
- In the repository on GitHub, the secrets `MSSTORE_TENANT_ID`, `MSSTORE_CLIENT_ID` and `MSSTORE_CLIENT_SECRET` (the tenant, the application and its key), and the variable `MSSTORE_PRODUCT_ID`, which is what the Store calls the app: the last part of its address there.

The key ends after two years at most, on the date Partner Center shows with it. From then on Deliver warns that it cannot reach the Store: make a new key and put it in `MSSTORE_CLIENT_SECRET`. A submission that was made or changed by hand in Partner Center and not handed in has to be thrown away there before the pipeline can make its own.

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

"I have no server" where a server is added, and "Help the Server Transcode" in the settings, only show in an app that came with an Ister server program (`Views\LocalServer.cs`). A release build carries one: `build-server.ps1` builds the server from the commit in `ci\pins.env`, fetches PostgreSQL and builds FFmpeg from source (with MinGW, in MSYS2), into `Girens\native\ister-server`, which the project copies next to the program as the folder `ister-server`. A debug build does not build it, and uses what an earlier build left there; `dotnet build -p:Server=true` builds it for a debug build too. `GIRENS_ISTER_SERVER=<path of the program>` has the app use another one, and the step `sign-in local` shows the questions without any. A server that other devices may reach listens on the network, which Windows asks about once. While the server runs, or the computer helps one, closing the window only hides it (`Background.cs`): an icon in the notification area, asked of the shell with `Shell_NotifyIcon`, opens the window again and quits; the steps `close`, `tray open|menu|quit`, `background on|off` and `local-stop` try it.

## Not there yet

- HDR output is on trial: it was only tried on a screen without HDR, where mpv does make the swap chain as asked.

- A package for winget; there is the zip, and the package for the Store.
- Reading an e-book aloud with the sound that comes with it.
- Backing up the photos of the computer by itself.
