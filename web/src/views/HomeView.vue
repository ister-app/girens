<script setup lang="ts">
// The start page of a server: what the user is in the middle of, of each
// library what came last, and the playlists.
import { computed, shallowRef, watch } from "vue";
import { bridge } from "@/core/bridge";
import type { Item } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import ItemShelf from "@/components/ItemShelf.vue";
import PageState from "@/components/PageState.vue";

/** How many of the newest items of a library the start page shows. */
const NEWEST = 12;

const session = useSession();
const version = () => session.version;
const deck = useLoaded(() => bridge().onDeck(), [version]);
const playlists = useLoaded(() => bridge().playlists().catch(() => []), [version]);
/** The newest of each library, by its id; a library is left out until it answered. */
const newest = shallowRef<Record<string, Item[]>>({});
const asking = shallowRef(0);

watch(
    () => [session.sections, session.version] as const,
    ([sections]) => {
        asking.value = sections.length;
        for (const section of sections) {
            bridge()
                .sectionNewest(section.id, section.kind, NEWEST)
                .catch(() => [])
                .then((items) => {
                    newest.value = { ...newest.value, [section.id]: items };
                    asking.value--;
                });
        }
    },
    { immediate: true },
);

const nothing = computed(
    () =>
        !deck.value.value?.length &&
        !playlists.value.value?.length &&
        !session.sections.some((section) => newest.value[section.id]?.length),
);
const waiting = computed(() => deck.loading.value || asking.value > 0);

function reload(): void {
    session.changed();
}
</script>

<template>
    <div class="home">
        <h1 class="visually-hidden">{{ t("Home") }}</h1>
        <PageState
            v-if="nothing"
            :loading="waiting"
            :error="deck.error.value"
            :empty="t('There is nothing here yet')"
            @retry="reload"
        />
        <ItemShelf :title="t('Continue watching')" :items="deck.value.value ?? []" wide @changed="reload" />
        <ItemShelf
            v-for="section in session.sections"
            :key="section.id"
            :title="section.title"
            :items="newest[section.id] ?? []"
            :to="{ name: 'library', params: { id: section.id } }"
            wide
            @changed="reload"
        />
        <ItemShelf :title="t('Playlists')" :items="playlists.value.value ?? []" :to="{ name: 'playlists' }" />
    </div>
</template>

<style scoped>
.home {
    padding-top: var(--gap-4);
}
</style>
