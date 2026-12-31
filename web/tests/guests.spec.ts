// Who else is on a track is named with its artist, each leading to a page.

import { expect, test } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

/** Puts a guest on every track the server tells of. */
function withGuest(value: unknown): void {
    if (Array.isArray(value)) {
        value.forEach(withGuest);
    } else if (value && typeof value === "object") {
        const found = value as Record<string, unknown>;
        if (Array.isArray(found.artists)) {
            found.artists.push({ type: "FEATURED", person: { id: "00000000-0000-4000-8000-000000000001", name: "Hozier" } });
        }
        Object.values(found).forEach(withGuest);
    }
}

test("a track names the guests on it", async ({ page }) => {
    const errors = watchErrors(page);
    await page.route("**/graphql", async (route) => {
        const response = await route.fetch();
        const body: unknown = await response.json().catch(() => undefined);
        if (body === undefined) return route.fulfill({ response });
        withGuest(body);
        await route.fulfill({ response, json: body });
    });
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: /music|muziek/i }).first().click();
    await page.getByRole("tab", { name: /^albums$/i }).or(page.getByRole("link", { name: /^albums$/i })).first().click();
    await page.locator("main a[href*='/item/album-']").first().click();
    const line = page.locator(".by").filter({ hasText: "Hozier" }).first();
    await expect(line).toHaveText(/\S feat\. Hozier/);
    await expect(line.getByRole("link", { name: "Hozier" })).toHaveAttribute("href", /artist-00000000-0000-4000-8000-000000000001/);
    expect(errors).toEqual([]);
    // What is still being asked for when the test is done is no fault.
    await page.unrouteAll({ behavior: "ignoreErrors" });
});
