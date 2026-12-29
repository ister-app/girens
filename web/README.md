# Girens in the browser

The same Girens, as a page: a Vue application around the core the other
applications use (`crates/girens-bridge`), compiled to WebAssembly. Nothing
runs on a server of its own; the page talks to plex.tv, a Plex server or an
Ister server straight from the browser, and `dist/` can be put on any static
host, in any folder.

## Building

    npm install
    npm run core      # the Rust core → src/core/pkg (see build-core.sh)
    npm run texts     # po/*.po → src/i18n/catalogs
    npm run dev       # http://127.0.0.1:5183
    npm run build     # type check, then dist/

`npm run core` needs a Rust toolchain with the target
`wasm32-unknown-unknown` and `wasm-bindgen` of the version in `Cargo.lock`.

## How it is put together

- `src/core/bridge.ts` starts the core once; every screen calls its methods
  (`src/core/pkg/girens_bridge.d.ts` lists them, generated from the Rust).
- `src/core/host.ts` is what the core asks of the page: settings, tokens and
  the accounts are kept in `localStorage`, for this site only.
- `src/core/player-engine.ts` stands in for mpv: one `<video>` element, with
  hls.js for an Ister server and dash.js for what a Plex server converts.
- `src/stores` hold what several screens share (who is signed in, what
  plays); `src/views` are the screens, `src/components` their parts.
- Looks are plain CSS: `src/styles/tokens.css` has every colour and size,
  each component its own scoped rules. Menus, dialogs, sliders and tabs are
  those of Reka UI, which brings behaviour and accessibility but no looks.
- Texts are written in English and looked up as gettext does. The
  translations of the desktop application are reused; what only the page
  says is in `src/i18n/extra/<language>.json` (`node
  scripts/missing-texts.mjs nl` lists what is missing).

## On a television

The page has a second look, for a screen that stands far off and a remote
with four arrows: larger, with a menu of icons at the side, and what the
remote is on told above the rows. It shows by itself in the browser of an
LG television (webOS) or a Samsung one (Tizen), with `?tv` in the address
(`?tv=0` for the usual look), and as a choice in the preferences of any
browser.

- `src/core/tv.ts` knows whether the page shows this way and sets `data-tv`
  on the root; the rules of a part for it are in the styles of that part,
  under `:root[data-tv]`, and the sizes in `src/styles/tv.css`.
- `src/core/spatial.ts` walks the page with the arrows. Left and right
  lead to what stands straight beside the remote, and to nothing where
  there is none: never to a tile of another row. Up and down lead to the
  nearest line of things, and in it to what stands straight above or
  below, or else to what is least far aside. A few attributes tell it
  more: `data-tv-start` (where the remote starts on a page, or in a part
  of it), `data-tv-row` (a row that is entered where it was left),
  `data-tv-group` (a part of the page: the menu, the page, the bar of what
  plays, the two lists of the preferences; the arrows stay in a part, and
  where it ends they cross to the part beside it, which is entered where
  it was left), `data-tv-box` (what is found in another place than it
  shows: the handle of a bar over the whole bar, an episode or a track
  over its whole line) and `data-tv-hold` (what gets a `tv-hold` event
  when OK is held: its menu). Parts hear the other keys of a remote (back,
  play, pause) with `onRemoteKey`.
- The remote is never on nothing: a page without anything to go to leaves
  it in the menu, and when what it was on is taken away (the bar after
  "stop") it goes back to where it was on the page.
- A line of a list (an episode, a track) is one thing to the remote: OK
  plays it and holding OK opens its menu. The small links under a tile are
  passed over.
- A television signs in with a code that is typed on another device:
  to plex.tv, to an Ister server and to a Jellyfin server alike.
- `src/core/plays.ts` knows what a television plays as it is in a file: for
  one of LG a list by the version of webOS (the one Jellyfin keeps), with
  what the television answers about HDR and Dolby Vision. The page tells it
  to the player as `played-video` (`hevc:10`: with the most bits a colour),
  `played-sound` and `played-containers`. A browser on a
  computer tells what it says it can be fed in short files, which is how
  a stream reaches it; one that cannot be fed tells nothing, and is left
  to try. Where the page tells it, media plays as it is from the first
  time on. Text subtitles the page draws itself, over the video. "What this screen plays" in
  the preferences shows all of it, with what the browser answers about
  every format.
  A player that tells this gets from a server only what it plays: of an
  Ister server the file as it is in fragmented MP4, with only the sound
  converted where that is what it lacks; of a Jellyfin server a stream that
  keeps the video and converts the sound; of a Plex server the file, or
  else what the server converts. On such a television media plays as it is
  from the first start, until the user turns that off.
- `webos/build.sh` makes the package for an LG television
  (`webos/dist/*.ipk`). The browser of a television is some years old, so
  that page is built for it: `./build-core.sh --plain` (the core without
  what WebAssembly got later) and `vite build --mode television` (for
  Chromium 87, that of webOS 22, into `dist-television/`). `src/core/old.ts`
  adds the few functions such a browser lacks. Installing on a television
  asks for its developer mode and LG's tools: `ares-setup-device`, then
  `ares-install webos/dist/*.ipk` and `ares-launch nl.g4d.girens`.

## What a server has to allow

A browser only lets a page talk to a server that allows it.

- plex.tv and Plex servers allow any page.
- An Ister server allows any page to ask, but only pages of its own host
  (any port, http or https) to listen for changes over a websocket. The
  page is meant to be served from the host of the server, where that just
  works; elsewhere its origin has to be in
  `app.ister.server.websocket.allowed-origins`, or what follows changes
  live (what plays elsewhere, watching along) stays silent.
- Its sign-in provider must accept the address of the page as a place to
  come back to.

What a browser cannot do is left out: keeping copies for offline use,
uploading or backing up photos, and passing sound through untouched. What a
browser cannot decode (HEVC in some, DTS, TrueHD) is converted by the
server, as long as "Play media as it is" is off.

## Checking

    npm run dev &     # on localhost, the host of the test server
    npx playwright test

runs the screens in a headless browser against the Ister server at
`GIRENS_TEST_ISTER` (default `localhost:8080`, user and password `ister`,
the development stack). `GIRENS_TEST_PLEX=https://…` also checks that a Plex
server answers a page; `GIRENS_TEST_PAGE` points the checks at another
address, such as a build.
