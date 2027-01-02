# Girens

Girens is a media player for [Plex](https://www.plex.tv/), [Ister](https://github.com/ister-app) and [Jellyfin](https://jellyfin.org/) servers. You can watch and listen to your music, shows and movies with this GTK app, and to the audiobooks and podcasts of an Ister server, with accounts of all kinds signed in next to each other.

All of them can be downloaded from for watching offline; what was watched that way is told to the server when it can be reached again.

## Signing in

A Plex account signs in on plex.tv in your browser, which also works with two-factor authentication. Girens shows a short code as well, to type at [plex.tv/link](https://plex.tv/link) on another device. A username and password can be entered in Girens itself, and a Plex server without a plex.tv account is reached by its address and a token. With a Plex Home you choose the profile to use.

An Ister server is signed in to by its address; the browser opens the page of its OpenID Connect provider. To stay signed in after the session in the browser has ended, Girens asks that provider for the `offline_access` scope. A provider that does not grant that to the `ister` client still works: Girens then asks to sign in again when the session has ended.

A Jellyfin server is signed in to by its address, with a username and password. Where the server has Quick Connect switched on, Girens can show a code instead, to approve on a device that is signed in already. Its movies, shows and music are there to browse, play and download; controlling other players and watching together are not there for a Jellyfin server.

Titles and descriptions of an Ister server are shown in the language of your desktop. What the server does not have in that language, such as the title of an episode that was never translated, is shown in English.

## Surround sound for a receiver

Girens decodes Dolby and DTS sound itself and plays it over as many speakers as the output of your system is set up for. With "Pass surround sound through" in the preferences it hands that sound to the output as it is in the file instead, for a receiver or soundbar to decode: Dolby Digital, Dolby Digital Plus, Dolby TrueHD, DTS and DTS-HD, and the Dolby Atmos and DTS:X they carry. A stream the server converts keeps that sound as well; with an Ister server that takes one that knows the `copyAudio` option. "Keep surround sound" asks the same of a converted stream without passing anything through, for speakers of the computer that are more than two.

The sound server only lets through the formats that are enabled for the output. In `pavucontrol` that is under Output Devices, Advanced: tick what your receiver decodes. What the output does not take, Girens decodes after all; lossless DTS is first tried as plain DTS, which older receivers and optical outputs do take.

While sound is passed through, the receiver sets the volume. Muting, another playback speed and playing along with someone else make Girens decode the sound itself for as long as they last.

On Linux Girens tells when the sound output does not take the sound as it is, with a button that sets it right: an output that turns everything into Dolby Digital itself (as a Steam Deck on a television does) is changed to the one that leaves the sound alone, the formats the receiver decodes are switched on where they were off, and other apps that keep the output busy are silenced for as long as the item plays. PipeWire only passes sound through while nothing else plays on that output.

## Why this app

Plex has a website and players of its own, and Ister has a web player. Girens adds what those lack on a Linux desktop or phone: a layout that adapts to a small screen, copies to watch without a connection, and an interface that fits in with GNOME (GTK 4 and libadwaita).

## How to install

Flatpak is the recommended installation method. You can get Girens Flatpak on Flathub.

<a href="https://flathub.org/apps/details/nl.g4d.Girens">
<img src="https://flathub.org/assets/badges/flathub-badge-i-en.png" width="190px" />
</a>

Versions that are not released yet are on the `beta` branch of Flathub:

```bash
flatpak remote-add --if-not-exists flathub-beta https://flathub.org/beta-repo/flathub-beta.flatpakrepo
flatpak install flathub-beta nl.g4d.Girens
```

### Other systems

The same Girens, with an interface made for each system on the same core:

- **Android**: the apk of the [latest release](https://github.com/ister-app/girens/releases/latest).
- **Windows 10 and 11**: the Microsoft Store, or the zip of the latest release, which needs nothing installed.
- **Mac** (Apple's own processor, macOS 15 or newer): the App Store, or the disk image of the latest release.
- **iPhone and iPad**: the App Store.
- **A browser**: [girens.ister.app](https://girens.ister.app), or the image `ghcr.io/ister-app/girens` to serve the page beside your own server.

The folders `android`, `windows`, `ios` and `web` each have a README that tells how to build theirs. The [guide](https://ister.app/girens) shows how Girens is used.

### Releases

A release is made every Monday when something changed that someone who uses Girens would notice; its version follows from the commits since the one before ([CONTRIBUTING.md](CONTRIBUTING.md)). Every night what is on `main` goes to TestFlight for whoever tests, and every push builds all the applications as artifacts of its run. The workflows are in `.github/workflows`.

## Password Storage

Girens never stores a password. The tokens it gets after signing in are kept in the
[Secret Service](https://www.freedesktop.org/wiki/Specifications/secret-storage-spec/),
so you should have something providing 
that service on your system. If you're using GNOME or KDE
this should work for you out of the box with gnome-keyring or
ksecretservice. On Windows they are kept in a file that only your Windows
account can read (DPAPI).

## How to build

```bash
flatpak-builder --user --force-clean --install-deps-from=flathub builddir nl.g4d.Girens.yaml
flatpak-builder --run builddir nl.g4d.Girens.yaml girens
```

### Working on Girens

Girens is written in Rust. The commands above build your checkout from
scratch. While developing it is quicker to build the dependencies once and
then the app itself inside the build sandbox:

```bash
flatpak-builder --user --force-clean --install-deps-from=flathub --stop-at=girens builddir-rust nl.g4d.Girens.yaml
flatpak build --share=network --filesystem=$PWD --env=PATH=/app/bin:/usr/bin:/usr/lib/sdk/rust-stable/bin builddir-rust \
  sh -c "cd $PWD && meson setup builddir-rust-meson --prefix=/app --libdir=lib -Dbuildtype=debug -Dnetwork_tests=false && ninja -C builddir-rust-meson install"
flatpak build --socket=wayland --socket=fallback-x11 --share=ipc --share=network --device=dri --socket=pulseaudio builddir-rust girens
```

`meson test -C builddir-rust-meson` (run the same way) runs the Rust tests
and Clippy.

What goes wrong is written to the log as a warning; start Girens with
`G_MESSAGES_DEBUG=all` to see the rest too.

## Update dependencies

```bash
flatpak run org.flathub.flatpak-external-data-checker nl.g4d.Girens.yaml --edit-only
```

After changing Rust dependencies (`Cargo.lock`), regenerate the list of crates
the Flatpak build downloads:

```bash
python3 build-aux/cargo-sources.py
```

The desktop apps ship the Ister server, to run one on the computer itself. Which
commit of it is `SERVER_REF` in `ci/pins.env`. To move to another one, change it
there and in the module `ister-server` of `nl.g4d.Girens.yaml`, then run
`build-aux/check-server-pin.sh`, which writes `ister-server-cargo-sources.json`
again and tells whether the three agree.
