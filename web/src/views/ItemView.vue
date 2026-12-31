<script setup lang="ts">
// One item: a film, a show with its seasons, an album with its tracks, a
// playlist with what is on it.
import { computed, nextTick, ref, shallowRef, watch } from "vue";
import { DropdownMenuContent, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from "reka-ui";
import { ArrowUpDown, BookOpen, Check, CloudDownload, Ellipsis, History, Image as ImageIcon, MonitorSmartphone, Pause, Play, Shuffle, Star, Stethoscope, Trash2, X } from "@lucide/vue";
import { useRoute, useRouter } from "vue-router";
import { DropdownMenuItem, DropdownMenuSeparator } from "reka-ui";
import { bridge, failureText } from "@/core/bridge";
import type { Credit, Item, SmartPlaylist } from "@/core/bridge";
import { clock, length, progressOf } from "@/core/format";
import { useLoaded } from "@/core/loading";
import { usePages } from "@/core/pages";
import { tv } from "@/core/tv";
import { n, t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useRemote } from "@/stores/remote";
import { useSession } from "@/stores/session";
import { useToasts } from "@/stores/toasts";
import ArtworkDialog from "@/components/ArtworkDialog.vue";
import HistoryDialog from "@/components/HistoryDialog.vue";
import SmartPlaylistDialog from "@/components/SmartPlaylistDialog.vue";
import CoverImage from "@/components/CoverImage.vue";
import EpisodeList from "@/components/EpisodeList.vue";
import PhotoItem from "@/components/PhotoItem.vue";
import SeasonPicker from "@/components/SeasonPicker.vue";
import ItemGrid from "@/components/ItemGrid.vue";
import ItemMenu from "@/components/ItemMenu.vue";
import ItemSubtitle from "@/components/ItemSubtitle.vue";
import ArtistTracks from "@/components/ArtistTracks.vue";
import ItemShelf from "@/components/ItemShelf.vue";
import BoneHero from "@/components/BoneHero.vue";
import PageState from "@/components/PageState.vue";
import PlacedList from "@/components/PlacedList.vue";
import PlayChoices from "@/components/PlayChoices.vue";

const props = defineProps<{ id: string }>();
const session = useSession();
const toasts = useToasts();
const player = usePlayer();
const router = useRouter();
const route = useRoute();
const sources = [() => props.id, () => session.version];

const loaded = useLoaded(() => bridge().item(props.id), sources);
const item = computed(() => loaded.value.value);
const kind = computed(() => item.value?.kind);
/** Whether what `item` holds can be so many that it comes as it comes in view. */
function isLong(item: Item): boolean {
    return item.kind === "playlist" || item.id.startsWith("podcast-");
}
const long = computed(() => !!item.value && isLong(item.value));
const pages = usePages<Item>(
    (offset, size) =>
        kind.value === "playlist" ? bridge().playlistItems(props.id, offset, size) : bridge().childrenPage(props.id, offset, size),
    100,
);
watch(
    [long, () => props.id, () => session.version],
    ([now, id], [, before]) => {
        if (now) void pages.restart(id === before);
        else pages.clear();
    },
    { immediate: true },
);
const children = useLoaded(async (): Promise<Item[]> => {
    const core = bridge();
    const here = await core.item(props.id);
    if (isLong(here)) return [];
    if (["show", "season", "artist", "album"].includes(here.kind)) return core.children(props.id);
    return [];
}, sources);
const cast = useLoaded(() => bridge().cast(props.id).catch(() => []), [() => props.id]);
const related = useLoaded(() => bridge().related(props.id, 20).catch(() => []), [() => props.id]);
// Of an artist: the tracks the user played and rated and the newest ones,
// and the albums of others the artist is on.
const ofArtist = useLoaded(
    async () => (kind.value === "artist" ? bridge().artistDiscover(props.id, 10).catch(() => undefined) : undefined),
    [() => props.id, kind],
);
const rating = ref<number>();
/** Under the name of what someone is in: the year, in how many episodes, and who they play. */
function creditLine(credit: Credit): string {
    return [
        credit.item.year ? String(credit.item.year) : undefined,
        credit.episodes ? n("{count} episode", "{count} episodes", credit.episodes) : undefined,
        credit.role ?? undefined,
    ]
        .filter(Boolean)
        .join(" · ");
}

// Someone of a cast has the page of an artist. Without albums there is
// nothing of them to play, and one the server has no item for cannot be
// rated or put anywhere either.
const nothingToPlay = computed(() => kind.value === "artist" && item.value?.childCount === 0);
const onTheServer = computed(() => !props.id.startsWith("person-"));

// On the page of the artist an album says when it came out, not once more
// whose it is.
const ownAlbums = computed(() => (children.value.value ?? []).map((album) => ({ ...album, parentTitle: undefined })));
// A long text about the item shows its first lines, and the rest when asked.
const summary = ref<HTMLElement>();
const wholeSummary = ref(false);
const longSummary = ref(false);
watch(
    [summary, item],
    () => {
        wholeSummary.value = false;
        void nextTick(() => {
            const text = summary.value;
            longSummary.value = !!text && text.scrollHeight > text.clientHeight + 2;
        });
    },
    { flush: "post" },
);
// Of a series the episodes of one season show: the one that was chosen, or
// else the first that is not watched through.
const chosenSeason = ref<string>();
const season = computed(() => {
    if (kind.value !== "show") return undefined;
    const seasons = children.value.value ?? [];
    return (
        seasons.find((one) => one.id === chosenSeason.value) ??
        seasons.find((one) => (one.viewedLeafCount ?? 0) < (one.leafCount ?? 1)) ??
        seasons[0]
    );
});
// The episodes of each season that was looked at. Another season shows at
// once: what is known of it, or else the places of its episodes until they
// are there, never the episodes of the season before.
const episodesOf = shallowRef<Record<string, Item[]>>({});
const episodesError = ref<string>();
const seasonEpisodes = computed(() => (season.value ? episodesOf.value[season.value.id] : undefined));

async function loadEpisodes(): Promise<void> {
    const of = season.value?.id;
    if (!of) return;
    episodesError.value = undefined;
    try {
        const found = await bridge().children(of);
        episodesOf.value = { ...episodesOf.value, [of]: found };
    } catch (error) {
        if (season.value?.id === of) episodesError.value = failureText(error);
    }
}

watch([() => season.value?.id, () => session.version], () => void loadEpisodes(), { immediate: true });
watch(
    () => props.id,
    () => (episodesOf.value = {}),
);
const remote = useRemote();
// A book of an Ister server: what there is to read of it.
const book = useLoaded(() => bridge().bookInfo(props.id).catch(() => undefined), sources);
const readable = computed(() => book.value.value?.files.some((one) => one.format !== "other") ?? false);
const showHistory = ref(false);
// Who runs an Ister server chooses the pictures of what is on it.
const showArtwork = ref(false);
const hasArtwork = computed(() => {
    try {
        return session.admin && session.isIster && !!item.value && bridge().hasArtwork(item.value.id);
    } catch {
        return false;
    }
});
// Whether the server can be asked about the file of this item.
const onServer = computed(() => session.diagnostics && !!item.value && bridge().hasServerFiles(item.value.id));
const hasHistory = computed(() => {
    try {
        return !!item.value && bridge().hasPlayHistory(props.id);
    } catch {
        return false;
    }
});
const isPodcast = computed(() => props.id.startsWith("podcast-"));

/** Lists the episodes of the podcast the other way round, which the server keeps. */
async function turnOrder(): Promise<void> {
    const newest = !(item.value?.newestFirst ?? true);
    if (await session.guarded(() => bridge().setPodcastOrder(props.id, newest))) {
        void loaded.reload();
        void pages.restart();
    }
}

async function unfollow(): Promise<void> {
    if (!confirm(t("Stop following {name}?", { name: item.value?.title ?? "" }))) return;
    if (await session.guarded(() => bridge().unfollowPodcast(props.id))) {
        session.changed();
        router.back();
    }
}

watch(item, (now) => (rating.value = now?.userRating), { immediate: true });

const square = computed(() => ["artist", "album", "track", "playlist"].includes(kind.value ?? ""));
const rows = computed(() => kind.value === "album" || kind.value === "playlist");
/** The lines of an album, a playlist or a podcast; `undefined` while it is not known how many there are. */
const lines = computed<(Item | undefined)[] | undefined>(() => (long.value ? pages.items.value : children.value.value));
/** How many lines there are, until it is known for sure as many as the server says it holds. */
const lineCount = computed(() => lines.value?.length ?? Math.min(item.value?.leafCount || 8, 12));
/** What the picture will look like, as far as the name of the item tells before it is there. */
const expected = computed(() =>
    props.id.startsWith("artist-") ? "round" : /^(album|playlist|podcast|track)-/.test(props.id) ? "square" : "poster",
);
/** The places of the albums of an artist, until they are there. */
const albumPlaces = computed<undefined[]>(() => Array(Math.min(item.value?.childCount || 6, 12)).fill(undefined));
const many = computed(() => ["show", "season", "artist", "album", "playlist"].includes(kind.value ?? ""));
const progress = computed(() => (item.value ? progressOf(item.value) : undefined));

const facts = computed(() => {
    const now = item.value;
    if (!now) return [];
    return [
        now.kind === "episode" ? now.seasonEpisode?.toUpperCase() : undefined,
        now.year,
        length(now.durationMs),
        now.leafCount && now.kind !== "movie"
            ? now.kind === "show" || now.kind === "season"
                ? n("{count} episode", "{count} episodes", now.leafCount)
                : n("{count} item", "{count} items", now.leafCount)
            : undefined,
        now.contentRating,
        now.audienceRating ? `★ ${now.audienceRating.toFixed(1)}` : undefined,
        ...now.genres.slice(0, 3),
        now.studio,
        now.status,
    ].filter(Boolean);
});

const parents = computed(() => {
    const now = item.value;
    if (!now) return [];
    return [
        now.grandparentId && now.grandparentTitle
            ? { id: now.grandparentId, title: now.grandparentTitle }
            : undefined,
        now.parentId && now.parentTitle ? { id: now.parentId, title: now.parentTitle } : undefined,
    ].filter((one) => !!one);
});

const resumes = computed(() => !!item.value?.playable && item.value.viewOffsetMs > 0);
const playLabel = computed(() =>
    resumes.value ? t("Resume from {time}", { time: clock(item.value!.viewOffsetMs) }) : t("Play"),
);

function rate(stars: number): void {
    const value = rating.value === stars * 2 ? 0 : stars * 2;
    rating.value = value || undefined;
    void session.guarded(() => bridge().rate(props.id, value));
}

/** Whether a line is something one keeps up with: an episode of a podcast or a chapter. */
function followed(child: Item): boolean {
    return child.id.startsWith("podcast") || child.id.startsWith("chapter-");
}

/** When a followed line came out and how much of it is left. */
function detailOf(child: Item): string {
    if (!followed(child)) return "";
    const day = child.originallyAvailableAt ? new Date(child.originallyAvailableAt) : undefined;
    const left =
        child.durationMs && child.viewOffsetMs > 0 && child.durationMs > child.viewOffsetMs
            ? t("{time} left", { time: clock(child.durationMs - child.viewOffsetMs) })
            : undefined;
    return [
        child.pending ? t("Not on the server yet") : undefined,
        day && !Number.isNaN(day.getTime()) ? day.toLocaleDateString(undefined, { dateStyle: "medium" }) : undefined,
        left,
    ]
        .filter(Boolean)
        .join(" · ");
}

function playChild(child: Item): void {
    // What the server does not have yet is fetched first.
    if (child.pending) {
        void session
            .guarded(() => bridge().fetchPending(child.id))
            .then((done) => {
                if (done) toasts.show(t("The server is fetching the episode; it can be played in a moment"));
            });
        return;
    }
    if (kind.value === "playlist") {
        void session.guarded(() => bridge().playPlaylistItem(props.id, child.id));
    } else player.play(child);
}

async function removeFromList(child: Item): Promise<void> {
    if (!child.playlistEntry) return;
    if (await session.guarded(() => bridge().removeFromPlaylist(props.id, child.playlistEntry!))) {
        void pages.restart(true);
    }
}

/** The rules of the dynamic playlist that is shown, while they are being changed. */
const rules = ref<SmartPlaylist>();

async function editRules(): Promise<void> {
    let known: SmartPlaylist | undefined;
    if (!(await session.guarded(async () => void (known = await bridge().smartPlaylist(props.id))))) return;
    if (known) rules.value = known;
    else toasts.show(t("The rules of this playlist can only be changed on the page of the server"));
}

function rulesSaved(): void {
    rules.value = undefined;
    void loaded.reload();
    void pages.restart(true);
}

async function renameList(): Promise<void> {
    const name = prompt(t("Name of the playlist"), item.value?.title);
    if (!name?.trim()) return;
    if (await session.guarded(() => bridge().renamePlaylist(props.id, name.trim()))) session.changed();
}

async function deleteList(): Promise<void> {
    if (!confirm(t("Delete the playlist {name}?", { name: item.value?.title ?? "" }))) return;
    if (await session.guarded(() => bridge().deletePlaylist(props.id))) {
        session.changed();
        void router.replace({ name: "playlists" });
    }
}
</script>

<template>
    <BoneHero v-if="!item && loaded.loading.value" :shape="expected" />
    <PageState v-else-if="!item" :error="loaded.error.value" @retry="loaded.reload" />
    <PhotoItem v-else-if="kind === 'photo'" :item="item" />
    <article v-else class="item">
        <div class="art" aria-hidden="true">
            <CoverImage :id="item.id" :picture="item.art ?? item.still" :blur="item.artBlur" :ratio="16 / 9" :width="1280" />
        </div>
        <header class="hero">
            <div class="poster" :class="{ square, round: kind === 'artist' }">
                <CoverImage
                    :id="item.id"
                    :picture="kind === 'episode' ? (item.still ?? item.cover) : item.cover"
                    :blur="item.coverBlur"
                    :ratio="kind === 'episode' ? 16 / 9 : square ? 1 : 2 / 3"
                    :width="320"
                    :round="kind === 'artist'"
                />
            </div>
            <div class="about">
                <nav v-if="parents.length" class="parents">
                    <RouterLink v-for="parent in parents" :key="parent.id" :to="{ name: 'item', params: { id: parent.id } }">
                        {{ parent.title }}
                    </RouterLink>
                </nav>
                <h1>{{ item.title || route.query.name }}</h1>
                <ul class="facts">
                    <li v-for="fact in facts" :key="String(fact)">{{ fact }}</li>
                    <li v-if="item.watched" class="seen"><Check :size="14" :stroke-width="3" /> {{ t("Played") }}</li>
                </ul>
                <div v-if="progress !== undefined" class="progress"><span :style="{ width: `${progress * 100}%` }" /></div>
                <div class="actions">
                    <RouterLink v-if="readable" class="button big" :class="{ primary: !book.value.value?.listens }" :data-tv-start="book.value.value?.listens ? undefined : ''" :to="{ name: 'read', params: { id: item.id } }">
                        <BookOpen :size="20" />
                        {{ book.value.value?.progress && !book.value.value.finished ? t("Read on") : t("Read") }}
                    </RouterLink>
                    <button v-if="(!readable || book.value.value?.listens) && !nothingToPlay" class="button primary big" data-tv-start @click="player.play(item, false, resumes ? { type: 'resume' } : { type: 'ask' })">
                        <Play :size="20" fill="currentColor" /> {{ playLabel }}
                    </button>
                    <button
                        v-if="resumes"
                        class="button"
                        @click="player.play(item, false, { type: 'beginning' })"
                    >
                        {{ t("From the beginning") }}
                    </button>
                    <!-- A book or a podcast is followed in its order; the server refuses to shuffle one. -->
                    <button
                        v-if="!item.playable && !readable && !isPodcast && !props.id.startsWith('book-') && !nothingToPlay"
                        class="button"
                        @click="player.play(item, true)"
                    >
                        <Shuffle :size="18" /> {{ t("Shuffle") }}
                    </button>
                    <DropdownMenuRoot v-if="onTheServer">
                        <DropdownMenuTrigger class="icon-button" :aria-label="t('More')"><Ellipsis :size="20" /></DropdownMenuTrigger>
                        <DropdownMenuPortal>
                            <DropdownMenuContent class="menu" align="start" :side-offset="6">
                                <ItemMenu :item="item" @changed="loaded.reload">
                                    <template v-if="remote.targets.length">
                                        <DropdownMenuSeparator class="menu-separator" />
                                        <DropdownMenuItem
                                            v-for="device in remote.targets"
                                            :key="device.id"
                                            class="menu-item"
                                            @select="session.guarded(() => bridge().playOn(device.id, item!.id))"
                                        >
                                            <MonitorSmartphone :size="18" /> {{ t("Play on {device}", { device: device.name }) }}
                                        </DropdownMenuItem>
                                    </template>
                                    <DropdownMenuItem v-if="hasHistory" class="menu-item" @select="showHistory = true">
                                        <History :size="18" /> {{ t("Play history") }}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem v-if="hasArtwork" class="menu-item" @select="showArtwork = true">
                                        <ImageIcon :size="18" /> {{ t("Choose artwork…") }}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem v-if="onServer" class="menu-item" @select="router.push({ name: 'diagnostics', query: { item: item.id } })">
                                        <Stethoscope :size="18" /> {{ t("File on the server…") }}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem
                                        v-if="isPodcast && item.newestFirst !== undefined && item.newestFirst !== null"
                                        class="menu-item"
                                        @select="turnOrder"
                                    >
                                        <ArrowUpDown :size="18" />
                                        {{ item.newestFirst ? t("Oldest episodes first") : t("Newest episodes first") }}
                                    </DropdownMenuItem>
                                    <DropdownMenuItem v-if="isPodcast && session.admin" class="menu-item" @select="unfollow">
                                        <Trash2 :size="18" /> {{ t("Stop following") }}
                                    </DropdownMenuItem>
                                    <template v-if="kind === 'playlist' && item.smart && session.server?.canSmartPlaylists">
                                        <DropdownMenuSeparator class="menu-separator" />
                                        <DropdownMenuItem class="menu-item" @select="editRules">{{ t("Edit") }}</DropdownMenuItem>
                                        <DropdownMenuItem class="menu-item" @select="deleteList">
                                            <Trash2 :size="18" /> {{ t("Delete") }}
                                        </DropdownMenuItem>
                                    </template>
                                    <template v-if="kind === 'playlist' && !item.smart">
                                        <DropdownMenuSeparator class="menu-separator" />
                                        <DropdownMenuItem class="menu-item" @select="renameList">{{ t("Rename") }}</DropdownMenuItem>
                                        <DropdownMenuItem class="menu-item" @select="deleteList">
                                            <Trash2 :size="18" /> {{ t("Delete") }}
                                        </DropdownMenuItem>
                                    </template>
                                </ItemMenu>
                            </DropdownMenuContent>
                        </DropdownMenuPortal>
                    </DropdownMenuRoot>
                    <div v-if="kind !== 'playlist' && onTheServer" class="stars" role="group" :aria-label="t('Rating')">
                        <button
                            v-for="star in 5"
                            :key="star"
                            :aria-label="n('{count} star', '{count} stars', star)"
                            :aria-pressed="(rating ?? 0) >= star * 2"
                            @click="rate(star)"
                        >
                            <Star :size="18" :fill="(rating ?? 0) >= star * 2 ? 'currentColor' : 'none'" />
                        </button>
                    </div>
                </div>
                <PlayChoices v-if="kind === 'movie' || kind === 'episode' || kind === 'clip'" :id="item.id" />
                <div v-if="item.summary" class="summary" :class="{ open: wholeSummary }">
                    <p ref="summary">{{ item.summary }}</p>
                    <button v-if="longSummary" class="more" :aria-expanded="wholeSummary" @click="wholeSummary = !wholeSummary">
                        {{ wholeSummary ? t("Less") : t("More") }}
                    </button>
                </div>
            </div>
        </header>

        <!-- What the user plays of an artist comes before all there is. -->
        <ArtistTracks
            v-if="kind === 'artist' && ofArtist.value.value"
            :artist="props.id"
            :found="ofArtist.value.value"
            @changed="ofArtist.reload"
        />

        <section v-if="rows && (lines ? lines.length : !pages.error.value && !children.error.value)" class="children">
            <PlacedList tag="ol" class="tracks" :count="lineCount" :aria-busy="lines ? undefined : 'true'" @wanted="(first, last) => long && pages.want(first, last)">
                <template #default="{ place }">
                    <!-- One line at most: what is on the place. -->
                    <li
                        v-for="child in [lines?.[place]].filter((one) => !!one)"
                        :key="child.playlistEntry ?? child.id"
                        data-tv-box
                        :class="{ now: player.current?.id === child.id }"
                    >
                        <!-- The whole line plays; the names in it that lead somewhere are links. -->
                        <div class="track" @click="playChild(child)">
                            <button class="number" :aria-label="t('Play')">
                                <Play class="go" :size="14" fill="currentColor" />
                                <span class="digit">
                                    <CloudDownload v-if="child.pending" :size="16" :aria-label="t('Not on the server yet')" />
                                    <Check v-else-if="followed(child) && child.watched" :size="16" :stroke-width="3" :aria-label="t('Played')" />
                                    <Pause v-else-if="followed(child) && child.viewOffsetMs > 0" :size="14" :aria-label="t('Begun')" />
                                    <template v-else>{{ kind === "album" ? (child.index ?? place + 1) : place + 1 }}</template>
                                </span>
                            </button>
                            <span v-if="kind === 'playlist'" class="thumb">
                                <CoverImage :id="child.id" :picture="child.cover ?? child.still" :blur="child.coverBlur" :ratio="1" :width="40" />
                            </span>
                            <span class="names">
                                <span class="name" :class="{ pending: child.pending }">{{ child.title }}</span>
                                <span v-if="detailOf(child)" class="by">{{ detailOf(child) }}</span>
                                <span v-if="kind === 'playlist' || child.grandparentTitle !== item.parentTitle" class="by">
                                    <ItemSubtitle :item="child" passed />
                                </span>
                            </span>
                            <span class="time">{{ child.durationMs ? clock(child.durationMs) : "" }}</span>
                        </div>
                        <button
                            v-if="kind === 'playlist' && !item.smart"
                            class="icon-button"
                            :aria-label="t('Remove')"
                            @click="removeFromList(child)"
                        >
                            <X :size="16" />
                        </button>
                    </li>
                    <li v-if="!lines?.[place]" class="empty-line" data-tv-box :aria-hidden="tv ? undefined : 'true'">
                        <div class="track" :tabindex="tv ? 0 : undefined">
                            <span class="number"><span class="bone digit-bone" /></span>
                            <span v-if="kind === 'playlist'" class="thumb"><span class="bone thumb-bone" /></span>
                            <span class="names">
                                <span class="empty-name"><span class="bone" :style="{ width: `${28 + ((place * 17) % 30)}%` }">&nbsp;</span></span>
                                <span v-if="kind === 'playlist' || isPodcast" class="empty-by"><span class="bone" style="width: 18%">&nbsp;</span></span>
                            </span>
                        </div>
                    </li>
                </template>
            </PlacedList>
        </section>
        <PageState v-else-if="long && pages.error.value" :error="pages.error.value" @retry="pages.restart()" />
        <section v-else-if="!rows && children.value.value?.length" class="children">
            <template v-if="kind === 'show'">
                <h2 class="sub">{{ t("Seasons") }}</h2>
                <div class="seasons">
                    <SeasonPicker :seasons="children.value.value" :chosen="season?.id" @choose="(id) => (chosenSeason = id)" />
                    <RouterLink v-if="season" class="whole" :to="{ name: 'item', params: { id: season.id } }">
                        {{ t("Open the season") }}
                    </RouterLink>
                </div>
                <PageState v-if="episodesError" :error="episodesError" @retry="loadEpisodes" />
                <EpisodeList
                    v-else
                    :items="seasonEpisodes ?? []"
                    :waiting="seasonEpisodes ? 0 : Math.min(season?.leafCount ?? 6, 12)"
                    @changed="session.changed()"
                />
            </template>
            <EpisodeList v-else-if="kind === 'season'" :items="children.value.value" @changed="children.reload" />
            <template v-else>
                <h2 class="sub">{{ kind === "artist" ? t("Albums") : "" }}</h2>
                <ItemGrid :items="kind === 'artist' ? ownAlbums : children.value.value" @changed="children.reload" />
            </template>
        </section>
        <section v-else-if="children.loading.value && many && !rows" class="children">
            <EpisodeList v-if="kind === 'season'" :items="[]" :waiting="Math.min(item.leafCount || 6, 12)" />
            <template v-else>
                <h2 class="sub">{{ kind === "show" ? t("Seasons") : t("Albums") }}</h2>
                <EpisodeList v-if="kind === 'show'" :items="[]" :waiting="6" />
                <ItemGrid v-else :items="albumPlaces" like="square" />
            </template>
        </section>

        <!-- The albums of others the artist is on, each saying whose it is. -->
        <section v-if="kind === 'artist' && ofArtist.value.value?.appearsOn.length" class="children">
            <h2 class="sub">{{ t("Appears on") }}</h2>
            <ItemGrid :items="ofArtist.value.value.appearsOn" @changed="ofArtist.reload" />
        </section>

        <!-- The books the artist wrote. -->
        <section v-if="kind === 'artist' && ofArtist.value.value?.books.length" class="children books">
            <h2 class="sub">{{ t("Books") }}</h2>
            <ItemGrid :items="ofArtist.value.value.books" @changed="ofArtist.reload" />
        </section>

        <!-- The films and series the artist is in, each once: an artist is a person, as someone of a cast is. -->
<section v-if="kind === 'artist' && ofArtist.value.value?.credits.length" class="children credits">
            <h2 class="sub">{{ t("Appears in") }}</h2>
            <ul class="filmography">
                <li v-for="credit in ofArtist.value.value.credits" :key="credit.item.id">
                    <RouterLink :to="{ name: 'item', params: { id: credit.item.id } }">
                        <span class="poster">
                            <CoverImage
                                :id="credit.item.id"
                                :picture="credit.item.cover"
                                :blur="credit.item.coverBlur"
                                :ratio="2 / 3"
                                :width="44"
                            />
                        </span>
                        <span class="texts">
                            <span class="name">{{ credit.item.title }}</span>
                            <span class="by">{{ creditLine(credit) }}</span>
                        </span>
                    </RouterLink>
                </li>
            </ul>
        </section>

        <section v-if="cast.value.value?.length" class="cast">
            <h2 class="sub">{{ t("Cast") }}</h2>
            <div class="people">
                <RouterLink
                    v-for="person in cast.value.value"
                    :key="person.id"
                    class="person"
                    :to="{ name: 'item', params: { id: person.page.id }, query: { name: person.name } }"
                >
                    <span class="face">
                        <CoverImage :id="person.id" :picture="person.thumb" :ratio="1" :width="96" round />
                    </span>
                    <span class="name">{{ person.name }}</span>
                    <span class="by">{{ person.role }}</span>
                </RouterLink>
            </div>
        </section>

        <HistoryDialog v-if="showHistory" :item="item" @close="showHistory = false" />
        <ArtworkDialog v-if="showArtwork" :item="item" @close="showArtwork = false" @changed="loaded.reload" />
        <SmartPlaylistDialog v-if="rules" :id="props.id" :known="rules" @close="rules = undefined" @saved="rulesSaved" />
        <ItemShelf class="related" :title="t('More like this')" :items="related.value.value ?? []" />
    </article>
</template>

<style scoped>
.item {
    position: relative;
}

.art {
    position: absolute;
    inset: 0 0 auto;
    height: min(62vh, 560px);
    overflow: hidden;
    opacity: 0.38;
    -webkit-mask-image: linear-gradient(#000 20%, transparent);
    mask-image: linear-gradient(#000 20%, transparent);
    pointer-events: none;
}

.art :deep(.cover) {
    height: 100%;
    border-radius: 0;
    background-color: transparent;
    aspect-ratio: auto !important;
}

.hero {
    position: relative;
    display: grid;
    grid-template-columns: minmax(140px, 240px) minmax(0, 1fr);
    gap: var(--gap-6);
    /* The picture stands beside the top of the text, however long that is. */
    align-items: start;
    padding: var(--gap-7) var(--page-pad) var(--gap-6);
}

.poster {
    box-shadow: var(--shadow);
    border-radius: var(--radius);
}

.poster.round {
    border-radius: 50%;
}

.about {
    display: grid;
    gap: var(--gap-3);
    min-width: 0;
}

.parents {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
    font-weight: 650;
    color: var(--accent);
}

.parents a:hover {
    text-decoration: underline;
}

.parents a + a::before {
    content: "·";
    margin-inline-end: var(--gap-2);
    color: var(--text-faint);
}

.facts {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-1) var(--gap-3);
    list-style: none;
    margin: 0;
    padding: 0;
    color: var(--text-dim);
    font-size: var(--text-s);
}

.seen {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--accent);
    font-weight: 600;
}

.progress {
    max-width: 320px;
    height: 4px;
    border-radius: 2px;
    background: var(--surface-3);
    overflow: hidden;
}

.progress span {
    display: block;
    height: 100%;
    background: var(--accent);
}

.actions {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap-2);
    margin-top: var(--gap-2);
}

