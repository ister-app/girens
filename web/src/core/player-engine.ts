// What plays in the page: one element for video and sound, which the core
// speaks to in the words of mpv (see `PagePlayer` in the bindings). A list
// of short files (HLS of an Ister server, DASH of the Plex transcoder) is
// played with hls.js or dash.js, anything else by the browser itself.

import type { Bridge, PagePlayer, PlayerTold, PlayerValue } from "./pkg/girens_bridge";
import { shallowRef } from "vue";
import { askTelevision, played } from "./plays";
import { television } from "./tv";

interface Track {
    type: "audio" | "sub";
    id: number;
    ffIndex?: number;
    title?: string;
    /** For subtitles that were added beside the stream. */
    element?: HTMLTrackElement;
    /** The same, where the page shows them itself. */
    cues?: Cue[];
}

/** A line of subtitles and when it shows, in seconds. */
interface Cue {
    from: number;
    to: number;
    text: string;
}

/**
 * The subtitles to show now, where the page shows them itself: on a
 * television, whose browser does not draw them over its video. A page
 * that shows the video shows this over it.
 */
export const spoken = shallowRef("");
let shown: Cue[] | undefined;
let looking = 0;

function tellSpoken(): void {
    const at = element.currentTime;
    const now = shown ? shown.filter((cue) => cue.from <= at && at < cue.to).map((cue) => cue.text).join("\n") : "";
    if (now !== spoken.value) spoken.value = now;
}

/** What plays a list of short files, whichever library does. */
interface Streaming {
    audioTracks(): Track[];
    selectAudio(id: number): void;
    destroy(): void;
}

const element = document.createElement("video");
element.playsInline = true;
element.preload = "auto";
element.className = "girens-video";

/** The element everything plays in; a page that shows video puts it in view. */
export const videoElement: HTMLVideoElement = element;

let aside: HTMLElement | undefined;

/**
 * Puts the picture in view in `host`, or out of sight without one. It
 * stays in the document between two places: a browser pauses what is
 * taken out of it.
 */
export function showVideo(host: HTMLElement | undefined): void {
    if (!host) {
        if (!element.isConnected) return;
        if (!aside) {
            aside = document.createElement("div");
            aside.hidden = true;
            document.body.append(aside);
        }
        host = aside;
    }
    if (element.parentElement !== host) host.prepend(element);
}

let bridge: Bridge | undefined;
let loaded = false;
/** Counts what was loaded, so that what comes late for the last one is dropped. */
let generation = 0;
let streaming: Streaming | undefined;
let added: Track[] = [];
let subtitleDelay = 0;
let wantedPause = true;
/** Where what is loaded next starts, in seconds; told before it is loaded. */
let startAt = 0;
let blobs: string[] = [];
/** The track of sound what is loaded next starts with, counted from one; none when it is not known. */
let startAudio = 0;

function tell(told: PlayerTold): void {
    bridge?.playerTold(told);
}

function tellProperty(
    name: "time-pos" | "pause" | "eof-reached" | "track-list/count",
    value: PlayerValue,
): void {
    tell({ type: "property", name, value });
}

function tracks(): Track[] {
    return [...(streaming?.audioTracks() ?? []), ...added];
}

function release(): void {
    streaming?.destroy();
    streaming = undefined;
    for (const track of added) track.element?.remove();
    added = [];
    shown = undefined;
    window.clearInterval(looking);
    spoken.value = "";
    for (const blob of blobs) URL.revokeObjectURL(blob);
    blobs = [];
    element.removeAttribute("src");
    element.load();
}

function failed(reason: string, of: number): void {
    if (of !== generation || !loaded) return;
    loaded = false;
    release();
    tell({ type: "failed", reason });
}

/**
 * The list of a stream as a television can be fed it. The sound that is to
 * play is made the one to start with: the first is often one a television
 * does not decode, like the TrueHD of a disc, and what feeds would fetch
 * that. And formats of sound that cannot be fed are no longer named with
 * the video, or the whole stream is refused for a track that never plays.
 */
export function fittedList(text: string, start: number, fed: (codec: string) => boolean): string {
    let sound = 0;
    return text
        .split("\n")
        .map((line) => {
            if (line.startsWith("#EXT-X-MEDIA:") && /TYPE=AUDIO/.test(line)) {
                sound++;
                return start > 0 ? line.replace(/DEFAULT=(YES|NO)/, `DEFAULT=${sound === start ? "YES" : "NO"}`) : line;
            }
            if (line.startsWith("#EXT-X-STREAM-INF:")) {
                return line.replace(/([:,])CODECS="([^"]*)"/, (_all, before: string, codecs: string) => {
                    const kept = codecs.split(",").filter((codec) => fed(codec.trim()));
                    return `${before}CODECS="${(kept.length ? kept : codecs.split(",")).join(",")}"`;
                });
            }
            return line;
        })
        .join("\n");
}

