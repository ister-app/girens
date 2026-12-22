<script setup lang="ts">
// A row of tiles under a heading, that scrolls sideways.
import { ref } from "vue";
import { ChevronLeft, ChevronRight } from "@lucide/vue";
import type { RouteLocationRaw } from "vue-router";
import type { Item } from "@/core/bridge";
import { t } from "@/i18n";
import ItemTile from "./ItemTile.vue";

defineProps<{
    title: string;
    items: Item[];
    wide?: boolean;
    /** Where the heading leads, when there is more of this. */
    to?: RouteLocationRaw;
}>();
const emit = defineEmits<{ changed: [] }>();
const row = ref<HTMLElement>();

function scroll(direction: number): void {
    const element = row.value;
    if (element) element.scrollBy({ left: direction * element.clientWidth * 0.85, behavior: "smooth" });
}
</script>

<template>
    <section v-if="items.length" class="shelf">
        <header>
            <h2>
                <RouterLink v-if="to" class="on" :to="to">{{ title }} <ChevronRight :size="18" /></RouterLink>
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
        <div ref="row" class="row">
            <ItemTile
                v-for="item in items"
                :key="item.id"
                :item="item"
                :wide="wide"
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

@media (max-width: 700px) {
    .row {
        --shelf-height: 150px;
    }
}
</style>