.big {
    min-height: 46px;
    padding-inline: var(--gap-5);
}

.stars {
    display: flex;
    margin-inline-start: var(--gap-2);
    color: var(--text-faint);
}

.stars button {
    padding: 4px 2px;
}

.stars button[aria-pressed="true"] {
    color: var(--accent);
}

.summary {
    max-width: 72ch;
    color: var(--text-dim);
    line-height: 1.6;
}

.summary p {
    white-space: pre-line;
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 4;
    line-clamp: 4;
    overflow: hidden;
}

.summary.open p {
    display: block;
}

.more {
    margin-top: var(--gap-1);
    color: var(--accent);
    font-weight: 650;
    font-size: var(--text-s);
}

.more:hover {
    text-decoration: underline;
}

.sub {
    padding: 0 var(--page-pad) var(--gap-3);
}

.children,
.cast {
    position: relative;
    margin-bottom: var(--gap-6);
}

.seasons {
    display: flex;
    align-items: center;
    gap: var(--gap-2);
    padding: 0 var(--page-pad) var(--gap-3);
}

.whole {
    margin-inline-start: auto;
    padding-inline: var(--gap-2);
    font-size: var(--text-s);
    color: var(--text-dim);
    white-space: nowrap;
}

.whole:hover {
    color: var(--accent);
}