function isFed(codec: string): boolean {
    try {
        return MediaSource.isTypeSupported(`video/mp4; codecs="${codec}"`) || MediaSource.isTypeSupported(`audio/mp4; codecs="${codec}"`);
    } catch {
        return true;
    }
}

async function playWithHls(url: string, of: number): Promise<void> {
    const { default: Hls } = await import("hls.js");
    if (of !== generation) return;
    if (!Hls.isSupported()) {
        // Safari plays these lists itself.
        element.src = url;
        startWhenKnown(of);
        return;
    }
    // Started where it is to play: the beginning is then not fetched first.
    const start = startAudio;
    // On a television the list is fitted to it before it is read.
    type Loader = new (config: unknown) => { load(context: { type?: string }, config: unknown, callbacks: Record<string, unknown>): void };
    const Plain = Hls.DefaultConfig.loader as unknown as Loader;
    class Fitting extends Plain {
        load(context: { type?: string }, config: unknown, callbacks: Record<string, unknown>): void {
            if (context.type !== "manifest") return super.load(context, config, callbacks);
            const done = callbacks.onSuccess as (response: { data: unknown }, ...rest: unknown[]) => void;
            super.load(context, config, {
                ...callbacks,
                onSuccess: (response: { data: unknown }, ...rest: unknown[]) => {
                    if (typeof response.data === "string") response.data = fittedList(response.data, start, isFed);
                    done(response, ...rest);
                },
            });
        }
    }
    const hls = new Hls({
        enableWorker: true,
        startPosition: startAt > 0 ? startAt : -1,
        ...(television ? { pLoader: Fitting as unknown as NonNullable<ConstructorParameters<typeof Hls>[0]>["pLoader"] } : {}),
    });
    let recovered = 0;
    hls.on(Hls.Events.ERROR, (_event, data) => {
        if (!data.fatal) return;
        // A fault in what is fed is got over, a few times; a stream of
        // which nothing can be fed is not, nor one that keeps breaking.
        if (data.type === Hls.ErrorTypes.MEDIA_ERROR && data.details !== Hls.ErrorDetails.MANIFEST_INCOMPATIBLE_CODECS_ERROR && recovered++ < 3) {
            hls.recoverMediaError();
            return;
        }
        failed(data.details, of);
    });
    hls.on(Hls.Events.MANIFEST_PARSED, () => {
        if (of === generation) tellProperty("track-list/count", tracks().length);
    });
    streaming = {
        audioTracks: () =>
            hls.audioTracks.map((track, index) => ({
                type: "audio" as const,
                id: index + 1,
                title: track.name,
            })),
        selectAudio: (id) => {
            hls.audioTrack = id - 1;
        },
        destroy: () => hls.destroy(),
    };
    hls.loadSource(url);
    hls.attachMedia(element);
}

async function playWithDash(url: string, of: number): Promise<void> {
    const dashjs = await import("dashjs");
    if (of !== generation) return;
    const player = dashjs.MediaPlayer().create();
    player.updateSettings({ streaming: { buffer: { fastSwitchEnabled: true } } });
    player.on(dashjs.MediaPlayer.events.ERROR, (event: unknown) => {
        const error = (event as { error?: { message?: string; code?: number } }).error;
        failed(error?.message ?? `dash error ${error?.code ?? ""}`, of);
    });
    player.on(dashjs.MediaPlayer.events.STREAM_INITIALIZED, () => {
        if (of === generation) tellProperty("track-list/count", tracks().length);
    });
    streaming = {
        audioTracks: () =>
            player.getTracksFor("audio").map((track, index) => ({
                type: "audio" as const,
                id: index + 1,
                title: track.lang ?? undefined,
            })),
        selectAudio: (id) => {
            const track = player.getTracksFor("audio")[id - 1];
            if (track) player.setCurrentTrack(track);
        },
        destroy: () => player.destroy(),
    };
    // The core says when to play.
    player.initialize(element, url, false, startAt > 0 ? startAt : undefined);
}

/** Has what the browser plays itself start where it is to, once it can. */
function startWhenKnown(of: number): void {
    const at = startAt;
    if (at <= 0) return;
    element.addEventListener(
        "loadedmetadata",
        () => {
            if (of === generation && loaded) element.currentTime = at;
        },
        { once: true },
    );
}

