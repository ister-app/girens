// What plays, as the core tells it, and what the buttons of a player do.

import { defineStore } from "pinia";
import { computed, ref, shallowRef, watch } from "vue";
import { bridge, onEvent } from "@/core/bridge";
import type {
    Item,
    PlayerEvent,
    PlayerState,
    Skippable,
    Start,
    SubtitlePictures,
} from "@/core/bridge";
import { coverUrl } from "@/core/covers";
import { subtitleOf } from "@/core/format";
import { videoElement } from "@/core/player-engine";
import { tv } from "@/core/tv";
import { useRemote } from "./remote";
import { useSession } from "./session";
import { useToasts } from "./toasts";

export interface Playing {
    item: Item;
    video: boolean;
    loading: boolean;
    paused: boolean;
    positionMs: number;
    skippable?: Skippable;
}

export const usePlayer = defineStore("player", () => {
    const session = useSession();
    const toasts = useToasts();

    const playing = shallowRef<Playing>();
    const state = shallowRef<PlayerState>();
    /** Whether the page of the player covers the rest. */
    const open = ref(false);
    /**
     * Whether the picture fills the screen. Kept here and not in the player's page: the player
     * keeps filling when that page closes, and the page that opens next has to show it.
     */
    const fill = ref(false);
    const busy = ref(false);
    /** The item the core asks where to start. */
    const asksResume = shallowRef<Item>();
    const subtitles = shallowRef<SubtitlePictures>();
    const repeat = ref(false);
    const speed = ref(1);
    const following = ref(false);
    /** Minutes after which playback pauses, and when that is. */
    const sleepAt = ref<number>();
    /** Items after which playback pauses. */
    const sleepItems = ref<number>();
    let sleepTimer: ReturnType<typeof setTimeout> | undefined;
    let started: string | undefined;
    /** Whether the page of the player opens when the next item starts, video or not. */
    let opens = false;

    const current = computed(() => playing.value?.item);
    const durationMs = computed(() => current.value?.durationMs ?? 0);

    async function refresh(): Promise<void> {
        try {
            state.value = await bridge().playerState();
        } catch {
            state.value = undefined;
        }
    }

    function update(change: Partial<Playing>): void {
        if (playing.value) playing.value = { ...playing.value, ...change };
    }

    function hear(event: PlayerEvent): void {
        switch (event.type) {
            case "busy":
                busy.value = event.busy;
                break;
            case "loading": {
                // On a television the player comes up when music begins, once:
                // it is where the remote finds what to press. Not at every
                // track after that, for who put it away.
                const begins = tv.value && !playing.value;
                playing.value = {
                    item: event.item,
                    video: playing.value?.video ?? false,
                    loading: true,
                    paused: false,
                    positionMs: 0,
                };
                if (isVideo(event.item) || begins) open.value = true;
                break;
            }
            case "askResume":
                asksResume.value = event.item;
                break;
            case "started": {
                // Another item began: one less to go before playback pauses.
                const counted = sleepItems.value;
                if (counted !== undefined && started !== undefined && started !== event.item.id) {
                    if (counted <= 1) {
                        sleepItems.value = undefined;
                        void bridge().pause();
                    } else sleepItems.value = counted - 1;
                }
                started = event.item.id;
                const begins = tv.value && !playing.value;
                playing.value = {
                    item: event.item,
                    video: event.video,
                    loading: false,
                    paused: false,
                    positionMs: playing.value?.item.id === event.item.id ? playing.value.positionMs : 0,
                };
                if (event.video || opens || begins) open.value = true;
                opens = false;
                void refresh();
                break;
            }
            case "paused":
                update({ paused: event.paused });
                break;
            case "position":
                update({ positionMs: event.positionMs });
                break;
            case "skippable":
                update({ skippable: event.part });
                break;
            case "queueChanged":
            case "streamsChanged":
                void refresh();
                break;
            case "repeatChanged":
                repeat.value = event.repeat;
                break;
            case "speedChanged":
                speed.value = event.speed;
                break;
            case "subtitles":
                subtitles.value = event.pictures;
                break;
            case "following":
                following.value = event.following;
                break;
            case "stopped":
                started = undefined;
                playing.value = undefined;
                open.value = false;
                // The picture was kept in the document for as long as it could go on.
                videoElement.remove();
                asksResume.value = undefined;
                subtitles.value = undefined;
                sleepIn(undefined);
                sleepItems.value = undefined;
                // What was watched moved on the start page.
                session.changed();
                void refresh();
                break;
        }
    }

    /** Tells the system what plays, for its own buttons and the keys for media. */
    function tellSystem(): void {
        const media = navigator.mediaSession;
        if (!media) return;
        const now = playing.value;
        if (!now) {
            media.metadata = null;
            media.playbackState = "none";
            return;
        }
        media.playbackState = now.paused ? "paused" : "playing";
        if (media.metadata?.title === now.item.title) return;
        const item = now.item;
        media.metadata = new MediaMetadata({
            title: item.title,
            artist: subtitleOf(item),
            album: item.kind === "track" ? (item.parentTitle ?? "") : "",
        });
        const picture = item.cover ?? item.still;
        if (picture) {
            void coverUrl(item.id, picture, 256, 256).then((src) => {
                if (src && playing.value?.item.id === item.id && media.metadata) {
                    media.metadata.artwork = [{ src, sizes: "512x512" }];
                }
            });
        }
    }

    function listenToSystem(): void {
        const media = navigator.mediaSession;
        if (!media) return;
        const handlers: [MediaSessionAction, MediaSessionActionHandler][] = [
            ["play", () => void bridge().resume()],
            ["pause", () => void bridge().pause()],
            ["stop", () => void bridge().stop()],
            ["previoustrack", () => void bridge().previous()],
            ["nexttrack", () => void bridge().next()],
            ["seekbackward", (details) => void bridge().seekBy(-(details.seekOffset ?? 10))],
            ["seekforward", (details) => void bridge().seekBy(details.seekOffset ?? 30)],
            ["seekto", (details) => {
                if (details.seekTime !== undefined) void bridge().seekTo(Math.round(details.seekTime * 1000));
            }],
        ];
        for (const [action, handler] of handlers) {
            try {
                media.setActionHandler(action, handler);
            } catch {
                // Not every browser knows every button.
            }
        }
    }

    /** Has the store hear the core. Called once, when it started. */
    function listen(): void {
        listenToSystem();
        watch(() => [playing.value?.item.id, playing.value?.paused], tellSystem);
        onEvent((event) => {
            if (event.type === "player") hear(event.event);
            else if (event.type === "message") toasts.show(event.text);
        });
        void refresh();
    }

    function act(work: () => Promise<unknown>): void {
        void session.guarded(work);
    }

    function play(item: Item | string, shuffle = false, start: Start = { type: "ask" }): void {
        const id = typeof item === "string" ? item : item.id;
        // The page of a video opens at once: the server takes a moment to make the queue,
        // and until then nothing would tell that the click was taken. Not when the core is
        // to ask where to start first. The core tells when it does not start after all.
        // Nor when it starts on another player: only that one tells whether it did.
        const shown =
            typeof item !== "string" && isVideo(item) && !playing.value &&
            (start.type !== "ask" || item.viewOffsetMs <= 0) && !useRemote().steers;
        if (shown) {
            playing.value = { item, video: false, loading: true, paused: false, positionMs: 0 };
            open.value = true;
        }
        act(() => bridge().play(id, shuffle, start, shown));
    }

    function answerResume(start: Start | undefined): void {
        asksResume.value = undefined;
        if (start) act(() => bridge().startCurrent(start));
        else act(() => bridge().stop());
    }

    /** Pauses playback in so many minutes; `undefined` takes that back. */
    function sleepIn(minutes: number | undefined): void {
        clearTimeout(sleepTimer);
        sleepTimer = undefined;
        sleepAt.value = undefined;
        if (minutes === undefined) return;
        sleepAt.value = Date.now() + minutes * 60_000;
        sleepTimer = setTimeout(() => {
            sleepAt.value = undefined;
            void bridge().pause();
        }, minutes * 60_000);
    }

    /**
     * Opens the page of the player for what another player is about to
     * tell that it plays: its picture is there, so nothing else opens it.
     */
    function openWhenStarted(wanted: boolean): void {
        opens = wanted;
    }

    function sleepAfter(items: number | undefined): void {
        sleepItems.value = items;
    }

    return {
        playing,
        state,
        open,
        fill,
        busy,
        asksResume,
        subtitles,
        repeat,
        speed,
        following,
        sleepAt,
        sleepItems,
        current,
        durationMs,
        listen,
        refresh,
        play,
        answerResume,
        sleepIn,
        sleepAfter,
        openWhenStarted,
        act,
        playPause: () => act(() => bridge().playPause()),
        next: () => act(() => bridge().next()),
        previous: () => act(() => bridge().previous()),
        stop: () => act(() => bridge().stop()),
        seekTo: (positionMs: number) => {
            update({ positionMs });
            act(() => bridge().seekTo(Math.round(positionMs)));
        },
        seekBy: (seconds: number) => act(() => bridge().seekBy(seconds)),
        enqueue: (item: Item, next: boolean) => act(() => bridge().enqueue(item.id, next)),
    };
});

export function isVideo(item: Item): boolean {
    return item.kind === "movie" || item.kind === "episode" || item.kind === "clip";
}
