<script setup lang="ts">
// The queue of the player: what played, what plays and what comes. A line
// plays at a click. What is still to come is dragged to another place by
// its grip, the lines between making room as it passes; a line is taken
// out by sliding it aside with a finger, by its cross under a mouse, and
// on a television by the buttons a line shows while the remote is on it.
import { nextTick, onBeforeUnmount, ref, watch } from "vue";
import { ArrowDown, ArrowUp, GripVertical, Trash2, X } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { PlayerState } from "@/core/bridge";
import { clock, subtitleOf } from "@/core/format";
import { give } from "@/core/spatial";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import CoverImage from "./CoverImage.vue";

const props = defineProps<{ state: PlayerState }>();
const player = usePlayer();
const list = ref<HTMLElement>();

/** How long a line takes to slide to its place, in milliseconds. */
const SLIDE = 160;

/** The line that is dragged: where it was, where it would land, and how far it is from its own place. */
const drag = ref<{ from: number; to: number; by: number; dropped: boolean }>();
/** The line a finger slides aside, and how far; `flies` once it was let go of. */
const swipe = ref<{ index: number; by: number; flies: boolean }>();
/** The line that was taken out, while the ones under it close the gap. */
const gone = ref<number>();
/** Set for a moment when the lines are put as the queue now is, so that they do not slide there. */
const still = ref(false);
let height = 0;

function editable(index: number): boolean {
    return props.state.queueEditable && index !== props.state.queueIndex;
}

/** Only what is still to come has a place to choose. */
function movable(index: number): boolean {
    return props.state.queueEditable && index > props.state.queueIndex;
}

function first(): number {
    return props.state.queueIndex + 1;
}

function last(): number {
    return props.state.queue.length - 1;
}

function lineOf(index: number): HTMLElement | undefined {
    return list.value?.querySelectorAll<HTMLElement>("li")[index];
}

/** How far a line is slid aside. */
function asideOf(index: number): Record<string, string> | undefined {
    const swiped = swipe.value;
    if (swiped?.index !== index) return undefined;
    const width = lineOf(index)?.offsetWidth || 1;
    return { transform: `translateX(${swiped.by}px)`, opacity: String(Math.max(0, 1 - Math.abs(swiped.by) / width)) };
}

/** How far a line is from its own place, up or down. */
function styleOf(index: number): Record<string, string> | undefined {
    if (gone.value !== undefined) {
        if (index === gone.value) return { visibility: "hidden" };
        return index > gone.value ? { transform: `translateY(${-height}px)` } : undefined;
    }
    const dragged = drag.value;
    if (!dragged) return undefined;
    if (index === dragged.from) return { transform: `translateY(${dragged.by}px)` };
    // The lines it passed make room for it.
    if (index > dragged.from && index <= dragged.to) return { transform: `translateY(${-height}px)` };
    if (index < dragged.from && index >= dragged.to) return { transform: `translateY(${height}px)` };
    return undefined;
}

/** Resolves when the queue was told anew, or after a while when that does not come. */
function changed(): Promise<void> {
    return new Promise((resolve) => {
        const timer = setTimeout(done, 800);
        const stop = watch(() => props.state.queue, done);
        function done(): void {
            clearTimeout(timer);
            stop();
            resolve();
        }
    });
}

function wait(time: number): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, time));
}

/** Puts the lines as the queue now is, without sliding them there. */
async function settle(): Promise<void> {
    still.value = true;
    drag.value = undefined;
    swipe.value = undefined;
    gone.value = undefined;
    await nextTick();
    requestAnimationFrame(() => requestAnimationFrame(() => (still.value = false)));
}

/**
 * Has the core change the queue once the lines are where they slide to, and
 * puts them as the queue then is: nothing is seen to move at that moment.
 */
async function change(work: () => Promise<unknown>): Promise<void> {
    await wait(SLIDE);
    const told = changed();
    player.act(work);
    await told;
    await settle();
}

// Dragging by the grip.

