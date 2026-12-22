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
