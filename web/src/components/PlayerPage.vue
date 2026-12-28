<script setup lang="ts">
// The player over the whole page: the video, or the cover of what sounds,
// with everything that can be set about it.
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
    PopoverContent,
    PopoverPortal,
    PopoverRoot,
    PopoverTrigger,
} from "reka-ui";
import {
    Captions,
    Cast,
    Check,
    ChevronDown,
    Gauge,
    ListMusic,
    LoaderCircle,
    Maximize,
    Minimize,
    Moon,
    Pause,
    Play,
    Proportions,
    Square,
    Repeat,
    RotateCcw,
    RotateCw,
    Shuffle,
    SkipBack,
    SkipForward,
    X,
} from "@lucide/vue";
import { bridge } from "@/core/bridge";
import { clock, subtitleOf } from "@/core/format";
import { showVideo } from "@/core/player-engine";
import { give, onRemoteKey, remoteHolder, settleStart } from "@/core/spatial";
import type { RemoteKey } from "@/core/spatial";
import { television, tv } from "@/core/tv";
import { n, t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useRemote } from "@/stores/remote";
import { useSession } from "@/stores/session";
import CoverImage from "./CoverImage.vue";
import ItemSubtitle from "./ItemSubtitle.vue";
import SeekBar from "./SeekBar.vue";
import SubtitlePictures from "./SubtitlePictures.vue";
import TargetList from "./TargetList.vue";
import VolumeControl from "./VolumeControl.vue";

const player = usePlayer();
const session = useSession();
/** Where what is shown plays, when that is another player: its buttons are done there. */
const elsewhere = useRemote();
const root = ref<HTMLElement>();
const stage = ref<HTMLElement>();
const playing = computed(() => player.playing!);
const item = computed(() => playing.value.item);
const video = computed(() => playing.value.video);
const state = computed(() => player.state);
const showQueue = ref(false);
const full = ref(false);
const fill = ref(false);
const idle = ref(false);
let idleTimer: ReturnType<typeof setTimeout> | undefined;

const speeds = [0.5, 0.75, 1, 1.25, 1.5, 1.75, 2];
const sleeps = [15, 30, 45, 60, 90];

function awake(): void {
    idle.value = false;
    clearTimeout(idleTimer);
    idleTimer = setTimeout(
        () => {
            if (video.value && !playing.value.paused && !root.value?.querySelector("[data-state=open]")) {
                idle.value = true;
            }
        },
        tv.value ? 5000 : 3000,
    );
}

/** The button the remote starts on: the one that plays and pauses. */
const main = ref<HTMLElement>();
const skip = ref<HTMLElement>();

/** Whether the remote is on one of the buttons, which are in sight. */
function onButton(): boolean {
    const active = document.activeElement;
    if (!(active instanceof HTMLElement) || active === root.value || !root.value?.contains(active)) return false;
    return !idle.value || active === skip.value;
}

/**
 * The remote of a television. Over a film that plays there are no buttons
 * in sight: OK pauses, left and right move through it, up and down bring
 * the buttons, which the arrows then walk through until they go again.
 */
function remote(key: RemoteKey): boolean {
    if (document.activeElement?.closest("[role=menu]")) return false;
    switch (key) {
        case "back":
            if (showQueue.value) showQueue.value = false;
            // A film is watched or it is not: leaving it ends it. What only
            // sounds goes on under the pages.
            else if (video.value) player.stop();
            else close();
            return true;
        case "ok":
            awake();
            if (onButton()) return false;
            player.playPause();
            return true;
        case "left":
        case "right":
            awake();
            if (onButton()) return false;
            player.seekBy(key === "left" ? -10 : 30);
            return true;
        case "up":
        case "down":
            if (onButton()) {
                awake();
                return false;
            }
            awake();
            if (main.value) give(main.value);
            return true;
        default:
            return false;
    }
}

// The buttons went out of sight: the remote is on the film again, not on
// one of them unseen.
watch(idle, (gone) => {
    if (gone && tv.value && document.activeElement !== skip.value) root.value?.focus({ preventScroll: true });
});

