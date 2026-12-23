// Takes the pictures of the guide (doc/user): a walk through the page, once
// in every language the guide is written in. Not one of the checks: it only
// runs when asked, by `ci/build-docs.sh`.
//
//     GIRENS_TOUR=1 npx playwright test tests/tour.spec.ts
//
// The pictures go to `doc/user/images/<language>/`, or the folder in
// `GIRENS_TOUR_DIR`. What is looked for is found by what it is, not by what
// it says, so that the same walk works in every language.

import path from "node:path";
import { fileURLToPath } from "node:url";
import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { ISTER } from "./ister";

const HERE = path.dirname(fileURLToPath(import.meta.url));
const OUT = process.env.GIRENS_TOUR_DIR ?? path.resolve(HERE, "../../doc/user/images");
const LANGUAGES = [
    { name: "en", locale: "en-US" },
    { name: "nl", locale: "nl-NL" },
];

test.skip(!process.env.GIRENS_TOUR, "only for the guide: set GIRENS_TOUR=1");
test.describe.configure({ mode: "serial" });

/** Waits until the covers in view are drawn and nothing moves any more. */
async function settle(page: Page): Promise<void> {
    await page.waitForLoadState("networkidle").catch(() => undefined);
    await page
        .waitForFunction(() => [...document.images].filter((image) => image.offsetParent).every((image) => image.complete), undefined, {
            timeout: 15_000,
        })
        .catch(() => undefined);
    await page.waitForTimeout(700);
}

async function signIn(page: Page): Promise<void> {
    await page.getByRole("tab", { name: "Ister" }).click();
    await page.getByRole("textbox").fill(ISTER);
    await page.getByRole("button", { name: /Ister/ }).click();
    await page.locator("#username").fill(process.env.GIRENS_TEST_USER ?? "ister");
    await page.locator("#password").fill(process.env.GIRENS_TEST_PASSWORD ?? "ister");
    await page.locator("#kc-login").click();
    await expect(page.locator(".tile").first()).toBeVisible({ timeout: 30_000 });
}

/** Opens a library by the name the server gives it, on the list of all it holds. */
async function library(page: Page, name: string): Promise<void> {
    await page.getByRole("navigation").getByRole("link", { name, exact: true }).click();
    await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
    // A library opens on what it suggests, with everything as the tab after
    // it; one that has nothing to suggest only has the tab of everything.
    await expect(page.getByRole("tab").first()).toBeVisible();
    await page.waitForTimeout(500);
    const tabs = page.getByRole("tab");
    if ((await tabs.count()) > 1) await tabs.nth(1).click();
    await expect(page.locator(".grid .tile").first()).toBeVisible({ timeout: 20_000 });
}

for (const language of LANGUAGES) {
    test.describe(`the guide in ${language.name}`, () => {
        const shot = (name: string) => path.join(OUT, language.name, `${name}.png`);

        test.describe("on a computer", () => {
            test.use({ viewport: { width: 1280, height: 800 }, locale: language.locale, colorScheme: "light" });

            test("signing in, browsing and playing", async ({ page }) => {
                test.setTimeout(240_000);
                await page.goto("./");
                await expect(page.getByRole("heading", { level: 1 })).toBeVisible({ timeout: 30_000 });
                await settle(page);
                await page.screenshot({ path: shot("sign-in") });

                await signIn(page);
                await settle(page);
                await page.screenshot({ path: shot("home") });

                await library(page, "Shows");
                await settle(page);
                await page.screenshot({ path: shot("library") });
                await page.locator(".grid .tile a.open").first().click();
                await expect(page.locator("article.item h1")).toBeVisible();
                await settle(page);
                await page.screenshot({ path: shot("show") });

                await library(page, "Movies");
                await page.locator(".grid .tile a.open").first().click();
                await expect(page.locator("article.item h1")).toBeVisible();
                await settle(page);
                await page.screenshot({ path: shot("film") });

                await library(page, "Music");
                await page.locator(".grid .tile a.open").first().click();
                await expect(page.locator("article.item h1")).toBeVisible();
                await settle(page);
                await page.screenshot({ path: shot("music") });

                await page.getByRole("searchbox").fill("the");
                await expect(page.locator(".tile").first()).toBeVisible({ timeout: 15_000 });
                await settle(page);
                await page.screenshot({ path: shot("search") });

                await page.getByRole("navigation").locator("a[href$='/settings']").click();
                await expect(page.getByRole("heading", { level: 1 })).toBeVisible();
                await settle(page);
                await page.screenshot({ path: shot("settings") });
            });
        });

        test.describe("on a phone", () => {
            test.use({ viewport: { width: 390, height: 800 }, locale: language.locale, colorScheme: "light", hasTouch: true });

            test("the same in a narrow window", async ({ page }) => {
                test.setTimeout(120_000);
                await page.goto("./");
                await expect(page.getByRole("heading", { level: 1 })).toBeVisible({ timeout: 30_000 });
                await signIn(page);
                await settle(page);
                await page.screenshot({ path: shot("phone-home") });
                await page.locator("header button").first().click();
                await expect(page.getByRole("navigation")).toBeVisible();
                await page.waitForTimeout(500);
                await page.screenshot({ path: shot("phone-menu") });
            });
        });
    });
}
