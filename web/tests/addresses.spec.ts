import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { ISTER, signIn } from "./ister";

/** The server the address of the page names. */
function named(page: Page): string {
    const found = /#\/s\/([^/?]+)/.exec(page.url());
    return found ? decodeURIComponent(found[1]) : "";
}

async function keycloak(page: Page, user: string): Promise<void> {
    await page.locator("#username").fill(user);
    await page.locator("#password").fill(user);
    await page.locator("#kc-login").click();
    await expect(page.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
}

test("an address names its server and leads there from a browser that is not signed in", async ({ browser }) => {
    const first = await (await browser.newContext()).newPage();
    await signIn(first);
    await expect.poll(() => named(first)).toBe(ISTER);
    await first.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await first.getByRole("tab", { name: "Everything" }).click();
    await first.locator(".grid .tile a.open").first().click();
    const title = (await first.locator("article.item h1").textContent())!.trim();
    const link = first.url();
    expect(link).toContain("/item/");

    // An address from before the server was in it still leads to the page.
    const old = link.replace(/#\/s\/[^/]+/, "#");
    await first.goto("about:blank");
    await first.goto(old);
    await expect(first.locator("article.item h1")).toHaveText(title, { timeout: 30_000 });
    await expect.poll(() => named(first)).toBe(ISTER);

    // Someone else, signed in nowhere: the link says what to sign in to,
    // and the page it is of comes after.
    const second = await (await browser.newContext()).newPage();
    await second.goto(link);
    await expect(second.getByText(`Sign in to ${ISTER} to open this link`)).toBeVisible({ timeout: 30_000 });
    await expect(second.getByRole("textbox")).toHaveValue(ISTER);
    await second.getByRole("button", { name: /Ister/ }).click();
    await keycloak(second, "ister");
    await expect(second.locator("article.item h1")).toHaveText(title, { timeout: 30_000 });
    expect(second.url()).toBe(link);
});

test("two tabs show two servers, each its own", async ({ browser }) => {
    const context = await browser.newContext();
    const one = await context.newPage();
    await signIn(one);
    await expect.poll(() => named(one)).toBe(ISTER);

    // The same server by another name, as another user: a second account.
    const other = ISTER.replace("localhost", "127.0.0.1");
    const two = await context.newPage();
    await two.goto("./");
    await expect(two.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
    await two.locator("header .account").click();
    await two.getByRole("menuitem", { name: "Accounts" }).click();
    await two.getByRole("button", { name: "Add an account" }).click();
    await two.getByRole("tab", { name: "Ister" }).click();
    await two.getByRole("textbox").fill(other);
    await context.clearCookies();
    await two.getByRole("button", { name: /Ister/ }).click();
    await keycloak(two, "ister2");
    await expect.poll(() => named(two)).toBe(other);

    // The first tab is where it was, also after it is loaded again.
    await one.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await expect(one.getByRole("heading", { level: 1, name: "Movies" })).toBeVisible();
    await one.reload();
    await expect(one.getByRole("heading", { level: 1, name: "Movies" })).toBeVisible({ timeout: 30_000 });
    expect(named(one)).toBe(ISTER);
    await two.reload();
    await expect(two.getByRole("navigation")).toBeVisible({ timeout: 30_000 });
    expect(named(two)).toBe(other);

    // A link to the other server changes the server of the tab it is opened in.
    await two.goto(one.url());
    await expect(two.getByRole("heading", { level: 1, name: "Movies" })).toBeVisible({ timeout: 30_000 });
    expect(named(two)).toBe(ISTER);
    await two.locator("header .account").click();
    await two.getByRole("menuitem", { name: "Accounts" }).click();
    await expect(two.locator(".entry.current")).toContainText(ISTER);
});

test("the server a page is served with is offered first, once", async ({ browser }) => {
    const context = await browser.newContext();
    // As when the page is served by an Ister server: it tells of itself.
    const told = await (await fetch(`http://${ISTER}/.well-known/ister`)).text();
    await context.route("http://localhost:5183/.well-known/ister", (route) =>
        route.fulfill({ contentType: "text/plain", body: told, headers: { "access-control-allow-origin": "*" } }),
    );
    const page = await context.newPage();
    await page.goto("./");
    const offer = page.getByRole("button", { name: /^Sign in to (?!an Ister)/ });
    await expect(offer).toBeVisible({ timeout: 30_000 });
    await page.screenshot({ path: "test-results/offered.png" });
    await offer.click();
    await keycloak(page, "ister");
    expect(named(page)).toBe("localhost:5183");

    // Signed out again, it is not offered a second time.
    await page.locator("header .account").click();
    await page.getByRole("menuitem", { name: "Accounts" }).click();
    page.on("dialog", (dialog) => void dialog.accept());
    await page.getByRole("button", { name: "Sign out" }).click();
    await expect(page.getByRole("tab", { name: "Plex" })).toBeVisible({ timeout: 30_000 });
    await page.reload();
    await expect(page.getByRole("tab", { name: "Plex" })).toBeVisible({ timeout: 30_000 });
    await expect(offer).toBeHidden();
});
