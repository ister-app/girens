import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { signIn } from "./ister";

/** Whether the film in `page` plays, by its own clock. */
async function plays(page: Page): Promise<boolean> {
    return page.evaluate(() => {
        const video = document.querySelector("video");
        return !!video && !video.paused && !video.ended;
    });
}

// One browser plays, another sees it, takes its controls, lets go of it
// and takes what it plays over.
test("what plays in one browser is steered from another, let go of and taken over", async ({ browser }) => {
    test.setTimeout(240_000);
    const here = await (await browser.newContext()).newPage();
    // Under a name of its own, to tell it from what other checks left on the server.
    const agent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";
    const there = await (await browser.newContext({ userAgent: agent })).newPage();
    await signIn(there);
    await signIn(here);

    await there.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await there.getByRole("tab", { name: "Everything" }).click();
    await there.locator(".grid .tile a.open").first().click();
    await there.getByRole("button", { name: "Play", exact: true }).first().click();
    await expect(there.locator("video")).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => plays(there), { timeout: 30_000 }).toBe(true);

    // One button leads to what plays elsewhere and what there is to play on.
    await expect(here.getByRole("navigation").getByRole("link", { name: "Now playing" })).toHaveCount(0);
    await here.getByRole("banner").getByRole("link", { name: "Now playing" }).click();
    const card = here.locator(".devices article.card").filter({ hasText: "Edge (Windows)" }).first();
    await expect(card).toBeVisible({ timeout: 15_000 });
    await expect(here.getByRole("heading", { name: "Play on" })).toBeVisible();
    const target = here.locator(".targets li").filter({ hasText: "Edge (Windows)" }).first();
    await expect(target).toContainText("Girens · ");
    await expect(target.getByRole("button", { name: "Connect" })).toBeVisible();
    await here.screenshot({ path: "test-results/remote.png" });

    // Its card takes its controls: the player here shows it, and plays nothing itself.
    await card.getByRole("button", { name: /^Control / }).click();
    const player = here.getByRole("dialog", { name: "Player" });
    await expect(player).toBeVisible({ timeout: 15_000 });
    await expect(player.locator(".there")).toContainText("Playing on ");
    expect(await here.evaluate(() => document.querySelector("video")?.currentSrc ?? "")).toBe("");
    await here.screenshot({ path: "test-results/remote-steered.png" });

    // What is pressed here is done there.
    await player.getByRole("button", { name: "Pause", exact: true }).click();
    await expect.poll(() => plays(there), { timeout: 15_000 }).toBe(false);
    await player.getByRole("button", { name: "Play", exact: true }).click();
    await expect.poll(() => plays(there), { timeout: 15_000 }).toBe(true);

    // Letting go leaves it playing there, and nothing of it here.
    await player.getByRole("button", { name: "Play on" }).click();
    const list = here.locator(".play-on");
    await expect(list.getByRole("button", { name: "Continue here" })).toBeVisible();
    await here.screenshot({ path: "test-results/remote-list.png" });
    await list.getByRole("button", { name: "Disconnect" }).click();
    await expect(player).toBeHidden({ timeout: 15_000 });
    await expect(here.locator(".playing-bar")).toHaveCount(0);
    await here.waitForTimeout(2000);
    expect(await plays(there)).toBe(true);

    // Connected to from the list, and then taken over: it goes on here and ends there.
    await target.getByRole("button", { name: "Connect" }).click();
    await expect(target).toContainText("Connected", { timeout: 15_000 });
    await expect(here.locator(".playing-bar")).toBeVisible({ timeout: 15_000 });
    await here.screenshot({ path: "test-results/remote-connected.png" });
    await here.locator(".targets").getByRole("button", { name: "Continue here" }).click();
    await expect(here.locator("video")).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => plays(here), { timeout: 30_000 }).toBe(true);
    await expect(there.locator("video")).toHaveCount(0, { timeout: 15_000 });

    // Nothing is left playing for the checks that come after.
    await here.locator(".player").hover();
    await here.locator(".player").getByRole("button", { name: "Stop" }).click();
    await expect(here.locator("video")).toHaveCount(0, { timeout: 15_000 });
});

// Connected to a player that plays nothing: what is started here starts
// there, and how loud it is, is set there.
test("what is started while connected plays on the other browser", async ({ browser }) => {
    test.setTimeout(240_000);
    const agent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";
    const there = await (await browser.newContext({ userAgent: agent })).newPage();
    const here = await (await browser.newContext()).newPage();
    await signIn(there);
    await signIn(here);

    await here.getByRole("banner").getByRole("link", { name: "Now playing" }).click();
    const target = here.locator(".targets li").filter({ hasText: "Edge (Windows)" }).first();
    await target.getByRole("button", { name: "Connect" }).click();
    await expect(target).toContainText("Connected", { timeout: 15_000 });

    await here.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await here.getByRole("tab", { name: "Everything" }).click();
    await here.locator(".grid .tile a.open").first().click();
    await here.getByRole("button", { name: "Play", exact: true }).first().click();
    await expect(there.locator("video")).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => plays(there), { timeout: 30_000 }).toBe(true);
    const bar = here.locator(".playing-bar");
    await expect(bar).toContainText("Playing on Edge (Windows)", { timeout: 15_000 });
    expect(await here.evaluate(() => document.querySelector("video")?.currentSrc ?? "")).toBe("");

    await bar.getByRole("slider", { name: "Volume" }).focus();
    await here.keyboard.press("Home");
    await expect.poll(() => there.evaluate(() => document.querySelector("video")?.volume), { timeout: 15_000 }).toBe(0);
    await here.keyboard.press("End");
    await expect.poll(() => there.evaluate(() => document.querySelector("video")?.volume), { timeout: 15_000 }).toBe(1);

    await bar.getByRole("button", { name: "Stop" }).click();
    await expect(there.locator("video")).toHaveCount(0, { timeout: 15_000 });
});
