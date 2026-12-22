import { expect, test } from "@playwright/test";
import { signIn } from "./ister";

test.use({ viewport: { width: 390, height: 800 }, locale: "nl-NL", colorScheme: "dark", hasTouch: true });

test("the page fits a phone, in Dutch and in the dark", async ({ page }) => {
    await page.goto("./");
    await expect(page.getByRole("heading", { name: "Aanmelden", level: 1 })).toBeVisible({ timeout: 30_000 });
    await page.getByRole("tab", { name: "Ister" }).click();
    await page.getByRole("textbox").fill(process.env.GIRENS_TEST_ISTER ?? "localhost:8080");
    await page.getByRole("button", { name: /Ister/ }).click();
    await page.locator("#username").fill("ister");
    await page.locator("#password").fill("ister");
    await page.locator("#kc-login").click();
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
    await page.waitForTimeout(1500);
    await page.screenshot({ path: "test-results/phone-home.png" });
    await page.getByRole("button", { name: "Hoofdmenu" }).click();
    await page.waitForTimeout(400);
    await page.screenshot({ path: "test-results/phone-menu.png" });
    await page.getByRole("navigation").getByRole("link", { name: "Shows" }).click();
    await page.getByRole("tab").filter({ hasNotText: "Ontdekken" }).first().click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item h1")).toBeVisible();
    await page.waitForTimeout(1200);
    await page.screenshot({ path: "test-results/phone-item.png" });
    // Nothing is wider than the screen.
    const wide = await page.evaluate(() => {
        const page = document.getElementById("page")!;
        const out = [...page.querySelectorAll("*")]
            .filter((element) => element.getBoundingClientRect().right > 391 && !element.closest(".row, .people"))
            .slice(0, 5)
            .map((element) => `${element.tagName}.${element.className} ${Math.round(element.getBoundingClientRect().right)}`);
        return { page: page.scrollWidth, root: document.documentElement.scrollWidth, out };
    });
    console.log(wide);
    expect(wide.page).toBeLessThanOrEqual(390);
});
