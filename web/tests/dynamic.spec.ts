import { expect, test } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

test("a dynamic playlist is made, changed and deleted", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.locator("nav a[href*='playlists']").first().click();
    await page.getByRole("button", { name: "New dynamic playlist" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator("input.field").first().fill("Girens web by rules");
    await dialog.locator(".rule input.value").fill("a");
    await page.waitForTimeout(500);
    await page.screenshot({ path: "test-results/dynamic-new.png" });
    await dialog.getByRole("button", { name: "Create" }).click();
    await expect(page.locator("article.item h1")).toHaveText("Girens web by rules", { timeout: 15_000 });
    await page.waitForTimeout(1500);
    await page.screenshot({ path: "test-results/dynamic-page.png" });

    // Its rules come back to be changed.
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Edit" }).click();
    const again = page.getByRole("dialog");
    await expect(again.locator(".rule input.value")).toHaveValue("a");
    await again.locator("input.field").first().fill("Girens web renamed");
    await again.getByRole("button", { name: "Save" }).click();
    await expect(page.locator("article.item h1")).toHaveText("Girens web renamed", { timeout: 15_000 });

    page.on("dialog", (asked) => void asked.accept());
    await page.getByRole("button", { name: "More" }).first().click();
    await page.getByRole("menuitem", { name: "Delete" }).click();
    await expect(page).toHaveURL(/playlists/);
    expect(errors).toEqual([]);
});

test("a library shows what fits rules", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.locator("nav a[href*='/library/movie-']").first().click();
    await page.getByRole("button", { name: "Filter" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.locator(".rule input.value").fill("u");
    await dialog.getByRole("button", { name: "Show" }).click();
    await expect(page.locator(".fitting .tile").first()).toBeVisible({ timeout: 15_000 });
    await page.waitForTimeout(800);
    await page.screenshot({ path: "test-results/filtered.png" });
    await page.getByRole("button", { name: "Close" }).click();
    await expect(page.locator(".fitting")).toHaveCount(0);
    expect(errors).toEqual([]);
});
