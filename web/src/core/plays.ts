// What this screen plays as it is in a file: the formats of video and
// sound, the kinds of HDR, and what a television tells about itself.
//
// A browser on a computer is asked and believed. The browser of a
// television is not to be believed in all of it: an LG television plays
// with a player of its own behind the page, which knows more than the
// browser says (HEVC in MKV, Dolby sound) and sometimes less. So for
// webOS there is a list by version, the one Jellyfin keeps for it, and
// the browser is only asked where that list leaves it open.

import { television } from "./tv";

/** One question to the browser and what it answered. */
export interface Probe {
    /** `HEVC 10 bit · MP4`. */
    name: string;
    /** What was asked: `video/mp4; codecs="hvc1.2.4.L153.B0"`. */
    type: string;
    /** What the element says: `probably`, `maybe` or nothing. */
    element: string;
    /** Whether it can be fed in short files (hls.js and dash.js do that). */
    fed: boolean | undefined;
}

export interface Probes {
    video: Probe[];
    sound: Probe[];
    lists: Probe[];
}

const HOLDERS: [string, string][] = [
    ["MP4", "video/mp4"],
    ["MKV", "video/x-matroska"],
    ["TS", "video/mp2t"],
];

const VIDEO: [string, string][] = [
    ["H.264", "avc1.640028"],
    ["HEVC", "hvc1.1.6.L120.90"],
    ["HEVC 10 bit", "hvc1.2.4.L153.B0"],
    ["HEVC 10 bit (hev1)", "hev1.2.4.L153.B0"],
    ["Dolby Vision 5", "dvh1.05.06"],
    ["Dolby Vision 5 (dvhe)", "dvhe.05.06"],
    ["Dolby Vision 8", "dvh1.08.06"],
    ["Dolby Vision 8 (dvhe)", "dvhe.08.06"],
    ["AV1", "av01.0.12M.08"],
    ["AV1 10 bit", "av01.0.12M.10"],
    ["VP9", "vp09.00.40.08"],
    ["VP9 10 bit", "vp09.02.51.10"],
];

const SOUND: [string, string][] = [
    ["AAC", "mp4a.40.2"],
    ["AC-3", "ac-3"],
    ["E-AC-3 (Atmos)", "ec-3"],
    ["TrueHD", "mlpa"],
    ["DTS", "dtsc"],
    ["DTS (dts-)", "dts-"],
    ["DTS-HD", "dtsh"],
    ["DTS-HD (dts+)", "dts+"],
    ["FLAC", "flac"],
    ["Opus", "opus"],
];

const LISTS: [string, string][] = [
    ["HLS", "application/vnd.apple.mpegurl"],
    ["HLS (x-mpegURL)", "application/x-mpegURL"],
    ["HLS · HEVC", 'application/vnd.apple.mpegurl; codecs="hvc1.2.4.L153.B0"'],
    ["HLS · E-AC-3", 'application/vnd.apple.mpegurl; codecs="avc1.640028, ec-3"'],
    ["DASH", "application/dash+xml"],
];

let asker: HTMLVideoElement | undefined;

function ask(name: string, type: string): Probe {
    asker ??= document.createElement("video");
    let element = "";
    let fed: boolean | undefined;
    try {
        element = asker.canPlayType(type);
    } catch {
        // Nothing, then.
    }
    try {
        fed = typeof MediaSource === "undefined" ? undefined : MediaSource.isTypeSupported(type);
    } catch {
        fed = undefined;
    }
    return { name, type, element, fed };
}

/** Asks the browser about every format in every holder. */
export function probes(): Probes {
    const video: Probe[] = [];
    for (const [codec, written] of VIDEO) {
        for (const [holder, mime] of HOLDERS) video.push(ask(`${codec} · ${holder}`, `${mime}; codecs="${written}"`));
    }
    const sound: Probe[] = [];
    for (const [codec, written] of SOUND) {
        sound.push(ask(`${codec} · MP4`, `audio/mp4; codecs="${written}"`));
        // Beside a video, as in a film: some browsers only answer for that.
        sound.push(ask(`${codec} · MP4 + H.264`, `video/mp4; codecs="avc1.640028, ${written}"`));
    }
    return { video, sound, lists: LISTS.map(([name, type]) => ask(name, type)) };
}

