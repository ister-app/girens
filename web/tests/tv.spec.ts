// The page as a television shows it, driven the way a remote does: with
// the arrows, OK (Enter) and back (Escape), and no pointer.

import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { ISTER, signIn, watchErrors } from "./ister";

// What the browser of an LG television calls itself.
const WEBOS =
    "Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/108.0.5359.211 Safari/537.36 WebAppManager";

test.use({ viewport: { width: 1920, height: 1080 } });

/** What the remote is on: a line that tells one place from another. */
function held(page: Page): Promise<string> {
    return page.evaluate(() => {
        const on = document.activeElement;
        if (!on || on === document.body) return "";
        const box = on.getBoundingClientRect();
        const text = (on.getAttribute("aria-label") || on.getAttribute("href") || on.textContent || "").trim();
        return `${on.tagName.toLowerCase()} ${text.slice(0, 60)} @${Math.round(box.left)},${Math.round(box.top)}`;
    });
}

async function press(page: Page, key: string, times = 1): Promise<void> {
    for (let count = 0; count < times; count++) {
        await page.keyboard.press(key);
        await page.waitForTimeout(150);
    }
}

/** Signed in as in a browser, then shown as a television does. */
async function television(page: Page): Promise<void> {
    await signIn(page);
    await page.goto("./?tv");
    await expect(page.locator("html[data-tv]")).toBeAttached();
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    // The remote starts on something of the page.
    await expect.poll(() => held(page), { timeout: 10_000 }).not.toBe("");
}

