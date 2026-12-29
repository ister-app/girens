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
        await expect(page.getByRole("img", { name: "Scan this with your phone to sign in" })).toBeVisible();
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

test("back on the sign-in screen leaves the application, whatever was seen before", async ({ page }) => {
    await page.addInitScript(() => {
        const host = window as unknown as { left: number; PalmSystem: { platformBack(): void } };
        host.left = 0;
        host.PalmSystem = { platformBack: () => void host.left++ };
    });
    // Pages in the history, as after signing out.
    await page.goto("./?tv");
    await expect(page.getByRole("tab", { name: "Ister" })).toBeVisible();
    await page.evaluate(() => history.pushState({ back: "/s/last", position: 5 }, ""));
    await press(page, "Escape");
    expect(await page.evaluate(() => (window as unknown as { left: number }).left)).toBe(1);
});

test("what the pointer is over shows it, until an arrow is pressed", async ({ page }) => {
    await page.goto("./?tv");
    const tab = page.getByRole("tab", { name: "Jellyfin" });
    await expect(tab).toBeVisible();
    const rim = () => tab.evaluate((node) => getComputedStyle(node).outlineStyle);
    expect(await rim()).toBe("none");
    await tab.hover();
    await page.mouse.move(...(await tab.boundingBox().then((box) => [box!.x + 20, box!.y + 15] as const)));
    await expect.poll(rim).toBe("solid");
    await press(page, "ArrowDown");
    expect(await rim()).toBe("none");
});

/** What the remote is on, without where on the screen that is. */
async function on(page: Page): Promise<string> {
    return (await held(page)).split(" @")[0];
}

/** How many tiles the row the remote is in has. */
function inRow(page: Page): Promise<number> {
    return page.evaluate(() => document.activeElement?.closest("[data-tv-row]")?.querySelectorAll(".tile").length ?? 0);
}

/** Down to a row of the start page with more than one tile in it. */
async function toFullRow(page: Page): Promise<void> {
    for (let step = 0; step < 6 && (await inRow(page)) < 2; step++) await press(page, "ArrowDown");
    expect(await inRow(page)).toBeGreaterThan(1);
}

