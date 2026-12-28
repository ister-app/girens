<script setup lang="ts">
// The tracks of an artist the user played and rated, and the newest ones:
// tabs to choose a list with, and its tracks as numbered lines.
import { computed, ref, watch } from "vue";
import { EllipsisVertical, Play, Star } from "@lucide/vue";
import { DropdownMenuContent, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from "reka-ui";
import { bridge } from "@/core/bridge";
import type { ArtistDiscover, ArtistList, Item } from "@/core/bridge";
import { clock } from "@/core/format";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import CoverImage from "./CoverImage.vue";
import ItemMenu from "./ItemMenu.vue";

const props = defineProps<{
    /** Whose tracks these are. */
    artist: string;
    found: ArtistDiscover;
}>();
const emit = defineEmits<{ changed: [] }>();
const player = usePlayer();

/** How many lines show before more are asked for. */
const few = 5;

const lists = computed(() =>
    (
        [
            { name: "mostPlayed", title: t("Most played"), tracks: props.found.mostPlayed },
            { name: "recentlyPlayed", title: t("Recently played"), tracks: props.found.recentlyPlayed },
            { name: "highestRated", title: t("Highest rated"), tracks: props.found.highestRated },
            { name: "recentlyAdded", title: t("Recently added"), tracks: props.found.recentlyAdded },
        ] satisfies { name: ArtistList; title: string; tracks: Item[] }[]
    ).filter((list) => list.tracks.length),
);
const chosen = ref<ArtistList>();
const whole = ref(false);
// The list that was chosen stays, unless it has nothing any more.
const list = computed(() => lists.value.find((one) => one.name === chosen.value) ?? lists.value[0]);
const shown = computed(() => (whole.value ? list.value?.tracks : list.value?.tracks.slice(0, few)) ?? []);
watch(
    () => list.value?.name,
    () => (whole.value = false),
);

// With a remote a track is one thing to go to: OK plays it, and holding OK
// opens its menu.
const menuOf = ref<string>();

/** A track plays its list: the rest of it follows. */
function play(track: Item): void {
    const name = list.value?.name;
    if (name) player.act(() => bridge().playArtistList(props.artist, name, track.id));
}

/** The stars of a track, of five: the server counts to ten. */
const stars = (track: Item): number => Math.round((track.userRating ?? 0) / 2);
</script>

<template>
    <section v-if="list" class="of-artist">
        <div class="kinds" role="tablist" :aria-label="t('Tracks')">
            <button
                v-for="one in lists"
                :key="one.name"
                class="kind"
                role="tab"
                :aria-selected="one.name === list.name"
                @click="chosen = one.name"
            >
                {{ one.title }}
            </button>
        </div>
        <ol class="tracks" role="tabpanel">
            <li
                v-for="(track, index) in shown"
                :key="track.id"
                :class="{ now: player.current?.id === track.id }"
                data-tv-box
                data-tv-hold
                @tv-hold="menuOf = track.id"
            >
                <!-- The whole line plays, and the rest of the list after it. -->
                <div class="track" @click="play(track)">
                    <button class="number" :aria-label="t('Play')">
                        <Play class="go" :size="14" fill="currentColor" />
                        <span class="digit">{{ index + 1 }}</span>
                    </button>
                    <span class="thumb">
                        <CoverImage :id="track.parentId ?? track.id" :picture="track.cover" :blur="track.coverBlur" :ratio="1" :width="40" />
                    </span>
                    <span class="names">
                        <span class="name">{{ track.title }}</span>
                        <span class="by">
                            <span v-if="list.name === 'highestRated' && stars(track)" class="stars" :aria-label="`${stars(track)} / 5`">
                                <Star v-for="star in 5" :key="star" :size="11" :fill="star <= stars(track) ? 'currentColor' : 'none'" />
                            </span>
                            <RouterLink v-if="track.parentId" class="to" :tabindex="tv ? -1 : undefined" :to="{ name: 'item', params: { id: track.parentId } }" @click.stop>
                                {{ track.parentTitle }}
                            </RouterLink>
                            <template v-else>{{ track.parentTitle }}</template>
                        </span>
                    </span>
                    <span v-if="list.name === 'mostPlayed'" class="time plays"><Play :size="11" fill="currentColor" /> {{ track.viewCount }}</span>
                    <span v-else class="time">{{ track.durationMs ? clock(track.durationMs) : "" }}</span>
                </div>
                <DropdownMenuRoot :open="menuOf === track.id" @update:open="(open) => (menuOf = open ? track.id : undefined)">
                    <DropdownMenuTrigger class="icon-button menu-of" :tabindex="tv ? -1 : undefined" :aria-label="t('More')">
                        <EllipsisVertical :size="16" />
                    </DropdownMenuTrigger>
                    <DropdownMenuPortal>
                        <!-- On a television beside what it is of, which stays in view. -->
                        <DropdownMenuContent class="menu" :side="tv ? 'left' : 'bottom'" :align="tv ? 'start' : 'end'" :side-offset="tv ? 12 : 4">
                            <ItemMenu :item="track" @changed="emit('changed')" />
                        </DropdownMenuContent>
                    </DropdownMenuPortal>
                </DropdownMenuRoot>
            </li>
        </ol>
        <button v-if="list.tracks.length > few" class="more" :aria-expanded="whole" @click="whole = !whole">
            {{ whole ? t("Less") : t("More") }}
        </button>
    </section>
</template>

<style scoped>
.of-artist {
    margin-top: var(--gap-5);
}

.kinds {
    display: flex;
    width: fit-content;
    max-width: calc(100% - 2 * var(--page-pad));
    margin: 0 var(--page-pad) var(--gap-3);
    padding: 3px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    overflow-x: auto;
}

.kind {
    display: inline-flex;
    align-items: center;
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

.kind[aria-selected="true"] {
    background: var(--accent);
    color: var(--on-accent);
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
    border-radius: 6px;
    overflow: hidden;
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
    display: flex;
    align-items: center;
    gap: var(--gap-2);
    color: var(--text-dim);
    font-size: var(--text-xs);
}

.to:hover {
    color: var(--text);
    text-decoration: underline;
}

.stars {
    display: inline-flex;
    gap: 1px;
    color: var(--accent);
}

.time {
    flex: none;
    color: var(--text-dim);
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
}

.plays {
    display: inline-flex;
    align-items: center;
    gap: 4px;
}

.more {
    margin: var(--gap-2) var(--page-pad) 0;
    color: var(--accent);
    font-weight: 600;
    font-size: var(--text-s);
}

:root[data-tv] .kind {
    min-height: 2.75rem;
    font-size: var(--text-m);
}

/* With a remote the whole line shows that it is on it. */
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

:root[data-tv] .menu-of {
    visibility: hidden;
}

:root[data-tv] .more {
    min-height: 2.75rem;
    padding: 0 var(--gap-3);
    margin-inline: calc(var(--page-pad) - var(--gap-3));
    font-size: var(--text-m);
}
</style>
