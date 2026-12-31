<script setup lang="ts">
// One library: everything in it, in an order, by one of its kinds.
import { computed, ref, shallowRef, watch } from "vue";
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuTrigger,
} from "reka-ui";
import { ArrowDown, ArrowUp, ArrowUpDown, Bookmark, Check, Funnel, Pencil, Play, Plus, Shuffle, Sparkles, Trash2, X } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Discover, Item, Kind, SmartPlaylist, Sort } from "@/core/bridge";
import { usePages } from "@/core/pages";
import type { SavedView } from "@/core/pkg/girens_bridge";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import ItemGrid from "@/components/ItemGrid.vue";
import ItemShelf from "@/components/ItemShelf.vue";
import PageState from "@/components/PageState.vue";
import PodcastDialog from "@/components/PodcastDialog.vue";
import SmartPlaylistDialog from "@/components/SmartPlaylistDialog.vue";
import ViewDialog from "@/components/ViewDialog.vue";

const props = defineProps<{ id: string }>();
const session = useSession();
const PAGE = 120;

const section = computed(() => session.sections.find((one) => one.id === props.id));
/** The kind the library is browsed by, when not its own. */
const of = ref<Kind>();
const sorts = ref<Sort[]>([]);
const sort = ref<string>();
const pages = usePages<Item>((offset, size) => bridge().sectionItems(props.id, of.value, offset, size, sort.value), PAGE);
const items = pages.items;
const total = computed(() => items.value?.length ?? 0);
const discover = shallowRef<Discover>();
const onDeck = shallowRef<Item[]>([]);
let opened = 0;

// Who runs the server may have it follow another podcast.
const addsPodcast = ref(false);
const canAddPodcast = computed(() => session.admin && props.id.startsWith("podcast-"));

// All books or all podcasts are not played one after the other, and an
// Ister server plays a whole library only in a random order.
const followed = computed(() => /^(book|audiobook|podcast)-/.test(props.id));
const plays = computed(() => section.value?.kind !== "photo" && !followed.value);

// What in the library fits rules, where the server can tell: the rules
// that are asked for, what fits them, and whether they are being asked.
const canFilter = computed(() => !!session.server?.canSmartPlaylists && /^(movie|show|artist)-/.test(props.id));
const asksRules = ref(false);
const savesRules = ref(false);
const rules = ref<SmartPlaylist>();
const fitting = shallowRef<Item[]>([]);
const fits = ref(false);
let filtered = 0;

async function filterBy(wanted: SmartPlaylist): Promise<void> {
    asksRules.value = false;
    closeView();
    rules.value = wanted;
    fits.value = true;
    fitting.value = [];
    const mine = ++filtered;
    let found: Item[] = [];
    await session.guarded(async () => void (found = await bridge().filteredItems(wanted)));
    // Not when other rules were asked for meanwhile.
    if (mine === filtered) {
        fitting.value = found;
        fits.value = false;
    }
}

function clearRules(): void {
    filtered++;
    fits.value = false;
    rules.value = undefined;
    fitting.value = [];
}

watch(() => props.id, clearRules);

// The views the user keeps of this library: rules under a name, on an
// Ister server. One that is open is shown instead of the library itself.
const canView = computed(() => {
    try {
        return session.isIster && bridge().viewKinds(props.id).length > 0;
    } catch {
        return false;
    }
});
const views = shallowRef<SavedView[]>([]);
const view = shallowRef<SavedView>();
const viewed = shallowRef<Item[]>([]);
const viewing = ref(false);
/** The view that is made (`true`) or changed. */
const editsView = shallowRef<SavedView | true>();
let viewAsked = 0;

async function loadViews(): Promise<void> {
    const mine = props.id;
    views.value = [];
    if (!canView.value) return;
    const found = await bridge()
        .savedViews(mine)
        .catch(() => []);
    if (mine === props.id) views.value = found;
}

async function openView(chosen: SavedView): Promise<void> {
    clearRules();
    view.value = chosen;
    viewed.value = [];
    viewing.value = true;
    const mine = ++viewAsked;
    let found: Item[] = [];
    await session.guarded(async () => void (found = await bridge().viewItems(chosen.id)));
    if (mine === viewAsked) {
        viewed.value = found;
        viewing.value = false;
    }
}

function closeView(): void {
    viewAsked++;
    view.value = undefined;
    viewed.value = [];
    viewing.value = false;
}

function viewSaved(kept: SavedView): void {
    editsView.value = undefined;
    void loadViews();
    void openView(kept);
}