test.describe("on a television", () => {
    test.use({ userAgent: WEBOS });

    test("a code that is typed on another device signs in to Ister", async ({ page, browser }) => {
        await page.goto("./");
        await expect(page.locator("html[data-tv]")).toBeAttached();
        await expect.poll(() => held(page)).toContain("Plex");
        // To the tab of Ister, down to the address, OK to type.
        await press(page, "ArrowRight");
        await press(page, "ArrowDown");
        await press(page, "Enter");
        await page.keyboard.type(ISTER);
        await press(page, "ArrowDown");
        await press(page, "Enter");

        const code = page.locator(".code strong");
        await expect(code).toHaveText(/\S{4,}/, { timeout: 15_000 });
        const typed = (await code.textContent())!.trim();
        const where = (await page.locator(".code").evaluate((node) => node.firstChild?.textContent ?? ""))
            .trim()
            .split(" ")
            .pop()!;
        expect(where).toMatch(/\/device$/);

        // The other device: there the code is typed and the user signs in.
        const other = await browser.newContext();
        const phone = await other.newPage();
        await phone.goto(`http://${where}?user_code=${typed}`);
        await phone.locator("#username").fill(process.env.GIRENS_TEST_USER ?? "ister");
        await phone.locator("#password").fill(process.env.GIRENS_TEST_PASSWORD ?? "ister");
        await phone.locator("#kc-login").click();
        // Whether this player may: yes.
        await phone.locator("#kc-login").click();
        await other.close();

        await expect(page.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
        await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
        await expect.poll(() => held(page), { timeout: 10_000 }).not.toBe("");
    });

    test("back gives up a sign-in that waits", async ({ page }) => {
        await page.goto("./");
        await press(page, "ArrowRight");
        await press(page, "ArrowDown");
        await press(page, "Enter");
        await page.keyboard.type(ISTER);
        await press(page, "ArrowDown");
        await press(page, "Enter");
        await expect(page.locator(".code strong")).toHaveText(/\S{4,}/, { timeout: 15_000 });
        await press(page, "Escape");
        await expect(page.getByRole("tab", { name: "Ister" })).toBeVisible();
        await expect.poll(() => held(page)).not.toBe("");
    });
});

test("the arrows walk the rows of the start page and the menu", async ({ page }) => {
    const errors = watchErrors(page);
    await television(page);
    const first = await held(page);
    expect(first).toMatch(/^a /);

    // Along the row and back.
    await press(page, "ArrowRight");
    const second = await held(page);
    expect(second).not.toBe(first);
    await press(page, "ArrowLeft");
    expect((await held(page)).split(" @")[0]).toBe(first.split(" @")[0]);

    // Down a row and up again comes back to where the row was left.
    await press(page, "ArrowRight");
    await press(page, "ArrowDown");
    const below = await held(page);
    expect(below.split(" @")[0]).not.toBe(second.split(" @")[0]);
    await press(page, "ArrowUp");
    expect((await held(page)).split(" @")[0]).toBe(second.split(" @")[0]);

    // What the remote is on is told above the rows.
    await expect(page.locator(".about h1, .about h2").first()).not.toBeEmpty();

    // Left of the first tile is the menu, entered at the page that is open.
    await press(page, "ArrowLeft", 2);
    await expect(page.locator("nav a[aria-current='page']")).toBeFocused();
    // Down the menu and OK opens a library; the remote goes to its tiles.
    await press(page, "ArrowDown", 2);
    const link = await page.evaluate(() => document.activeElement?.getAttribute("href") ?? "");
    expect(link).toContain("/library/");
    await press(page, "Enter");
    await expect(page).toHaveURL(/\/library\//);
    await expect.poll(() => held(page), { timeout: 10_000 }).toMatch(/^(a|button) /);
    expect(errors).toEqual([]);
});

test("OK opens what the remote is on, and back returns to it", async ({ page }) => {
    const errors = watchErrors(page);
    await television(page);
    await press(page, "ArrowRight");
    const tile = (await held(page)).split(" @")[0];
    await press(page, "Enter");
    await expect(page.locator("article.item h1")).toBeVisible();
    // On the page of an item the remote starts on what plays it.
    await expect(page.locator("article.item [data-tv-start]").first()).toBeFocused({ timeout: 10_000 });

    await press(page, "Escape");
    await expect(page.locator("article.item")).toHaveCount(0);
    await expect.poll(async () => (await held(page)).split(" @")[0], { timeout: 10_000 }).toBe(tile);
    expect(errors).toEqual([]);
});

test("down from what plays a series are its episodes, whose menu opens when OK is held", async ({ page }) => {
    await television(page);
    await press(page, "ArrowLeft", 3);
    await expect(page.locator("nav a[aria-current='page']")).toBeFocused();
    const shows = await page.locator("nav a[href*='/library/']").filter({ hasText: /show|serie/i }).first().getAttribute("href");
    for (let step = 0; step < 12; step++) {
        if ((await page.evaluate(() => document.activeElement?.getAttribute("href"))) === shows) break;
        await press(page, "ArrowDown");
    }
    await press(page, "Enter");
    await expect
        .poll(() => page.evaluate(() => document.activeElement?.getAttribute("href") ?? ""), { timeout: 15_000 })
        .toContain("/item/show-");
    await press(page, "Enter");
    const play = page.locator("article.item [data-tv-start]").first();
    await expect(play).toBeFocused({ timeout: 10_000 });
    await expect(page.locator(".episodes li, li .still").first()).toBeVisible({ timeout: 15_000 });

    // Down, past the seasons, to the first episode: not into the menu at
    // the side, which lies that way as well.
    for (let step = 0; step < 4; step++) {
        if (await page.evaluate(() => document.activeElement?.classList.contains("still"))) break;
        await press(page, "ArrowDown");
    }
    const episode = await held(page);
    expect(episode).toMatch(/^button /);
    expect(await page.evaluate(() => !!document.activeElement?.closest("li"))).toBe(true);

    // Holding OK gives the menu of the episode; back closes it, and the
    // remote is on the episode again.
    await page.keyboard.down("Enter");
    await expect(page.getByRole("menu")).toBeVisible();
    await page.keyboard.up("Enter");
    await expect(page.getByRole("menuitem").first()).toBeFocused();
    await press(page, "Escape");
    await expect(page.getByRole("menu")).toHaveCount(0);
    await expect.poll(() => held(page)).toBe(episode);

    // And up again to what plays the series.
    await press(page, "ArrowUp", 4);
    expect(await page.evaluate(() => !!document.activeElement?.closest(".actions, .hero, header"))).toBe(true);
});

test("a film plays and stops with the remote", async ({ page }) => {
    await television(page);
    // By way of the menu to the library of films.
    await press(page, "ArrowLeft", 3);
    await expect(page.locator("nav a[aria-current='page']")).toBeFocused();
    const films = await page.locator("nav a[href*='/library/']").filter({ hasText: /movie|film/i }).first().getAttribute("href");
    for (let step = 0; step < 12; step++) {
        if ((await page.evaluate(() => document.activeElement?.getAttribute("href"))) === films) break;
        await press(page, "ArrowDown");
    }
    expect(await page.evaluate(() => document.activeElement?.getAttribute("href"))).toBe(films);
    await press(page, "Enter");
    await expect(page).toHaveURL(/\/library\//);
    // The remote goes to the first of what the library suggests: a film.
    await expect
        .poll(() => page.evaluate(() => document.activeElement?.getAttribute("href") ?? ""), { timeout: 15_000 })
        .toContain("/item/movie-");
    await press(page, "Enter");
    await expect(page.locator("article.item [data-tv-start]").first()).toBeFocused({ timeout: 10_000 });
    await press(page, "Enter");

    const video = page.locator("video");
    await expect(video).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => video.evaluate((node: HTMLVideoElement) => node.currentTime), { timeout: 30_000 }).toBeGreaterThan(0.5);
    // OK pauses, and plays again.
    await press(page, "Enter");
    await expect.poll(() => video.evaluate((node: HTMLVideoElement) => node.paused)).toBe(true);
    await press(page, "Enter");
    await expect.poll(() => video.evaluate((node: HTMLVideoElement) => node.paused)).toBe(false);
    // Right skips ahead.
    const before = await video.evaluate((node: HTMLVideoElement) => node.currentTime);
    await press(page, "ArrowRight");
    await expect.poll(() => video.evaluate((node: HTMLVideoElement) => node.currentTime), { timeout: 15_000 }).toBeGreaterThan(before + 10);
    // Back stops, and the remote is on what played it again.
    await press(page, "Escape");
    await expect(video).toHaveCount(0);
    await expect(page.locator("article.item [data-tv-start]").first()).toBeFocused({ timeout: 10_000 });
});

test("the television view is a choice in the preferences of a browser", async ({ page }) => {
    await signIn(page);
    await expect(page.locator("html[data-tv]")).toHaveCount(0);
    await page.getByRole("navigation").locator("a[href$='/settings']").click();
    const choice = page.getByRole("switch", { name: /television|tv/i });
    await choice.click();
    await expect(page.locator("html[data-tv]")).toBeAttached();
    await choice.click();
    await expect(page.locator("html[data-tv]")).toHaveCount(0);
});