// What can be skipped is skipped with OK while it is offered.
watch(
    () => playing.value.skippable,
    (now) => {
        if (!tv.value) return;
        if (now) void nextTick(() => !onButton() && skip.value && give(skip.value));
        else if (document.activeElement === skip.value) root.value?.focus({ preventScroll: true });
    },
);

function place(): void {
    showVideo(video.value ? stage.value : undefined);
}

function toggleFull(): void {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void root.value?.requestFullscreen().catch(() => {});
}

function onFull(): void {
    full.value = !!document.fullscreenElement;
}

/** Back to the pages; what plays goes on in the bar under them. */
function close(): void {
    if (document.fullscreenElement) void document.exitFullscreen();
    player.open = false;
}

function set(work: () => Promise<unknown>): void {
    player.act(async () => {
        await work();
        await player.refresh();
    });
}

function toggleFill(): void {
    fill.value = !fill.value;
    set(() => bridge().setVideoFill(fill.value));
}

function key(event: KeyboardEvent): void {
    const target = event.target as HTMLElement;
    if (target.closest("input, textarea, [role=menu], [role=slider], .play-on")) return;
    awake();
    switch (event.key) {
        case " ":
            // On a button the space bar presses it.
            if (target.closest("button")) return;
            player.playPause();
            break;
        case "k":
            player.playPause();
            break;
        case "ArrowLeft":
            player.seekBy(-10);
            break;
        case "ArrowRight":
            player.seekBy(30);
            break;
        case "f":
            toggleFull();
            break;
        case "m":
            set(() => bridge().setMuted(!state.value?.muted));
            break;
        case "n":
            player.next();
            break;
        case "p":
            player.previous();
            break;
        case "Escape":
            if (!document.fullscreenElement) player.open = false;
            return;
        default:
            return;
    }
    event.preventDefault();
}

/** What had the remote when the player came over the page: it gets it back. */
let before: HTMLElement | undefined;

onMounted(() => {
    place();
    awake();
    before = remoteHolder();
    // Keys are for the player now, not for the button that opened it.
    root.value?.focus();
    // What only sounds has its buttons in sight: the remote starts on them.
    if (tv.value && !video.value && main.value) give(main.value);
    document.addEventListener("fullscreenchange", onFull);
    window.addEventListener("keydown", key);
});

onBeforeUnmount(onRemoteKey(remote));

onBeforeUnmount(() => {
    clearTimeout(idleTimer);
    document.removeEventListener("fullscreenchange", onFull);
    window.removeEventListener("keydown", key);
    if (document.fullscreenElement) void document.exitFullscreen();
    // The bar that comes in its place takes the picture from there.
    showVideo(undefined);
    if (tv.value) {
        const to = before;
        void nextTick(() => {
            if (to?.isConnected) give(to);
            else settleStart();
        });
    }
});

watch(video, place, { flush: "post" });
// It turned out to be a film: its buttons go out of sight, and the remote
// is on the film itself.
watch(video, (now) => {
    if (now && tv.value && document.activeElement === main.value) root.value?.focus({ preventScroll: true });
});

const sleepText = computed(() => {
    if (player.sleepItems !== undefined) {
        return n("After {count} item", "After {count} items", player.sleepItems);
    }
    if (player.sleepAt !== undefined) {
        return t("At {time}", {
            time: new Date(player.sleepAt).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" }),
        });
    }
    return undefined;
});
</script>

