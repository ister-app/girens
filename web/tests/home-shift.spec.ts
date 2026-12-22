import { expect, test } from "@playwright/test";
import { signIn } from "./ister";

// The start page takes its shape at once: rows do not push each other down
// as their answers come in.
test("the start page does not jump while it loads", async ({ page }) => {
    await signIn(page);
    await expect(page.locator(".shelf .tile").first()).toBeVisible({ timeout: 30_000 });
    await page.waitForTimeout(1500);
    // Again, as someone who comes back to it: every answer a little late and
    // in its own time, as on a server that is far away.
    await page.addInitScript(() => {
        (window as unknown as { shifts: number[] }).shifts = [];
        new PerformanceObserver((list) => {
            for (const entry of list.getEntries() as unknown as { value: number; hadRecentInput: boolean }[]) {
                if (!entry.hadRecentInput) (window as unknown as { shifts: number[] }).shifts.push(entry.value);
            }
        }).observe({ type: "layout-shift", buffered: true });
    });
    let turn = 0;
    await page.route(/localhost:8080\/graphql/, async (route) => {
        await new Promise((done) => setTimeout(done, 150 + ((turn++ * 137) % 600)));
        await route.continue();
    });
    await page.reload();
    await expect(page.locator(".shelf .tile").first()).toBeVisible({ timeout: 30_000 });
    await page.waitForTimeout(4000);
    const shifts = await page.evaluate(() => (window as unknown as { shifts: number[] }).shifts);
    const total = shifts.reduce((sum, one) => sum + one, 0);
    console.log({ shifts: shifts.map((one) => +one.toFixed(3)), total: +total.toFixed(3) });
    expect(total).toBeLessThan(0.1);
});