/** What the screen says of itself, as far as a page can ask. */
export function screenFacts(): [string, string][] {
    const matches = (query: string) => {
        try {
            return window.matchMedia(query).matches ? "yes" : "no";
        } catch {
            return "?";
        }
    };
    return [
        ["screen", `${window.screen.width}×${window.screen.height}`],
        ["page", `${window.innerWidth}×${window.innerHeight}`],
        ["devicePixelRatio", String(window.devicePixelRatio)],
        ["dynamic-range: high", matches("(dynamic-range: high)")],
        ["video-dynamic-range: high", matches("(video-dynamic-range: high)")],
        ["color-gamut: p3", matches("(color-gamut: p3)")],
        ["color-gamut: rec2020", matches("(color-gamut: rec2020)")],
    ];
}

/** Whether the browser says it decodes a picture of 3840 wide with HDR. */
export async function hdrFacts(): Promise<[string, string][]> {
    const capabilities = navigator.mediaCapabilities;
    if (!capabilities?.decodingInfo) return [["mediaCapabilities", "not there"]];
    const asked: [string, Record<string, unknown>][] = [
        ["HEVC 2160p HDR10", { contentType: 'video/mp4; codecs="hvc1.2.4.L153.B0"', hdrMetadataType: "smpteSt2086", colorGamut: "rec2020", transferFunction: "pq" }],
        ["HEVC 2160p HLG", { contentType: 'video/mp4; codecs="hvc1.2.4.L153.B0"', colorGamut: "rec2020", transferFunction: "hlg" }],
        ["HEVC 2160p HDR10+", { contentType: 'video/mp4; codecs="hvc1.2.4.L153.B0"', hdrMetadataType: "smpteSt2094-40", colorGamut: "rec2020", transferFunction: "pq" }],
        ["Dolby Vision 2160p", { contentType: 'video/mp4; codecs="dvh1.08.06"', hdrMetadataType: "smpteSt2094-10", colorGamut: "rec2020", transferFunction: "pq" }],
        ["HEVC 2160p 60", { contentType: 'video/mp4; codecs="hvc1.2.4.L153.B0"' }],
        ["HEVC 2160p 120", { contentType: 'video/mp4; codecs="hvc1.2.4.L156.B0"', framerate: 120 }],
    ];
    const facts: [string, string][] = [];
    for (const [name, video] of asked) {
        try {
            const answer = await capabilities.decodingInfo({
                type: "file",
                video: { width: 3840, height: 2160, bitrate: 40_000_000, framerate: 60, ...video },
            } as unknown as MediaDecodingConfiguration);
            facts.push([name, answer.supported ? (answer.powerEfficient ? "yes, by the hardware" : "yes") : "no"]);
        } catch (failure) {
            // An older browser does not know the words for HDR.
            facts.push([name, `not asked: ${failure instanceof Error ? failure.name : String(failure)}`]);
        }
    }
    return facts;
}

// ---- A television of LG ----

/**
 * The version of webOS, by the Chromium its browser is: 22 for the
 * televisions of 2022, 6 and 5 for those of 2021 and 2020. A television
 * does not tell it otherwise before it is asked, which takes a while.
 */
export function webosVersion(agent: string): number | undefined {
    if (!/Web0S|webOS/i.test(agent)) return undefined;
    const chrome = Number(/Chrom(?:e|ium)\/(\d+)/.exec(agent)?.[1]);
    if (!chrome) return undefined;
    const known: [number, number][] = [
        [120, 25],
        [108, 24],
        [94, 23],
        [87, 22],
        [79, 6],
        [68, 5],
        [53, 4],
        [38, 3],
        [34, 2],
        [26, 1],
    ];
    return known.find(([from]) => chrome >= from)?.[1];
}

interface PalmBridge {
    onservicecallback: ((answer: string) => void) | null;
    call(address: string, parameters: string): void;
    cancel?(): void;
}

type Answer = Record<string, unknown>;

/** Asks a service of the television; nothing when it has none or stays silent. */
function luna(address: string, parameters: Answer): Promise<Answer | undefined> {
    const Bridge = (window as unknown as { PalmServiceBridge?: new () => PalmBridge }).PalmServiceBridge;
    if (!Bridge) return Promise.resolve(undefined);
    return new Promise((resolve) => {
        const timer = window.setTimeout(() => resolve({ errorText: "no answer" }), 4000);
        try {
            const bridge = new Bridge();
            bridge.onservicecallback = (answer) => {
                window.clearTimeout(timer);
                try {
                    resolve(JSON.parse(answer) as Answer);
                } catch {
                    resolve({ errorText: answer });
                }
            };
            bridge.call(address, JSON.stringify(parameters));
        } catch (failure) {
            window.clearTimeout(timer);
            resolve({ errorText: String(failure) });
        }
    });
}

