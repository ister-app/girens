import { expect, test } from "@playwright/test";
import { signIn, toPreferences, watchErrors } from "./ister";

const AFTER = process.env.GIRENS_TEST_SHOTS ?? "test-results";

// The preferences have the same groups in every application of Girens; an
// Ister server, signed in to as who runs it, has all of them.
test("the preferences show their groups, keep a change and lead to the server", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await toPreferences(page);
    await expect(page.getByRole("heading", { level: 2 })).toHaveText([
        "Playback",
        "Language and subtitles",
        "This device",
        "Sharing and devices",
        "Account",
        "Server management",
        "About",
    ]);
    // The devices and the server are here, no longer in the menu.
    const nav = page.getByRole("navigation");
    await expect(nav.getByRole("link", { name: "Devices" })).toHaveCount(0);
    await expect(nav.getByRole("link", { name: "Server", exact: true })).toHaveCount(0);
    await expect(page.locator("#settings-sharing .list li").filter({ hasText: "This device" })).toBeVisible();
    await page.waitForTimeout(800);
    await page.screenshot({ path: `${AFTER}/web-settings.png` });
    await page.screenshot({ path: `${AFTER}/web-settings-whole.png`, fullPage: true });

    // A switch is kept: it is as it was left after the page is opened again.
    const clips = page.getByRole("switch", { name: /Prefer music clips/ });
    const was = await clips.isChecked();
    await clips.click();
    await expect(clips).toBeChecked({ checked: !was });
    await page.reload();
    await expect(page.getByRole("switch", { name: /Prefer music clips/ })).toBeChecked({ checked: !was, timeout: 30_000 });
    await page.getByRole("switch", { name: /Prefer music clips/ }).click();

    // The list at the side goes to a group.
    await page.getByRole("group", { name: "Preferences" }).getByRole("button", { name: "About" }).click();
    await expect(page.locator("#settings-about")).toBeInViewport();
    await page.waitForTimeout(600);
    await page.screenshot({ path: `${AFTER}/web-settings-about.png` });

    // Signing out asks first; saying no leaves everything as it is.
    let asked = "";
    page.once("dialog", (dialog) => {
        asked = dialog.message();
        void dialog.dismiss();
    });
    await page.locator("#settings-account").getByRole("button", { name: "Sign out" }).click();
    expect(asked).toContain("Sign out of");
    await expect(page.locator("#settings-account")).toBeVisible();

    await page.locator("#settings-server a[href$='/server']").click();
    await expect(page.locator(".admin")).toBeVisible();
    await page.locator(".admin .back").click();
    await expect(page.locator("#settings-playback")).toBeVisible();
    expect(errors).toEqual([]);
});

test.describe("on a phone", () => {
    test.use({ viewport: { width: 390, height: 800 }, hasTouch: true });

    test("the preferences are one column in a narrow window", async ({ page }) => {
        await signIn(page);
        await page.locator("header button").first().click();
        await page.getByRole("navigation").locator("a[href$='/settings']").click();
        await expect(page.locator("#settings-playback")).toBeVisible();
        await expect(page.getByRole("group", { name: "Preferences" })).toBeHidden();
        await page.waitForTimeout(800);
        await page.screenshot({ path: `${AFTER}/web-settings-phone.png` });
        await page.screenshot({ path: `${AFTER}/web-settings-phone-whole.png`, fullPage: true });
        expect(await page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
    });
});
