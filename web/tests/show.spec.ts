import { expect, test } from "@playwright/test";
import { signIn } from "./ister";

test("season picker", async ({ page }) => {
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Shows" }).click();
    await page.getByRole("tab", { name: "Shows" }).click();
    await page.locator(".grid .tile", { hasText: "Bees" }).locator("a.open").click();
    await expect(page.getByRole("tab", { name: "Season 2" })).toBeVisible({ timeout: 20_000 });
    // Too narrow for five seasons side by side.
    await page.setViewportSize({ width: 430, height: 800 });
    const list = page.getByRole("button", { name: "Seasons" });
    await expect(list).toBeVisible();
    await page.getByRole("button", { name: "Next" }).last().click();
    await expect(list).toContainText("Season 2");
    await list.click();
    await page.waitForTimeout(400);
    await page.locator("#page").evaluate((el) => (el.scrollTop = 420));
    await page.screenshot({ path: "test-results/seasons-narrow.png" });
    await page.getByRole("menuitem", { name: /Season 4/ }).click();
    await expect(list).toContainText("Season 4");
    await expect(page.locator(".episodes li").first()).toBeVisible();
    await page.setViewportSize({ width: 1360, height: 860 });
    await expect(page.getByRole("tab", { name: "Season 4" })).toHaveAttribute("aria-selected", "true");
});
