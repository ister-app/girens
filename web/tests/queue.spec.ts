// The queue of the player: a line is dragged to another place
// and taken out, with a mouse, with the keys, with a finger and with the
// remote of a television.

import { expect, test } from "@playwright/test";
import type { Locator, Page } from "@playwright/test";
import { signIn, watchErrors } from "./ister";

/** Plays the first album and opens the queue of the player. */
async function openQueue(page: Page, query = ""): Promise<Locator> {
    await signIn(page);
    if (query) await page.goto(`./${query}`);
    return playAlbum(page);
}

async function playAlbum(page: Page): Promise<Locator> {
    const menu = page.getByRole("button", { name: "Main menu" });
    if (await menu.isVisible()) await menu.click();
    await page.getByRole("navigation").getByRole("link", { name: "Music" }).click();
    await page.getByRole("tab", { name: "Albums" }).click();
    await page.locator(".grid .tile a.open").first().click();
    await expect(page.locator("article.item .tracks li").first()).toBeVisible();
    await page.locator("article.item .tracks li .track .name").first().click();
    const bar = page.getByRole("contentinfo", { name: "Player" });
    const player = page.getByRole("dialog", { name: "Player" });
    // On a television the player comes up by itself.
    await expect(bar.or(player).first()).toBeVisible({ timeout: 30_000 });
    if (await page.locator("html[data-tv]").count()) {
        await expect(player).toBeVisible();
    } else {
        // A narrow bar has no button for it: its title opens the player.
        const open = bar.getByRole("button", { name: /Open the player/ });
        if (await open.isVisible()) await open.click();
        else await bar.locator("button.title").click();
    }
    await player.getByRole("button", { name: "Play queue" }).click();
    const queue = player.getByRole("complementary", { name: "Play queue" });
    await expect(queue.locator("li").nth(2)).toBeVisible();
    return queue;
}

function titles(queue: Locator): Promise<string[]> {
    return queue.locator("li .title").allTextContents();
}

async function stop(page: Page): Promise<void> {
    await page.keyboard.press("Escape");
    await page.getByRole("contentinfo", { name: "Player" }).getByRole("button", { name: "Stop" }).click();
}

test("what is to come is dragged to another place, the lines between making room", async ({ page }) => {
    const errors = watchErrors(page);
    const queue = await openQueue(page);
    const before = await titles(queue);
    expect(before.length).toBeGreaterThanOrEqual(4);
    // What plays is moved too, but not taken out.
    await expect(queue.locator("li").first().locator("button.grip")).toHaveCount(1);
    await expect(queue.locator("li").first().getByRole("button", { name: "Remove" })).toHaveCount(0);

    const grip = (await queue.locator("li").nth(1).locator("button.grip").boundingBox())!;
    const line = (await queue.locator("li").nth(1).boundingBox())!.height;
    await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
    await page.mouse.down();
    await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2 + line * 2, { steps: 8 });
    await page.waitForTimeout(250);
    // The two it passed have gone up a line, while it is still held.
    const shifted = await queue.locator("li").evaluateAll((lines) => lines.map((line) => new DOMMatrix(getComputedStyle(line).transform).m42));
    expect(Math.round(shifted[2])).toBe(-Math.round(line));
    expect(Math.round(shifted[3])).toBe(-Math.round(line));
    expect(Math.round(shifted[1])).toBe(Math.round(line * 2));
    await page.screenshot({ path: "test-results/queue-drag.png" });
    await page.mouse.up();
    const moved = [before[0], before[2], before[3], before[1], ...before.slice(4)];
    await expect.poll(() => titles(queue)).toEqual(moved);
    // The server has it so too: the queue is the same when it is read again.
    await page.waitForTimeout(1000);
    expect(await titles(queue)).toEqual(moved);

    // With the keys: one place up, and out.
    await queue.locator("li").nth(3).locator("button.queued").focus();
    await page.keyboard.press("Alt+ArrowUp");
    const stepped = [moved[0], moved[1], moved[3], moved[2], ...moved.slice(4)];
    await expect.poll(() => titles(queue)).toEqual(stepped);
    // The keys went along with the line.
    await expect(queue.locator("li").nth(2).locator("button.queued")).toBeFocused();
    await page.keyboard.press("Delete");
    const left = stepped.filter((_, index) => index !== 2);
    await expect.poll(() => titles(queue)).toEqual(left);

    // The cross of a line shows under the mouse.
    const second = queue.locator("li").nth(1);
    await expect(second.getByRole("button", { name: "Remove" })).toHaveCSS("opacity", "0");
    await second.hover();
    await expect(second.getByRole("button", { name: "Remove" })).toHaveCSS("opacity", "1");
    await second.getByRole("button", { name: "Remove" }).click();
    await expect.poll(() => titles(queue)).toEqual(left.filter((_, index) => index !== 1));
    await stop(page);
    expect(errors).toEqual([]);
});

