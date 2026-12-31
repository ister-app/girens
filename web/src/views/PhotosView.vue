<script setup lang="ts">
// The photos of an Ister server: by the day they were taken, or by album.
import { computed, ref, shallowReactive, shallowRef, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { ArrowLeft, LogOut, Users } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Photo, PhotoAlbum, PhotoFilter, PhotoMonth, PhotoScope } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { tv } from "@/core/tv";
import { n, t } from "@/i18n";
import { useSession } from "@/stores/session";
import AlbumMembersDialog from "@/components/AlbumMembersDialog.vue";
import PageState from "@/components/PageState.vue";
import PlacedList from "@/components/PlacedList.vue";
import PhotoThumb from "@/components/PhotoThumb.vue";
import PhotoViewer from "@/components/PhotoViewer.vue";

const session = useSession();
const route = useRoute();
const router = useRouter();

type Tab = PhotoScope | "albums" | "favorites";
const tab = computed<Tab>(() => (typeof route.query.show === "string" ? (route.query.show as Tab) : "mine"));
const albumId = computed(() => (typeof route.query.album === "string" ? route.query.album : undefined));
const tabs: [Tab, () => string][] = [
    ["mine", () => t("Timeline")],
    ["favorites", () => t("Favourites")],
    ["albums", () => t("Albums")],
    ["shared", () => t("Shared")],
    ["trash", () => t("Bin")],
];

const filter = computed<PhotoFilter>(() => ({
    scope: albumId.value ? "album" : tab.value === "favorites" || tab.value === "albums" ? "mine" : (tab.value as PhotoScope),
    albumId: albumId.value,
    directoryId: undefined,
    folder: undefined,
    favorite: tab.value === "favorites",
    placeId: undefined,
}));

const albums = useLoaded(
    async (): Promise<PhotoAlbum[]> => (tab.value === "albums" || albumId.value ? bridge().photoAlbums() : []),
    [tab, albumId, () => session.version],
);
const album = computed(() => albums.value.value?.find((one) => one.id === albumId.value));
const months = shallowRef<PhotoMonth[]>([]);
const byMonth = shallowReactive(new Map<string, Photo[]>());
/** The months that were asked for. */
let fetched = new Set<string>();
let shownFilter = "";
const loading = ref(true);
const error = ref<string>();
let asked = 0;

async function load(): Promise<void> {
    const mine = ++asked;
    const now = JSON.stringify(filter.value) + tab.value;
    // The same photos in a new state: what shows stays until that is there.
    const again = now === shownFilter ? [...byMonth.keys()] : [];
    shownFilter = now;
    fetched = new Set();
    if (!again.length) {
        byMonth.clear();
        months.value = [];
    }
    if (tab.value === "albums" && !albumId.value) {
        loading.value = false;
        return;
    }
    loading.value = true;
    try {
        const found = await bridge().photoMonths(filter.value);
        if (mine !== asked) return;
        months.value = found;
        error.value = undefined;
        for (const month of again) {
            if (found.some((one) => one.month === month)) void loadMonth(month);
            else byMonth.delete(month);
        }
    } catch (failure) {
        if (mine === asked) error.value = String(failure instanceof Error ? failure.message : failure);
    } finally {
        if (mine === asked) loading.value = false;
    }
}

async function loadMonth(month: string): Promise<void> {
    if (fetched.has(month)) return;
    const mine = asked;
    fetched.add(month);
    try {
        const photos = await bridge().photosOfMonth(filter.value, month);
        if (mine === asked) byMonth.set(month, photos);
    } catch (failure) {
        console.warn(failure);
        // Asked again once it comes in view again.
        if (mine === asked) fetched.delete(month);
    }
}

watch([filter, () => session.version], load, { immediate: true });

/** The photo that is seen large, and the month it is of. */
const viewed = ref<{ id: string; month: string }>();
/** The months around that one that are there without a gap: what can be stepped through. */
const around = computed(() => {
    const at = months.value.findIndex((one) => one.month === viewed.value?.month);
    if (at < 0) return [];
    let from = at;
    let to = at;
    while (from > 0 && byMonth.has(months.value[from - 1].month)) from--;
    while (to < months.value.length - 1 && byMonth.has(months.value[to + 1].month)) to++;
    return months.value.slice(from, to + 1).flatMap(({ month }) => (byMonth.get(month) ?? []).map((photo) => ({ month, photo })));
});
const all = computed(() => around.value.map((one) => one.photo));
const viewing = computed({
    get: () => {
        const at = around.value.findIndex((one) => one.photo.id === viewed.value?.id);
        return at < 0 ? undefined : at;
    },
    set: (to) => {
        const one = to === undefined ? undefined : around.value[to];
        viewed.value = one && { id: one.photo.id, month: one.month };
    },
});
// The months on either side are there before one steps into them.
watch(viewed, (now) => {
    const at = months.value.findIndex((one) => one.month === now?.month);
    if (at < 0) return;
    for (const month of [months.value[at - 1], months.value[at + 1]]) if (month) void loadMonth(month.month);
});

function monthName(month: string): string {
    const [year, number] = month.split("-").map(Number);
    return new Date(year, number - 1, 1).toLocaleDateString([], { month: "long", year: "numeric" });
}