function load(url: string): void {
    const of = ++generation;
    if (loaded) {
        release();
        tell({ type: "endFile" });
    }
    loaded = true;
    wantedPause = true;
    const path = url.split(/[?#]/)[0].toLowerCase();
    const start =
        path.endsWith(".m3u8") ? playWithHls(url, of)
        : path.endsWith(".mpd") ? playWithDash(url, of)
        : Promise.resolve().then(() => {
              element.src = url;
              startWhenKnown(of);
          });
    start.catch((error: unknown) => failed(String(error), of));
}

function stop(): void {
    if (!loaded) return;
    generation++;
    loaded = false;
    release();
    tell({ type: "endFile" });
}

/** `00:01:02.500` or `01:02,500` as seconds. */
function seconds(stamp: string): number {
    const parts = stamp.replace(",", ".").split(":").map(Number);
    return parts.reduce((total, part) => total * 60 + part, 0);
}

function stamp(time: number): string {
    const at = Math.max(0, time);
    const hours = Math.floor(at / 3600);
    const minutes = Math.floor((at % 3600) / 60);
    const rest = (at % 60).toFixed(3).padStart(6, "0");
    return `${String(hours).padStart(2, "0")}:${String(minutes).padStart(2, "0")}:${rest}`;
}

/** Subtitles as WebVTT, which is what a browser shows, shifted by `delay`. */
function asWebVtt(text: string, delay: number): string {
    const body = text.replace(/\r/g, "").replace(/^\uFEFF/, "");
    const times = /(\d{1,2}:)?\d{1,2}:\d{2}[.,]\d{3}\s+-->\s+(\d{1,2}:)?\d{1,2}:\d{2}[.,]\d{3}/g;
    const shifted = body.replace(times, (line) => {
        const [from, to] = line.split(/\s+-->\s+/);
        return `${stamp(seconds(from) + delay)} --> ${stamp(seconds(to) + delay)}`;
    });
    return shifted.startsWith("WEBVTT") ? shifted : `WEBVTT\n\n${shifted}`;
}

/** The lines of subtitles in SubRip or WebVTT, without what styles them, shifted by `delay`. */
export function cuesOf(text: string, delay: number): Cue[] {
    const time = /((?:\d{1,2}:)?\d{1,2}:\d{2}[.,]\d{3})\s+-->\s+((?:\d{1,2}:)?\d{1,2}:\d{2}[.,]\d{3})/;
    const cues: Cue[] = [];
    for (const block of text.replace(/\r/g, "").replace(/^\uFEFF/, "").split(/\n{2,}/)) {
        const lines = block.split("\n");
        const at = lines.findIndex((line) => time.test(line));
        if (at < 0) continue;
        const [, from, to] = time.exec(lines[at])!;
        const said = lines
            .slice(at + 1)
            .join("\n")
            .replace(/<[^>]*>|\{\\[^}]*\}/g, "")
            .replace(/&lt;/g, "<")
            .replace(/&gt;/g, ">")
            .replace(/&nbsp;/g, " ")
            .replace(/&amp;/g, "&")
            .trim();
        if (said) cues.push({ from: seconds(from) + delay, to: seconds(to) + delay, text: said });
    }
    return cues;
}

async function addSubtitles(url: string, select: boolean, title?: string): Promise<void> {
    const of = generation;
    const response = await fetch(url);
    if (!response.ok) throw new Error(`HTTP ${response.status}`);
    const text = await response.text();
    if (of !== generation) return;
    if (television) {
        const id = 1000 + added.length;
        added.push({ type: "sub", id, title, cues: cuesOf(text, subtitleDelay) });
        if (select) selectSubtitles(id);
        tellProperty("track-list/count", tracks().length);
        return;
    }
    const blob = URL.createObjectURL(
        new Blob([asWebVtt(text, subtitleDelay)], { type: "text/vtt" }),
    );
    blobs.push(blob);
    const track = document.createElement("track");
    track.kind = "subtitles";
    track.label = title ?? "";
    track.src = blob;
    element.append(track);
    const id = 1000 + added.length;
    added.push({ type: "sub", id, title, element: track });
    if (select) selectSubtitles(id);
    tellProperty("track-list/count", tracks().length);
}

function selectSubtitles(id: number | undefined): void {
    for (const track of added) {
        if (track.element) track.element.track.mode = track.id === id ? "showing" : "disabled";
    }
    shown = added.find((track) => track.id === id)?.cues;
    // Looked at more often than the element tells where it is: a line comes
    // and goes on its moment.
    window.clearInterval(looking);
    if (shown) looking = window.setInterval(tellSpoken, 100);
    tellSpoken();
}

export const pagePlayer: PagePlayer = {
    set(name, value) {
        switch (name) {
            case "pause":
                wantedPause = value === true;
                if (wantedPause) element.pause();
                else if (loaded) element.play().catch(() => tellProperty("pause", true));
                break;
            case "playback-time":
            case "time-pos":
                if (typeof value === "number" && loaded) element.currentTime = value;
                break;
            case "speed":
                if (typeof value === "number") element.playbackRate = value;
                break;
            case "volume":
                if (typeof value === "number") element.volume = Math.min(1, Math.max(0, value / 100));
                break;
            case "mute":
                element.muted = value === true;
                break;
            case "loop-file":
                element.loop = value === "inf";
                break;
            case "panscan":
                element.style.objectFit = value === 1 ? "cover" : "contain";
                break;
            case "sub-delay":
                if (typeof value === "number") subtitleDelay = value;
                break;
            case "start":
                // Seconds, or `none` for the beginning.
                startAt = Math.max(0, Number(value) || 0);
                break;
            case "start-aid":
                startAudio = typeof value === "number" ? value : 0;
                break;
            case "aid":
                if (typeof value === "number") streaming?.selectAudio(value);
                break;
            case "sid":
                selectSubtitles(typeof value === "number" ? value : undefined);
                break;
        }
    },
    get(name) {
        switch (name) {
            case "pause":
                return element.paused;
            case "time-pos":
            case "playback-time":
                return loaded ? element.currentTime : undefined;
            case "duration":
                return Number.isFinite(element.duration) ? element.duration : undefined;
            case "speed":
                return element.playbackRate;
            case "volume":
                return Math.round(element.volume * 100);
            case "mute":
                return element.muted;
            case "video-params/aspect":
                return element.videoHeight > 0 ? element.videoWidth / element.videoHeight : undefined;
            case "track-list/count":
                return tracks().length;
            // What plays here as it is in a file, where that is known: the
            // player has the rest converted. Nothing in a browser, which
            // is left to try.
            case "played-sound":
                return played()?.sound.join(",");
            case "played-video":
                return played()?.video.join(",");
        }
        const track = /^track-list\/(\d+)\/(type|id|ff-index|title)$/.exec(name);
        if (track) {
            const found = tracks()[Number(track[1])];
            switch (found && track[2]) {
                case "type":
                    return found.type;
                case "id":
                    return found.id;
                case "ff-index":
                    return found.ffIndex;
                case "title":
                    return found.title;
            }
        }
        return undefined;
    },
    command(name, args) {
        switch (name) {
            case "loadfile":
                load(args[0]);
                break;
            case "stop":
                stop();
                break;
            case "seek": {
                // So many seconds from where it is, or to that second.
                const by = Number(args[0]);
                if (!loaded || !Number.isFinite(by)) break;
                const to = args[1] === "absolute" ? by : element.currentTime + by;
                const end = Number.isFinite(element.duration) ? element.duration : Infinity;
                element.currentTime = Math.min(Math.max(0, to), Math.max(0, end - 1));
                break;
            }
            case "sub-add":
                addSubtitles(args[0], args[1] === "select", args[2]).catch((error: unknown) =>
                    console.warn("Could not load subtitles:", error),
                );
                break;
        }
    },
};

/** Has the core hear what the element does. Called once, when it started. */
export function connectPlayer(to: Bridge): void {
    bridge = to;
    // Asked now, so that it is known by the time something plays.
    void askTelevision();
    element.addEventListener("loadedmetadata", () => {
        if (loaded) tellProperty("track-list/count", tracks().length);
    });
    // Ready to play, at the start and after every jump.
    element.addEventListener("canplay", () => {
        if (loaded && !element.seeking) tell({ type: "playbackRestart" });
    });
    element.addEventListener("timeupdate", () => {
        if (loaded) tellProperty("time-pos", element.currentTime);
        tellSpoken();
    });
    element.addEventListener("seeked", tellSpoken);
    element.addEventListener("pause", () => {
        if (loaded && !element.ended) tellProperty("pause", true);
    });
    element.addEventListener("play", () => {
        if (loaded) tellProperty("pause", false);
    });
    element.addEventListener("ended", () => {
        if (loaded) tellProperty("eof-reached", true);
    });
    element.addEventListener("error", () => {
        // What a library plays reports its own errors.
        if (streaming) return;
        failed(element.error?.message || "the browser cannot play this", generation);
    });
}
