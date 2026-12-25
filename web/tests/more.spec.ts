import { expect, test } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

test("books, comics, photos, devices and the server can be opened", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    const nav = page.getByRole("navigation");
    console.log(await nav.getByRole("link").allTextContents());

    // A book to read.
    await nav.getByRole("link", { name: "Books", exact: true }).click();
    await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    await page.screenshot({ path: "test-results/books.png" });
    const tiles = page.locator(".grid .tile a.open");
    for (let index = 0; index < Math.min(await tiles.count(), 8); index++) {
        await tiles.nth(index).click();
        await expect(page.locator("article.item h1")).toBeVisible();
        await page.waitForTimeout(700);
        const read = page.getByRole("link", { name: /^Read/ });
        if (await read.count()) {
            await read.click();
            await expect(page.locator(".reader")).toBeVisible();
            await page.waitForTimeout(2500);
            await page.screenshot({ path: "test-results/reader.png" });
            await page.keyboard.press("PageDown");
            await page.waitForTimeout(600);
            await page.getByRole("button", { name: "Back" }).click();
            break;
        }
        await page.goBack();
    }

    const comics = nav.getByRole("link", { name: "Comics" });
    if (await comics.count()) {
        await comics.click();
        await expect(page.locator(".volume").first()).toBeVisible();
        await page.locator(".volume").first().click();
        await expect(page.locator("button.volume").first()).toBeVisible();
        await page.screenshot({ path: "test-results/comics.png" });
        await page.locator("button.volume").first().click();
        await expect(page.locator(".reader img.page")).toBeVisible({ timeout: 20_000 });
        await page.keyboard.press("ArrowRight");
        await page.waitForTimeout(1500);
        await page.screenshot({ path: "test-results/comic.png" });
        await page.keyboard.press("Escape");
    }

    const photos = nav.getByRole("link", { name: "Photos" });
    if (await photos.count()) {
        await photos.click();
        await expect(page.locator(".thumb").first()).toBeVisible({ timeout: 20_000 });
        await page.waitForTimeout(1500);
        await page.screenshot({ path: "test-results/photos.png" });
        await page.locator(".thumb").first().click();
        await expect(page.locator(".viewer img")).toBeVisible({ timeout: 20_000 });
        await page.keyboard.press("i");
        await page.waitForTimeout(1200);
        await page.screenshot({ path: "test-results/photo.png" });
        await page.keyboard.press("Escape");
        await page.getByRole("tab", { name: "Albums" }).click();
        await page.waitForTimeout(800);
    }

    for (const name of ["Now playing", "Preferences", "Playlists"]) {
        const link = nav.getByRole("link", { name });
        if (!(await link.count())) continue;
        await link.click();
        await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
        await page.waitForTimeout(1200);
        await page.screenshot({ path: `test-results/${name.toLowerCase().replace(" ", "-")}.png` });
    }

    await page.getByRole("searchbox").fill("bee");
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 15_000 });
    await page.screenshot({ path: "test-results/search.png" });
    expect(errors).toEqual([]);
});
