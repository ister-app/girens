import { expect, test } from "@playwright/test";

// Whether a page may talk to plex.tv and to a Plex server at all: the core
// runs in the browser, which only lets through what the other side allows.
test("plex.tv lets a page start a sign-in", async ({ page }) => {
    await page.goto("./");
    await page.getByRole("button", { name: /plex\.tv/ }).click();
    await expect(page.getByRole("link", { name: /again/i })).toBeVisible({ timeout: 20_000 });
    const link = await page.getByRole("link", { name: /again/i }).getAttribute("href");
    expect(link).toContain("app.plex.tv/auth");
    await page.screenshot({ path: "test-results/plex-waiting.png" });
    await page.getByRole("button", { name: "Cancel" }).click();
});

test("a Plex server answers a page", async ({ page }) => {
    const server = process.env.GIRENS_TEST_PLEX;
    test.skip(!server, "GIRENS_TEST_PLEX is not set");
    await page.goto("./");
    const status = await page.evaluate(async (url) => {
        const answer = await fetch(`${url}/identity`, { headers: { Accept: "application/json" } });
        return answer.status;
    }, server!);
    expect(status).toBe(200);
});