.tracks {
    list-style: none;
    margin: 0;
    padding: 0 calc(var(--page-pad) - var(--gap-2));
}

.tracks li {
    display: flex;
    align-items: center;
    border-radius: var(--radius);
}

.tracks li:hover {
    background: var(--surface);
}

/* Among many lines all are as high as the highest. */
.tracks li {
    min-height: var(--row, 0);
}

.tracks .bone {
    display: inline-block;
    line-height: 1;
}

.empty-name {
    font-weight: 600;
}

.empty-by {
    font-size: var(--text-xs);
}

.tracks .digit-bone {
    width: 14px;
    height: 12px;
}

.tracks .thumb-bone {
    display: block;
    width: 100%;
    padding-top: 100%;
}

.tracks .empty-line,
.tracks .empty-line .track {
    background: none;
    cursor: default;
}

.track {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 48px;
    padding: 4px var(--gap-2);
    cursor: pointer;
}

.number {
    flex: none;
    width: 28px;
    display: grid;
    place-items: center;
    color: var(--text-faint);
    font-variant-numeric: tabular-nums;
    font-size: var(--text-s);
}

.name.pending {
    color: var(--text-dim);
}

.go {
    display: none;
    color: var(--text);
}

.tracks li:hover .go {
    display: block;
}

.tracks li:hover .digit {
    display: none;
}

