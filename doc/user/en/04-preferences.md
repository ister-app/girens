---
description: "The preferences of Girens: how it looks, how it plays, and the accounts that are signed in."
---

# Preferences

**Preferences**, at the bottom of the list on the left, is where Girens is set up. Every application of Girens has the same groups, in the same order; each shows only what there is on that device and for that server.

![The preferences in a browser](../images/en/settings.png)

- **Playback**
    - **Play media as it is**: the server sends a file as it is, without converting it first. That is the best picture and sound. Girens looks at every file first: what this device does not play of it, only the sound for one, is converted, and the rest stays as it is. In a browser, on a television, on Android with its own player and on Apple devices this is on until you turn it off; on Linux and Windows you turn it on yourself.
    - **Resolution when converting**: how large the picture is that the server converts to, on a server that leaves the choice to you.
    - **Play with the player of Android** (Android only): the player of the system plays instead of the one of Girens. It hands the video straight to the screen, which a television needs for 4K and HDR, so a television starts with it. What it cannot play, the player of Girens still plays.
    - **Prefer music clips**: where a track has a clip, play that.
    - **Skip intros**: go past the intro of an episode without asking.
    - On Linux and Windows also whether surround sound goes to a receiver as it is in the file, and whether a video the server converts keeps all channels of its sound instead of stereo.
    - **HDR output (on trial)** (Windows only): draws the video in HDR on a screen that Windows is set to show it on. Dolby Vision is shown as HDR10. It has not been tried on many screens yet; turn it off when the picture looks wrong.
- **Language and subtitles**: the languages you prefer to hear and to read, the most wanted first, and whether subtitles stay away when you understand what is spoken. An Ister server keeps these with your account, so they are the same on every device.
- **Sleep timer** (the applications): pauses playback by itself, after a while or after what plays, also by itself at night.
- **This device**: how Girens looks here: light, dark, or what your system is set to. On a phone also the backup of your photos.
- **Sharing and devices**: who sees what you play and who may control it, and **Your devices**: where your account is signed in. A device can be renamed, and removing one signs it out.
- **Account**: who is signed in. **Accounts** adds another account or goes to one, and **Sign out** forgets this one on this device, after asking whether you are sure.
- **Server management**: for whoever manages an Ister server; see below.
- **About**: the version of Girens, where to report a problem, and where the server gets what it knows from.

What plays on your other devices, to steer it or to take it over, is not in the preferences: it has a place of its own, **Now playing**. So have the downloads in the applications.

## Letting your computer help the server

Converting video is heavy work, and a small server is slow at it. Girens for Linux, Windows and a Mac can lend an Ister server the processor of your computer: under **Server** in the preferences, or **This Computer** in the settings on Windows and a Mac, switch on **Help the Server Transcode**. While Girens runs, the server then has your computer convert video, for you and for everybody else who watches.

If you manage the server, your computer takes part at once. Otherwise it waits until somebody who manages it lets your computer in; the row tells where it stands. Your computer only makes connections itself, so it works from behind any router, and nothing on it is shared. Switch it off again to take your computer out.

## Girens in the background

While Girens runs a server on your computer, or your computer helps a server, closing the window does not end Girens: others may be watching. The window goes away and Girens keeps running, with an icon in the system tray (Windows and Linux) or the menu bar (a Mac) that tells so. Click the icon on Windows or Linux, or choose **Open Girens** from its menu, to get the window back. **Quit Girens and Stop the Server** in that menu ends Girens for real, and so does **Quit** in the menu of Girens on Linux and a Mac. What was playing on the computer itself stops when the window closes; on a Mac music goes on, as it always does there.

When the server stops and the computer no longer helps, the icon goes and a hidden window comes back.

On Linux the icon needs a desktop with a system tray: KDE has one, GNOME needs an extension for it. GNOME lists Girens among its background apps instead, where it can be ended too.

To have closing the window end Girens and the server with it, switch off **Keep Running in the Background**, next to the settings of the server or of helping.

## Managing an Ister server

Who manages an Ister server finds the libraries, the users and what the server is busy with under **Server management** in the preferences. The activity follows the server live: the work of each node, what is being converted and for how far, and what waits.

Under **Computers That Help** are the computers that were added to convert video for the server. One that somebody else added waits there until you let it in, and any of them can be removed.

A server that tells what went wrong on it also has **Diagnostics**:

- **Failed work**: what the server gave up on after trying a few times, with the reason. Try it again once the cause is solved, or throw it away.
- **Incomplete in the libraries**: films and shows without details or pictures, files that were never looked into, and titles that are in a library twice. The server can try each of them again.
- **What the upkeep found**: files nothing refers to, files that are gone, and when the nightly jobs last ran.
- **A file**: type the path of a file as the server sees it to read why it is or is not in a library, how its conversion stands, and to have its directory checked for files that are gone. For a film or an episode, **File on the server…** in its menu shows the same.
- **Settings of the nodes**: what each node really runs with and where each value comes from. Secrets are hidden.

From Diagnostics a directory can also be checked for files that are gone, chosen from a list.

### More for who manages the server

- **Fetch details again**, in the menu of a film, show, episode, artist, album or track: the server throws away what it tells about that one item, with its pictures, and fetches it anew.
- **Choose artwork** also takes a picture of your own (**Upload a picture…**, a JPEG, PNG or WebP of at most 20 MB) and, for a film or an episode, what the video shows at a moment you name (**Take from the video…**). A picture you added can be removed again.
- **Photo folders**: who each folder of the photos is for: one user, everybody or nobody.
- **Look for new podcast episodes** has the server ask every podcast for what is new.
- **Upload** sends a folder from this device into a library: a show, an album under its artist, a folder full of artists. Choose the directory it goes to, the folder, and what it is called on the server. **Show What the Server Would Do** shows what the server will make of every file before anything is sent, and what it takes the top folder for; an album that shows up as an artist tells you to name the artist as the folder it goes under. Files the server would not pick up are left out. The upload goes on while you look at something else, and a connection that broke costs at most one piece.

None of this is there for a Plex or Jellyfin server.

## Views

A library of films, shows or music on an Ister server has **Views**: rules that pick what fits them, kept under a name. Films from before 1980 you have not seen, albums added this month, artists by genre. A view is made with the same rules as a playlist by rules, and can show artists, albums and shows too. It is yours, and there on every device.

The order you put a library in is kept by the server as well, so that it is the same wherever you sign in.

## Sharing an album of photos

Who owns an album of photos, or manages it, chooses under **Members** who else is in it and what they may do: look, add photos too, or also say who is in it. An album somebody else let you into has **Leave album**.
