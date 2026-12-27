// A Jellyfin server: that of `builddir-rust-meson/jellyfin-stack`.

import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { watchErrors } from "./ister";

const JELLYFIN = process.env.GIRENS_TEST_JELLYFIN ?? "localhost:8096";
const USER = process.env.GIRENS_TEST_JELLYFIN_USER ?? "jellyfin";
const PASSWORD = process.env.GIRENS_TEST_JELLYFIN_PASSWORD ?? "jellyfin";

async function signIn(page: Page): Promise<void> {
    await page.goto("./");
    await page.getByRole("tab", { name: "Jellyfin" }).click();
    await page.getByLabel("The address of the Jellyfin server").fill(JELLYFIN);
    await page.getByLabel("Username").fill(USER);
    await page.getByLabel("Password").fill(PASSWORD);
    await page.getByRole("button", { name: "Sign in to a Jellyfin server" }).click();
    await expect(page.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
}

/** A token of someone who is signed in, to approve a code with. */
async function token(): Promise<{ token: string; user: string }> {
    const answer = await fetch(`http://${JELLYFIN}/Users/AuthenticateByName`, {
        method: "POST",
        headers: {
            "Content-Type": "application/json",
            Authorization: 'MediaBrowser Client="Girens test", Device="test", DeviceId="girens-web-test", Version="1"',
        },
        body: JSON.stringify({ Username: USER, Pw: PASSWORD }),
    });
    const signedIn = (await answer.json()) as { AccessToken: string; User: { Id: string } };
    return { token: signedIn.AccessToken, user: signedIn.User.Id };
}

test("a wrong password is told, the right one opens the libraries", async ({ page }) => {
    await page.goto("./");
    await page.getByRole("tab", { name: "Jellyfin" }).click();
    await page.getByLabel("The address of the Jellyfin server").fill(JELLYFIN);
    await page.getByLabel("Username").fill(USER);
    await page.getByLabel("Password").fill("wrong");
    await page.getByRole("button", { name: "Sign in to a Jellyfin server" }).click();
    await expect(page.getByRole("status").or(page.locator(".toast")).first()).toBeVisible({ timeout: 15_000 });
    await expect(page.getByRole("navigation")).toBeHidden();

    const errors = watchErrors(page);
    await page.getByLabel("Password").fill(PASSWORD);
    await page.getByRole("button", { name: "Sign in to a Jellyfin server" }).click();
    const navigation = page.getByRole("navigation");
    await expect(navigation).toBeVisible({ timeout: 30_000 });
    for (const library of ["Movies", "Shows", "Music"]) {
        await expect(navigation.getByRole("link", { name: library })).toBeVisible();
    }
    await page.waitForTimeout(1500);
    await page.screenshot({ path: "test-results/jellyfin-home.png" });

    // Still signed in after the page was loaded again.
    await page.reload();
    await expect(page.getByRole("navigation").getByRole("link", { name: "Movies" })).toBeVisible({ timeout: 30_000 });
    expect(errors).toEqual([]);
});

test("a code that is approved elsewhere signs in", async ({ page }) => {
    await page.goto("./");
    await page.getByRole("tab", { name: "Jellyfin" }).click();
    await page.getByLabel("The address of the Jellyfin server").fill(JELLYFIN);
    await page.getByRole("button", { name: "Use a Code" }).click();
    const digits = page.locator("output.digits");
    await expect(digits).toHaveText(/^\d{6}$/, { timeout: 15_000 });
    await page.screenshot({ path: "test-results/jellyfin-code.png" });

    const code = (await digits.textContent())!.trim();
    const by = await token();
    const approved = await fetch(`http://${JELLYFIN}/QuickConnect/Authorize?code=${code}&userId=${by.user}`, {
        method: "POST",
        headers: {
            Authorization: `MediaBrowser Client="Girens test", Device="test", DeviceId="girens-web-test", Version="1", Token="${by.token}"`,
        },
    });
    expect(approved.ok).toBe(true);
    await expect(page.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
});

test("a series lists its episodes and a film plays", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    const navigation = page.getByRole("navigation");
    await navigation.getByRole("link", { name: "Shows" }).click();
    await page.getByRole("tab", { name: "Shows" }).click();
    await page.locator(".grid .tile", { hasText: "Bees" }).locator("a.open").first().click();
    await expect(page.locator("article.item h1")).toHaveText("Bees");
    await expect(page.getByText("The First Spring")).toBeVisible({ timeout: 15_000 });
    await page.screenshot({ path: "test-results/jellyfin-show.png" });

    await navigation.getByRole("link", { name: "Movies" }).click();
    await page.getByRole("tab", { name: "Everything" }).click();
    await page.locator(".grid .tile", { hasText: "Tiger" }).locator("a.open").first().click();
    await expect(page.locator("article.item h1")).toHaveText("Tiger");
    // A film that was left unfinished has a button of its own to start over.
    const beginning = page.locator("article.item").getByRole("button", { name: "From the beginning" });
    await expect(page.locator("article.item .actions .button.primary")).toBeVisible();
    if (await beginning.isVisible()) await beginning.click();
    else await page.locator("article.item .actions .button.primary").click();

    const player = page.getByRole("dialog", { name: "Player" });
    await expect(player).toBeVisible({ timeout: 30_000 });
    const video = page.locator("video.girens-video");
    await expect
        .poll(() => video.evaluate((element: HTMLVideoElement) => element.currentTime), { timeout: 40_000 })
        .toBeGreaterThan(2);
    await page.mouse.move(400, 400);
    await page.screenshot({ path: "test-results/jellyfin-video.png" });

    // Far on, it still plays: the server converts from there.
    await video.evaluate((element: HTMLVideoElement) => (element.currentTime = 120));
    await expect
        .poll(() => video.evaluate((element: HTMLVideoElement) => element.currentTime), { timeout: 40_000 })
        .toBeGreaterThan(122);

    // The controls went out of sight meanwhile.
    await page.mouse.move(500, 300);
    await page.mouse.move(520, 320);
    await player.getByRole("button", { name: "Stop" }).click();
    await expect(player).toBeHidden();
    expect(errors).toEqual([]);
});

test("the sound and the subtitles of an episode are chosen before it plays", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("searchbox").fill("The Pond Kingdom");
    await page.locator(".tile", { hasText: "The Pond Kingdom" }).locator("a.open").first().click();
    await expect(page.locator("article.item h1")).toHaveText("The Pond Kingdom");

    // One file: it is told, but is no button; sound and subtitles are.
    await expect(page.locator("article.item .choices .choice.fixed")).toContainText("Version");
    const choices = page.locator("article.item .choices");
    await expect(choices.getByRole("button", { name: "Audio" })).toBeVisible({ timeout: 15_000 });
    await expect(choices.getByRole("button", { name: "Version" })).toBeHidden();
    const subtitles = choices.getByRole("button", { name: "Subtitles" });
    await page.screenshot({ path: "test-results/choices.png" });

    await subtitles.click();
    const menu = page.getByRole("menu");
    await expect(menu.getByRole("menuitem").first()).toHaveText("None");
    await page.screenshot({ path: "test-results/choices-menu.png" });
    const wanted = (await menu.getByRole("menuitem").nth(2).textContent())!.trim();
    await menu.getByRole("menuitem").nth(2).click();
    await expect(subtitles.locator(".chosen")).toHaveText(wanted);

    const audio = choices.getByRole("button", { name: "Audio" });
    await audio.click();
    const sound = (await menu.getByRole("menuitem").nth(1).textContent())!.trim();
    await menu.getByRole("menuitem").nth(1).click();
    await expect(audio.locator(".chosen")).toHaveText(sound);

    // The player starts with what was chosen.
    const beginning = page.locator("article.item").getByRole("button", { name: "From the beginning" });
    if (await beginning.isVisible()) await beginning.click();
    else await page.locator("article.item .actions .button.primary").click();
    const player = page.getByRole("dialog", { name: "Player" });
    await expect(player).toBeVisible({ timeout: 30_000 });
    const video = page.locator("video.girens-video");
    await expect
        .poll(() => video.evaluate((element: HTMLVideoElement) => element.currentTime), { timeout: 40_000 })
        .toBeGreaterThan(1);
    await page.mouse.move(400, 400);
    await player.getByRole("button", { name: "Audio and subtitles" }).click();
    await expect(page.getByRole("menuitem", { name: wanted })).toHaveAttribute("data-state", "checked");
    await expect(page.getByRole("menuitem", { name: sound })).toHaveAttribute("data-state", "checked");
    await page.screenshot({ path: "test-results/choices-playing.png" });
    await page.keyboard.press("Escape");
    await page.mouse.move(500, 300);
    await player.getByRole("button", { name: "Stop" }).click();
    await expect(player).toBeHidden();

    // And none again.
    await subtitles.click();
    await menu.getByRole("menuitem").first().click();
    await expect(subtitles.locator(".chosen")).toHaveText("None");
    expect(errors).toEqual([]);
});

