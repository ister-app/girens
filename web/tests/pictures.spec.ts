import { expect, test } from "@playwright/test";
import { signIn } from "./ister";

// A server must not be asked for a wave of pictures at once: a Plex server
// locks up under one.
test("pictures are fetched a few at a time", async ({ page }) => {
    let busy = 0;
    let most = 0;
    let all = 0;
    page.on("request", (request) => {
        if (request.resourceType() !== "image" || request.url().includes("localhost:5183")) return;
        all++;
        most = Math.max(most, ++busy);
    });
    const over = (request: { resourceType(): string; url(): string }) => {
        if (request.resourceType() === "image" && !request.url().includes("localhost:5183")) busy--;
    };
    page.on("requestfinished", over);
    page.on("requestfailed", over);

    await signIn(page);
    await expect(page.locator(".tile img.loaded").first()).toBeVisible({ timeout: 30_000 });
    const nav = page.getByRole("navigation");
    for (const name of ["Movies", "Shows", "Music"]) {
        await nav.getByRole("link", { name }).click();
        await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
        await page.waitForTimeout(1500);
        await page.locator("#page").evaluate((element) => element.scrollTo({ top: 4000 }));
        await page.waitForTimeout(1000);
    }
    console.log({ all, most });
    expect(all).toBeGreaterThan(10);
    expect(most).toBeLessThanOrEqual(4);
});
