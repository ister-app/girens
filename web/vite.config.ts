import { defineConfig } from "vite";
import type { Plugin } from "vite";
import vue from "@vitejs/plugin-vue";
import { readFileSync } from "node:fs";
import { fileURLToPath, URL } from "node:url";

// A key picture of H.264 that comes without the settings it is read with
// (the PPS) is given the ones in force. hls.js tells them to the browser
// once, at the start, and the browser puts those before every key picture
// that brings none: stale ones, in a film that changes them as it goes
// (the quantisation of a Blu-ray does, every second or so). A television
// then shows such a picture and what follows it wrongly for a moment.
const KEY_PICTURE = `          VideoSample.key = true;
          VideoSample.frame = true;
          break;
        // SEI
`;
const WITH_SETTINGS = `          VideoSample.key = true;
          VideoSample.frame = true;
          if (track.sps && track.pps && !VideoSample.units.some(one => one.type === 8)) {
            VideoSample.units.push({ data: track.sps[0], type: 7 }, { data: track.pps[0], type: 8 });
          }
          break;
        // SEI
`;
function settingsWithKeyPictures(): Plugin {
    return {
        name: "girens-settings-with-key-pictures",
        enforce: "pre",
        transform(code, id) {
            if (!/hls\.js\/dist\/hls\.mjs/.test(id)) return undefined;
            // Not found after an update of hls.js: look at it again rather than lose it unseen.
            if (code.split(KEY_PICTURE).length !== 2) throw new Error("hls.js no longer reads a key picture as it did: see vite.config.ts");
            return { code: code.replace(KEY_PICTURE, WITH_SETTINGS), map: null };
        },
    };
}

const version = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8")).version;

// `--mode television` builds the page for the browser of a television,
// which is some years old: with the core of `build-core.sh --plain`, and
// written for the Chromium of webOS 22, into `dist-television`.
export default defineConfig(({ mode }) => {
    const television = mode === "television";
    const source = (path: string) => fileURLToPath(new URL(path, import.meta.url));
    return {
        // Served from any folder: every address in the build is relative.
        base: "./",
        plugins: [vue(), settingsWithKeyPictures()],
        // Read as it is, so that the above reaches it while developing too.
        optimizeDeps: { exclude: ["hls.js"] },
        define: { __APP_VERSION__: JSON.stringify(version) },
        resolve: {
            alias: [
                ...(television ? [{ find: "@/core/pkg/girens_bridge", replacement: source("./src/core/pkg-plain/girens_bridge") }] : []),
                { find: "@", replacement: source("./src") },
            ],
        },
        // The players of streams are large, and only fetched when one plays.
        build: {
            target: television ? "chrome87" : "es2022",
            outDir: television ? "dist-television" : "dist",
            chunkSizeWarningLimit: 900,
        },
        // On the IPv4 side of `localhost`: a browser that looks there first (as
        // Firefox does) finds nothing when only the IPv6 side listens.
        server: { host: "127.0.0.1", port: 5183, strictPort: true },
        preview: { host: "127.0.0.1", port: 5183, strictPort: true },
    };
});
