<script setup lang="ts">
import { computed } from "vue";
import { useRoute } from "vue-router";
import { bridge } from "@/core/bridge";
import type { Item, Kind } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import ItemShelf from "@/components/ItemShelf.vue";
import PageState from "@/components/PageState.vue";

const route = useRoute();
const query = computed(() => (typeof route.query.q === "string" ? route.query.q.trim() : ""));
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
        <h1 class="heading">{{ t("Search") }}<template v-if="query">: {{ query }}</template></h1>
        <PageState
            v-if="!groups.length"
            :loading="found.loading.value"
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
</style>
