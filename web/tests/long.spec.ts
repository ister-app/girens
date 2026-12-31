// Lists that are long: they are as long as they are from the start, and
// only what is in view is asked for. The server is the stand-in of
// `long-jellyfin.mjs`, which the check starts itself.

import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { serve } from "./long-jellyfin.mjs";
import { watchErrors } from "./ister";

const PORT = 8098;
let server: Awaited<ReturnType<typeof serve>>;

test.beforeAll(async () => {
    server = await serve(PORT, 150);
});
test.afterAll(() => server.close());

async function signIn(page: Page): Promise<void> {
    await page.goto("./");
    await page.getByRole("tab", { name: "Jellyfin" }).click();
    await page.getByLabel("The address of the Jellyfin server").fill(`localhost:${PORT}`);
    await page.getByLabel("Username").fill("someone");
    await page.getByLabel("Password").fill("something");
    await page.getByRole("button", { name: "Sign in to a Jellyfin server" }).click();
    await expect(page.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
}

/** The places at which parts of long lists were asked for, since the last time. */
function starts(): number[] {
    return server.asked.splice(0).map((one: { start: number }) => one.start);
}

const scrollTo = (page: Page, part: number) =>
    page.locator("#page").evaluate((element, to) => {
        element.scrollTop = (element.scrollHeight - element.clientHeight) * to;
    }, part);

test("a library goes to its end at once, and back to where it was", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    await page.waitForTimeout(500);
    starts();
    const height = await page.locator("#page").evaluate((element) => element.scrollHeight);

    await scrollTo(page, 1);
    await expect(page.locator(".bone-tile").first()).toBeVisible();
    await page.screenshot({ path: "test-results/long-bones.png" });
    await expect(page.locator(".bone-tile")).toHaveCount(0);
    await expect(page.locator(".grid .tile").last()).toBeInViewport();
    // Only what is at the end, and the page is as long as it was.
    expect(starts().every((start) => start >= 4800)).toBe(true);
    expect(await page.locator("#page").evaluate((element) => element.scrollHeight)).toBe(height);
    // Few tiles are on the page.
    expect(await page.locator(".grid .tile").count()).toBeLessThan(150);
    await page.screenshot({ path: "test-results/long-end.png" });

    await scrollTo(page, 0.5);
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    await expect(page.locator(".bone-tile")).toHaveCount(0);
    const tile = page.locator(".grid .tile a.open").nth(31);
    // In the middle of the view: a click on what is out of view would scroll to it first.
    const at = await page.locator("#page").evaluate((element) => element.scrollTop);
    await tile.click();
    await expect(page.locator("article.item")).toBeVisible();
    await page.goBack();
    await expect.poll(() => page.locator("#page").evaluate((element) => element.scrollTop)).toBe(at);
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    // The stand-in has no pictures.
    expect(errors.filter((one) => !one.includes("404"))).toEqual([]);
});

test("a playlist has all of its lines", async ({ page }) => {
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Playlists" }).click();
    await page.locator(".tile a.open").first().click();
    await expect(page.locator(".tracks li .name").first()).toBeVisible();
    await page.waitForTimeout(500);
    starts();
    await scrollTo(page, 1);
    await expect(page.locator(".tracks li").last().locator(".digit")).toHaveText("1234");
    expect(starts().every((start) => start >= 1100)).toBe(true);
    await page.screenshot({ path: "test-results/long-playlist.png" });
});

test("a remote walks on into what is not there yet", async ({ page }) => {
    await signIn(page);
    await page.goto("./?tv");
    await expect(page.locator("html[data-tv]")).toBeAttached();
    await page.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    await page.locator(".grid .tile a.open").first().focus();
    // Faster than the server answers, for more than a page.
    const column = () => page.evaluate(() => Math.round(document.activeElement!.getBoundingClientRect().left));
    const left = await column();
    for (let row = 0; row < 40; row++) {
        await page.keyboard.press("ArrowDown");
        await page.waitForTimeout(30);
        expect(await page.evaluate(() => !!document.activeElement?.closest(".grid"))).toBe(true);
    }
    expect(Math.abs((await column()) - left)).toBeLessThan(30);
    await expect(page.locator(".bone-tile")).toHaveCount(0);
    // What came took the remote over.
    expect(await page.evaluate(() => !!document.activeElement?.closest(".tile"))).toBe(true);
    const href = await page.evaluate(() => document.activeElement!.getAttribute("href"));
    await page.screenshot({ path: "test-results/long-tv.png" });
    await page.keyboard.press("Enter");
    await expect(page.locator("article.item")).toBeVisible();
    await page.waitForTimeout(500);
    await page.keyboard.press("Escape");
    await expect.poll(() => page.evaluate(() => document.activeElement?.getAttribute("href")), { timeout: 8000 }).toBe(href);
});
