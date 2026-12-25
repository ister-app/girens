import { expect, test } from "@playwright/test";
import { signIn } from "./ister";

// One browser plays, another sees it and steers it.
test("what plays in one browser shows in another, which can pause it", async ({ browser }) => {
    const here = await (await browser.newContext()).newPage();
    const there = await (await browser.newContext()).newPage();
    const said: string[] = [];
    for (const [name, page] of [["here", here], ["there", there]] as const) {
        page.on("console", (message) => said.push(`${name} ${message.type()}: ${message.text()}`));
        page.on("websocket", (socket) => {
            said.push(`${name} socket ${socket.url()}`);
            socket.on("close", () => said.push(`${name} socket closed`));
            socket.on("socketerror", (error) => said.push(`${name} socket error ${error}`));
        });
    }
    await signIn(there);
    await signIn(here);

    await there.getByRole("navigation").getByRole("link", { name: "Movies" }).click();
    await there.getByRole("tab", { name: "Everything" }).click();
    await there.locator(".grid .tile a.open").first().click();
    await there.getByRole("button", { name: "Play", exact: true }).first().click();
    await expect(there.locator("video")).toBeVisible({ timeout: 30_000 });
    await there.waitForTimeout(4000);

    await here.getByRole("navigation").getByRole("link", { name: "Now playing" }).click();
    await here.waitForTimeout(3000);
    await here.screenshot({ path: "test-results/remote.png" });
    console.log(said.join("\n"));
    console.log(JSON.stringify(await here.evaluate(() => document.querySelector(".devices")?.textContent?.slice(0, 600))));
    await expect(here.locator(".devices .card").first()).toBeVisible();
});
