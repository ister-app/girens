import { expect, test } from "@playwright/test";
import { signIn } from "./ister";

test("the artist under an album leads to the artist", async ({ page }) => {
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Music" }).click();
    await page.getByRole("tab", { name: "Albums" }).click();
    const tile = page.locator(".grid .tile").first();
    const artist = (await tile.locator(".subtitle a").textContent())!.trim();
    await tile.locator(".subtitle a").click();
    await expect(page.locator("article.item h1")).toHaveText(artist);

    // From what plays: the bar at the bottom leads to the artist and the album too.
    await page.locator(".grid .tile a.open").first().click();
    const album = (await page.locator("article.item h1").textContent())!.trim();
    await page.locator("article.item .tracks li .track .name").first().click();
    const bar = page.getByRole("contentinfo", { name: "Player" });
    await expect(bar).toBeVisible({ timeout: 30_000 });
    await page.getByRole("navigation").getByRole("link", { name: "Home" }).click();
    await bar.getByRole("link", { name: album }).click();
    await expect(page.locator("article.item h1")).toHaveText(album);
    await bar.getByRole("link", { name: artist }).click();
    await expect(page.locator("article.item h1")).toHaveText(artist);
    await bar.getByRole("button", { name: "Stop" }).click();
});
