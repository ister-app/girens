<script setup lang="ts">
// The line under the name of an item, in which what it belongs to (the
// artist of an album, the series of an episode) leads there.
import { computed } from "vue";
import type { Item } from "@/core/bridge";
import { subtitleOf } from "@/core/format";
import { tv } from "@/core/tv";

const props = defineProps<{
    item: Item;
    /** Under a tile or in a line that is one thing to a remote: it does not stop at these links. */
    passed?: boolean;
}>();
defineEmits<{ go: [] }>();

interface Part {
    text: string;
    /** The item this part of the line leads to. */
    id?: string;
    /** What stands between it and the part before it, when that is not a dot. */
    before?: string;
}

const parts = computed<Part[]>(() => {
    const item = props.item;
    let found: (Part | undefined)[];
    switch (item.kind) {
        case "episode":
            found = [
                item.grandparentTitle ? { text: item.grandparentTitle, id: item.grandparentId } : undefined,
                item.seasonEpisode ? { text: item.seasonEpisode.toUpperCase(), id: item.parentId } : undefined,
            ];
            break;
        case "season":
            found = [item.parentTitle ? { text: item.parentTitle, id: item.parentId } : undefined];
            break;
        case "album":
            found = [
                item.parentTitle ? { text: item.parentTitle, id: item.parentId } : undefined,
                item.year ? { text: String(item.year) } : undefined,
            ];
            break;
        case "track":
            found = [
                item.grandparentTitle ? { text: item.grandparentTitle, id: item.grandparentId } : undefined,
                ...item.guests.map((guest, index) => ({ text: guest.title, id: guest.id, before: index ? ", " : " feat. " })),
                item.parentTitle ? { text: item.parentTitle, id: item.parentId } : undefined,
            ];
            break;
        default:
            found = [{ text: subtitleOf(item) }];
    }
    return found.filter((part): part is Part => !!part?.text);
});
</script>

<template>
    <span v-if="parts.length" class="line">
        <template v-for="(part, index) in parts" :key="index">
            <span v-if="index" class="dot">{{ part.before ?? " · " }}</span>
            <RouterLink v-if="part.id" class="to" :tabindex="tv && passed ? -1 : undefined" :to="{ name: 'item', params: { id: part.id } }" @click.stop="$emit('go')">
                {{ part.text }}
            </RouterLink>
            <template v-else>{{ part.text }}</template>
        </template>
    </span>
</template>

<style scoped>
.to:hover {
    color: var(--text);
    text-decoration: underline;
}
</style>
