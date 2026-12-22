<script setup lang="ts">
// Tiles in as many columns as fit.
import type { Item } from "@/core/bridge";
import ItemTile from "./ItemTile.vue";

defineProps<{ items: Item[]; wide?: boolean }>();
const emit = defineEmits<{ changed: [] }>();
</script>

<template>
    <div class="grid" :class="{ wide }">
        <ItemTile
            v-for="item in items"
            :key="item.id"
            :item="item"
            :wide="wide"
            @changed="emit('changed')"
        />
    </div>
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
</style>
