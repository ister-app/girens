<script setup lang="ts">
// The player over the whole page: the video, or the cover of what sounds,
// with everything that can be set about it.
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuLabel,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuSeparator,
    DropdownMenuTrigger,
} from "reka-ui";
import {
    Captions,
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
import { videoElement } from "@/core/player-engine";
import { n, t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import CoverImage from "./CoverImage.vue";
import ItemSubtitle from "./ItemSubtitle.vue";
import SeekBar from "./SeekBar.vue";
import SubtitlePictures from "./SubtitlePictures.vue";
import VolumeControl from "./VolumeControl.vue";

const player = usePlayer();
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
    idleTimer = setTimeout(() => {
        if (video.value && !playing.value.paused && !root.value?.querySelector("[data-state=open]")) {
            idle.value = true;
        }
    }, 3000);
}

function place(): void {
    if (video.value && stage.value && videoElement.parentElement !== stage.value) {
        stage.value.prepend(videoElement);
    }
}

function toggleFull(): void {
    if (document.fullscreenElement) void document.exitFullscreen();
    else void root.value?.requestFullscreen().catch(() => {});
}

function onFull(): void {
    full.value = !!document.fullscreenElement;
}

function close(): void {
    if (document.fullscreenElement) void document.exitFullscreen();
    // Video has nowhere else to be shown: closing its page stops it.
    if (video.value) player.stop();
    else player.open = false;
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
    if (target.closest("input, textarea, [role=menu], [role=slider]")) return;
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

onMounted(() => {
    place();
    awake();
    // Keys are for the player now, not for the button that opened it.
    root.value?.focus();
    document.addEventListener("fullscreenchange", onFull);
    window.addEventListener("keydown", key);
});

onBeforeUnmount(() => {
    clearTimeout(idleTimer);
    document.removeEventListener("fullscreenchange", onFull);
    window.removeEventListener("keydown", key);
    if (document.fullscreenElement) void document.exitFullscreen();
    videoElement.remove();
});

watch(video, place, { flush: "post" });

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
            <button class="icon-button" :aria-label="video ? t('Stop') : t('Close')" @click="close">
                <X v-if="video" :size="22" />
                <ChevronDown v-else :size="22" />
            </button>
            <div class="what">
                <div class="title">{{ item.title }}</div>
                <div class="subtitle">
                    <!-- Video has no other place to be: leaving its page would stop it. -->
                    <template v-if="video">{{ subtitleOf(item) }}</template>
                    <ItemSubtitle v-else :item="item" @go="player.open = false" />
                </div>
            </div>
        </header>

        <button
            v-if="playing.skippable"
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
                    <VolumeControl />
                </div>
                <div class="group center">
                    <button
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
                    <button class="main" :aria-label="playing.paused ? t('Play') : t('Pause')" @click="player.playPause()">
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
                    <DropdownMenuRoot>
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
                    <button class="icon-button" :aria-label="t('Play queue')" :aria-pressed="showQueue" @click="showQueue = !showQueue">
                        <ListMusic :size="20" />
                    </button>
                    <template v-if="video">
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
                        v-if="index !== state.queueIndex"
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
        translate: 0 24px;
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
    transition: scale var(--quick) var(--ease);
}

.main:hover {
    scale: 1.06;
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
