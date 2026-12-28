<script setup lang="ts">
// The episodes of a season, one under the other: a still, what it is
// called and how far the user is in it.
import { ref } from "vue";
import { useRouter } from "vue-router";
import { DropdownMenuContent, DropdownMenuItem, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from "reka-ui";
import { Check, EllipsisVertical, Info, Play } from "@lucide/vue";
import type { Item } from "@/core/bridge";
import { length, progressOf } from "@/core/format";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import CoverImage from "./CoverImage.vue";
import ItemMenu from "./ItemMenu.vue";

defineProps<{
    items: Item[];
    /** How many places to hold while the episodes are not there yet. */
    waiting?: number;
}>();
const emit = defineEmits<{ changed: [] }>();
const player = usePlayer();
const router = useRouter();
// With a remote an episode is one thing to go to: OK plays it, and holding
// OK opens its menu, which also leads to its page.
const menuOf = ref<string>();
</script>

<template>
    <ol v-if="!items.length && waiting" class="episodes" aria-busy="true">
        <li v-for="place in waiting" :key="place" class="place" aria-hidden="true">
            <span class="still"><span class="picture" /></span>
            <span class="text">
                <span class="line" />
                <span class="line short" />
            </span>
        </li>
    </ol>
    <ol v-else class="episodes">
        <li
            v-for="episode in items"
            :key="episode.id"
            :class="{ now: player.current?.id === episode.id }"
            data-tv-box
            data-tv-hold
            @tv-hold="menuOf = episode.id"
        >
            <button class="still" :aria-label="t('Play')" @click="player.play(episode)">
                <CoverImage
                    :id="episode.id"
                    :picture="episode.still ?? episode.cover"
                    :blur="episode.stillBlur ?? episode.coverBlur"
                    :ratio="16 / 9"
                    :width="200"
                />
                <span class="go"><Play :size="20" fill="currentColor" /></span>
                <span v-if="progressOf(episode) !== undefined" class="progress">
                    <span :style="{ width: `${progressOf(episode)! * 100}%` }" />
                </span>
            </button>
            <RouterLink class="text" :tabindex="tv ? -1 : undefined" :to="{ name: 'item', params: { id: episode.id } }">
                <span class="title">
                    <template v-if="episode.index != null">{{ episode.index }}. </template>{{ episode.title }}
                </span>
                <span class="facts">
                    {{ [length(episode.durationMs), episode.originallyAvailableAt?.slice(0, 10)].filter(Boolean).join(" · ") }}
                </span>
                <span v-if="episode.summary" class="summary">{{ episode.summary }}</span>
            </RouterLink>
            <Check v-if="episode.watched" class="seen" :size="18" :stroke-width="3" :aria-label="t('Played')" />
            <DropdownMenuRoot :open="menuOf === episode.id" @update:open="(open) => (menuOf = open ? episode.id : undefined)">
                <DropdownMenuTrigger class="icon-button more" :tabindex="tv ? -1 : undefined" :aria-label="t('More')"><EllipsisVertical :size="18" /></DropdownMenuTrigger>
                <DropdownMenuPortal>
                    <!-- On a television beside what it is of, which stays in view. -->
                <DropdownMenuContent class="menu" :side="tv ? 'right' : 'bottom'" :align="tv ? 'start' : 'end'" :side-offset="tv ? 12 : 4">
                        <DropdownMenuItem v-if="tv" class="menu-item" @select="router.push({ name: 'item', params: { id: episode.id } })">
                            <Info :size="18" /> {{ t("Details") }}
                        </DropdownMenuItem>
                        <ItemMenu :item="episode" @changed="emit('changed')" />
                    </DropdownMenuContent>
                </DropdownMenuPortal>
            </DropdownMenuRoot>
        </li>
    </ol>
</template>

<style scoped>
.episodes {
    list-style: none;
    margin: 0;
    padding: 0 calc(var(--page-pad) - var(--gap-2));
}

li {
    display: flex;
    align-items: center;
    gap: var(--gap-4);
    padding: var(--gap-2);
    border-radius: var(--radius);
}

li:hover {
    background: var(--surface);
}

.still {
    position: relative;
    flex: none;
    width: 176px;
    border-radius: var(--radius);
}

/* A place kept for an episode: as large as one. */
.place:hover {
    background: none;
}

.picture {
    display: block;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
    background: var(--surface-2);
}

.line {
    height: 12px;
    width: min(320px, 60%);
    border-radius: 4px;
    background: var(--surface-2);
}

.line.short {
    width: min(140px, 30%);
    margin-top: 6px;
}

.go {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    border-radius: var(--radius);
    background: rgb(0 0 0 / 0.45);
    color: #fff;
    opacity: 0;
    transition: opacity var(--quick) var(--ease);
}

.still:hover .go,
.still:focus-visible .go {
    opacity: 1;
}

.progress {
    position: absolute;
    inset: auto 6px 6px;
    height: 4px;
    border-radius: 2px;
    background: rgb(0 0 0 / 0.55);
    overflow: hidden;
}

.progress span {
    display: block;
    height: 100%;
    background: var(--accent);
}

.text {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
    align-self: stretch;
    align-content: center;
}

.title {
    font-weight: 650;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.now .title {
    color: var(--accent);
}

.facts {
    font-size: var(--text-s);
    color: var(--text-dim);
}

.summary {
    font-size: var(--text-s);
    color: var(--text-dim);
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    max-width: 80ch;
}

.seen {
    flex: none;
    color: var(--accent);
}

/* With a remote the whole line shows that it is on it. */
:root[data-tv] .still {
    width: 11rem;
}

:root[data-tv] .still:focus {
    outline: none;
}

:root[data-tv] li:focus-within {
    background: var(--surface-3);
    box-shadow: 0 0 0 0.1875rem var(--ring);
}

:root[data-tv] li:focus-within .go {
    opacity: 1;
}

:root[data-tv] .more {
    visibility: hidden;
}

:root[data-tv] .progress {
    inset: auto 0.5rem 0.5rem;
    height: 0.3125rem;
}

@media (max-width: 700px) {
    li {
        gap: var(--gap-3);
    }

    .still {
        width: 112px;
    }

    .summary {
        display: none;
    }
}
</style>
