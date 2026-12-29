<script setup lang="ts">
// An item as a tile: its picture, what it is called, and how far the user is.
import { computed, ref } from "vue";
import { DropdownMenuContent, DropdownMenuPortal, DropdownMenuRoot, DropdownMenuTrigger } from "reka-ui";
import { Check, EllipsisVertical, Play } from "@lucide/vue";
import type { Item } from "@/core/bridge";
import { progressOf, shapeOf } from "@/core/format";
import { remoteOn, tv } from "@/core/tv";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import CoverImage from "./CoverImage.vue";
import ItemMenu from "./ItemMenu.vue";
import ItemSubtitle from "./ItemSubtitle.vue";

const props = defineProps<{
    item: Item;
    /** Shows the still of an episode, wide, instead of the poster of its show. */
    wide?: boolean;
    /** Leaves out the line under the title. */
    plain?: boolean;
    /** The picture alone: a page that tells about what the remote is on names it there. */
    bare?: boolean;
}>();
const emit = defineEmits<{ changed: [] }>();

const player = usePlayer();
// With a remote the menu of a tile opens by holding OK on it.
const menu = ref(false);
// Only what has a still is shown wide; an album among episodes stays square.
const shape = computed(() =>
    props.wide && ["episode", "movie", "clip", "show", "season"].includes(props.item.kind)
        ? "wide"
        : shapeOf(props.item),
);
const ratio = computed(() => (shape.value === "poster" ? 2 / 3 : shape.value === "square" ? 1 : 16 / 9));
const picture = computed(() =>
    shape.value === "wide" ? (props.item.still ?? props.item.art ?? props.item.cover) : props.item.cover,
);
const blur = computed(() =>
    shape.value === "wide" ? (props.item.stillBlur ?? props.item.artBlur) : props.item.coverBlur,
);
const progress = computed(() => progressOf(props.item));
const playsNow = computed(() => player.current?.id === props.item.id);
const opens = computed(() => {
    // A chapter stands for its book, which is what it opens: a book is
    // taken as a whole.
    if (props.item.id.startsWith("chapter-") && props.item.parentId) {
        return { name: "item", params: { id: props.item.parentId } };
    }
    return props.item.kind === "track" ? undefined : { name: "item", params: { id: props.item.id } };
});

function activate(event: MouseEvent): void {
    // A track has no page of its own: it plays.
    if (!opens.value) {
        event.preventDefault();
        player.play(props.item);
    }
}
</script>

<template>
    <article
        class="tile"
        :class="[shape, { now: playsNow, bare }]"
        data-tv-hold
        @tv-hold="menu = true"
        @focusin="remoteOn = item"
    >
        <component
            :is="opens ? 'RouterLink' : 'button'"
            :to="opens"
            class="open"
            :aria-label="item.title"
            @click="activate"
        >
            <CoverImage
                :id="item.id"
                :picture="picture"
                :blur="blur"
                :ratio="ratio"
                :width="shape === 'wide' ? 300 : 180"
                :alt="bare ? item.title : ''"
                :round="item.kind === 'artist'"
            >
                <!-- No picture to know it by: its name, then. -->
                <span v-if="bare" class="named">{{ item.title }}</span>
            </CoverImage>
            <span v-if="progress !== undefined" class="progress">
                <span :style="{ width: `${progress * 100}%` }" />
            </span>
            <span v-if="item.watched && item.kind !== 'artist'" class="watched" :title="t('Played')">
                <Check :size="12" :stroke-width="3.5" />
            </span>
        </component>
        <button
            v-if="item.kind !== 'photo' && !tv"
            class="play"
            :style="{ marginTop: `calc(${100 / ratio}% - 52px)` }"
            :aria-label="t('Play')"
            @click.stop="player.play(item)"
        >
            <Play :size="20" fill="currentColor" />
        </button>
        <DropdownMenuRoot v-model:open="menu">
            <DropdownMenuTrigger class="more" :tabindex="tv ? -1 : undefined" :aria-label="t('More')">
                <EllipsisVertical :size="18" />
            </DropdownMenuTrigger>
            <DropdownMenuPortal>
                <!-- On a television beside what it is of, which stays in view. -->
                <DropdownMenuContent class="menu" :side="tv ? 'right' : 'bottom'" :align="tv ? 'start' : 'end'" :side-offset="tv ? 12 : 4">
                    <ItemMenu :item="item" @changed="emit('changed')"><slot name="menu" /></ItemMenu>
                </DropdownMenuContent>
            </DropdownMenuPortal>
        </DropdownMenuRoot>
        <div v-if="!bare" class="text">
            <div class="title" :title="item.title">{{ item.title }}</div>
            <div v-if="!plain" class="subtitle"><ItemSubtitle :item="item" passed /></div>
        </div>
    </article>
</template>

<style scoped>
.tile {
    position: relative;
    min-width: 0;
}

.open {
    position: relative;
    display: block;
    width: 100%;
    border-radius: var(--radius);
    transition: transform var(--quick) var(--ease);
}

.tile:hover .open {
    transform: translateY(-2px);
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

.watched {
    position: absolute;
    top: 6px;
    inset-inline-start: 6px;
    display: grid;
    place-items: center;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
}

.play,
.more {
    position: absolute;
    display: grid;
    place-items: center;
    border-radius: 50%;
    opacity: 0;
    transition: opacity var(--quick) var(--ease), transform var(--quick) var(--ease);
}

.play {
    width: 44px;
    height: 44px;
    inset-inline-start: 8px;
    /* Over the lower corner of the picture, whatever stands below it:
       the margin that puts it there follows the shape of the picture. */
    top: 0;
    background: var(--accent);
    color: var(--on-accent);
    box-shadow: var(--shadow);
}

.play:hover {
    transform: scale(1.08);
}

.more {
    width: 32px;
    height: 32px;
    top: 6px;
    inset-inline-end: 6px;
    background: rgb(0 0 0 / 0.6);
    color: #fff;
}

.tile:hover .play,
.tile:hover .more,
.play:focus-visible,
.more:focus-visible,
.more[data-state="open"] {
    opacity: 1;
}

@media (hover: none) {
    .play {
        display: none;
    }
    .more {
        opacity: 1;
    }
}

.text {
    padding: var(--gap-2) 2px 0;
}

.title {
    font-weight: 600;
    font-size: var(--text-s);
    line-height: 1.3;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.now .title {
    color: var(--accent);
}

.subtitle {
    font-size: var(--text-xs);
    color: var(--text-dim);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.round .title,
.tile:has(.cover.round) .text {
    text-align: center;
}

.named {
    padding: var(--gap-3);
    font-weight: 650;
    text-align: center;
    color: var(--text-dim);
}

/* With a remote: the tile it is on is larger and has a rim. Its menu
   opens by holding OK, so the button for it only says where it comes. */
:root[data-tv] .open {
    transition: transform var(--quick) var(--ease), box-shadow var(--quick) var(--ease);
}

:root[data-tv] .tile:hover .open {
    transform: none;
}

:root[data-tv][data-tv-pointing] .tile .open:hover,
:root[data-tv] .open:focus {
    outline: none;
    transform: scale(1.06);
    box-shadow: 0 0 0 0.1875rem var(--ring), var(--shadow);
    z-index: 1;
}

:root[data-tv] .more {
    visibility: hidden;
}

:root[data-tv] .progress {
    inset: auto 0.5rem 0.5rem;
    height: 0.3125rem;
}

:root[data-tv] .watched {
    width: 1.5rem;
    height: 1.5rem;
}

:root[data-tv] .text {
    padding-top: 0.75rem;
}
</style>