<template>
    <div
        ref="root"
        class="player"
        :class="{ video, idle, queue: showQueue }"
        role="dialog"
        tabindex="-1"
        aria-modal="true"
        :data-keys="tv ? undefined : 'own'"
        :aria-label="t('Player')"
        @pointermove="awake"
        @pointerdown="awake"
    >
        <div ref="stage" class="stage" @click="video && player.playPause()" @dblclick="video && toggleFull()">
            <SubtitlePictures v-if="video && player.subtitles" :pictures="player.subtitles" />
            <template v-if="!video">
                <div class="backdrop">
                    <CoverImage :id="item.id" :picture="item.cover" :blur="item.coverBlur" :ratio="1" :width="64" />
                </div>
                <div class="sleeve">
                    <CoverImage :id="item.id" :picture="item.cover ?? item.still" :blur="item.coverBlur" :ratio="1" :width="480" />
                </div>
            </template>
            <LoaderCircle v-if="playing.loading" class="spin loading" :size="48" />
        </div>

        <header class="top">
            <button class="icon-button" :aria-label="t('Close')" @click="close">
                <ChevronDown :size="22" />
            </button>
            <div class="what">
                <div class="title">{{ item.title }}</div>
                <div class="subtitle">
                    <ItemSubtitle :item="item" @go="close" />
                </div>
                <div v-if="elsewhere.elsewhere" class="there">
                    <Cast :size="14" /> {{ t("Playing on {name}", { name: elsewhere.elsewhere }) }}
                </div>
            </div>
            <!-- What to play on, and the ways back. Not on a television, which is played on. -->
            <PopoverRoot v-if="!tv && session.server?.canRemote">
                <PopoverTrigger class="icon-button cast" :class="{ active: !!elsewhere.elsewhere }" :aria-label="t('Play on')">
                    <Cast :size="20" />
                </PopoverTrigger>
                <PopoverPortal :to="root">
                    <PopoverContent class="menu play-on" side="bottom" align="end" :side-offset="8">
                        <div class="menu-label">{{ t("Play on") }}</div>
                        <TargetList />
                    </PopoverContent>
                </PopoverPortal>
            </PopoverRoot>
        </header>

        <button
            v-if="playing.skippable"
            ref="skip"
            class="button primary skip"
            @click="player.act(() => bridge().skipPart())"
        >
            {{ playing.skippable === "intro" ? t("Skip intro") : t("Skip credits") }}
        </button>

        <footer class="controls" @click.stop>
            <SeekBar
                times
                :position-ms="playing.positionMs"
                :duration-ms="player.durationMs"
                @seek="player.seekTo"
            />
            <div class="row">
                <div class="group">
                    <!-- A television has its own volume, on its remote. -->
                    <VolumeControl v-if="!tv" />
                </div>
                <div class="group center">
                    <!-- Another player is not asked to shuffle, nor how fast to play. -->
                    <button
                        v-if="!elsewhere.steers"
                        class="icon-button"
                        :aria-label="t('Shuffle')"
                        :aria-pressed="state?.shuffled"
                        @click="set(() => bridge().setShuffle(!state?.shuffled))"
                    >
                        <Shuffle :size="20" />
                    </button>
                    <button class="icon-button" :aria-label="t('Previous')" :disabled="!state?.hasPrevious" @click="player.previous()">
                        <SkipBack :size="22" fill="currentColor" />
                    </button>
                    <button class="icon-button" :aria-label="t('Skip backward')" @click="player.seekBy(-10)">
                        <RotateCcw :size="22" />
                    </button>
                    <button ref="main" class="main" :aria-label="playing.paused ? t('Play') : t('Pause')" @click="player.playPause()">
                        <Play v-if="playing.paused" :size="28" fill="currentColor" />
                        <Pause v-else :size="28" fill="currentColor" />
                    </button>
                    <button class="icon-button" :aria-label="t('Skip forward')" @click="player.seekBy(30)">
                        <RotateCw :size="22" />
                    </button>
                    <button class="icon-button" :aria-label="t('Next')" :disabled="!state?.hasNext" @click="player.next()">
                        <SkipForward :size="22" fill="currentColor" />
                    </button>
                    <button
                        class="icon-button"
                        :aria-label="t('Repeat')"
                        :aria-pressed="player.repeat"
                        @click="player.act(() => bridge().setRepeat(!player.repeat))"
                    >
                        <Repeat :size="20" />
                    </button>
                </div>
                <div class="group end">
                    <DropdownMenuRoot v-if="state && (state.audioStreams.length > 1 || state.subtitleStreams.length || state.versions.length > 1)">
                        <DropdownMenuTrigger class="icon-button" :aria-label="t('Audio and subtitles')">
                            <Captions :size="20" />
                        </DropdownMenuTrigger>
                        <DropdownMenuPortal :to="root">
                            <DropdownMenuContent class="menu" side="top" align="end" :side-offset="8">
                                <template v-if="state.audioStreams.length > 1">
                                    <DropdownMenuLabel class="menu-label">{{ t("Audio") }}</DropdownMenuLabel>
                                    <DropdownMenuItem
                                        v-for="stream in state.audioStreams"
                                        :key="stream.id"
                                        class="menu-item"
                                        :data-state="stream.selected ? 'checked' : undefined"
                                        @select="set(() => bridge().setAudioStream(stream.id))"
                                    >
                                        {{ stream.title }}
                                        <Check v-if="stream.selected" class="tick" :size="16" />
                                    </DropdownMenuItem>
                                </template>
                                <template v-if="state.subtitleStreams.length">
                                    <DropdownMenuLabel class="menu-label">{{ t("Subtitles") }}</DropdownMenuLabel>
                                    <DropdownMenuItem
                                        class="menu-item"
                                        :data-state="state.subtitleStreams.some((one) => one.selected) ? undefined : 'checked'"
                                        @select="set(() => bridge().setSubtitleStream(undefined))"
                                    >
                                        {{ t("None") }}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        v-for="stream in state.subtitleStreams"
                                        :key="stream.id"
                                        class="menu-item"
                                        :data-state="stream.selected ? 'checked' : undefined"
                                        @select="set(() => bridge().setSubtitleStream(stream.id))"
                                    >
                                        {{ stream.title }}
                                        <Check v-if="stream.selected" class="tick" :size="16" />
                                    </DropdownMenuItem>
                                </template>
                                <template v-if="state.versions.length > 1">
                                    <DropdownMenuLabel class="menu-label">{{ t("Version") }}</DropdownMenuLabel>
                                    <!-- The one that plays is the first. -->
                                    <DropdownMenuItem
                                        v-for="(version, index) in state.versions"
                                        :key="version.id"
                                        class="menu-item"
                                        :data-state="index === 0 ? 'checked' : undefined"
                                        @select="set(() => bridge().setVersion(version.id))"
                                    >
                                        {{ version.title }}
                                        <Check v-if="index === 0" class="tick" :size="16" />
                                    </DropdownMenuItem>
                                </template>
                            </DropdownMenuContent>
                        </DropdownMenuPortal>
                    </DropdownMenuRoot>
                    <DropdownMenuRoot v-if="!elsewhere.steers">
                        <DropdownMenuTrigger class="icon-button" :class="{ active: player.speed !== 1 }" :aria-label="t('Playback speed')">
                            <Gauge :size="20" />
                        </DropdownMenuTrigger>
                        <DropdownMenuPortal :to="root">
                            <DropdownMenuContent class="menu" side="top" align="end" :side-offset="8">
                                <DropdownMenuLabel class="menu-label">{{ t("Playback speed") }}</DropdownMenuLabel>
                                <DropdownMenuItem
                                    v-for="speed in speeds"
                                    :key="speed"
                                    class="menu-item"
                                    :data-state="player.speed === speed ? 'checked' : undefined"
                                    @select="player.act(() => bridge().setSpeed(speed))"
                                >
                                    {{ speed }}×
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenuPortal>
                    </DropdownMenuRoot>
                    <DropdownMenuRoot>
                        <DropdownMenuTrigger class="icon-button" :class="{ active: !!sleepText }" :aria-label="t('Sleep Timer')">
                            <Moon :size="20" />
                        </DropdownMenuTrigger>
                        <DropdownMenuPortal :to="root">
                            <DropdownMenuContent class="menu" side="top" align="end" :side-offset="8">
                                <DropdownMenuLabel class="menu-label">
                                    {{ t("Sleep Timer") }}<template v-if="sleepText"> · {{ sleepText }}</template>
                                </DropdownMenuLabel>
                                <DropdownMenuItem v-for="minutes in sleeps" :key="minutes" class="menu-item" @select="player.sleepIn(minutes)">
                                    {{ n("{count} minute", "{count} minutes", minutes) }}
                                </DropdownMenuItem>
                                <DropdownMenuItem class="menu-item" @select="player.sleepAfter(1)">
                                    {{ t("At the end of this item") }}
                                </DropdownMenuItem>
                                <template v-if="sleepText">
                                    <DropdownMenuSeparator class="menu-separator" />
                                    <DropdownMenuItem class="menu-item" @select="(player.sleepIn(undefined), player.sleepAfter(undefined))">
                                        {{ t("Off") }}
                                    </DropdownMenuItem>
                                </template>
                            </DropdownMenuContent>
                        </DropdownMenuPortal>
                    </DropdownMenuRoot>
                    <!-- Not every server tells the queue of another player. -->
                    <button
                        v-if="!elsewhere.steers || (state?.queue.length ?? 0) > 1"
                        class="icon-button"
                        :aria-label="t('Play queue')"
                        :aria-pressed="showQueue"
                        @click="showQueue = !showQueue"
                    >
                        <ListMusic :size="20" />
                    </button>
                    <button class="icon-button" :aria-label="t('Stop')" @click="player.stop()">
                        <Square :size="18" fill="currentColor" />
                    </button>
                    <template v-if="video && !television">
                        <button class="icon-button" :aria-label="t('Fill window')" :aria-pressed="fill" @click="toggleFill">
                            <Proportions :size="20" />
                        </button>
                        <button class="icon-button" :aria-label="t('Fullscreen')" @click="toggleFull">
                            <Minimize v-if="full" :size="20" />
                            <Maximize v-else :size="20" />
                        </button>
                    </template>
                </div>
            </div>
        </footer>

        <aside v-if="showQueue && state" class="queue-list" :aria-label="t('Play queue')" @click.stop>
            <h2>{{ t("Play queue") }}</h2>
            <ol>
                <li v-for="(queued, index) in state.queue" :key="index + queued.id" :class="{ now: index === state.queueIndex }">
                    <button class="queued" @click="player.act(() => bridge().playIndex(index))">
                        <span class="thumb">
                            <CoverImage :id="queued.id" :picture="queued.cover ?? queued.still" :blur="queued.coverBlur" :ratio="1" :width="44" />
                        </span>
                        <span class="names">
                            <span class="title">{{ queued.title }}</span>
                            <span class="subtitle">{{ subtitleOf(queued) }}</span>
                        </span>
                        <span class="length">{{ queued.durationMs ? clock(queued.durationMs) : "" }}</span>
                    </button>
                    <button
                        v-if="index !== state.queueIndex && !elsewhere.steers"
                        class="icon-button"
                        :aria-label="t('Remove')"
                        @click="player.act(() => bridge().removeQueued(index))"
                    >
                        <X :size="16" />
                    </button>
                </li>
            </ol>
        </aside>
    </div>