test("the arrows walk the rows of the start page and the menu", async ({ page }) => {
    const errors = watchErrors(page);
    await television(page);
    expect(await held(page)).toMatch(/^a /);
    await toFullRow(page);
    const first = await on(page);

    // Along the row and back.
    await press(page, "ArrowRight");
    const second = await on(page);
    expect(second).not.toBe(first);
    await press(page, "ArrowLeft");
    expect(await on(page)).toBe(first);

    // Down a row and up again comes back to where the row was left.
    await press(page, "ArrowRight");
    await press(page, "ArrowDown");
    expect(await on(page)).not.toBe(second);
    await press(page, "ArrowUp");
    expect(await on(page)).toBe(second);

    // What the remote is on is told above the rows.
    await expect(page.locator(".about h1, .about h2").first()).not.toBeEmpty();

    // Left of the first tile is the menu, entered at the page that is open.
    await press(page, "ArrowLeft", 2);
    await expect(page.locator("nav a[aria-current='page']")).toBeFocused();
    // Right of the menu is the page, where it was left, from wherever in the menu.
    await press(page, "ArrowRight");
    expect(await on(page)).toBe(first);
    await press(page, "ArrowLeft");
    await press(page, "ArrowDown", 3);
    await press(page, "ArrowRight");
    expect(await on(page)).toBe(first);

    // Down the menu and OK opens a library; the remote goes to its tiles.
    await press(page, "ArrowLeft");
    await expect(page.locator("nav a[aria-current='page']")).toBeFocused();
    await press(page, "ArrowDown", 2);
    const link = await page.evaluate(() => document.activeElement?.getAttribute("href") ?? "");
    expect(link).toContain("/library/");
    await press(page, "Enter");
    await expect(page).toHaveURL(/\/library\//);
    await expect.poll(() => held(page), { timeout: 10_000 }).toMatch(/^a /);
    expect(errors).toEqual([]);
});

test("sideways an arrow stays in its line", async ({ page }) => {
    await television(page);
    await toFullRow(page);
    // At the end of a row nothing is to the right: not a tile of another
    // row, nor a button that lies further up.
    const tiles = await inRow(page);
    await press(page, "ArrowRight", tiles + 1);
    const last = await on(page);
    await press(page, "ArrowRight");
    expect(await on(page)).toBe(last);
    expect(await inRow(page)).toBe(tiles);
});

test("the preferences are walked as two lists side by side", async ({ page }) => {
    await television(page);
    await press(page, "ArrowLeft", 4);
    await expect(page.locator("nav a[aria-current='page']")).toBeFocused();
    for (let step = 0; step < 14; step++) {
        if ((await page.evaluate(() => document.activeElement?.getAttribute("href") ?? "")).endsWith("/settings")) break;
        await press(page, "ArrowDown");
    }
    await press(page, "Enter");
    const groups = page.locator(".settings .jump button");
    await expect(groups.first()).toBeFocused({ timeout: 10_000 });
    // Down the groups, and right of any of them is what they hold.
    await press(page, "ArrowDown", 2);
    await expect(groups.nth(2)).toBeFocused();
    await press(page, "ArrowRight");
    expect(await page.evaluate(() => !!document.activeElement?.closest(".settings .groups"))).toBe(true);
    // Down stays in what they hold, and left is the group that was left.
    await press(page, "ArrowDown", 3);
    expect(await page.evaluate(() => !!document.activeElement?.closest(".settings .groups"))).toBe(true);
    for (let step = 0; step < 4; step++) {
        if (await page.evaluate(() => !!document.activeElement?.closest(".settings .jump"))) break;
        await press(page, "ArrowLeft");
    }
    await expect(groups.nth(2)).toBeFocused();
    // Left of the groups is the menu, and right of that the groups again.
    await press(page, "ArrowLeft");
    await expect(page.locator("nav a[aria-current='page']")).toBeFocused();
    await press(page, "ArrowRight");
    await expect(groups.nth(2)).toBeFocused();
});

test("a page with nothing to go to leaves the remote in the menu", async ({ page }) => {
    await television(page);
    const link = page.locator("nav a[href$='/devices']");
    test.skip((await link.count()) === 0, "this server has no other players to steer");
    await press(page, "ArrowLeft", 4);
    for (let step = 0; step < 14; step++) {
        if ((await page.evaluate(() => document.activeElement?.getAttribute("href") ?? "")).endsWith("/devices")) break;
        await press(page, "ArrowDown");
    }
    await press(page, "Enter");
    await expect(page).toHaveURL(/\/devices/);
    test.skip((await page.locator("#page").locator("a[href], button").count()) > 0, "something plays elsewhere");
    await expect(link).toBeFocused({ timeout: 10_000 });
});

test("a track of an artist is one line to the remote, and stopping leaves it on the page", async ({ page }) => {
    await television(page);
    await press(page, "ArrowLeft", 4);
    const music = await page.locator("nav a[href*='/library/artist-']").first().getAttribute("href");
    for (let step = 0; step < 14; step++) {
        if ((await page.evaluate(() => document.activeElement?.getAttribute("href"))) === music) break;
        await press(page, "ArrowDown");
    }
    await press(page, "Enter");
    await expect(page).toHaveURL(/\/library\/artist-/);
    // The remote starts on a tile, not on the buttons above them.
    await expect.poll(() => held(page), { timeout: 15_000 }).toMatch(/^a /);
    // By way of all artists to the page of one.
    await press(page, "ArrowUp");
    await press(page, "ArrowRight");
    await press(page, "Enter");
    await expect(page.locator("#page a[href*='/item/artist-']").first()).toBeVisible({ timeout: 15_000 });
    await press(page, "ArrowDown");
    expect(await page.evaluate(() => document.activeElement?.getAttribute("href") ?? "")).toContain("/item/artist-");
    await press(page, "Enter");
    await expect(page.locator("article.item [data-tv-start]").first()).toBeFocused({ timeout: 10_000 });
    const tracks = page.locator(".of-artist .tracks li");
    await expect(tracks.first()).toBeVisible({ timeout: 15_000 });

    // Down to the first track: every arrow down is one line further.
    for (let step = 0; step < 5; step++) {
        if (await page.evaluate(() => !!document.activeElement?.closest(".of-artist .tracks"))) break;
        await press(page, "ArrowDown");
    }
    await expect(tracks.nth(0).locator("button.number")).toBeFocused();
    await press(page, "ArrowRight");
    await expect(tracks.nth(0).locator("button.number")).toBeFocused();
    await press(page, "ArrowDown");
    await expect(tracks.nth(1).locator("button.number")).toBeFocused();

    // OK plays it; below the page is the bar of what plays, entered at play and pause.
    await press(page, "Enter");
    const bar = page.locator("footer.playing-bar");
    await expect(bar).toBeVisible({ timeout: 15_000 });
    for (let step = 0; step < 12; step++) {
        if (await page.evaluate(() => !!document.activeElement?.closest("footer"))) break;
        await press(page, "ArrowDown");
    }
    await expect(bar.locator("button.main")).toBeFocused();
    // Up is the page again, where it was left.
    await press(page, "ArrowUp");
    expect(await page.evaluate(() => !!document.activeElement?.closest("#page"))).toBe(true);
    const before = await on(page);
    // Stopping takes the bar away: the remote is on the page, not nowhere.
    await press(page, "ArrowDown");
    await press(page, "ArrowRight", 3);
    await expect(bar.locator("button").last()).toBeFocused();
    await press(page, "Enter");
    await expect(bar).toHaveCount(0);
    await expect.poll(() => on(page), { timeout: 5_000 }).toBe(before);
});

test("back on the start page leaves the application, also when come to by the menu", async ({ page }) => {
    await page.addInitScript(() => {
        const host = window as unknown as { left: number; PalmSystem: { platformBack(): void } };
        host.left = 0;
        host.PalmSystem = { platformBack: () => void host.left++ };
    });
    await television(page);
    const start = new URL(page.url()).hash;
    await page.locator(".tile .open").first().click();
    await expect.poll(() => new URL(page.url()).hash).not.toBe(start);
    await page.getByRole("navigation").locator(`a[href="${start}"]`).first().click();
    await expect.poll(() => new URL(page.url()).hash).toBe(start);
    await press(page, "Escape");
    expect(await page.evaluate(() => (window as unknown as { left: number }).left)).toBe(1);
    expect(new URL(page.url()).hash).toBe(start);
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
