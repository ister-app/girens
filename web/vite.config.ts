import { defineConfig } from "vite";
import vue from "@vitejs/plugin-vue";
import { readFileSync } from "node:fs";
import { fileURLToPath, URL } from "node:url";

const version = JSON.parse(readFileSync(new URL("./package.json", import.meta.url), "utf8")).version;

export default defineConfig({
    // Served from any folder: every address in the build is relative.
    base: "./",
    plugins: [vue()],
    define: { __APP_VERSION__: JSON.stringify(version) },
    resolve: {
        alias: { "@": fileURLToPath(new URL("./src", import.meta.url)) },
    },
    // The players of streams are large, and only fetched when one plays.
    build: { target: "es2022", chunkSizeWarningLimit: 900 },
    // On the IPv4 side of `localhost`: a browser that looks there first (as
    // Firefox does) finds nothing when only the IPv6 side listens.
    server: { host: "127.0.0.1", port: 5183, strictPort: true },
    preview: { host: "127.0.0.1", port: 5183, strictPort: true },
});