</template>

<style scoped>
.player {
    outline: none;
    position: fixed;
    inset: 0;
    z-index: 40;
    display: grid;
    grid-template: "top queue" auto "stage queue" minmax(0, 1fr) "controls queue" auto / minmax(0, 1fr) auto;
    background: var(--bg);
    animation: up 240ms var(--ease);
}

@keyframes up {
    from {
        transform: translate(0, 24px);
        opacity: 0;
    }
}

.player.video {
    background: #000;
    color: #fff;
    /* Over a picture the colours of the dark page, whatever the page has. */
    --accent: #e9c320;
    --on-accent: #241a00;
    --text: #fff;
    --text-dim: rgb(255 255 255 / 0.75);
    --surface-2: rgb(255 255 255 / 0.14);
    --surface-3: rgb(255 255 255 / 0.22);
}

.stage {
    grid-area: stage;
    position: relative;
    display: grid;
    place-items: center;
    min-height: 0;
    overflow: hidden;
}

.video .stage {
    grid-area: 1 / 1 / -1 / 2;
}

.video.idle {
    cursor: none;
}

.backdrop {
    position: absolute;
    inset: -80px;
    filter: blur(80px) saturate(1.3);
    opacity: 0.35;
}

.backdrop :deep(.cover) {
    height: 100%;
    aspect-ratio: auto !important;
}