test("what plays is moved too, and what played goes back behind it", async ({ page }) => {
    const errors = watchErrors(page);
    const queue = await openQueue(page);
    const before = await titles(queue);
    expect(before.length).toBeGreaterThanOrEqual(4);
    // Paused, so that what plays stays what it is.
    await page.getByRole("dialog", { name: "Player" }).getByRole("button", { name: "Pause", exact: true }).click();
    const now = queue.locator("li.now .title");
    const drag = async (from: number, lines: number): Promise<void> => {
        await expect(queue.locator("li.lifted")).toHaveCount(0);
        const grip = (await queue.locator("li").nth(from).locator("button.grip").boundingBox())!;
        const line = (await queue.locator("li").nth(from).boundingBox())!.height;
        const [x, y] = [grip.x + grip.width / 2, grip.y + grip.height / 2];
        await page.mouse.move(x, y);
        await page.mouse.down();
        await page.mouse.move(x, y + line * lines, { steps: 8 });
        await page.mouse.up();
    };

    // What plays, two places down: it still plays, and two have played.
    await drag(0, 2);
    const moved = [before[1], before[2], before[0], ...before.slice(3)];
    await expect.poll(() => titles(queue)).toEqual(moved);
    await expect(now).toHaveText([before[0]]);
    await expect(queue.locator("li").nth(2)).toHaveClass(/now/);

    // What played, to right after what plays.
    await drag(0, 2);
    const again = [before[2], before[0], before[1], ...before.slice(3)];
    await expect.poll(() => titles(queue)).toEqual(again);
    await expect(now).toHaveText([before[0]]);
    // The server has it so too.
    await page.waitForTimeout(1000);
    expect(await titles(queue)).toEqual(again);
    await expect(now).toHaveText([before[0]]);
    await page.getByRole("dialog", { name: "Player" }).getByRole("button", { name: "Next", exact: true }).click();
    await expect(now).toHaveText([before[1]], { timeout: 15_000 });
    await stop(page);
    expect(errors).toEqual([]);
});

test.describe("under a finger", () => {
    test.use({ viewport: { width: 390, height: 800 }, hasTouch: true, isMobile: true });

    test("a line that is slid aside is taken out", async ({ page }) => {
        const queue = await openQueue(page);
        const before = await titles(queue);
        // No cross: a finger slides the line.
        await expect(queue.locator("li").nth(1).getByRole("button", { name: "Remove" })).toBeHidden();
        const box = (await queue.locator("li").nth(1).locator(".names").boundingBox())!;
        const slide = async (by: number): Promise<void> => {
            const [x, y] = [box.x + box.width / 2, box.y + box.height / 2];
            const client = await page.context().newCDPSession(page);
            const at = (x: number) => [{ x, y, id: 1 }];
            await client.send("Input.dispatchTouchEvent", { type: "touchStart", touchPoints: at(x) });
            for (let step = 1; step <= 6; step++) {
                await client.send("Input.dispatchTouchEvent", { type: "touchMove", touchPoints: at(x + (by * step) / 6) });
                await page.waitForTimeout(20);
            }
            if (Math.abs(by) > 100) await page.screenshot({ path: "test-results/queue-swipe.png" });
            await client.send("Input.dispatchTouchEvent", { type: "touchEnd", touchPoints: [] });
        };
        // Not far enough: it comes back.
        await slide(-40);
        await page.waitForTimeout(500);
        expect(await titles(queue)).toEqual(before);
        await slide(-200);
        await expect.poll(() => titles(queue)).toEqual(before.filter((_, index) => index !== 1));
        // What plays stays, however far it is slid.
        expect((await titles(queue))[0]).toBe(before[0]);
    });
});

