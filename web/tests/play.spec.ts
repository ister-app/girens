import { expect, test } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

test("a film plays", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await page.getByRole("tab", { name: "Everything" }).click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item h1")).toBeVisible();
    await page.locator("article.item .actions .button.primary").click();

    // Something that was left unfinished asks where to start.
    const beginning = page.getByRole("button", { name: /beginning/i });
    const player = page.getByRole("dialog", { name: "Player" });
    await expect(player.or(beginning).first()).toBeVisible({ timeout: 30_000 });
    if (await beginning.isVisible()) await beginning.click();

    await expect(player).toBeVisible({ timeout: 30_000 });
    const video = page.locator("video.girens-video");
    await expect(video).toBeVisible();
    await expect
        .poll(() => video.evaluate((element: HTMLVideoElement) => element.currentTime), { timeout: 40_000 })
        .toBeGreaterThan(2);
    await page.mouse.move(400, 400);
    await page.screenshot({ path: "test-results/video.png" });

    // Pausing holds it where it is.
    await page.keyboard.press("k");
    await expect.poll(() => video.evaluate((element: HTMLVideoElement) => element.paused)).toBe(true);

    await player.getByRole("button", { name: "Stop" }).click();
    await expect(player).toBeHidden();
    expect(errors).toEqual([]);
});

test("the player opens at the click, and stopping then starts nothing", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await page.getByRole("tab", { name: "Everything" }).click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item h1")).toBeVisible();

    // A server that takes its time: the page of the film does not wait for it.
    let slow = true;
    await page.route(/localhost:8080/, async (route) => {
        if (slow) await new Promise((done) => setTimeout(done, 2000));
        await route.continue();
    });
    await page.locator("article.item .actions .button.primary").click();
    const player = page.getByRole("dialog", { name: "Player" });
    await expect(player).toBeVisible({ timeout: 1000 });

    await player.getByRole("button", { name: "Stop" }).click();
    await expect(player).toBeHidden();
    slow = false;
    await page.waitForTimeout(5000);
    await expect(player).toBeHidden();
    await expect(page.locator("video.girens-video")).toHaveCount(0);
    expect(errors).toEqual([]);
});

test("an album plays, one track after the other", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Music" }).click();
    await page.getByRole("tab", { name: "Albums" }).click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item .tracks li").first()).toBeVisible();
    await page.screenshot({ path: "test-results/album.png" });
    await page.locator("article.item .tracks li .track .name").first().click();

    const bar = page.getByRole("contentinfo", { name: "Player" });
    await expect(bar).toBeVisible({ timeout: 30_000 });
    const position = () =>
        page.evaluate(() => (document.querySelector("video.girens-video") as HTMLVideoElement | null)?.currentTime ?? -1);
    // Sound has no page of its own to be in: the element plays out of sight.
    await expect.poll(() => bar.locator(".time").first().textContent(), { timeout: 30_000 }).not.toBe("0:00");
    console.log("position", await position());
    await bar.getByRole("button", { name: "Next" }).click();
    await page.waitForTimeout(2500);
    await bar.getByRole("button", { name: /Open the player/ }).click();
    const player = page.getByRole("dialog", { name: "Player" });
    await expect(player).toBeVisible();
    await player.getByRole("button", { name: "Play queue" }).click();
    await page.waitForTimeout(800);
    await page.screenshot({ path: "test-results/music.png" });
    await page.keyboard.press("Escape");
    await bar.getByRole("button", { name: "Stop" }).click();
    await expect(bar).toBeHidden();
    expect(errors).toEqual([]);
});