.sleeve {
    position: relative;
    width: min(46vh, 70vw, 480px);
    border-radius: var(--radius-l);
    box-shadow: var(--shadow);
}

.loading {
    position: absolute;
}

.top {
    grid-area: top;
    z-index: 2;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    padding: var(--gap-3) var(--gap-4);
}

.what {
    min-width: 0;
}

.title,
.subtitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.there {
    display: flex;
    align-items: center;
    gap: var(--gap-1);
    font-size: var(--text-s);
    font-weight: 600;
    color: var(--accent);
}

.cast {
    flex: none;
    margin-inline-start: auto;
}

.play-on {
    width: min(360px, calc(100vw - 24px));
    max-width: none;
}

.top .title {
    font-weight: 700;
    font-size: var(--text-l);
}

.subtitle {
    color: var(--text-dim);
    font-size: var(--text-s);
}

.controls {
    grid-area: controls;
    z-index: 2;
    display: grid;
    gap: var(--gap-2);
    padding: var(--gap-3) var(--gap-5) var(--gap-4);
}

.video .top {
    background: linear-gradient(rgb(0 0 0 / 0.7), transparent);
}

.video .controls {
    background: linear-gradient(transparent, rgb(0 0 0 / 0.8));
    padding-top: var(--gap-6);
}

