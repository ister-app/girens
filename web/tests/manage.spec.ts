import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

// Needs an admin to sign in as, and for the upload a directory of films
// the server may write to. `GIRENS_TEST_UPLOAD` is a folder with a film in
// it to send, `GIRENS_TEST_COVER` a picture; without them those steps are
// skipped.
const FOLDER = process.env.GIRENS_TEST_UPLOAD;
const COVER = process.env.GIRENS_TEST_COVER;

async function openMovies(page: Page): Promise<void> {
    await page.getByRole("navigation").getByRole("link", { name: "Movies", exact: true }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Movies" })).toBeVisible();
}

test("a view is kept, looked at, changed and deleted", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await openMovies(page);
    await page.getByRole("button", { name: "Views" }).click();
    await page.getByRole("menuitem", { name: "New view…" }).click();
    const dialog = page.getByRole("dialog");
    await dialog.getByRole("textbox").first().fill("Girens web test");
    await dialog.getByRole("button", { name: "Add a rule" }).click();
    await dialog.locator(".rule .value").fill("a");
    await dialog.getByRole("button", { name: "Count what fits" }).click();
    await expect(dialog.locator(".fits")).toContainText(/fit/);
    await dialog.getByRole("button", { name: "Create" }).click();
    // What fits comes instead of the library.
    await expect(page.locator(".fits strong")).toHaveText("Girens web test");
    await expect(page.locator(".fitting .tile").first()).toBeVisible();
    const fitting = await page.locator(".fitting .tile").count();
    await page.screenshot({ path: "test-results/view.png" });

    await page.getByRole("button", { name: "Edit" }).click();
    await page.getByRole("dialog").locator(".rule .value").fill("zzzz-nothing");
    await page.getByRole("dialog").getByRole("button", { name: "Save" }).click();
    await expect(page.getByText("Nothing fits this view")).toBeVisible();
    expect(fitting).toBeGreaterThan(0);

    // It is in the list, and gone after it was deleted.
    await page.getByRole("button", { name: "Views" }).click();
    await expect(page.getByRole("menuitem", { name: "Girens web test" })).toBeVisible();
    await page.keyboard.press("Escape");
    page.once("dialog", (asked) => void asked.accept());
    await page.locator(".fits").getByRole("button", { name: "Delete" }).click();
    await expect(page.locator(".fits")).toHaveCount(0);
    await page.getByRole("button", { name: "Views" }).click();
    await expect(page.getByRole("menuitem", { name: "Girens web test" })).toHaveCount(0);
    expect(errors).toEqual([]);
});

test("who runs the server chooses and adds artwork, and has details fetched again", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await openMovies(page);
    await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item h1")).toBeVisible();
    await page.getByRole("button", { name: "More" }).click();
    await expect(page.getByRole("menuitem", { name: "Fetch details again" })).toBeVisible();
    await page.getByRole("menuitem", { name: "Choose artwork…" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.getByRole("tab", { name: "Cover" })).toBeVisible();
    await expect(dialog.locator(".choices li").first().or(dialog.getByText("There are no pictures to choose from"))).toBeVisible();
    const before = await dialog.locator(".choices li").count();

    // A frame of the video is added, and removed again.
    await dialog.getByRole("button", { name: "Take from the video…" }).click();
    await dialog.getByRole("textbox").fill("0:00:03");
    await dialog.getByRole("button", { name: "Take this picture" }).click();
    await expect(dialog.locator(".choices li")).toHaveCount(before + 1, { timeout: 30_000 });
    await expect(dialog.getByText("Added here")).toBeVisible();
    await expect(dialog.locator(".choices li.chosen img")).toBeVisible();
    await page.screenshot({ path: "test-results/artwork.png" });
    page.once("dialog", (asked) => void asked.accept());
    await dialog.getByRole("button", { name: "Remove this picture" }).first().click();
    await expect(dialog.locator(".choices li")).toHaveCount(before);

    if (COVER) {
        await dialog.getByLabel("Upload a picture…").setInputFiles(COVER);
        await expect(dialog.locator(".choices li")).toHaveCount(before + 1, { timeout: 30_000 });
        page.once("dialog", (asked) => void asked.accept());
        await dialog.getByRole("button", { name: "Remove this picture" }).first().click();
        await expect(dialog.locator(".choices li")).toHaveCount(before);
    }
    await dialog.getByRole("button", { name: "Let the server choose" }).click();
    await dialog.getByRole("button", { name: "Close" }).click();
    expect(errors).toEqual([]);
});

