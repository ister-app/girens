import { expect, test } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

// Needs a server from 6.6 on, and an admin to sign in as.
test("who runs the server can find out what went wrong on it", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Server", exact: true }).click();
    // The activity comes over the live connection.
    await expect(page.getByRole("heading", { name: "Activity" })).toBeVisible({ timeout: 20_000 });
    await page.screenshot({ path: "test-results/server.png", fullPage: true });
    await page.getByRole("link", { name: "Diagnostics" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Diagnostics" })).toBeVisible();

    // The work that failed, or that nothing did.
    await expect(page.locator(".work").first().or(page.getByText("Nothing Failed"))).toBeVisible();
    if (await page.locator(".work").count()) {
        await page.locator(".work .summary").first().click();
        await expect(page.getByRole("button", { name: "Try Again", exact: true })).toBeVisible();
    }
    await page.screenshot({ path: "test-results/diagnostics-failed.png", fullPage: true });

    await page.getByRole("button", { name: "Incomplete in the Libraries" }).click();
    await expect(page.getByRole("heading", { level: 2 })).toContainText(/found/i);
    await page.screenshot({ path: "test-results/diagnostics-incomplete.png" });

    await page.getByRole("button", { name: "What the Upkeep Found" }).click();
    await expect(page.locator(".report").first().or(page.getByText("No Upkeep Job Ran Yet"))).toBeVisible();

    await page.getByRole("button", { name: "Settings of the Nodes" }).click();
    await expect(page.locator(".report li").first()).toBeVisible();
    const all = await page.locator(".report li").count();
    await page.getByRole("searchbox", { name: "Search settings" }).fill("rabbitmq");
    await expect.poll(() => page.locator(".report li").count()).toBeLessThan(all);
    await page.screenshot({ path: "test-results/diagnostics-settings.png" });

    // A path nothing is at is told so.
    await page.getByRole("button", { name: "A File", exact: true }).click();
    await page.getByRole("textbox", { name: "Path on the server" }).fill("/media/movies/No Such Film (1900).mkv");
    await page.getByRole("button", { name: "Look", exact: true }).click();
    await expect(page.getByText("There is no such file")).toBeVisible();

    // The file of a film, from the menu of the film.
    await page.getByRole("navigation").getByRole("link", { name: "Movies", exact: true }).click();
    await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item h1")).toBeVisible();
    await page.getByRole("button", { name: "More" }).click();
    await page.getByRole("menuitem", { name: /File on the server/ }).click();
    await expect(page.getByText("On the storage")).toBeVisible();
    await page.getByRole("button", { name: "How Its Conversion Stands" }).click();
    await expect(page.getByRole("heading", { name: "Conversion of the File" })).toBeVisible();
    await page.screenshot({ path: "test-results/diagnostics-file.png", fullPage: true });
    expect(errors).toEqual([]);
});