test("on a television a line shows what the remote can do with it", async ({ page }) => {
    const queue = await openQueue(page, "?tv");
    await expect(page.locator("html[data-tv]")).toBeAttached();
    const before = await titles(queue);
    const on = (): Promise<string> =>
        page.evaluate(() => {
            const active = document.activeElement;
            const lines = [...document.querySelectorAll(".queue-list li")];
            return `${lines.findIndex((line) => line.contains(active))} ${active?.getAttribute("aria-label") ?? "line"}`;
        });
    await queue.locator("li").nth(1).locator("button.queued").focus();
    await page.keyboard.press("ArrowRight");
    expect(await on()).toBe("1 Move up");
    await page.keyboard.press("ArrowRight");
    expect(await on()).toBe("1 Move down");
    await page.screenshot({ path: "test-results/queue-tv.png" });
    await page.keyboard.press("Enter");
    const moved = [before[0], before[2], before[1], ...before.slice(3)];
    await expect.poll(() => titles(queue)).toEqual(moved);
    // The remote went along with the line, to move it on.
    await expect.poll(on).toBe("2 Move down");
    await page.keyboard.press("ArrowRight");
    expect(await on()).toBe("2 Remove");
    await page.keyboard.press("Enter");
    await expect.poll(() => titles(queue)).toEqual(moved.filter((_, index) => index !== 2));
    await expect.poll(on).toBe("2 line");
    // Down the list with the arrows, as before.
    await page.keyboard.press("ArrowDown");
    expect(await on()).toBe("3 line");
});

test("the queue of a player elsewhere is changed from here", async ({ browser }) => {
    test.setTimeout(180_000);
    const here = await (await browser.newContext()).newPage();
    // Under a name of its own, to tell it from what other checks left on the server.
    const agent = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Safari/537.36 Edg/140.0.0.0";
    const there = await (await browser.newContext({ userAgent: agent })).newPage();
    await signIn(there);
    await signIn(here);
    const theirs = await playAlbum(there);
    const before = await titles(theirs);
    // Paused, so that what plays stays what it is while the queue is changed.
    await there.getByRole("dialog", { name: "Player" }).getByRole("button", { name: "Pause", exact: true }).click();

    await here.getByRole("banner").getByRole("link", { name: "Now playing" }).click();
    const card = here.locator(".devices article.card").filter({ hasText: "Edge (Windows)" }).first();
    await card.getByRole("button", { name: /^Control / }).click();
    const player = here.getByRole("dialog", { name: "Player" });
    await expect(player.locator(".there")).toContainText("Playing on ", { timeout: 15_000 });
    await player.getByRole("button", { name: "Play queue" }).click();
    const queue = player.getByRole("complementary", { name: "Play queue" });
    await expect.poll(() => titles(queue), { timeout: 15_000 }).toEqual(before);

    // Dragged here, it is moved there.
    const grip = (await queue.locator("li").nth(1).locator("button.grip").boundingBox())!;
    const line = (await queue.locator("li").nth(1).boundingBox())!.height;
    await here.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
    await here.mouse.down();
    await here.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2 + line, { steps: 6 });
    await here.mouse.up();
    const moved = [before[0], before[2], before[1], ...before.slice(3)];
    await expect.poll(() => titles(queue)).toEqual(moved);
    await expect.poll(() => titles(theirs), { timeout: 15_000 }).toEqual(moved);

    // Taken out here, it is gone there.
    await expect(queue.locator("li.lifted")).toHaveCount(0);
    await queue.locator("li").nth(3).locator("button.queued").focus();
    await here.keyboard.press("Delete");
    const left = moved.filter((_, index) => index !== 3);
    await expect.poll(() => titles(queue)).toEqual(left);
    await expect.poll(() => titles(theirs), { timeout: 15_000 }).toEqual(left);
    await here.waitForTimeout(1500);
    expect(await titles(queue)).toEqual(left);

    await player.getByRole("button", { name: "Stop" }).click();
    await expect(there.getByRole("contentinfo", { name: "Player" })).toBeHidden({ timeout: 15_000 });
});