let pointer: { id: number; y: number; at: number; scrolled: number } | undefined;
let frame = 0;

function grab(event: PointerEvent, index: number): void {
    if (drag.value || swipe.value || gone.value !== undefined || !movable(index) || !list.value) return;
    event.preventDefault();
    (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
    height = lineOf(index)?.offsetHeight ?? 0;
    pointer = { id: event.pointerId, y: event.clientY, at: event.clientY, scrolled: list.value.scrollTop };
    drag.value = { from: index, to: index, by: 0, dropped: false };
    frame = requestAnimationFrame(follow);
}

/** Where the dragged line is, counted from the finger and from how far the list rolled since. */
function place(): void {
    const dragged = drag.value;
    if (!dragged || dragged.dropped || !pointer || !list.value || !height) return;
    const moved = pointer.at - pointer.y + list.value.scrollTop - pointer.scrolled;
    const by = Math.min(Math.max(moved, (first() - dragged.from) * height), (last() - dragged.from) * height);
    drag.value = { ...dragged, by, to: dragged.from + Math.round(by / height) };
}

/** Rolls the list while the line is held near its top or its bottom. */
function follow(): void {
    const within = list.value;
    if (!within || !pointer || !drag.value || drag.value.dropped) return;
    const box = within.getBoundingClientRect();
    const edge = 56;
    const over = Math.max(0, pointer.at - (box.bottom - edge)) - Math.max(0, box.top + edge - pointer.at);
    if (over) {
        within.scrollTop += Math.sign(over) * Math.min(14, Math.abs(over) / 4 + 2);
        place();
    }
    frame = requestAnimationFrame(follow);
}

function dragged(event: PointerEvent): void {
    if (!pointer || event.pointerId !== pointer.id) return;
    pointer.at = event.clientY;
    place();
}

function drop(event: PointerEvent): void {
    if (!pointer || event.pointerId !== pointer.id) return;
    cancelAnimationFrame(frame);
    pointer = undefined;
    const held = drag.value;
    if (!held) return;
    // It slides the last bit, into the place the others left open.
    drag.value = { ...held, by: (held.to - held.from) * height, dropped: true };
    if (held.to === held.from) void wait(SLIDE).then(settle);
    else void change(() => bridge().moveQueued(held.from, held.to));
}

function letGo(event: PointerEvent): void {
    if (!pointer || event.pointerId !== pointer.id) return;
    cancelAnimationFrame(frame);
    pointer = undefined;
    if (drag.value) drag.value = { ...drag.value, to: drag.value.from, by: 0, dropped: true };
    void wait(SLIDE).then(settle);
}

// Sliding a line aside with a finger.

let touch: { id: number; index: number; x: number; y: number; slides: boolean } | undefined;
/** A slide ends with a click on the line, which is not meant as one. */
let slid = false;

function touched(event: PointerEvent, index: number): void {
    slid = false;
    if (event.pointerType === "mouse" || tv.value || !editable(index)) return;
    if (drag.value || swipe.value || gone.value !== undefined) return;
    if ((event.target as HTMLElement).closest(".grip")) return;
    touch = { id: event.pointerId, index, x: event.clientX, y: event.clientY, slides: false };
}

function slides(event: PointerEvent): void {
    if (!touch || event.pointerId !== touch.id) return;
    const [across, down] = [event.clientX - touch.x, event.clientY - touch.y];
    if (!touch.slides) {
        // Up or down is the list being rolled.
        if (Math.abs(down) > 10 && Math.abs(down) > Math.abs(across)) touch = undefined;
        else if (Math.abs(across) > 10) {
            touch.slides = true;
            lineOf(touch.index)?.setPointerCapture(event.pointerId);
        }
        if (!touch?.slides) return;
    }
    swipe.value = { index: touch.index, by: across, flies: false };
}

function released(event: PointerEvent): void {
    if (!touch || event.pointerId !== touch.id) return;
    const { index, slides: slidAside } = touch;
    touch = undefined;
    const slidBy = swipe.value?.by ?? 0;
    if (!slidAside) return;
    slid = true;
    const width = lineOf(index)?.offsetWidth ?? 0;
    if (event.type === "pointercancel" || Math.abs(slidBy) < Math.max(72, width * 0.3)) {
        swipe.value = { index, by: 0, flies: true };
        void wait(SLIDE).then(settle);
        return;
    }
    void takeOut(index, Math.sign(slidBy) * width);
}

/** The line flies out, and the ones under it close the gap. */
async function takeOut(index: number, to: number): Promise<void> {
    height = lineOf(index)?.offsetHeight ?? 0;
    if (to) {
        swipe.value = { index, by: to, flies: true };
        await wait(SLIDE);
    }
    swipe.value = undefined;
    gone.value = index;
    await change(() => bridge().removeQueued(index));
}

function clicked(event: MouseEvent): void {
    if (!slid) return;
    slid = false;
    event.preventDefault();
    event.stopPropagation();
}

// Buttons and keys.

function busy(): boolean {
    return !!drag.value || !!swipe.value || gone.value !== undefined;
}

/** What is being taken out: a line that is asked for meanwhile waits for it. */
let leaving = Promise.resolve();

function remove(index: number, focus?: string): void {
    if (drag.value || swipe.value || !editable(index)) return;
    // The lines under one that goes are a place further than they will be.
    const at = gone.value !== undefined && index > gone.value ? index - 1 : index;
    leaving = leaving.then(async () => {
        if (busy() || !editable(at) || at > last()) return;
        await takeOut(at, 0);
        if (focus) hand(Math.min(at, last()), focus);
    });
}

/** One place up or down, the line it changes places with sliding the other way. */
function step(index: number, by: number, focus?: string): void {
    const to = index + by;
    if (busy() || !movable(index) || to < first() || to > last()) return;
    height = lineOf(index)?.offsetHeight ?? 0;
    drag.value = { from: index, to, by: by * height, dropped: true };
    void change(() => bridge().moveQueued(index, to)).then(() => {
        if (focus) hand(to, focus);
    });
}

/** Gives the keys to a part of a line; to the line itself when that part is not to be used. */
function hand(index: number, part: string): void {
    const line = lineOf(index);
    const itself = line?.querySelector<HTMLElement>(".queued");
    if (!line || !itself) return;
    // What a line can do only shows, and so only takes the keys, while the keys are on that line.
    itself.focus({ preventScroll: true });
    give(line.querySelector<HTMLElement>(`${part}:not(:disabled)`) ?? itself);
}

function keys(event: KeyboardEvent, index: number): void {
    if (event.altKey && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
        event.preventDefault();
        event.stopPropagation();
        step(index, event.key === "ArrowUp" ? -1 : 1, ".queued");
    } else if (event.key === "Delete") {
        event.preventDefault();
        remove(index, ".queued");
    }
}

onBeforeUnmount(() => cancelAnimationFrame(frame));
</script>

<template>
    <aside ref="list" class="queue-list" :aria-label="t('Play queue')" @click.stop>
        <h2>{{ t("Play queue") }}</h2>
        <ol :class="{ still }">
            <li
                v-for="(queued, index) in state.queue"
                :key="index + queued.id"
                :class="{
                    now: index === state.queueIndex,
                    lifted: drag?.from === index,
                    held: drag?.from === index && !drag.dropped,
                    sliding: swipe?.index === index && !swipe.flies,
                    back: swipe?.index === index && swipe.by > 0,
                }"
                :style="styleOf(index)"
                @pointerdown="touched($event, index)"
                @pointermove="slides"
                @pointerup="released"
                @pointercancel="released"
                @click.capture="clicked"
            >
                <Trash2 v-if="swipe?.index === index" class="bin" :size="18" aria-hidden="true" />
                <div class="line" :style="asideOf(index)">
                <button
                    class="queued"
                    :aria-keyshortcuts="editable(index) ? (movable(index) ? 'Alt+ArrowUp Alt+ArrowDown Delete' : 'Delete') : undefined"
                    @click="player.act(() => bridge().playIndex(index))"
                    @keydown="keys($event, index)"
                >
                    <span class="thumb">
                        <CoverImage :id="queued.id" :picture="queued.cover ?? queued.still" :blur="queued.coverBlur" :ratio="1" :width="44" />
                    </span>
                    <span class="names">
                        <span class="title">{{ queued.title }}</span>
                        <span class="subtitle">{{ subtitleOf(queued) }}</span>
                    </span>
                    <span class="length">{{ queued.durationMs ? clock(queued.durationMs) : "" }}</span>
                </button>
                <template v-if="editable(index) && tv">
                    <button v-if="movable(index)" class="icon-button act up" :aria-label="t('Move up')" :disabled="index <= first()" @click="step(index, -1, '.up')">
                        <ArrowUp :size="18" />
                    </button>
                    <button v-if="movable(index)" class="icon-button act down" :aria-label="t('Move down')" :disabled="index >= last()" @click="step(index, 1, '.down')">
                        <ArrowDown :size="18" />
                    </button>
                    <button class="icon-button act remove" :aria-label="t('Remove')" @click="remove(index, '.queued')">
                        <X :size="18" />
                    </button>
                </template>
                <template v-else-if="editable(index)">
                    <button class="icon-button remove" :aria-label="t('Remove')" @click="remove(index)">
                        <X :size="16" />
                    </button>
                    <button
                        v-if="movable(index)"
                        class="icon-button grip"
                        tabindex="-1"
                        :aria-label="t('Move')"
                        @pointerdown="grab($event, index)"
                        @pointermove="dragged"
                        @pointerup="drop"
                        @pointercancel="letGo"
                    >
                        <GripVertical :size="16" />
                    </button>
                    <span v-else class="grip" />
                </template>
                </div>
            </li>
        </ol>
    </aside>