test("an album plays", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Music" }).click();
    await page.getByRole("tab", { name: "Albums" }).click();
    await page.locator(".grid .tile", { hasText: "Running" }).locator("a.open").first().click();
    await expect(page.locator("article.item .tracks li").first()).toBeVisible();
    await page.locator("article.item .tracks li .track .name", { hasText: "First Stride" }).click();
    const bar = page.getByRole("contentinfo", { name: "Player" });
    await expect(bar).toBeVisible({ timeout: 30_000 });
    await expect.poll(() => bar.locator(".time").first().textContent(), { timeout: 30_000 }).not.toBe("0:00");
    await page.screenshot({ path: "test-results/jellyfin-album.png" });
    expect(errors).toEqual([]);
});

test("a session the server ended asks to sign in again", async ({ page }) => {
    await signIn(page);

    // The server forgets the device that signed in last: this page.
    const by = await token();
    const headers = {
        Authorization: `MediaBrowser Client="Girens test", Device="test", DeviceId="girens-web-test", Version="1", Token="${by.token}"`,
    };
    const devices = (await (await fetch(`http://${JELLYFIN}/Devices`, { headers })).json()) as {
        Items: { Id: string; AppName: string; DateLastActivity: string }[];
    };
    const mine = devices.Items.filter((device) => device.AppName !== "Girens test").sort((a, b) =>
        b.DateLastActivity.localeCompare(a.DateLastActivity),
    )[0];
    const gone = await fetch(`http://${JELLYFIN}/Devices?id=${mine.Id}`, { method: "DELETE", headers });
    expect(gone.ok).toBe(true);

    await page.reload();
    const account = page.getByRole("button", { name: new RegExp(JELLYFIN) });
    await expect(account).toBeVisible({ timeout: 30_000 });
    await account.click();
    await expect(page.getByRole("tab", { name: "Jellyfin" })).toHaveAttribute("aria-selected", "true", { timeout: 30_000 });
    await expect(page.getByLabel("The address of the Jellyfin server")).toHaveValue(new RegExp(JELLYFIN));
    await page.screenshot({ path: "test-results/jellyfin-again.png" });

    await page.getByLabel("Username").fill(USER);
    await page.getByLabel("Password").fill(PASSWORD);
    await page.getByRole("button", { name: "Sign in to a Jellyfin server" }).click();
    await expect(page.getByRole("navigation").getByRole("link", { name: "Movies" })).toBeVisible({ timeout: 30_000 });
});
