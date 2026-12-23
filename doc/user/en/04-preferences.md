---
description: "The preferences of Girens: how it looks, how it plays, and the accounts that are signed in."
---

# Preferences

**Preferences**, at the bottom of the list on the left, is where Girens is set up for this device.

![The preferences in a browser](../images/en/settings.png)

- **Colour scheme**: light, dark, or what your system is set to.
- **Play media as it is**: the server sends a file as it is, without converting it first. That is the best picture and sound, but not every browser or device plays every file; leave it off when something does not play.
- **Prefer music clips**: where a track has a clip, play that.
- **Account**: who is signed in. **Accounts** adds another account or goes to one, and **Sign out** forgets this one on this device.

The applications have more, each what fits its device: the languages you prefer for sound and subtitles, how many episodes of a show are kept for offline use, and on Linux whether surround sound goes to a receiver as it is in the file.

**Devices** lists where your account is signed in, and **Server** is for whoever manages an Ister server.

## Managing an Ister server

Who manages an Ister server finds the libraries, the users and what the server is busy with under **Server**. The activity follows the server live: the work of each node, what is being converted and for how far, and what waits.

A server that tells what went wrong on it also has **Diagnostics**:

- **Failed work**: what the server gave up on after trying a few times, with the reason. Try it again once the cause is solved, or throw it away.
- **Incomplete in the libraries**: films and shows without details or pictures, files that were never looked into, and titles that are in a library twice. The server can try each of them again.
- **What the upkeep found**: files nothing refers to, files that are gone, and when the nightly jobs last ran.
- **A file**: type the path of a file as the server sees it to read why it is or is not in a library, how its conversion stands, and to have its directory checked for files that are gone. For a film or an episode, **File on the server…** in its menu shows the same.
- **Settings of the nodes**: what each node really runs with and where each value comes from. Secrets are hidden.

None of this is there for a Plex or Jellyfin server.
