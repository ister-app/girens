<script setup lang="ts">
// Chooses the season whose episodes show. A few seasons stand side by side;
// when they do not fit, they make way for a list to pick from and two
// arrows to the season before and after, so that nothing has to be
// scrolled sideways.
import { computed, nextTick, onBeforeUnmount, onMounted, ref, watch } from "vue";
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuTrigger,
} from "reka-ui";
import { Check, ChevronDown, ChevronLeft, ChevronRight } from "@lucide/vue";
import type { Item } from "@/core/bridge";
import { n, t } from "@/i18n";

const props = defineProps<{ seasons: Item[]; chosen?: string }>();
const emit = defineEmits<{ choose: [id: string] }>();

const root = ref<HTMLElement>();
const measure = ref<HTMLElement>();
const fits = ref(true);
let observer: ResizeObserver | undefined;

const index = computed(() => props.seasons.findIndex((one) => one.id === props.chosen));
const current = computed(() => props.seasons[index.value]);

function seen(season: Item): boolean {
    return !!season.leafCount && season.viewedLeafCount === season.leafCount;
}

function check(): void {
    // The row that is measured is always there, out of sight, so that the
    // answer does not depend on which of the two is showing.
    if (root.value && measure.value) fits.value = measure.value.scrollWidth <= root.value.clientWidth;
}

function step(by: number): void {
    const to = props.seasons[index.value + by];
    if (to) emit("choose", to.id);
}

onMounted(() => {
    observer = new ResizeObserver(check);
    if (root.value) observer.observe(root.value);
    check();
});
onBeforeUnmount(() => observer?.disconnect());
watch(
    () => props.seasons,
    () => void nextTick(check),
);
</script>

<template>
    <div ref="root" class="picker">
        <div class="hidden" aria-hidden="true">
            <div ref="measure" class="row measure">
                <span v-for="one in seasons" :key="one.id" class="season">
                    {{ one.title }}<Check v-if="seen(one)" :size="14" />
                </span>
            </div>
        </div>

        <div v-if="fits" class="row" role="tablist" :aria-label="t('Seasons')">
            <button
                v-for="one in seasons"
                :key="one.id"
                class="season"
                role="tab"
                :aria-selected="one.id === chosen"
                @click="emit('choose', one.id)"
            >
                {{ one.title }}
                <Check v-if="seen(one)" :size="14" :stroke-width="3" />
            </button>
        </div>

        <div v-else class="row">
            <button class="icon-button" :aria-label="t('Previous')" :disabled="index <= 0" @click="step(-1)">
                <ChevronLeft :size="20" />
            </button>
            <DropdownMenuRoot>
                <DropdownMenuTrigger class="season chosen" :aria-label="t('Seasons')">
                    {{ current?.title }}
                    <span class="of">{{ index + 1 }} / {{ seasons.length }}</span>
                    <ChevronDown :size="16" />
                </DropdownMenuTrigger>
                <DropdownMenuPortal>
                    <DropdownMenuContent class="menu" align="start" :side-offset="6">
                        <DropdownMenuItem
                            v-for="one in seasons"
                            :key="one.id"
                            class="menu-item"
                            :data-state="one.id === chosen ? 'checked' : undefined"
                            @select="emit('choose', one.id)"
                        >
                            <span class="name">{{ one.title }}</span>
                            <span v-if="one.leafCount" class="count">
                                {{ seen(one) ? "✓" : n("{count} episode", "{count} episodes", one.leafCount) }}
                            </span>
                        </DropdownMenuItem>
                    </DropdownMenuContent>
                </DropdownMenuPortal>
            </DropdownMenuRoot>
            <button
                class="icon-button"
                :aria-label="t('Next')"
                :disabled="index >= seasons.length - 1"
                @click="step(1)"
            >
                <ChevronRight :size="20" />
            </button>
        </div>
    </div>
</template>

<style scoped>
.picker {
    position: relative;
    flex: 1;
    min-width: 0;
}

.row {
    display: flex;
    align-items: center;
    gap: var(--gap-2);
}

/* Holds the row that is measured, without making the page any wider. */
.hidden {
    position: absolute;
    inset: 0;
    overflow: hidden;
    visibility: hidden;
    pointer-events: none;
}

.measure {
    width: max-content;
}

.season {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    padding-inline: var(--gap-4);
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    color: var(--text-dim);
    font-weight: 600;
    font-size: var(--text-s);
    white-space: nowrap;
}

button.season:hover {
    color: var(--text);
}

.season[aria-selected="true"],
.season.chosen {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
}

:root[data-tv] .season {
    min-height: 2.5rem;
    padding-inline: 1.25rem;
}

:root[data-tv] .season:focus {
    border-radius: var(--radius-pill);
    border-color: var(--ring);
}

.of {
    font-weight: 400;
    opacity: 0.75;
    font-variant-numeric: tabular-nums;
}

.name {
    flex: 1;
}

.count {
    font-size: var(--text-xs);
    color: var(--text-dim);
    padding-inline-start: var(--gap-4);
}
</style>
