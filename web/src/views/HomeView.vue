<script setup lang="ts">
// The start page of a server: what the user is in the middle of, of each
// library what came last, and the playlists.
import { computed, shallowRef, watch } from "vue";
import { bridge } from "@/core/bridge";
import type { Item, Section } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import ItemShelf from "@/components/ItemShelf.vue";
import PageState from "@/components/PageState.vue";
import TvAbout from "@/components/TvAbout.vue";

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

// Which rows had something the last time, by server: those keep their place
// while they load. One that never had anything is not held a place for, so
// that it does not show and go again. The first time every row is held one.
const KNOWN = "girens.home.";
const rowsKey = computed(() => KNOWN + (session.serverKey ?? ""));
const known = computed<string[] | undefined>(() => {
    try {
        return JSON.parse(localStorage.getItem(rowsKey.value) ?? "null") ?? undefined;
    } catch {
        return undefined;
    }
});

function place(row: string, shape: Shape, answered: boolean): Shape | undefined {
    if (answered) return undefined;
    return !known.value || known.value.includes(row) ? shape : undefined;
}

// On a television a row shows what it has once every row above it does:
// the remote starts on the first thing there is, and that is to be what
// the user is in the middle of, not a library that answered sooner.
const deckAnswered = computed(() => deck.value.value !== undefined || !deck.loading.value);

/** Whether the row at `index` among the libraries may show what it has. */
function turn(index: number): boolean {
    if (!tv.value) return true;
    return deckAnswered.value && session.sections.slice(0, index).every((section) => newest.value[section.id] !== undefined);
}

type Shape = "poster" | "square" | "wide";

function shapeOfSection(section: Section): Shape {
    if (section.id.startsWith("book-")) return "poster";
    if (["artist", "album", "track", "photo"].includes(section.kind)) return "square";
    return "wide";
}

// Once everything answered: what to hold a place for next time.
watch(
    () => !deck.loading.value && !playlists.loading.value && asking.value === 0,
    (done) => {
        if (!done || !session.serverKey) return;
        const rows = session.sections.filter((section) => newest.value[section.id]?.length).map((section) => section.id);
        if (deck.value.value?.length) rows.push("deck");
        if (playlists.value.value?.length) rows.push("playlists");
        localStorage.setItem(rowsKey.value, JSON.stringify(rows));
    },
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
    <div class="home" :class="{ tv }">
        <h1 class="visually-hidden">{{ t("Home") }}</h1>
        <!-- On a television the pictures stand alone, and what the remote is on is told above them. -->
        <TvAbout v-if="tv" />
        <div class="rows" :data-tv-pivot="tv ? 'start' : undefined">
        <PageState
            v-if="nothing && !(waiting && (!known || known.length))"
            :loading="waiting"
            :error="deck.error.value"
            :empty="t('There is nothing here yet')"
            @retry="reload"
        />
        <ItemShelf
            :title="t('Continue watching')"
            :items="deck.value.value ?? []"
            :waiting="place('deck', 'wide', deck.value.value !== undefined || !deck.loading.value)"
            wide
            :bare="tv"
            @changed="reload"
        />
        <ItemShelf
            v-for="(section, index) in session.sections"
            :key="section.id"
            :title="section.title"
            :items="turn(index) ? (newest[section.id] ?? []) : []"
            :to="{ name: 'library', params: { id: section.id } }"
            :waiting="place(section.id, shapeOfSection(section), turn(index) && newest[section.id] !== undefined)"
            wide
            :bare="tv"
            @changed="reload"
        />
        <ItemShelf
            :title="t('Playlists')"
            :items="turn(session.sections.length) ? (playlists.value.value ?? []) : []"
            :to="{ name: 'playlists' }"
            :waiting="place('playlists', 'square', turn(session.sections.length) && (playlists.value.value !== undefined || !playlists.loading.value))"
            :bare="tv"
        />
        </div>
    </div>
</template>

<style scoped>
.home {
    padding-top: var(--gap-4);
}

/* On a television the rows move under what is told about the tile the
   remote is on: the row it is in is always the first of them. */
.home.tv {
    position: relative;
    height: 100%;
    padding-top: 0;
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
}

.home.tv .rows {
    position: relative;
    overflow-y: auto;
    scrollbar-width: none;
    /* Room for the last row to come to the top as well. */
    padding-bottom: 14rem;
}

.home.tv .rows::-webkit-scrollbar {
    display: none;
}
</style>
