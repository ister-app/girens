import { expect, test } from "@playwright/test";

test("the core starts and asks to sign in", async ({ page }) => {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => {
        if (message.type() === "error") errors.push(message.text());
    });
    await page.goto("./");
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible({ timeout: 30_000 });
    await expect(page.getByRole("tab", { name: "Plex" })).toBeVisible();
    await page.screenshot({ path: "test-results/sign-in.png" });
    expect(errors).toEqual([]);
});
