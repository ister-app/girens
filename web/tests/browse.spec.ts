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

    // An artist is a person: the films and series the artist is in are on the page as well.
    await expect(page.locator(".credits .filmography li").first()).toBeVisible();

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

test("someone of a cast has the page of an artist, with what else they are in", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    // The film Tiger of the test library, which Owl is in.
    await page.getByRole("navigation", { name: "Main menu" }).getByRole("link", { name: "Movies" }).click();
    await expect(page).toHaveURL(/\/s\/[^/]+\/library\//);
    await page.goto(page.url().replace(/(\/s\/[^/]+\/).*/, "$1item/movie-d5ad5c6d-85f5-4bfc-b3fb-f6624722748d"));
    await page.locator("a.person", { hasText: "Owl" }).click();
    await expect(page).toHaveURL(/\/item\/artist-/);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText("Owl");
    await expect(page.locator(".credits .filmography")).toContainText("Tiger");
    // Owl wrote books.
    await expect(page.locator(".books .tile").first()).toBeVisible();
    // Nothing of Owl to play: no albums.
    await expect(page.getByRole("button", { name: "Shuffle" })).toHaveCount(0);
    await page.waitForTimeout(1000);
    await page.screenshot({ path: "test-results/person.png" });
    expect(errors).toEqual([]);
});

test("a book names who wrote it, which leads to the page of the writer", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.getByRole("navigation", { name: "Main menu" }).getByRole("link", { name: "Books" }).click();
    await expect(page).toHaveURL(/\/s\/[^/]+\/library\//);
    await page.locator(".tile a.open").first().click();
    await expect(page).toHaveURL(/\/item\/book-/);
    const writer = page.locator(".parents a").first();
    const name = await writer.innerText();
    await writer.click();
    await expect(page).toHaveURL(/\/item\/artist-/);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(name);
    // The book is among what the writer wrote.
    await expect(page.locator(".books .tile").first()).toBeVisible();
    await page.screenshot({ path: "test-results/writer.png" });
    expect(errors).toEqual([]);
});

test("a chapter that is listened to opens its book from the home page", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.getByRole("navigation", { name: "Main menu" }).getByRole("link", { name: "Books" }).click();
    await expect(page).toHaveURL(/\/s\/[^/]+\/library\//);
    await page.locator(".tile a.open").first().click();
    await expect(page).toHaveURL(/\/item\/book-/);
    const book = /item\/(book-[^/?#]+)/.exec(page.url())![1];
    const title = await page.getByRole("heading", { level: 1 }).innerText();
    // Long enough for the server to hear where the chapter is.
    const lines = page.locator(".tracks li");
    await lines.first().locator(".track").click();
    await expect(lines.first()).toHaveClass(/now/, { timeout: 30_000 });
    await page.waitForTimeout(15_000);
    await page.getByRole("button", { name: "Pause", exact: true }).first().click();
    await page.getByRole("navigation", { name: "Main menu" }).getByRole("link", { name: "Home" }).click();
    // The chapter goes by the name of its book, and leads to it rather than playing.
    const chapter = page.locator(".tile", { hasText: title }).locator(`a.open[href*="${book}"]`).first();
    await chapter.click({ timeout: 30_000 });
    await expect(page).toHaveURL(/\/item\/book-/);
    await expect(page.getByRole("heading", { level: 1 })).toHaveText(title);
    expect(errors).toEqual([]);
});
