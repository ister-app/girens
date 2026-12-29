// What the page says it plays as it is in a file: in a browser what that
// says it can be fed, and on a television of LG what its version and its
// own answers come to.
// Asked of the part that knows, which needs no server.

import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";

const agent = (chrome: number) =>
    `Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${chrome}.0.0.0 Safari/537.36 WebAppManager`;

interface Played {
    video: string[];
    sound: string[];
    containers: string[];
}

/** The formats told, without how far each of them plays. */
const formats = (told: string[]) => told.map((one) => one.split(":")[0]);

/** A television that answers `configs` when asked what it is. */
async function withTelevision(page: Page, configs: Record<string, unknown>): Promise<void> {
    await page.addInitScript((answer) => {
        class PalmServiceBridge {
            onservicecallback: ((answer: string) => void) | null = null;
            call(address: string, parameters: string): void {
                const names = (JSON.parse(parameters) as { configNames?: string[] }).configNames ?? [];
                const found = Object.fromEntries(names.filter((name) => name in answer).map((name) => [name, answer[name]]));
                const told = address.endsWith("/getConfigs")
                    ? { returnValue: true, configs: found }
                    : { returnValue: false, errorText: "Denied" };
                setTimeout(() => this.onservicecallback?.(JSON.stringify(told)), 0);
            }
        }
        (window as unknown as Record<string, unknown>).PalmServiceBridge = PalmServiceBridge;
    }, configs);
}

/** What the page tells the player, after the television was asked. */
async function played(page: Page): Promise<Played | undefined> {
    await page.goto("./");
    return page.evaluate(async (address) => {
        const plays = (await import(/* @vite-ignore */ address)) as {
            askTelevision(): Promise<unknown>;
            played(): Played | undefined;
        };
        await plays.askTelevision();
        return plays.played();
    }, new URL("src/core/plays.ts", page.url()).href);
}

/** What a browser that can be fed the formats in `fed` tells the player. */
async function toldBy(page: Page, fed: string[]): Promise<Played | undefined> {
    await page.goto("./");
    return page.evaluate(
        async ([address, fed]) => {
            const plays = (await import(/* @vite-ignore */ address as string)) as {
                playedInBrowser(asks: (type: string) => boolean, opens: (type: string) => boolean): Played | undefined;
            };
            const asks = (type: string) => (fed as string[]).some((codec) => type === codec || type.includes(`"${codec}"`));
            return plays.playedInBrowser(asks, asks);
        },
        [new URL("src/core/plays.ts", page.url()).href, fed] as const,
    );
}

test("a browser tells what it can be fed", async ({ page }) => {
    // The browser the tests run in: H.264 and AAC at the least.
    const here = (await played(page))!;
    expect(formats(here.video)).toContain("h264");
    expect(here.containers).toContain("mp4");
    expect(here.sound).toContain("aac");
    // One with only that is given no HEVC, HDR or Dolby sound.
    expect(await toldBy(page, ["avc1.640028", "mp4a.40.2", "audio/mpeg", "opus"])).toEqual({
        video: ["h264:8"],
        sound: ["aac", "mp3", "opus"],
        containers: ["mp4"],
    });
    // One that plays more gets it as it is, Dolby Vision only where it says so.
    const more = (await toldBy(page, ["avc1.640028", "hvc1.1.6.L120.90", "hvc1.2.4.L153.B0", "mp4a.40.2", "ac-3", "ec-3"]))!;
    expect(more.video).toEqual(["h264:8", "hevc:10", "hdr10", "hlg"]);
    expect(more.sound).toEqual(["aac", "ac3", "eac3"]);
    expect((await toldBy(page, ["avc1.640028", "dvh1.05.06"]))!.video).toContain("dovi");
    // More bits a colour, and a file in Matroska, only where it says so.
    const deep = (await toldBy(page, ["avc1.640028", "avc1.6E0028", "hvc1.1.6.L120.90", "video/x-matroska"]))!;
    expect(deep.video).toEqual(["h264:10", "hevc:8"]);
    expect(deep.containers).toEqual(["mp4", "mkv"]);
    // One that cannot be fed plays streams by itself, and is left to try.
    expect(await toldBy(page, [])).toBeUndefined();
});

test.describe("a television of 2022 with Dolby Vision", () => {
    test.use({ userAgent: agent(87) });

    test("plays HEVC with HDR and Dolby sound, and neither DTS nor TrueHD", async ({ page }) => {
        await withTelevision(page, { "tv.model.supportHDR": true, "tv.config.supportDolbyHDRContents": true });
        const told = (await played(page))!;
        expect(formats(told.video)).toEqual(expect.arrayContaining(["h264", "hevc", "av1", "hdr10", "hlg", "dovi"]));
        expect(told.sound).toEqual(expect.arrayContaining(["aac", "ac3", "eac3", "opus"]));
        expect(told.sound).not.toContain("dts");
        expect(told.sound).not.toContain("truehd");
    });
});

test.describe("a television that says nothing of itself", () => {
    test.use({ userAgent: agent(108) });

    test("has HDR10 as every one of them, and no Dolby Vision", async ({ page }) => {
        await withTelevision(page, {});
        const told = (await played(page))!;
        expect(formats(told.video)).toEqual(expect.arrayContaining(["hevc", "hdr10", "hlg"]));
        expect(told.video).not.toContain("dovi");
    });
});

test.describe("a television without HDR", () => {
    test.use({ userAgent: agent(68) });

    test("is not given HDR", async ({ page }) => {
        await withTelevision(page, { "tv.model.supportHDR": false });
        const told = (await played(page))!;
        expect(formats(told.video)).toContain("hevc");
        expect(told.video).not.toContain("hdr10");
        expect(told.video).not.toContain("hlg");
    });
});

test("subtitles the page shows itself are read without what styles them", async ({ page }) => {
    await page.goto("./");
    const cues = await page.evaluate(async (address) => {
        const engine = (await import(/* @vite-ignore */ address)) as {
            cuesOf(text: string, delay: number): { from: number; to: number; text: string }[];
        };
        const srt = "1\r\n00:00:01,500 --> 00:00:03,000\r\n<i>Hello</i> {\\an8}there\r\nyou &amp; me\r\n\r\n2\r\n01:02:03,250 --> 01:02:04,000\r\n\r\n";
        const vtt = "WEBVTT\n\nNOTE made up\n\n00:05.000 --> 00:06.000 line:10%\n- One\n- Two\n";
        return [...engine.cuesOf(srt, -1), ...engine.cuesOf(vtt, 0)];
    }, new URL("src/core/player-engine.ts", page.url()).href);
    expect(cues).toEqual([
        { from: 0.5, to: 2, text: "Hello there\nyou & me" },
        { from: 5, to: 6, text: "- One\n- Two" },
    ]);
});
