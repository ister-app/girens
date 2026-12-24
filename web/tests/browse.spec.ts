import { expect, test } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

test("signing in to Ister shows what is on the server", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.waitForTimeout(1500);
    await page.screenshot({ path: "test-results/home.png" });

    // A reload finds the account again.
    await page.reload();
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });

    const libraries = page.locator("nav a[href*='/library/']");
    const count = await libraries.count();
    expect(count).toBeGreaterThan(0);
    for (let index = 0; index < count; index++) {
        await libraries.nth(index).click();
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await page.waitForTimeout(1500);
        await page.screenshot({ path: `test-results/library-${index}-discover.png` });
        // A library opens on what it suggests; the list is one choice on.
        await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
        await page.waitForTimeout(800);
        await page.screenshot({ path: `test-results/library-${index}.png` });
    }

    await libraries.first().click();
    await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item h1")).toBeVisible();
    await page.waitForTimeout(1500);
    await page.screenshot({ path: "test-results/item.png" });
    expect(errors).toEqual([]);
});

test("an artist shows the tracks that were played and added, in rows under the albums", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.getByRole("searchbox").fill("Wolves");
    await page.locator("a[href*='/item/artist-']").first().click();
    await expect(page.getByRole("heading", { level: 1, name: "Wolves" })).toBeVisible();

    // The newest tracks are there whoever looks; what was played depends on the user.
    const added = page.locator(".shelf.of-artist").filter({ has: page.getByRole("heading", { name: "Recently added" }) });
    await expect(added.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    // A track says what album it is on, and plays when it is chosen.
    await expect(added.locator(".tile .subtitle").first()).toHaveText(/Running|Howling/);
    await expect(added.locator(".tile a.open")).toHaveCount(0);
    await page.waitForTimeout(1500);
    await page.screenshot({ path: "test-results/artist.png", fullPage: true });
    expect(errors).toEqual([]);
});
