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

test("the file, the sound and the subtitles are chosen before something plays", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);

    // A film that comes in two files: the other one is chosen, and plays.
    await page.getByRole("searchbox").fill("Tiger");
    await page.locator(".tile", { hasText: "Tiger" }).locator("a.open").first().click();
    await expect(page.locator("article.item h1")).toHaveText("Tiger");
    const choices = page.locator("article.item .choices");
    const version = choices.getByRole("button", { name: "Version" });
    await expect(version).toBeVisible({ timeout: 15_000 });
    const menu = page.getByRole("menu");
    await version.click();
    await expect(menu.getByRole("menuitem")).toHaveCount(2);
    await expect(menu.getByRole("menuitem").first()).toHaveAttribute("data-state", "checked");
    const other = (await menu.getByRole("menuitem").nth(1).textContent())!.trim();
    await page.screenshot({ path: "test-results/choices-version.png" });
    await menu.getByRole("menuitem").nth(1).click();
    await expect(version.locator(".chosen")).toHaveText(other);

    const start = async (): Promise<void> => {
        const beginning = page.locator("article.item").getByRole("button", { name: "From the beginning" });
        if (await beginning.isVisible()) await beginning.click();
        else await page.locator("article.item .actions .button.primary").click();
        await expect(page.getByRole("dialog", { name: "Player" })).toBeVisible({ timeout: 30_000 });
        await expect
            .poll(() => page.locator("video.girens-video").evaluate((element: HTMLVideoElement) => element.currentTime), { timeout: 40_000 })
            .toBeGreaterThan(1);
        await page.mouse.move(400, 400);
    };
    const stop = async (): Promise<void> => {
        const player = page.getByRole("dialog", { name: "Player" });
        await page.mouse.move(500, 300);
        await player.getByRole("button", { name: "Stop" }).click();
        await expect(player).toBeHidden();
    };
    await start();
    // The file that plays is the first the player names.
    await page.getByRole("dialog", { name: "Player" }).getByRole("button", { name: "Audio and subtitles" }).click();
    await expect(page.getByRole("menuitem", { name: other })).toHaveAttribute("data-state", "checked");
    await page.keyboard.press("Escape");
    await stop();
    // The page still shows it as chosen.
    await expect(version.locator(".chosen")).toHaveText(other);

    // An episode with more sound and subtitles than one.
    await page.getByRole("searchbox").fill("The Pond Kingdom");
    await page.locator(".tile", { hasText: "The Pond Kingdom" }).locator("a.open").first().click();
    await expect(page.locator("article.item h1")).toHaveText("The Pond Kingdom");
    const audio = choices.getByRole("button", { name: "Audio" });
    const subtitles = choices.getByRole("button", { name: "Subtitles" });
    await expect(audio).toBeVisible({ timeout: 15_000 });
    // One file: it is told, but is no button.
    await expect(version).toBeHidden();
    await expect(choices.locator(".choice.fixed")).toContainText("Version");
    await subtitles.click();
    await expect(menu.getByRole("menuitem").first()).toHaveText("None");
    const text = (await menu.getByRole("menuitem").nth(2).textContent())!.trim();
    await menu.getByRole("menuitem").nth(2).click();
    await expect(subtitles.locator(".chosen")).toHaveText(text);
    await audio.click();
    const sound = (await menu.getByRole("menuitem").nth(1).textContent())!.trim();
    await menu.getByRole("menuitem").nth(1).click();
    await expect(audio.locator(".chosen")).toHaveText(sound);
    await page.screenshot({ path: "test-results/choices-ister.png" });

    await start();
    await page.getByRole("dialog", { name: "Player" }).getByRole("button", { name: "Audio and subtitles" }).click();
    await expect(page.getByRole("menuitem", { name: text })).toHaveAttribute("data-state", "checked");
    await expect(page.getByRole("menuitem", { name: sound })).toHaveAttribute("data-state", "checked");
    // What is chosen in the player shows on the page behind it.
    await page.getByRole("menuitem", { name: "None" }).click();
    await stop();
    await expect(subtitles.locator(".chosen")).toHaveText("None");
    expect(errors).toEqual([]);
});

test("a film goes on in the bar when its page is left", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await page.getByRole("tab", { name: "Everything" }).click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item h1")).toBeVisible();
    const address = page.url();
    await page.locator("article.item .actions .button.primary").click();

    const beginning = page.getByRole("button", { name: /beginning/i });
    const player = page.getByRole("dialog", { name: "Player" });
    await expect(player.or(beginning).first()).toBeVisible({ timeout: 30_000 });
    if (await beginning.isVisible()) await beginning.click();
    const video = page.locator("video.girens-video");
    const position = () => video.evaluate((element: HTMLVideoElement) => element.currentTime);
    await expect.poll(position, { timeout: 40_000 }).toBeGreaterThan(1);

    // Closing the page leaves the picture small in the bar, and it runs on.
    await player.getByRole("button", { name: "Close" }).click();
    await expect(player).toBeHidden();
    const bar = page.getByRole("contentinfo", { name: "Player" });
    await expect(bar.locator("video.girens-video")).toBeVisible();
    expect(await video.evaluate((element: HTMLVideoElement) => element.paused)).toBe(false);
    const left = await position();
    await expect.poll(position, { timeout: 20_000 }).toBeGreaterThan(left + 1);
    await page.screenshot({ path: "test-results/video-bar.png" });

    // Other pages can be gone to meanwhile.
    await page.getByRole("navigation").getByRole("link", { name: "Home" }).click();
    await expect(page).not.toHaveURL(address);
    expect(await video.evaluate((element: HTMLVideoElement) => element.paused)).toBe(false);

    // The browser's own way back closes the player and no more than that.
    await bar.getByRole("button", { name: /Open the player/ }).click();
    await expect(player.locator("video.girens-video")).toBeVisible();
    const behind = page.url();
    await page.goBack();
    await expect(player).toBeHidden();
    await expect(bar).toBeVisible();
    expect(page.url()).toBe(behind);
    expect(await video.evaluate((element: HTMLVideoElement) => element.paused)).toBe(false);

    await bar.getByRole("button", { name: "Stop" }).click();
    await expect(bar).toBeHidden();
    await expect(page.locator("video.girens-video")).toHaveCount(0);
    expect(errors).toEqual([]);
});