async function deleteView(): Promise<void> {
    const gone = view.value;
    if (!gone || !confirm(t("Delete the view {name}?", { name: gone.name }))) return;
    if (await session.guarded(() => bridge().deleteView(gone.id))) {
        closeView();
        void loadViews();
    }
}

watch(
    () => props.id,
    () => {
        closeView();
        void loadViews();
    },
    { immediate: true },
);

const kindNames: Partial<Record<Kind, () => string>> = {
    movie: () => t("Movies"),
    show: () => t("Shows"),
    season: () => t("Seasons"),
    episode: () => t("Episodes"),
    artist: () => t("Artists"),
    album: () => t("Albums"),
    track: () => t("Tracks"),
    photo: () => t("Photos"),
    clip: () => t("Videos"),
};
const kind = computed<Kind | undefined>(() => of.value ?? section.value?.kind);
const wide = computed(() => kind.value === "episode" || kind.value === "clip");
const descending = computed(() => sort.value?.endsWith(":desc") ?? false);
const sortKey = computed(() => sort.value?.replace(/:desc$/, ""));
const currentSort = computed(() => sorts.value.find((one) => one.key === sortKey.value));
/** Whether what the library suggests is shown instead of what it holds. */
const discovers = ref(false);
/** Whether what it suggests is still being asked for. */
const discovering = ref(true);
const hasDiscover = computed(
    () =>
        onDeck.value.length > 0 ||
        !!discover.value?.recentlyPlayed.length ||
        !!discover.value?.mostPlayed.length ||
        !!discover.value?.highestRated.length,
);
/** What the library can be listed by; of one that has no choice, what it holds. */
const kinds = computed<Kind[]>(() => {
    const here = section.value;
    if (!here) return [];
    return here.kinds.length ? here.kinds : [here.kind];
});
const countText = computed(() => {
    // A library without a choice may hold something else than its kind
    // says (podcasts are artists to the core): only the number then.
    const name =
        section.value?.kinds.length && kind.value ? kindNames[kind.value]?.().toLowerCase() : undefined;
    return name ? `${total.value} ${name}` : String(total.value);
});

function restart(): void {
    void pages.restart();
}

/** What a tile looks like before there is one. */
const like = computed(() => {
    if (/^book-/.test(props.id)) return "poster" as const;
    return kind.value && ["artist", "album", "track", "photo", "playlist"].includes(kind.value) ? ("square" as const) : ("poster" as const);
});

async function open(): Promise<void> {
    const here = section.value;
    if (!here) return;
    // What the library suggests comes first, as long as it suggests anything.
    discovers.value = true;
    discovering.value = true;
    pages.clear();
    discover.value = undefined;
    onDeck.value = [];
    const core = bridge();
    const view = await core.sectionView(here.uuid).catch(() => undefined);
    of.value = view && view !== here.kind && here.kinds.includes(view) ? view : undefined;
    await loadSorts();
    restart();
    const mine = ++opened;
    const [deck, found] = await Promise.all([
        core.sectionOnDeck(here.id).catch(() => []),
        core.sectionDiscover(here.id, here.kind, 20).catch(() => undefined),
    ]);
    if (mine !== opened) return;
    onDeck.value = deck;
    discover.value = found;
    discovering.value = false;
    if (!hasDiscover.value) discovers.value = false;
}

async function loadSorts(): Promise<void> {
    const here = section.value;
    if (!here) return;
    const core = bridge();
    const [known, kept] = await Promise.all([
        core.sectionSorts(here.id, of.value).catch(() => []),
        core.sectionSort(here.uuid, of.value).catch(() => undefined),
    ]);
    sorts.value = known;
    // It is kept with its direction; ascending is how a list is asked for
    // without one.
    sort.value = kept?.replace(/:asc$/, "");
}

async function browseBy(to: Kind): Promise<void> {
    const here = section.value;
    if (!here) return;
    const was = discovers.value;
    discovers.value = false;
    if (to === kind.value) {
        if (was && !total.value) restart();
        return;
    }
    of.value = to === here.kind ? undefined : to;
    void bridge().setSectionView(here.uuid, of.value);
    document.getElementById("page")?.scrollTo({ top: 0 });
    await loadSorts();
    restart();
}

/** Sorts by `chosen`; `flip` turns the order it is in around. */
function sortBy(chosen: Sort, flip: boolean): void {
    const here = section.value;
    if (!here) return;
    const same = sortKey.value === chosen.key;
    if (same && !flip) return;
    const down = same ? !descending.value : chosen.descendingByDefault;
    sort.value = down ? `${chosen.key}:desc` : chosen.key;
    void bridge().setSectionSort(here.uuid, of.value, down ? sort.value : `${chosen.key}:asc`);
    restart();
}

