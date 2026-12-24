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

test("an artist lists the tracks that were played and added under tabs", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.getByRole("searchbox").fill("Wolves");
    await page.locator("a[href*='/item/artist-']").first().click();
    await expect(page.getByRole("heading", { level: 1, name: "Wolves" })).toBeVisible();

    // The newest tracks are there whoever looks; what was played depends on the user.
    const tracks = page.locator(".of-artist");
    await tracks.getByRole("tab", { name: "Recently added" }).click({ timeout: 30_000 });
    await expect(tracks.getByRole("tab", { name: "Recently added" })).toHaveAttribute("aria-selected", "true");
    // Five lines until more are asked for, each with the album the track is on.
    await expect(tracks.locator(".tracks li")).toHaveCount(5);
    await expect(tracks.locator(".tracks li .by").first()).toHaveText(/Running|Howling/);
    await tracks.locator("button.more").click();
    await expect(tracks.locator(".tracks li")).toHaveCount(10);
    // The tracks come before the albums, which say when they came out.
    const albums = page.locator(".children .tile");
    await expect(albums.first().locator(".subtitle")).toHaveText(/^\s*\d{4}\s*$/);
    const above = (await tracks.boundingBox())!.y < (await albums.first().boundingBox())!.y;
    expect(above).toBe(true);
    await page.waitForTimeout(1500);
    await page.screenshot({ path: "test-results/artist.png" });

    // A track plays its list: the next one of the list follows it.
    const lines = tracks.locator(".tracks li");
    const second = await lines.nth(2).locator(".name").innerText();
    await lines.nth(1).locator(".track").click();
    await expect(lines.nth(1)).toHaveClass(/now/, { timeout: 30_000 });
    await page.getByRole("button", { name: "Next", exact: true }).first().click();
    await expect(lines.nth(2)).toHaveClass(/now/, { timeout: 30_000 });
    expect(second.length).toBeGreaterThan(0);
    expect(errors).toEqual([]);
});