const CONFIG = "luna://com.webos.service.config/getConfigs";

/** What the library of LG asks for a television, and what it asks about Atmos. */
const CONFIGS = [
    "tv.config.supportDolbyHDRContents",
    "tv.model.supportHDR",
    "tv.hw.panelResolution",
    "tv.hw.displayType",
    "tv.hw.ddrSize",
    "tv.model.modelname",
    "tv.nyx.firmwareVersion",
    "tv.nyx.platformVersion",
];
const SOUND_CONFIGS = ["tv.config.supportDolbyTVATMOS", "tv.model.soundModeType"];

/** What a television of LG told about itself. */
export interface Television {
    /** The version of webOS by its browser. */
    version: number | undefined;
    model?: string;
    firmware?: string;
    hdr10?: boolean;
    dolbyVision?: boolean;
    dolbyAtmos?: boolean;
    /** `UD` for 3840 wide, `8K`. */
    panel?: string;
}

let known: Television | undefined;
let asking: Promise<Television | undefined> | undefined;

function configsOf(answer: Answer | undefined): Answer {
    const configs = answer?.configs;
    return configs && typeof configs === "object" ? (configs as Answer) : {};
}

/** Asks the television what it is, once; nothing where the page is not on one of LG. */
export function askTelevision(): Promise<Television | undefined> {
    if (television !== "webos") return Promise.resolve(undefined);
    asking ??= (async () => {
        const [main, sound] = await Promise.all([
            luna(CONFIG, { configNames: CONFIGS }),
            luna(CONFIG, { configNames: SOUND_CONFIGS }),
        ]);
        const configs = { ...configsOf(main), ...configsOf(sound) };
        const flag = (name: string) => (typeof configs[name] === "boolean" ? (configs[name] as boolean) : undefined);
        const text = (name: string) => (typeof configs[name] === "string" ? (configs[name] as string) : undefined);
        known = {
            version: webosVersion(navigator.userAgent),
            model: text("tv.model.modelname"),
            firmware: text("tv.nyx.firmwareVersion"),
            hdr10: flag("tv.model.supportHDR"),
            dolbyVision: flag("tv.config.supportDolbyHDRContents"),
            dolbyAtmos: flag("tv.config.supportDolbyTVATMOS"),
            panel: text("tv.hw.panelResolution"),
        };
        return known;
    })();
    return asking;
}

/**
 * Everything the television answers when asked, for whoever wants to know
 * what it can do: the questions of LG's own library. A television answers
 * an application nothing else: asking for all it has under a name is
 * refused.
 */
export async function televisionAnswers(): Promise<[string, string][]> {
    if (television !== "webos") return [];
    const host = window as unknown as { PalmSystem?: { deviceInfo?: string } };
    const answers: [string, string][] = [];
    const add = (name: string, answer: unknown) =>
        answers.push([name, answer === undefined ? "not there" : typeof answer === "string" ? answer : JSON.stringify(answer)]);

    add("PalmSystem.deviceInfo", host.PalmSystem?.deviceInfo);
    add("getConfigs", await luna(CONFIG, { configNames: CONFIGS }));
    add("getConfigs (sound)", await luna(CONFIG, { configNames: SOUND_CONFIGS }));
    add(
        "getSystemInfo",
        await luna("luna://com.webos.service.tv.systemproperty/getSystemInfo", {
            keys: ["modelName", "firmwareVersion", "sdkVersion", "UHD", "OLED", "ddrSize"],
        }),
    );
    add(
        "sound output",
        await luna("luna://com.webos.settingsservice/getSystemSettings", {
            category: "sound",
            keys: ["soundOutput", "soundOutputDigital"],
        }),
    );
    add("ARC", await luna("luna://com.webos.service.arccontroller/getARCState", {}));
    return answers;
}

// ---- What the player is told ----

/** What plays here as it is in a file, in the names servers use (`hevc`, `eac3`). */
export interface Played {
    /**
     * Formats of video, each with the most bits a colour and the largest
     * picture where those are known (`hevc:10:3840x2160`), and the kinds of
     * HDR among them: `hdr10`, `hlg`, `dovi`.
     */
    video: string[];
    sound: string[];
    /** What a file may be held in to play whole: `mp4`, `mkv`. */
    containers: string[];
}