test("who runs the server sends a folder into a library", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Server", exact: true }).click();
    await expect(page.getByRole("button", { name: "Look for new podcast episodes" })).toBeVisible();
    await expect(page.getByRole("heading", { name: "Photo folders" })).toBeVisible();
    await page.screenshot({ path: "test-results/server-folders.png", fullPage: true });
    await page.getByRole("link", { name: "Upload" }).click();
    await expect(page.getByRole("heading", { level: 1, name: "Upload to a library" })).toBeVisible();
    await expect(page.locator(".list li").first()).toBeVisible();
    test.skip(!FOLDER, "no folder to send");

    // Into the first directory of films the server may write to.
    const target = page.locator(".list li:not(.off)").filter({ hasText: "Movies" }).first();
    await target.getByRole("radio").check();
    await page.getByLabel("Choose a folder…").setInputFiles(FOLDER!);
    await expect(page.getByLabel("Name of the folder on the server")).toHaveValue(/.+/);
    // So that it can be sent again where an earlier run left it.
    await page.getByLabel("Replace files that are there already").check();
    await page.getByRole("button", { name: "Preview" }).click();
    await expect(page.getByRole("heading", { name: "What the server makes of it" })).toBeVisible();
    await expect(page.locator(".preview .summary")).toContainText("To send");
    // What is not a film is left out, and can be shown alone.
    await page.getByText(/Only the \d+ that/).click();
    const lines = page.locator(".preview .report").last().locator("li");
    await expect(lines.filter({ hasText: "notes.xyz" })).toHaveCount(1);
    await expect(lines.locator(".good")).toHaveCount(0);
    await expect(page.locator(".preview .summary")).toContainText("1 file");
    await page.screenshot({ path: "test-results/upload-preview.png", fullPage: true });

    await page.getByRole("button", { name: "Upload", exact: true }).click();
    await expect(page.getByRole("heading", { name: /was sent/ })).toBeVisible({ timeout: 60_000 });
    await expect(page.getByText(/1 of 1 files/)).toBeVisible();
    await page.screenshot({ path: "test-results/upload-done.png" });
    expect(errors).toEqual([]);
});

test("a directory is checked for files that are gone", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Server", exact: true }).click();
    await page.getByRole("link", { name: "Diagnostics" }).click();
    await page.getByRole("button", { name: "What the Upkeep Found" }).click();
    const directories = page.getByRole("combobox", { name: "Directory to check" });
    await expect(directories).toBeVisible();
    await directories.selectOption({ index: 1 });
    await page.getByRole("button", { name: "Check", exact: true }).click();
    await expect(page.getByText(/Checking; what is found|being checked already/)).toBeVisible();
    expect(errors).toEqual([]);
});

test("an album of photos gets members, and a folder of photos somebody it is for", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await page.getByRole("navigation").getByRole("link", { name: "Photos", exact: true }).click();
    await page.getByRole("tab", { name: "Albums" }).click();
    const known = page.locator(".albums .album").filter({ hasText: "Girens web members" });
    await expect(page.getByRole("button", { name: "New album" })).toBeVisible();
    // The albums there are have come by now.
    await page.waitForLoadState("networkidle");
    if (!(await known.count())) {
        page.once("dialog", (asked) => void asked.accept("Girens web members"));
        await page.getByRole("button", { name: "New album" }).click();
    }
    await known.first().click();
    await page.getByRole("button", { name: "Members" }).click();
    const dialog = page.getByRole("dialog");
    await expect(dialog.getByText("The album is shared with nobody yet")).toBeVisible();
    // Somebody is let in, may do more, and is taken out again.
    const others = dialog.getByRole("combobox", { name: "Add somebody" });
    await others.selectOption({ index: 1 });
    await dialog.getByRole("button", { name: "Add", exact: true }).click();
    const member = dialog.locator(".members li");
    await expect(member).toHaveCount(1);
    await member.getByRole("combobox").selectOption("CONTRIBUTOR");
    await expect(member.getByRole("combobox")).toHaveValue("CONTRIBUTOR");
    await page.screenshot({ path: "test-results/members.png" });
    await member.getByRole("button").click();
    await expect(member).toHaveCount(0);
    await dialog.getByRole("button", { name: "Close" }).click();

    // A folder of photos is given to everybody and back to who had it.
    await page.getByRole("navigation").getByRole("link", { name: "Server", exact: true }).click();
    const folders = page.locator("section").filter({ has: page.getByRole("heading", { name: "Photo folders" }) });
    const owner = folders.getByRole("combobox").first();
    await expect(owner).toBeVisible();
    const was = await owner.inputValue();
    await owner.selectOption(was === "*" ? "" : "*");
    await expect(owner).toHaveValue(was === "*" ? "" : "*");
    await page.reload();
    await expect(owner).toHaveValue(was === "*" ? "" : "*");
    await folders.scrollIntoViewIfNeeded();
    await page.screenshot({ path: "test-results/folders.png" });
    await owner.selectOption(was);
    await expect(owner).toHaveValue(was);
    expect(errors).toEqual([]);
});

test("the order of a library is kept", async ({ page }) => {
    const errors = watchErrors(page);
    await signIn(page);
    await openMovies(page);
    await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    const sort = page.getByRole("button", { name: "Sort", exact: true });
    await sort.click();
    const chosen = page.getByRole("menuitem").nth(1);
    const name = (await chosen.innerText()).trim();
    await chosen.click();
    await expect(sort).toContainText(name);
    const way = page.getByRole("button", { name: /^(Ascending|Descending)$/ });
    const was = await way.getAttribute("aria-label");
    await way.click();
    await expect(way).not.toHaveAttribute("aria-label", was!);
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    // The server keeps it: it is there again in a page that starts anew.
    await page.reload();
    await page.getByRole("tab").filter({ hasNotText: "Discover" }).first().click();
    await expect(sort).toContainText(name);
    await expect(way).not.toHaveAttribute("aria-label", was!);
    await expect(page.locator(".grid .tile").first()).toBeVisible();
    // Back to the order a library starts in.
    await sort.click();
    await page.getByRole("menuitem").first().click();
    await expect(way).toBeVisible();
    if ((await way.getAttribute("aria-label")) === "Descending") await way.click();
    await expect(way).toHaveAttribute("aria-label", "Ascending");
    expect(errors).toEqual([]);
});
