import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { readFileSync } from "node:fs";
import { fileURLToPath, URL } from "node:url";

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
        plugins: [vue()],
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
