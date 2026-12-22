<script setup lang="ts">
// One library: everything in it, in an order, by one of its kinds.
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import {
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuPortal,
    DropdownMenuRoot,
    DropdownMenuTrigger,
} from "reka-ui";
import { ArrowDown, ArrowUp, ArrowUpDown, Play, Plus, Shuffle } from "@lucide/vue";
import { bridge, failureText } from "@/core/bridge";
import type { Discover, Item, Kind, Sort } from "@/core/bridge";
import { n, t } from "@/i18n";
import { useSession } from "@/stores/session";
import ItemGrid from "@/components/ItemGrid.vue";
import ItemShelf from "@/components/ItemShelf.vue";
import PageState from "@/components/PageState.vue";
import PodcastDialog from "@/components/PodcastDialog.vue";

const props = defineProps<{ id: string }>();
const session = useSession();
const PAGE = 120;

const section = computed(() => session.sections.find((one) => one.id === props.id));
/** The kind the library is browsed by, when not its own. */
const of = ref<Kind>();
const sorts = ref<Sort[]>([]);
const sort = ref<string>();
const items = shallowRef<Item[]>([]);
const total = ref(0);
const loading = ref(true);
const error = ref<string>();
const discover = shallowRef<Discover>();
const onDeck = shallowRef<Item[]>([]);
const end = ref<HTMLElement>();
let asked = 0;
let observer: IntersectionObserver | undefined;

// Who runs the server may have it follow another podcast.
const addsPodcast = ref(false);
const canAddPodcast = computed(() => session.admin && props.id.startsWith("podcast-"));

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

async function more(): Promise<void> {
    const here = section.value;
    if (!here || (items.value.length >= total.value && items.value.length > 0)) return;
    const mine = asked;
    loading.value = true;
    try {
        const page = await bridge().sectionItems(here.id, of.value, items.value.length, PAGE, sort.value);
        if (mine !== asked) return;
        items.value = [...items.value, ...page.items];
        total.value = page.items.length ? page.total : items.value.length;
        error.value = undefined;
    } catch (failure) {
        if (mine !== asked) return;
        error.value = failureText(failure);
    } finally {
        if (mine === asked) loading.value = false;
    }
}

function restart(): void {
    asked++;
    items.value = [];
    total.value = 0;
    void more();
}

async function open(): Promise<void> {
    const here = section.value;
    if (!here) return;
    asked++;
    items.value = [];
    discover.value = undefined;
    onDeck.value = [];
    const core = bridge();
    const view = await core.sectionView(here.uuid).catch(() => undefined);
    of.value = view && view !== here.kind && here.kinds.includes(view) ? view : undefined;
    await loadSorts();
    restart();
    core.sectionOnDeck(here.id)
        .then((found) => (onDeck.value = found))
        .catch(() => {});
    core.sectionDiscover(here.id, here.kind, 20)
        .then((found) => (discover.value = found))
        .catch(() => {});
}

async function loadSorts(): Promise<void> {
    const here = section.value;
    if (!here) return;
    const core = bridge();
    [sorts.value, sort.value] = await Promise.all([
        core.sectionSorts(here.id, of.value).catch(() => []),
        core.sectionSort(here.uuid, of.value).catch(() => undefined),
    ]);
}

async function browseBy(to: Kind): Promise<void> {
    const here = section.value;
    if (!here) return;
    of.value = to === here.kind ? undefined : to;
    void bridge().setSectionView(here.uuid, of.value);
    await loadSorts();
    restart();
}

function sortBy(chosen: Sort): void {
    const here = section.value;
    if (!here) return;
    const down = sortKey.value === chosen.key ? !descending.value : chosen.descendingByDefault;
    sort.value = down ? `${chosen.key}:desc` : chosen.key;
    void bridge().setSectionSort(here.uuid, of.value, sort.value);
    restart();
}

function play(shuffle: boolean): void {
    const here = section.value;
    if (here) void session.guarded(() => bridge().playSection(here.id, of.value, sort.value, shuffle));
}

watch(() => [props.id, section.value?.uuid], open, { immediate: true });

