// Signing in to the Ister server of the development stack, as a user would.

import { expect } from "@playwright/test";
import type { Page } from "@playwright/test";

export const ISTER = process.env.GIRENS_TEST_ISTER ?? "localhost:8080";

/** What the page said that it should not have. */
export function watchErrors(page: Page): string[] {
    const errors: string[] = [];
    page.on("pageerror", (error) => errors.push(String(error)));
    page.on("console", (message) => {
        if (message.type() === "error") errors.push(message.text());
    });
    return errors;
}

export async function signIn(page: Page): Promise<void> {
    await page.goto("./");
    await page.getByRole("tab", { name: "Ister" }).click();
    await page.getByRole("textbox").fill(ISTER);
    await page.getByRole("button", { name: /Ister/ }).click();
    await page.locator("#username").fill(process.env.GIRENS_TEST_USER ?? "ister");
    await page.locator("#password").fill(process.env.GIRENS_TEST_PASSWORD ?? "ister");
    await page.locator("#kc-login").click();
    await expect(page.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
}

/** To the preferences, where the devices and the server are since they left the menu. */
export async function toPreferences(page: Page): Promise<void> {
    await page.getByRole("navigation").locator("a[href$='/settings']").click();
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
}

/** To the page of who runs the server, by way of the preferences. */
export async function toServer(page: Page): Promise<void> {
    await toPreferences(page);
    await page.locator("#settings-server a[href$='/server']").click();
    await expect(page.locator(".admin")).toBeVisible();
}