</template>

<style scoped>
h2 {
    margin-bottom: var(--gap-3);
}

ol {
    list-style: none;
    margin: 0;
    padding: 0;
    /* A line that is slid aside does not make the list wider. */
    overflow-x: clip;
}

li {
    position: relative;
    border-radius: var(--radius);
    transition: transform 160ms var(--ease);
    /* The list rolls under a finger; sideways the line itself is slid. */
    touch-action: pan-y;
}

.line {
    display: flex;
    align-items: center;
    border-radius: var(--radius);
    transition: transform 160ms var(--ease), opacity 160ms var(--ease);
}

li:hover {
    background: var(--surface-2);
}

.still li,
.still .line,
li.held,
li.sliding .line {
    transition: none;
}

/* What sliding a line aside does shows where the line was. */
.bin {
    position: absolute;
    inset-block: 0;
    inset-inline-end: var(--gap-4);
    margin-block: auto;
    color: var(--danger);
}

li.back .bin {
    inset-inline: var(--gap-4) auto;
}

li.lifted {
    position: relative;
    z-index: 1;
    background: var(--surface-3);
    box-shadow: 0 6px 18px rgb(0 0 0 / 0.35);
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

.grip {
    flex: none;
    width: 32px;
    cursor: grab;
    touch-action: none;
}

span.grip {
    cursor: auto;
}

li.lifted .grip {
    cursor: grabbing;
}

/* The cross is for a mouse: it shows on the line the mouse or the keys are on. A finger slides the line aside. */
.remove:not(.act) {
    display: none;
}

@media (hover: hover) and (pointer: fine) {
    .remove:not(.act) {
        display: inline-grid;
        width: 32px;
        opacity: 0;
    }

    li:hover .remove,
    li:focus-within .remove {
        opacity: 1;
    }
}

/* On a television: what can be done with a line shows while the remote is on it. */
.act {
    display: none;
}

li:focus-within .act {
    display: inline-grid;
}

:root[data-tv] .thumb {
    width: 2.75rem;
}

:root[data-tv] .queued:focus {
    border-radius: var(--radius);
    background: var(--surface-3);
}
</style>