onMounted(() => {
    observer = new IntersectionObserver(
        (entries) => {
            if (entries.some((entry) => entry.isIntersecting) && !loading.value) void more();
        },
        { root: document.getElementById("page"), rootMargin: "800px" },
    );
    if (end.value) observer.observe(end.value);
});
onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
    <div v-if="section" class="library">
        <header class="head">
            <div>
                <h1>{{ section.title }}</h1>
                <p v-if="total" class="count">{{ n("{count} item", "{count} items", total) }}</p>
            </div>
            <div class="actions">
                <button class="button primary" @click="play(false)"><Play :size="18" fill="currentColor" /> {{ t("Play") }}</button>
                <button class="button" @click="play(true)"><Shuffle :size="18" /> {{ t("Shuffle") }}</button>
                <button v-if="canAddPodcast" class="button" @click="addsPodcast = true"><Plus :size="18" /> {{ t("Add a podcast") }}</button>
                <DropdownMenuRoot v-if="sorts.length">
                    <DropdownMenuTrigger class="button">
                        <ArrowUpDown :size="18" />
                        {{ sorts.find((one) => one.key === sortKey)?.title ?? t("Sort") }}
                    </DropdownMenuTrigger>
                    <DropdownMenuPortal>
                        <DropdownMenuContent class="menu" align="end" :side-offset="6">
                            <DropdownMenuItem
                                v-for="one in sorts"
                                :key="one.key"
                                class="menu-item"
                                :data-state="one.key === sortKey ? 'checked' : undefined"
                                @select="sortBy(one)"
                            >
                                {{ one.title }}
                                <template v-if="one.key === sortKey">
                                    <ArrowDown v-if="descending" class="way" :size="16" />
                                    <ArrowUp v-else class="way" :size="16" />
                                </template>
                            </DropdownMenuItem>
                        </DropdownMenuContent>
                    </DropdownMenuPortal>
                </DropdownMenuRoot>
            </div>
        </header>

        <div v-if="section.kinds.length > 1" class="kinds" role="tablist">
            <button
                v-for="one in section.kinds"
                :key="one"
                class="kind"
                role="tab"
                :aria-selected="one === kind"
                @click="browseBy(one)"
            >
                {{ kindNames[one]?.() ?? one }}
            </button>
        </div>

        <template v-if="!of">
            <ItemShelf :title="t('Continue watching')" :items="onDeck" wide />
            <ItemShelf :title="t('Recently played')" :items="discover?.recentlyPlayed ?? []" />
            <ItemShelf :title="t('Most played')" :items="discover?.mostPlayed ?? []" />
            <ItemShelf :title="t('Highest rated')" :items="discover?.highestRated ?? []" />
        </template>

        <ItemGrid :items="items" :wide="wide" />
        <PageState
            v-if="loading || error || !items.length"
            :loading="loading"
            :error="error"
            :empty="t('There is nothing here yet')"
            @retry="more"
        />
        <div ref="end" class="end" />
        <PodcastDialog v-if="addsPodcast" @close="addsPodcast = false" @followed="restart" />
    </div>
    <PageState v-else :empty="t('This library is not there any more')" />
</template>

<style scoped>
.head {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    justify-content: space-between;
    gap: var(--gap-4);
    padding: var(--gap-4) var(--page-pad) var(--gap-5);
}

.count {
    color: var(--text-dim);
    font-size: var(--text-s);
    margin-top: var(--gap-1);
}

.actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
}

.way {
    margin-inline-start: auto;
}

.kinds {
    display: flex;
    gap: var(--gap-2);
    padding: 0 var(--page-pad) var(--gap-5);
    overflow-x: auto;
}

.kind {
    min-height: 34px;
    padding-inline: var(--gap-4);
    border-radius: var(--radius-pill);
    border: 1px solid var(--line);
    color: var(--text-dim);
    font-weight: 600;
    font-size: var(--text-s);
    white-space: nowrap;
}

.kind[aria-selected="true"] {
    background: var(--text);
    border-color: var(--text);
    color: var(--bg);
}

.end {
    height: 1px;
}
</style>
