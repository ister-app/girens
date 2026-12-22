import { defineConfig } from "@playwright/test";

// The checks run against a server that is already there: the page from
// `npm run dev`, and the Ister server of `GIRENS_TEST_ISTER`. Both are on
// the host `localhost`, as the page and its server are where they run for
// real: an Ister server only lets pages of its own host listen for changes.
export default defineConfig({
    testDir: "tests",
    timeout: 90_000,
    workers: 1,
    reporter: "list",
    use: {
        baseURL: process.env.GIRENS_TEST_PAGE ?? "http://localhost:5183/",
        viewport: { width: 1360, height: 860 },
        screenshot: "only-on-failure",
    },
});
