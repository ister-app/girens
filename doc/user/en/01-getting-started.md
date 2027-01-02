---
description: Sign in to a Plex, Ister or Jellyfin server with Girens and find your way around the home page.
---

# Getting started

The first time Girens opens, it asks where your media are. Choose the kind of server at the top.

![The page to sign in on, with a tab for each kind of server](../images/en/sign-in.png)

## Plex

**Sign in on plex.tv** opens a page of plex.tv in your browser, which also works with two-factor authentication. Girens shows a short code as well, to type at [plex.tv/link](https://plex.tv/link) on another device. A username and password can be typed in Girens itself. With a Plex Home you then choose the profile to use.

## Ister

Type the address of your server, such as `media.example.com`. Your browser opens the page your server signs you in with; once that is done, Girens goes on by itself.

### No server yet

Girens for Linux, Windows and a Mac comes with an Ister server of its own. Under **I have no server**, choose **Set Up**, and Girens starts one on your computer. It asks for:

- **Your account**: a username and a password of at least 8 characters. You are the administrator of this server, and sign in with this on every device.
- **The server**: its name, and whether other devices may use it. Switched off, only this computer reaches it. Switched on, the televisions, phones and computers in your home sign in at the address Girens shows under the preferences.
- **Your media**: the folders with your films, series, music, books, comics and photos. A kind you leave empty gets no library.
- **Posters and descriptions**: these come from [themoviedb.org](https://www.themoviedb.org), with a free key of your own. Without one your films and series are there, without posters.

Everything stays on your computer: the server, its database and what it converts for playing. The server runs for as long as Girens runs, also after you close its window: Girens then stays in the background, with an icon in the system tray or the menu bar (see [Preferences](04-preferences.md)). Quit Girens to stop the server; it is there again the next time you open Girens. The first start takes about a minute.

What you chose here can be changed later, under **Server** in the preferences; on Windows and a Mac that is **This Computer** in the settings.

A television has no browser. There Girens shows a QR code to scan with your phone, and a code to type on another device: for plex.tv at plex.tv/link, for an Ister server at the page it names. Girens goes on once you have signed in there.

## Jellyfin

Type the address of your server, with your username and password. Where the server has Quick Connect switched on, Girens can show a code instead, to approve on a device that is signed in already.

## The home page

After signing in you see what you were in the middle of, and what was added last to each library.

![The home page: what to continue, and each library in a row](../images/en/home.png)

On the left are the libraries of the server. At the top is the field to search in, and beside it the account you use. Several accounts can be signed in next to each other, also of different kinds: choose another one there.

In a narrow window, as on a phone, the list of libraries is behind the button at the top left.

![The home page in a narrow window](../images/en/phone-home.png)
