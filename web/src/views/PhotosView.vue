<script setup lang="ts">
// The photos of an Ister server: by the day they were taken, or by album.
import { computed, reactive, ref, shallowRef, watch } from "vue";
import { useRoute, useRouter } from "vue-router";
import { ArrowLeft, LogOut, Users } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Photo, PhotoAlbum, PhotoFilter, PhotoMonth, PhotoScope } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { n, t } from "@/i18n";
import { useSession } from "@/stores/session";
import AlbumMembersDialog from "@/components/AlbumMembersDialog.vue";
import PageState from "@/components/PageState.vue";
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
const byMonth = reactive(new Map<string, Photo[]>());
const loading = ref(true);
const error = ref<string>();
let asked = 0;

async function load(): Promise<void> {
    const mine = ++asked;
    byMonth.clear();
    months.value = [];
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
        // The newest are asked for at once, the rest as they come into view.
        for (const month of found.slice(0, 2)) void loadMonth(month.month, mine);
    } catch (failure) {
        if (mine === asked) error.value = String(failure instanceof Error ? failure.message : failure);
    } finally {
        if (mine === asked) loading.value = false;
    }
}

async function loadMonth(month: string, mine = asked): Promise<void> {
    if (byMonth.has(month)) return;
    byMonth.set(month, []);
    const photos = await bridge()
        .photosOfMonth(filter.value, month)
        .catch(() => []);
    if (mine === asked) byMonth.set(month, photos);
}

watch([filter, () => session.version], load, { immediate: true });

const vSeen = {
    mounted(element: HTMLElement, binding: { value: string }) {
        const observer = new IntersectionObserver(
            (entries) => {
                if (entries.some((entry) => entry.isIntersecting)) {
                    observer.disconnect();
                    void loadMonth(binding.value);
                }
            },
            { rootMargin: "600px" },
        );
        observer.observe(element);
    },
};

const all = computed(() => months.value.flatMap((month) => byMonth.get(month.month) ?? []));
const viewing = ref<number>();

function view(photo: Photo): void {
    viewing.value = all.value.findIndex((one) => one.id === photo.id);
}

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
            <section v-for="month in months" :key="month.month" v-seen="month.month" class="month">
                <h2>{{ monthName(month.month) }} <small>{{ month.count }}</small></h2>
                <div class="grid" :style="{ minHeight: byMonth.get(month.month)?.length ? undefined : '120px' }">
                    <PhotoThumb v-for="photo in byMonth.get(month.month) ?? []" :key="photo.id" :photo="photo" @click="view(photo)" />
                </div>
            </section>
            <PageState
                v-if="loading || error || !months.length"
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