function play(shuffle: boolean): void {
    const here = section.value;
    if (here) void session.guarded(() => bridge().playSection(here.id, of.value, sort.value, shuffle));
}

watch(() => [props.id, section.value?.uuid], open, { immediate: true });
</script>

<template>
    <div v-if="section" class="library">
        <header class="head">
            <h1>{{ section.title }}</h1>
            <div class="actions">
                <button v-if="plays && !session.isIster" class="button primary" @click="play(false)"><Play :size="18" fill="currentColor" /> {{ t("Play") }}</button>
                <button v-if="plays" class="button" @click="play(true)"><Shuffle :size="18" /> {{ t("Shuffle") }}</button>
                <button v-if="canFilter" class="button" @click="asksRules = true"><Funnel :size="18" /> {{ t("Filter") }}</button>
                <DropdownMenuRoot v-if="canView">
                    <DropdownMenuTrigger class="button"><Bookmark :size="18" /> {{ t("Views") }}</DropdownMenuTrigger>
                    <DropdownMenuPortal>
                        <DropdownMenuContent class="menu" align="end" :side-offset="6">
                            <DropdownMenuItem v-for="one in views" :key="one.id" class="menu-item" @select="openView(one)">
                                {{ one.name }}
                                <Check v-if="one.id === view?.id" class="way" :size="16" />
                            </DropdownMenuItem>
                            <DropdownMenuItem class="menu-item" @select="editsView = true"><Plus :size="18" /> {{ t("New view…") }}</DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenuPortal>
                </DropdownMenuRoot>
                <button v-if="canAddPodcast" class="button" @click="addsPodcast = true"><Plus :size="18" /> {{ t("Add a podcast") }}</button>
            </div>
        </header>

        <!-- The choices right above what they change: what is listed, and in
             which order. The last one shows what the library suggests instead. -->
        <div class="browse">
            <div class="kinds" role="tablist" :aria-label="t('Browse by')">
                <button v-if="hasDiscover || discovering" class="kind" role="tab" :aria-selected="discovers" @click="discovers = true">
                    <Sparkles :size="15" /> {{ t("Discover") }}
                </button>
                <button
                    v-for="one in kinds"
                    :key="one"
                    class="kind"
                    role="tab"
                    :aria-selected="!discovers && one === kind"
                    @click="browseBy(one)"
                >
                    {{ section.kinds.length ? (kindNames[one]?.() ?? one) : t("Everything") }}
                </button>
            </div>
            <template v-if="!discovers">
                <span v-if="total" class="count">{{ countText }}</span>
                <div v-if="sorts.length" class="sorting">
                    <DropdownMenuRoot>
                        <DropdownMenuTrigger class="button quiet" :aria-label="t('Sort')">
                            <ArrowUpDown :size="18" />
                            {{ currentSort?.title ?? t("Sort") }}
                        </DropdownMenuTrigger>
                        <DropdownMenuPortal>
                            <DropdownMenuContent class="menu" align="end" :side-offset="6">
                                <DropdownMenuItem
                                    v-for="one in sorts"
                                    :key="one.key"
                                    class="menu-item"
                                    :data-state="one.key === sortKey ? 'checked' : undefined"
                                    @select="sortBy(one, false)"
                                >
                                    {{ one.title }}
                                    <Check v-if="one.key === sortKey" class="way" :size="16" />
                                </DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenuPortal>
                    </DropdownMenuRoot>
                    <button
                        v-if="currentSort"
                        class="icon-button"
                        :aria-label="descending ? t('Descending') : t('Ascending')"
                        :title="descending ? t('Descending') : t('Ascending')"
                        @click="sortBy(currentSort, true)"
                    >
                        <ArrowDown v-if="descending" :size="18" />
                        <ArrowUp v-else :size="18" />
                    </button>
                </div>
            </template>
        </div>

        <!-- A view that is open comes instead of the library itself. -->
        <div v-if="view" class="fitting">
            <div class="fits">
                <strong>{{ view.name }}</strong>
                <span v-if="!viewing" class="count">{{ viewed.length }}</span>
                <button v-if="view.plain" class="button quiet" @click="editsView = view"><Pencil :size="18" /> {{ t("Edit") }}</button>
                <button class="button quiet" @click="deleteView"><Trash2 :size="18" /> {{ t("Delete") }}</button>
                <button class="icon-button" :aria-label="t('Close')" :title="t('Close')" @click="closeView"><X :size="18" /></button>
            </div>
            <ItemGrid :items="viewing && !viewed.length ? undefined : viewed" :wide="view.holds === 'episode'" :like="like" data-tv-start />
            <PageState v-if="!viewing && !viewed.length" :empty="t('Nothing fits this view')" />
        </div>
        <!-- What fits the rules comes instead of the library itself. -->
        <div v-else-if="rules" class="fitting">
            <div class="fits">
                <strong>{{ t("What fits the rules") }}</strong>
                <button class="button quiet" @click="asksRules = true">{{ t("Change the rules") }}</button>
                <button class="button quiet" @click="savesRules = true"><Plus :size="18" /> {{ t("Save as dynamic playlist") }}</button>
                <button class="icon-button" :aria-label="t('Close')" :title="t('Close')" @click="clearRules"><X :size="18" /></button>
            </div>
            <ItemGrid :items="fits && !fitting.length ? undefined : fitting" :like="like" data-tv-start />
            <PageState v-if="!fits && !fitting.length" :empty="t('Nothing in the library fits these rules')" />
        </div>
        <div v-else-if="discovers" class="discover" data-tv-start>
            <ItemShelf v-if="discovering" :title="t('Recently played')" :items="[]" :waiting="like" />
            <ItemShelf v-if="discovering" :title="t('Most played')" :items="[]" :waiting="like" />
            <ItemShelf :title="t('Continue watching')" :items="onDeck" wide />
            <ItemShelf :title="t('Recently played')" :items="discover?.recentlyPlayed ?? []" />
            <ItemShelf :title="t('Most played')" :items="discover?.mostPlayed ?? []" />
            <ItemShelf :title="t('Highest rated')" :items="discover?.highestRated ?? []" />
        </div>
        <template v-else>
            <PageState v-if="pages.error.value || (items && !total)" :error="pages.error.value" :empty="t('There is nothing here yet')" @retry="restart" />
            <ItemGrid v-else :items="items" :wide="wide" :like="like" :round="kind === 'artist' && !props.id.startsWith('podcast-')" data-tv-start @wanted="pages.want" />
        </template>
        <PodcastDialog v-if="addsPodcast" @close="addsPodcast = false" @followed="restart" />
        <SmartPlaylistDialog
            v-if="asksRules"
            filter
            :library="props.id"
            :known="rules"
            @close="asksRules = false"
            @chosen="filterBy"
        />
        <ViewDialog
            v-if="editsView"
            :library="props.id"
            :known="editsView === true ? undefined : editsView"
            @close="editsView = undefined"
            @saved="viewSaved"
        />
        <SmartPlaylistDialog v-if="savesRules && rules" :known="rules" @close="savesRules = false" @saved="savesRules = false" />
    </div>
    <PageState v-else :empty="t('This library is not there any more')" />
