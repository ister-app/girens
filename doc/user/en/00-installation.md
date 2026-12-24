---
description: Where to get Girens, the media player for Plex, Ister and Jellyfin servers, for Linux, Android, Windows, a Mac, an iPhone or iPad, and a browser.
---

# Installing Girens

Girens plays the films, shows and music of your own media server: a Plex, an Ister or a Jellyfin server. It is the same Girens everywhere, with an interface made for each kind of device.

| For | Where |
|---|---|
| Linux | [Flathub](https://flathub.org/apps/nl.g4d.Girens) |
| Android | The apk of the [latest release](https://github.com/ister-app/girens/releases/latest) |
| Windows 10 and 11 | The Microsoft Store, or the zip of the latest release |
| A Mac | The App Store, or the disk image of the latest release |
| iPhone and iPad | The App Store |
| A browser | [girens.ister.app](https://girens.ister.app) |

## Linux

Install Girens from [Flathub](https://flathub.org/apps/nl.g4d.Girens), in the software centre of your desktop or with:

```sh
flatpak install flathub nl.g4d.Girens
```

Every release also has the file `nl.g4d.Girens.flatpak`, to install without Flathub.

## Android

Download `Girens-<version>-android.apk` from the latest release and open it. Android asks once whether your browser may install applications.

The same apk runs on a television or a box with Android TV or Google TV, where Girens is worked with the remote.

## Windows

The zip needs nothing installed: unpack it anywhere and start `Girens.exe`.

## A Mac

Open the disk image and drag Girens to Applications. It is for a Mac with Apple's own processor and macOS 15 or newer.

## A browser

Nothing to install: open [girens.ister.app](https://girens.ister.app). The page talks to your server straight from your browser; nothing of yours passes through another server.

Whoever runs an Ister server can serve the page beside it, from the image `ghcr.io/ister-app/girens`. A browser cannot keep copies for offline use; for that, use one of the applications.
