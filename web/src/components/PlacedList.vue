<script setup lang="ts">
// A grid (or with one column a list) of any length, of which only the rows
// around what is in view are on the page. The others are room above and
// below them, so that the scrollbar goes to any place at once. All rows are
// equally high: as high as what is in them asks.
import { computed, nextTick, onBeforeUnmount, onBeforeUpdate, onMounted, onUpdated, ref, watch } from "vue";
import { give } from "@/core/spatial";
import { tv } from "@/core/tv";

const props = withDefaults(
    defineProps<{
        count: number;
        tag?: string;
        /** A list no longer than this is on the page as a whole. */
        whole?: number;
    }>(),
    { tag: "div", whole: 90 },
);
const emit = defineEmits<{
    /** The first and the last place in view or near it, once the user came to rest there. */
    wanted: [first: number, last: number];
}>();
defineSlots<{ default(props: { place: number }): unknown }>();

/** How long the user stays somewhere before what is there is asked for. */
const FLY_BY = 120;

const root = ref<HTMLElement>();
const columns = ref(1);
/** How high a row is, and how far the next one starts below it. */
const height = ref(0);
const step = ref(0);
const from = ref(0);
const to = ref(12);

const whole = computed(() => props.count <= props.whole);
const first = computed(() => (whole.value ? 0 : Math.min(from.value * columns.value, props.count)));
const last = computed(() => (whole.value ? props.count : Math.min(to.value * columns.value, props.count)));
const places = computed(() => Array.from({ length: Math.max(0, last.value - first.value) }, (_, index) => first.value + index));
const style = computed(() => {
    if (whole.value || !step.value) return undefined;
    const above = Math.floor(first.value / columns.value);
    const below = Math.max(0, Math.ceil(props.count / columns.value) - Math.ceil(last.value / columns.value));
    return {
        // Above and below what the page itself keeps free there.
        borderTop: `${above * step.value}px solid transparent`,
        borderBottom: `${below * step.value}px solid transparent`,
        gridAutoRows: `${height.value}px`,
        // For the lines of a list, which are to be equally high as well.
        "--row": `${height.value}px`,
    };
});

let page: HTMLElement | null = null;
let sizes: ResizeObserver | undefined;
let width = 0;
let frame = 0;
let timer: ReturnType<typeof setTimeout> | undefined;

/** Takes note of how many columns there are and how high a row is. */
function measure(): void {
    const grid = root.value;
    if (!grid || !grid.clientWidth) return;
    const look = getComputedStyle(grid);
    const now = look.display === "grid" ? look.gridTemplateColumns.split(" ").filter(Boolean).length : 1;
    // At another width the pictures have another height.
    if (width !== grid.clientWidth) {
        width = grid.clientWidth;
        height.value = 0;
    }
    columns.value = Math.max(1, now);
    let highest = height.value;
    for (const child of Array.from(grid.children)) highest = Math.max(highest, (child as HTMLElement).offsetHeight);
    height.value = highest;
    step.value = highest + (parseFloat(look.rowGap) || 0);
}

/** Has the rows around what is in view on the page. */
function look(): void {
    const grid = root.value;
    if (!grid || !page || whole.value || !step.value) return;
    const view = page.clientHeight;
    const above = page.getBoundingClientRect().top - grid.getBoundingClientRect().top;
    const rows = Math.ceil(props.count / columns.value);
    // A screen more on either side, for who scrolls on.
    const top = Math.max(0, Math.min(rows - 1, Math.floor((above - view) / step.value)));
    from.value = top;
    to.value = Math.max(top + 1, Math.min(rows, Math.ceil((above + 2 * view) / step.value)));
}

/** Tells which places are in view, or a screen away from it. */
function tell(): void {
    const grid = root.value;
    if (!grid || !page || !step.value || !props.count) return;
    const view = page.clientHeight;
    const above = page.getBoundingClientRect().top - grid.getBoundingClientRect().top;
    const start = Math.max(0, Math.floor((above - view) / step.value)) * columns.value;
    const end = Math.min(props.count, Math.ceil((above + 2 * view) / step.value) * columns.value);
    if (end > start) emit("wanted", start, end - 1);
}

function rest(): void {
    if (timer) return;
    const at = page?.scrollTop ?? 0;
    timer = setTimeout(() => {
        timer = undefined;
        // Still on its way: what flies by is not asked for.
        if (page && Math.abs(page.scrollTop - at) > page.clientHeight) rest();
        else tell();
    }, FLY_BY);
}

function scrolled(): void {
    rest();
    if (!frame) {
        frame = requestAnimationFrame(() => {
            frame = 0;
            look();
        });
    }
}

async function settle(): Promise<void> {
    await nextTick();
    measure();
    look();
    // The rows that came with that may be higher.
    await nextTick();
    measure();
    rest();
}

onMounted(() => {
    page = document.getElementById("page");
    page?.addEventListener("scroll", scrolled, { passive: true });
    if (typeof ResizeObserver === "undefined") window.addEventListener("resize", settle);
    else {
        sizes = new ResizeObserver(() => {
            if (root.value && root.value.clientWidth !== width) void settle();
            else scrolled();
        });
        if (root.value) sizes.observe(root.value);
        if (page) sizes.observe(page);
    }
    void settle();
});
onBeforeUnmount(() => {
    page?.removeEventListener("scroll", scrolled);
    window.removeEventListener("resize", settle);
    sizes?.disconnect();
    cancelAnimationFrame(frame);
    clearTimeout(timer);
});
watch(() => props.count, settle);

/** Measures again from nothing, when what is in the rows has another shape than before. */
function reshape(): void {
    height.value = 0;
    void settle();
}
defineExpose({ reshape });

// What comes on the place the remote is on takes the remote over.
/** The place of the first row that is on the page now. */
let shown = 0;
let held: { element: Element; place: number } | undefined;
onBeforeUpdate(() => {
    held = undefined;
    const active = document.activeElement;
    if (!tv.value || !active || !root.value?.contains(active)) return;
    const index = Array.from(root.value.children).findIndex((one) => one.contains(active));
    if (index >= 0) held = { element: active, place: shown + index };
});
onUpdated(() => {
    shown = first.value;
    if (!held || held.element.isConnected) return;
    const now = root.value?.children[held.place - shown];
    const to = now?.matches("[tabindex]") ? now : now?.querySelector("a[href], button, [tabindex]");
    if (to) give(to as HTMLElement);
});
</script>

<template>
    <component :is="tag" ref="root" class="placed" :style="style">
        <template v-for="place in places" :key="place"><slot :place="place" /></template>
    </component>
</template>

<style scoped>
/* The browser is not to move the page when rows come and go. */
.placed {
    overflow-anchor: none;
}
</style>