</template>

<style scoped>
.head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap-4);
    padding: var(--gap-4) var(--page-pad) var(--gap-3);
}

.fits {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap-2);
    padding: 0 var(--page-pad) var(--gap-3);
}

.fits strong {
    margin-right: auto;
}

.fits .count {
    margin-right: var(--gap-2);
}

.actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
}

/* Stays in view while the list scrolls, so that what is listed and in
   which order can always be seen and changed. */
.browse {
    position: sticky;
    top: 0;
    z-index: 5;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap-2) var(--gap-4);
    min-height: 62px;
    margin-bottom: var(--gap-4);
    padding: var(--gap-3) var(--page-pad);
    background: var(--bg);
    background: color-mix(in oklab, var(--bg) 88%, transparent);
    backdrop-filter: blur(14px);
    border-block: 1px solid var(--line);
}

.kinds {
    display: flex;
    padding: 3px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    overflow-x: auto;
}

.kind {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    padding-inline: var(--gap-4);
    border-radius: var(--radius-pill);
    color: var(--text-dim);
    font-weight: 600;
    font-size: var(--text-s);
    white-space: nowrap;
    transition: background var(--quick) var(--ease), color var(--quick) var(--ease);
}

.kind:hover {
    color: var(--text);
}

:root[data-tv] .kind {
    min-height: 2.75rem;
    font-size: var(--text-m);
}

.kind[aria-selected="true"] {
    background: var(--accent);
    color: var(--on-accent);
}

.count {
    color: var(--text-dim);
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
}

.sorting {
    margin-inline-start: auto;
    display: flex;
    align-items: center;
}

.way {
    margin-inline-start: auto;
}

</style>
