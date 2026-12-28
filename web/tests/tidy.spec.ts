import { expect, test } from "@playwright/test";
import { signIn, toPreferences } from "./ister";

// Every run of the checks signs in as a new device; this forgets the ones
// that are left over. Only run when asked: GIRENS_TEST_TIDY=1.
test("the devices the checks left behind are forgotten", async ({ page }) => {
    test.skip(!process.env.GIRENS_TEST_TIDY, "GIRENS_TEST_TIDY is not set");
    test.setTimeout(300_000);
    page.on("dialog", (dialog) => void dialog.accept());
    await signIn(page);
    await toPreferences(page);
    const left = page.locator(".list li", { hasText: /^\s*(Chrome \(Linux\)|Edge \(Windows\))/ }).filter({ hasNotText: "This device" });
    await page.waitForTimeout(1500);
    let before = await left.count();
    console.log("left behind:", before);
    while (before > 0) {
        await left.first().getByRole("button", { name: "Remove" }).click();
        await expect(left).toHaveCount(before - 1, { timeout: 15_000 });
        before--;
    }
});