.video .top,
.video .controls,
.video .skip {
    transition: opacity 260ms var(--ease);
}

.video.idle .top,
.video.idle .controls {
    opacity: 0;
    pointer-events: none;
}

.row {
    display: grid;
    grid-template-columns: 1fr auto 1fr;
    align-items: center;
    gap: var(--gap-3);
}

.group {
    display: flex;
    align-items: center;
    gap: var(--gap-1);
}

.group.end {
    justify-content: flex-end;
}

.main {
    display: grid;
    place-items: center;
    width: 56px;
    height: 56px;
    margin-inline: var(--gap-2);
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
    transition: transform var(--quick) var(--ease);
}

.main:hover {
    transform: scale(1.06);
}

.skip {
    position: absolute;
    z-index: 3;
    inset: auto var(--gap-5) 140px auto;
}

.tick {
    margin-inline-start: auto;
}

.queue-list {
    grid-area: queue;
    z-index: 2;
    width: min(380px, 100vw);
    overflow-y: auto;
    padding: var(--gap-4);
    background: var(--surface);
    border-inline-start: 1px solid var(--line);
    color: var(--text);
}

.video .queue-list {
    background: rgb(20 18 12 / 0.92);
}

.queue-list h2 {
    margin-bottom: var(--gap-3);
}

ol {
    list-style: none;
    margin: 0;
    padding: 0;
}

li {
    display: flex;
    align-items: center;
    border-radius: var(--radius);
}

li:hover {
    background: var(--surface-2);
}

.queued {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    padding: 6px;
    text-align: start;
}

.thumb {
    flex: none;
    width: 44px;
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
}

.names .title {
    font-weight: 600;
    font-size: var(--text-s);
}

.now .names .title {
    color: var(--accent);
}

.length {
    font-size: var(--text-xs);
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
}

/* On a television. */
:root[data-tv] .main {
    width: 3.75rem;
    height: 3.75rem;
}

:root[data-tv] .main:focus {
    border-radius: 50%;
    outline-offset: 0.25rem;
}

:root[data-tv] .controls {
    padding: var(--gap-4) var(--gap-7) var(--gap-6);
}

:root[data-tv] .top {
    padding: var(--gap-5) var(--gap-6);
}

:root[data-tv] .skip {
    inset: auto var(--gap-7) 11rem auto;
}

:root[data-tv] .queue-list {
    width: min(26rem, 100vw);
}

:root[data-tv] .thumb {
    width: 2.75rem;
}

:root[data-tv] .queued:focus {
    border-radius: var(--radius);
    background: var(--surface-3);
}

@media (max-width: 860px) {
    .row {
        grid-template-columns: 1fr;
        justify-items: center;
    }

    .group:first-child {
        display: none;
    }

    .queue-list {
        position: absolute;
        inset: 0;
        width: auto;
    }

    .controls {
        padding-inline: var(--gap-3);
    }
}
</style>