function show(to: Tab): void {
    void router.replace({ name: "photos", query: to === "mine" ? {} : { show: to } });
}

const showMembers = ref(false);

/** Takes the user out of an album somebody else let them into. */
async function leave(): Promise<void> {
    const here = album.value;
    if (!here || !confirm(t("Leave the album {name}? Its photos are no longer shown to you.", { name: here.name }))) return;
    if (await session.guarded(() => bridge().leavePhotoAlbum(here.id))) {
        session.changed();
        show("albums");
    }
}

async function newAlbum(): Promise<void> {
    const name = prompt(t("Name of the new album"));
    if (name?.trim() && (await session.guarded(() => bridge().createPhotoAlbum(name.trim())))) session.changed();
}
</script>

<template>
    <div class="photos">
        <header class="head">
            <template v-if="albumId">
                <button class="icon-button" :aria-label="t('Back')" @click="show('albums')"><ArrowLeft :size="20" /></button>
                <h1>{{ album?.name ?? t("Album") }}</h1>
                <button v-if="album && (album.isOwner || album.canManage)" class="button" @click="showMembers = true">
                    <Users :size="18" /> {{ t("Members") }}
                </button>
                <button v-if="album && !album.isOwner" class="button" @click="leave"><LogOut :size="18" /> {{ t("Leave album") }}</button>
            </template>
            <h1 v-else>{{ t("Photos") }}</h1>
        </header>
        <div v-if="!albumId" class="tabs" role="tablist">
            <button v-for="[name, title] in tabs" :key="name" role="tab" class="tab" :aria-selected="tab === name" @click="show(name)">
                {{ title() }}
            </button>
        </div>

        <template v-if="tab === 'albums' && !albumId">
            <div class="albums">
                <RouterLink
                    v-for="one in albums.value.value ?? []"
                    :key="one.id"
                    class="album"
                    :to="{ name: 'photos', query: { show: 'albums', album: one.id } }"
                >
                    <PhotoThumb v-if="one.cover" :photo="one.cover" tabindex="-1" />
                    <span v-else class="blank" />
                    <span class="name">{{ one.name }}</span>
                    <span class="count">{{ n("{count} photo", "{count} photos", one.count) }}</span>
                </RouterLink>
            </div>
            <div class="actions"><button class="button" @click="newAlbum">{{ t("New album") }}</button></div>
        </template>

        <template v-else>
            <section v-for="month in months" :key="month.month" class="month">
                <h2>{{ monthName(month.month) }} <small>{{ month.count }}</small></h2>
                <PlacedList class="grid" :whole="0" :count="byMonth.get(month.month)?.length ?? month.count" @wanted="loadMonth(month.month)">
                    <template #default="{ place }">
                        <PhotoThumb
                            v-for="photo in [byMonth.get(month.month)?.[place]].filter((one) => !!one)"
                            :key="photo.id"
                            :photo="photo"
                            @click="viewed = { id: photo.id, month: month.month }"
                        />
                        <span v-if="!byMonth.get(month.month)" class="bone empty-photo" :tabindex="tv ? 0 : undefined" />
                    </template>
                </PlacedList>
            </section>
            <PageState
                v-if="!months.length"
                :loading="loading"
                :error="error"
                :empty="t('There are no photos here')"
                @retry="load"
            />
        </template>

        <AlbumMembersDialog v-if="showMembers && album" :album="album" @close="showMembers = false" />
        <PhotoViewer
            v-if="viewing !== undefined"
            v-model:index="viewing"
            :photos="all"
            @close="viewing = undefined"
            @changed="session.changed()"
        />
    </div>
</template>

<style scoped>
.head h1 {
    margin-inline-end: auto;
}

.head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap-2);
    padding: var(--gap-4) var(--page-pad) var(--gap-4);
}

.tabs {
    display: flex;
    gap: var(--gap-2);
    padding: 0 var(--page-pad) var(--gap-5);
    overflow-x: auto;
}

.tab {
    min-height: 34px;
    padding-inline: var(--gap-4);
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    color: var(--text-dim);
    font-weight: 600;
    font-size: var(--text-s);
    white-space: nowrap;
}

.tab[aria-selected="true"] {
    background: var(--text);
    border-color: var(--text);
    color: var(--bg);
}

.month {
    padding: 0 var(--page-pad) var(--gap-5);
}

.month h2 {
    margin-bottom: var(--gap-3);
    text-transform: capitalize;
}

.month small {
    font-weight: 400;
    font-size: var(--text-s);
    color: var(--text-faint);
    margin-inline-start: var(--gap-2);
}

.grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(132px, 1fr));
    gap: 4px;
}

.empty-photo::before {
    content: "";
    display: block;
    padding-top: 100%;
}

.albums {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(180px, 1fr));
    gap: var(--gap-5) var(--gap-4);
    padding-inline: var(--page-pad);
}

.album {
    display: grid;
    gap: 2px;
}

.album :deep(.thumb),
.blank {
    aspect-ratio: 1;
    border-radius: var(--radius);
    background-color: var(--surface-2);
    pointer-events: none;
    margin-bottom: var(--gap-2);
}

.name {
    font-weight: 600;
}

.count {
    font-size: var(--text-xs);
    color: var(--text-dim);
}

.actions {
    padding: var(--gap-5) var(--page-pad);
}
</style>
