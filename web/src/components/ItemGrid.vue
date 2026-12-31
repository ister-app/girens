<script setup lang="ts">
// Tiles in as many columns as fit. A place that has no item yet shows the
// shape of what comes.
import { computed, ref, watch } from "vue";
import type { Item } from "@/core/bridge";
import { shapeOf } from "@/core/format";
import BoneTile from "./BoneTile.vue";
import ItemTile from "./ItemTile.vue";
import PlacedList from "./PlacedList.vue";

const props = defineProps<{
    /** `undefined` while it is not known how many there are. */
    items: (Item | undefined)[] | undefined;
    wide?: boolean;
    /** What the tiles look like, for as long as there is none to tell. */
    like?: "poster" | "square" | "wide";
    round?: boolean;
}>();
const emit = defineEmits<{ changed: []; wanted: [first: number, last: number] }>();

const known = computed(() => props.items?.find((one) => one));
const shape = computed(() => {
    if (props.wide) return "wide";
    return known.value ? shapeOf(known.value) : (props.like ?? "poster");
});
const circle = computed(() => (known.value ? known.value.kind === "artist" : props.round));
const list = ref<InstanceType<typeof PlacedList>>();
// The first tiles tell how high a row is.
watch([shape, () => !!known.value], () => list.value?.reshape());
</script>

<template>
    <PlacedList
        ref="list"
        class="grid"
        :class="{ wide }"
        :count="items ? items.length : 24"
        :aria-busy="items ? undefined : 'true'"
        @wanted="(first, last) => emit('wanted', first, last)"
    >
        <template #default="{ place }">
            <ItemTile v-if="items?.[place]" :key="items[place]!.id" :item="items[place]!" :wide="wide" @changed="emit('changed')" />
            <BoneTile v-else :shape="shape" :round="circle" />
        </template>
    </PlacedList>
</template>

<style scoped>
.grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile-width), 1fr));
    gap: var(--gap-5) var(--gap-4);
    padding-inline: var(--page-pad);
    align-items: start;
}

.grid.wide {
    grid-template-columns: repeat(auto-fill, minmax(calc(var(--tile-width) * 1.6), 1fr));
}

/* Room for the tile the remote is on to grow. */
:root[data-tv] .grid {
    gap: var(--gap-6) var(--gap-5);
    padding-block: 0.75rem;
}
</style>
