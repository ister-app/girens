<script setup lang="ts">
// A row of tiles under a heading, that scrolls sideways.
import { ref } from "vue";
import { ChevronLeft, ChevronRight } from "@lucide/vue";
import type { RouteLocationRaw } from "vue-router";
import type { Item } from "@/core/bridge";
import { t } from "@/i18n";
import { tv } from "@/core/tv";
import ItemTile from "./ItemTile.vue";

defineProps<{
    title: string;
    items: Item[];
    wide?: boolean;
    /** Where the heading leads, when there is more of this. */
    to?: RouteLocationRaw;
    /**
     * The shape of the tiles to hold the place of the row with while its
     * items are not there yet, so that what is below it does not jump.
     */
    waiting?: "poster" | "square" | "wide";
    /** Pictures alone, see `ItemTile`. */
    bare?: boolean;
}>();
const emit = defineEmits<{ changed: [] }>();
const row = ref<HTMLElement>();

function scroll(direction: number): void {
    const element = row.value;
    if (element) element.scrollBy({ left: direction * element.clientWidth * 0.85, behavior: "smooth" });
}
</script>

<template>
    <section v-if="items.length || waiting" class="shelf" data-tv-row :aria-busy="!items.length || undefined">
        <header>
            <h2>
                <!-- With a remote the libraries are gone to from the menu: one thing less to pass in every row. -->
                <RouterLink v-if="to" class="on" :to="to" :tabindex="tv ? -1 : undefined">{{ title }} <ChevronRight v-if="!tv" :size="18" /></RouterLink>
                <template v-else>{{ title }}</template>
            </h2>
            <slot name="more" />
            <div class="arrows">
                <button class="icon-button" :aria-label="t('Previous')" @click="scroll(-1)">
                    <ChevronLeft :size="20" />
                </button>
                <button class="icon-button" :aria-label="t('Next')" @click="scroll(1)">
                    <ChevronRight :size="20" />
                </button>
            </div>
        </header>
        <div v-if="!items.length" class="row" aria-hidden="true">
            <div v-for="place in 8" :key="place" class="place" :class="waiting">
                <div class="picture" />
                <div class="line" />
                <div class="line short" />
            </div>
        </div>
        <div v-else ref="row" class="row">
            <ItemTile
                v-for="item in items"
                :key="item.id"
                :item="item"
                :wide="wide"
                :bare="bare"
                @changed="emit('changed')"
            />
        </div>
    </section>
</template>

<style scoped>
.shelf {
    margin-bottom: var(--gap-6);
}

header {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    margin-bottom: var(--gap-3);
    padding-inline: var(--page-pad);
}

.on {
    display: inline-flex;
    align-items: center;
    gap: 2px;
}

.on:hover {
    color: var(--accent);
}

.arrows {
    margin-inline-start: auto;
    display: flex;
}

@media (hover: none) {
    .arrows {
        display: none;
    }
}

.row {
    display: flex;
    gap: var(--gap-4);
    overflow-x: auto;
    padding: 4px var(--page-pad) var(--gap-2);
    scroll-padding-inline: var(--page-pad);
    scroll-snap-type: x proximity;
    scrollbar-width: none;
    align-items: flex-start;
}

.row::-webkit-scrollbar {
    display: none;
}

/* Every picture is as high as the next, and as wide as what it shows asks. */
.row {
    --shelf-height: 190px;
}

.row > * {
    flex: none;
    width: calc(var(--shelf-height) * 2 / 3);
    scroll-snap-align: start;
}

.row > :deep(.wide) {
    width: calc(var(--shelf-height) * 16 / 9);
}

.row > :deep(.square) {
    width: var(--shelf-height);
}

/* A place kept for a tile: as large as one, with its two lines of text. */
.place .picture {
    height: var(--shelf-height);
    border-radius: var(--radius);
    background: var(--surface-2);
}

.place .line {
    height: calc(var(--text-s) * 1.3 - 6px);
    margin: calc(var(--gap-2) + 3px) 2px 3px;
    width: 70%;
    border-radius: 4px;
    background: var(--surface-2);
}

.place .line.short {
    height: calc(var(--text-xs) * 1.5 - 6px);
    margin-top: 6px;
    width: 40%;
}

@media (max-width: 700px) {
    .row {
        --shelf-height: 150px;
    }
}

/* With a remote the row moves under it, so there are no arrows to move it
   with, and the tile the remote is on has room to grow. */
:root[data-tv] .arrows {
    display: none;
}

:root[data-tv] .row {
    --shelf-height: 11.5rem;
    gap: var(--gap-5);
    padding-block: 0.875rem;
    overflow-y: hidden;
    scroll-snap-type: none;
}

:root[data-tv] header {
    margin-bottom: 0;
}

:root[data-tv] .shelf {
    margin-bottom: var(--gap-4);
}
</style>
