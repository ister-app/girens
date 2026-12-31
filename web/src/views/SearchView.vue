<script setup lang="ts">
import { computed, onBeforeUnmount, ref, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { Search } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Item, Kind } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import ItemShelf from "@/components/ItemShelf.vue";
import PageState from "@/components/PageState.vue";

const route = useRoute();
const router = useRouter();
const query = computed(() => (typeof route.query.q === "string" ? route.query.q.trim() : ""));

// On a television there is no bar above the pages to type in: what is
// looked for is typed here.
const typed = ref(query.value);
let typing: ReturnType<typeof setTimeout> | undefined;
watch(typed, (text) => {
    clearTimeout(typing);
    typing = setTimeout(() => {
        const q = text.trim();
        if (q !== query.value) void router.replace({ name: "search", query: q ? { q } : {} });
    }, 350);
});
onBeforeUnmount(() => clearTimeout(typing));
const found = useLoaded(
    async () => (query.value ? bridge().searchAll(query.value, undefined, 60) : []),
    [query],
);

const names: [Kind, () => string][] = [
    ["movie", () => t("Movies")],
    ["show", () => t("Shows")],
    ["episode", () => t("Episodes")],
    ["artist", () => t("Artists")],
    ["album", () => t("Albums")],
    ["track", () => t("Tracks")],
    ["playlist", () => t("Playlists")],
    ["clip", () => t("Videos")],
    ["season", () => t("Seasons")],
    ["other", () => t("More")],
];

const groups = computed(() => {
    const by = new Map<Kind, Item[]>();
    for (const item of found.value.value ?? []) {
        const list = by.get(item.kind) ?? [];
        list.push(item);
        by.set(item.kind, list);
    }
    return names.flatMap(([kind, title]) =>
        by.has(kind) ? [{ kind, title: title(), items: by.get(kind)! }] : [],
    );
});
</script>

<template>
    <div class="search-page">
        <label v-if="tv" class="ask">
            <Search :size="22" />
            <input v-model="typed" type="search" data-tv-start :placeholder="t('Search')" :aria-label="t('Search')" />
        </label>
        <h1 class="heading" :class="{ 'visually-hidden': tv }">{{ t("Search") }}<template v-if="query">: {{ query }}</template></h1>
        <template v-if="!groups.length && query && found.loading.value">
            <ItemShelf :title="t('Movies')" :items="[]" waiting="poster" />
            <ItemShelf :title="t('Shows')" :items="[]" waiting="poster" />
        </template>
        <PageState
            v-else-if="!groups.length && (query || !tv)"
            :error="found.error.value"
            :empty="t('Nothing found')"
            @retry="found.reload"
        />
        <ItemShelf
            v-for="group in groups"
            :key="group.kind"
            :title="group.title"
            :items="group.items"
            :wide="group.kind === 'episode'"
        />
    </div>
</template>

<style scoped>
.heading {
    font-size: var(--text-xl);
    padding: var(--gap-4) var(--page-pad) var(--gap-5);
}

.ask {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    max-width: 44rem;
    min-height: 3.5rem;
    margin: var(--gap-6) var(--page-pad) var(--gap-5);
    padding-inline: var(--gap-4);
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    background: var(--surface);
    color: var(--text-dim);
}

.ask:focus-within {
    color: var(--text);
    box-shadow: 0 0 0 0.1875rem var(--ring);
}

.ask input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: none;
    font-size: var(--text-l);
}

.ask input:focus {
    outline: none;
}
</style>
