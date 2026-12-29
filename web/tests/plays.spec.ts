// What the page says it plays as it is in a file: nothing in a browser,
// and on a television of LG what its version and its own answers come to.
// Asked of the part that knows, which needs no server.

import { expect, test } from "@playwright/test";
import type { Page } from "@playwright/test";

const agent = (chrome: number) =>
    `Mozilla/5.0 (Web0S; Linux/SmartTV) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/${chrome}.0.0.0 Safari/537.36 WebAppManager`;

interface Played {
    video: string[];
    sound: string[];
}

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

test("a browser is left to try", async ({ page }) => {
    expect(await played(page)).toBeUndefined();
});

test.describe("a television of 2022 with Dolby Vision", () => {
    test.use({ userAgent: agent(87) });

    test("plays HEVC with HDR and Dolby sound, and neither DTS nor TrueHD", async ({ page }) => {
        await withTelevision(page, { "tv.model.supportHDR": true, "tv.config.supportDolbyHDRContents": true });
        const told = (await played(page))!;
        expect(told.video).toEqual(expect.arrayContaining(["h264", "hevc", "av1", "hdr10", "hlg", "dovi"]));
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
        expect(told.video).toEqual(expect.arrayContaining(["hevc", "hdr10", "hlg"]));
        expect(told.video).not.toContain("dovi");
    });
});

test.describe("a television without HDR", () => {
    test.use({ userAgent: agent(68) });

    test("is not given HDR", async ({ page }) => {
        await withTelevision(page, { "tv.model.supportHDR": false });
        const told = (await played(page))!;
        expect(told.video).toContain("hevc");
        expect(told.video).not.toContain("hdr10");
        expect(told.video).not.toContain("hlg");
    });
});

test("subtitles a television shows itself are read without what styles them", async ({ page }) => {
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

test("the list of a stream is fitted to what a television can be fed", async ({ page }) => {
    await page.goto("./");
    const fitted = await page.evaluate(async (address) => {
        const engine = (await import(/* @vite-ignore */ address)) as {
            fittedList(text: string, start: number, fed: (codec: string) => boolean): string;
        };
        const list = [
            '#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="TrueHD",DEFAULT=YES,AUTOSELECT=YES,URI="1.m3u8"',
            '#EXT-X-MEDIA:TYPE=AUDIO,GROUP-ID="a",NAME="AC3",DEFAULT=NO,AUTOSELECT=YES,URI="2.m3u8"',
            '#EXT-X-STREAM-INF:BANDWIDTH=8,CODECS="hvc1.2.4.L153.B0,mlpa",SUPPLEMENTAL-CODECS="dvh1.08.06/db1p",AUDIO="a"',
            "video.m3u8",
        ].join("\n");
        const fed = (codec: string) => codec !== "mlpa";
        return [engine.fittedList(list, 2, fed), engine.fittedList(list, 0, fed), engine.fittedList(list, 0, () => false)].map((one) => one.split("\n"));
    }, new URL("src/core/player-engine.ts", page.url()).href);
    // The track to start with is the one a stream starts on, and sound that cannot be fed is not named.
    expect(fitted[0][0]).toContain("DEFAULT=NO");
    expect(fitted[0][1]).toContain("DEFAULT=YES");
    expect(fitted[0][2]).toContain('CODECS="hvc1.2.4.L153.B0",SUPPLEMENTAL-CODECS="dvh1.08.06/db1p"');
    // Without a track to start with the stream starts on its own.
    expect(fitted[1][0]).toContain("DEFAULT=YES");
    // Where nothing can be fed the list is left to say so itself.
    expect(fitted[2][2]).toContain('CODECS="hvc1.2.4.L153.B0,mlpa"');
});
