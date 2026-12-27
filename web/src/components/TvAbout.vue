<script setup lang="ts">
// What the remote of a television is on, told at the top of a page of
// pictures: its wide picture behind the page, its name large, what it is
// in a line, and the beginning of what it is about.
import { computed, onBeforeUnmount, ref, watch } from "vue";
import type { Item } from "@/core/bridge";
import { length } from "@/core/format";
import { remoteOn } from "@/core/tv";
import { n } from "@/i18n";
import CoverImage from "./CoverImage.vue";

// Nothing of the page before this one.
remoteOn.value = undefined;

const on = computed(() => remoteOn.value);

// An episode goes by the name of its series, a chapter by that of its book.
const title = computed(() => {
    const item = on.value;
    if (!item) return "";
    if (item.kind === "episode") return item.grandparentTitle ?? item.title;
    if (item.id.startsWith("chapter-")) return item.parentTitle ?? item.title;
    return item.title;
});

const line = computed(() => {
    const item = on.value;
    if (!item) return [];
    return [
        item.kind === "episode" ? [item.seasonEpisode?.toUpperCase(), item.title].filter(Boolean).join(" · ") : undefined,
        item.kind === "album" || item.kind === "track" ? (item.kind === "track" ? (item.grandparentTitle ?? item.parentTitle) : item.parentTitle) : undefined,
        item.kind === "season" ? item.parentTitle : undefined,
        item.year ? String(item.year) : undefined,
        length(item.durationMs),
        item.kind === "show" && item.childCount ? n("{count} season", "{count} seasons", item.childCount) : undefined,
        item.kind === "playlist" && item.leafCount ? n("{count} item", "{count} items", item.leafCount) : undefined,
        item.contentRating,
        item.audienceRating ? `★ ${item.audienceRating.toFixed(1)}` : undefined,
    ].filter(Boolean) as string[];
});

// The picture follows the remote once it rests: walking along a row does
// not fetch a screen full for every tile that is passed.
const shown = ref<Item>();
let resting: ReturnType<typeof setTimeout> | undefined;
watch(
    on,
    (item) => {
        clearTimeout(resting);
        resting = setTimeout(() => (shown.value = item), shown.value ? 350 : 0);
    },
    { immediate: true },
);
onBeforeUnmount(() => clearTimeout(resting));

const picture = computed(() => {
    const item = shown.value;
    if (!item) return undefined;
    return item.kind === "episode" ? (item.art ?? item.still) : (item.art ?? item.still);
});
</script>

<template>
    <div class="backdrop" aria-hidden="true">
        <Transition name="fade">
            <CoverImage
                v-if="shown && picture"
                :id="shown.id"
                :key="shown.id"
                :picture="picture"
                :blur="shown.artBlur ?? shown.stillBlur"
                :ratio="16 / 9"
                :width="960"
            />
        </Transition>
    </div>
    <header class="about" aria-live="polite">
        <template v-if="on">
            <h2 class="name">{{ title }}</h2>
            <ul class="line">
                <li v-for="fact in line" :key="fact">{{ fact }}</li>
            </ul>
            <p v-if="on.summary" class="summary">{{ on.summary }}</p>
        </template>
    </header>
</template>

<style scoped>
.backdrop {
    position: absolute;
    inset: 0 0 auto auto;
    width: 68%;
    height: 27rem;
    overflow: hidden;
    opacity: 0.55;
    pointer-events: none;
    mask-image: linear-gradient(to right, transparent, #000 45%), linear-gradient(#000 45%, transparent);
    mask-composite: intersect;
    -webkit-mask-image: linear-gradient(to right, transparent, #000 45%), linear-gradient(#000 45%, transparent);
    -webkit-mask-composite: source-in;
}

.backdrop :deep(.cover) {
    position: absolute;
    inset: 0;
    height: 100%;
    border-radius: 0;
    background-color: transparent;
    aspect-ratio: auto !important;
}

.fade-enter-active,
.fade-leave-active {
    transition: opacity 400ms var(--ease);
}

.fade-enter-from,
.fade-leave-to {
    opacity: 0;
}

.about {
    position: relative;
    display: grid;
    align-content: end;
    gap: var(--gap-2);
    height: 13.5rem;
    max-width: 44rem;
    padding: var(--gap-5) var(--page-pad) var(--gap-4);
}

.name {
    font-size: var(--text-xxl);
    font-weight: 750;
    letter-spacing: -0.02em;
    line-height: 1.15;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.line {
    display: flex;
    flex-wrap: wrap;
    gap: 0 var(--gap-3);
    list-style: none;
    margin: 0;
    padding: 0;
    max-height: 1.5em;
    overflow: hidden;
    color: var(--text-dim);
    font-size: var(--text-m);
    font-weight: 550;
}

.summary {
    color: var(--text-dim);
    font-size: var(--text-s);
    line-height: 1.5;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 3;
    line-clamp: 3;
    overflow: hidden;
}
</style>