.thumb {
    flex: none;
    width: 40px;
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
}

.name,
.by {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.name {
    font-weight: 600;
}

.now .name,
.now .number {
    color: var(--accent);
}

.by {
    font-size: var(--text-xs);
    color: var(--text-dim);
}

.time {
    font-size: var(--text-s);
    color: var(--text-dim);
    font-variant-numeric: tabular-nums;
}

.people {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 112px;
    gap: var(--gap-4);
    overflow-x: auto;
    padding: 2px var(--page-pad) var(--gap-2);
    scrollbar-width: none;
}

.person {
    display: grid;
    justify-items: center;
    gap: 2px;
    text-align: center;
    min-width: 0;
}

.person .name,
.person .by {
    max-width: 100%;
    font-size: var(--text-s);
}

.face {
    width: 96px;
    height: 96px;
    margin-bottom: var(--gap-2);
    border-radius: 50%;
    overflow: hidden;
    background: var(--surface-2);
}

.filmography {
    margin: 0;
    padding: 0 calc(var(--page-pad) - var(--gap-2));
    list-style: none;
}

.filmography a {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    padding: 4px var(--gap-2);
    border-radius: var(--radius);
    color: inherit;
    text-decoration: none;
}

.filmography a:hover {
    background: var(--surface);
}

.filmography .poster {
    flex: none;
    width: 44px;
    border-radius: 6px;
    overflow: hidden;
}

.filmography .texts {
    display: flex;
    flex-direction: column;
    min-width: 0;
}

.filmography .name {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.filmography .by {
    color: var(--text-dim);
    font-size: var(--text-xs);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.related {
    position: relative;
}

/* On a television: the sizes of a screen far off, and a line of a list
   shows as a whole that the remote is on it. */
:root[data-tv] .hero {
    grid-template-columns: 15rem minmax(0, 1fr);
    padding-top: var(--gap-6);
}

:root[data-tv] .art {
    height: min(62vh, 35rem);
}

:root[data-tv] .big {
    min-height: 3.25rem;
}

:root[data-tv] .progress {
    max-width: 20rem;
    height: 0.3125rem;
}

:root[data-tv] .stars button {
    padding: 0.375rem 0.125rem;
}

:root[data-tv] .track {
    min-height: 3.25rem;
    padding: 0.25rem var(--gap-3);
}

:root[data-tv] .tracks li:focus-within {
    background: var(--surface-3);
    box-shadow: 0 0 0 0.1875rem var(--ring);
}

:root[data-tv] .tracks li:focus-within .go {
    display: block;
}

:root[data-tv] .tracks li:focus-within .digit {
    display: none;
}

:root[data-tv] .number {
    width: 1.75rem;
}

:root[data-tv] .number:focus {
    outline: none;
    background: none;
}

:root[data-tv] .thumb {
    width: 2.5rem;
}

:root[data-tv] .people {
    grid-auto-columns: 7rem;
    padding-block: 0.5rem;
}

:root[data-tv] .face {
    width: 6rem;
    height: 6rem;
}

:root[data-tv] .person:focus {
    border-radius: var(--radius);
}

:root[data-tv] .filmography .poster {
    width: 2.75rem;
}

@media (max-width: 700px) {
    .hero {
        grid-template-columns: 1fr;
        justify-items: start;
        padding-top: var(--gap-5);
        gap: var(--gap-4);
    }

    .poster {
        width: 150px;
    }
}
</style>