function plays(type: string): boolean {
    return ask("", type).element !== "";
}

/** What a television of LG plays, by its version and what it told. */
export function playedOnWebos(version: number | undefined, told: Television | undefined, asks: (type: string) => boolean = plays): Played {
    // Its own player takes these whatever the browser says of them. H.264
    // of 10 bits no television decodes.
    const video = ["h264:8", "hevc:10", "mpeg2video", "vc1"];
    if ((version ?? 0) >= 5 || asks('video/mp4; codecs="av01.0.12M.08"')) video.push("av1:10");
    if (asks('video/webm; codecs="vp09.00.40.08"') || asks('video/webm; codecs="vp9"')) video.push("vp9");
    // HDR10 on every one of them unless the television says otherwise, and
    // HLG where HDR10 is. Dolby Vision only where it said so.
    if (told?.hdr10 !== false) video.push("hdr10", "hlg");
    if (told?.dolbyVision) video.push("dovi");

    const sound = ["aac", "mp3", "mp2", "ac3", "eac3", "pcm_s16le", "pcm_s24le"];
    if ((version ?? 0) >= 3.5) sound.push("opus");
    // The televisions of 2020 to 2022 lost DTS; the others are asked.
    const withoutDts = version !== undefined && version >= 5 && version < 23;
    if (!withoutDts && (asks('video/mp4; codecs="dts-"') || asks('video/mp4; codecs="dts+"'))) sound.push("dts");
    // No television of LG is known to decode TrueHD; one that says it does is believed.
    if (asks('video/mp4; codecs="avc1.640028, mlpa"')) sound.push("truehd");
    return { video, sound, containers: ["mp4", "mkv", "ts", "webm"] };
}

/** Whether the browser can be fed `type` in short files, which is how a stream reaches it. */
function feeds(type: string): boolean {
    return ask("", type).fed === true;
}

/**
 * What a browser plays of a stream, by what it says it can be fed. Nothing
 * where it cannot be fed at all, or not even H.264: such a browser plays
 * streams by itself, and is left to try. `opens` is what it says of a file
 * it is handed whole.
 */
export function playedInBrowser(asks: (type: string) => boolean = feeds, opens: (type: string) => boolean = plays): Played | undefined {
    const seen = (codec: string) => asks(`video/mp4; codecs="${codec}"`);
    const heard = (codec: string) => asks(`audio/mp4; codecs="${codec}"`);
    if (!seen("avc1.640028")) return undefined;
    // Asked for more bits a colour by the profile that has them.
    const deep = (codec: string, more: string) => `${codec}:${seen(more) ? 10 : 8}`;
    const video = [deep("h264", "avc1.6E0028")];
    if (seen("hvc1.1.6.L120.90")) video.push(deep("hevc", "hvc1.2.4.L153.B0"));
    // HDR is 10 bit; a screen without HDR is shown it by the browser as it can.
    if (seen("hvc1.2.4.L153.B0")) video.push("hdr10", "hlg");
    if (seen("dvh1.05.06")) video.push("dovi");
    if (seen("av01.0.12M.08")) video.push(deep("av1", "av01.0.12M.10"));
    if (seen("vp09.00.40.08")) video.push(deep("vp9", "vp09.02.51.10"));
    const sound: string[] = [];
    if (heard("mp4a.40.2")) sound.push("aac");
    if (asks("audio/mpeg") || heard("mp3")) sound.push("mp3");
    if (heard("ac-3")) sound.push("ac3");
    if (heard("ec-3")) sound.push("eac3");
    if (heard("opus")) sound.push("opus");
    if (heard("flac")) sound.push("flac");
    const containers = ["mp4"];
    if (opens("video/webm")) containers.push("webm");
    if (opens("video/x-matroska")) containers.push("mkv");
    return { video, sound, containers };
}

/**
 * What the page plays as it is: on a television of LG what its version and
 * its own answers come to, in a browser what the browser says it can be
 * fed. Nothing on another television, which is left to try and to fall back.
 */
export function played(): Played | undefined {
    if (television === "webos") return playedOnWebos(webosVersion(navigator.userAgent), known);
    return television ? undefined : playedInBrowser();
}
