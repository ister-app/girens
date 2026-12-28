<script setup lang="ts">
// What plays, at the bottom of every page.
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { Cast, ChevronUp, LoaderCircle, Pause, Play, SkipBack, SkipForward, Square } from "@lucide/vue";
import { showVideo } from "@/core/player-engine";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useRemote } from "@/stores/remote";
import CoverImage from "./CoverImage.vue";
import ItemSubtitle from "./ItemSubtitle.vue";
import SeekBar from "./SeekBar.vue";
import VolumeControl from "./VolumeControl.vue";

const player = usePlayer();
const remote = useRemote();
const item = computed(() => player.playing!.item);
const video = computed(() => player.playing!.video);
const screen = ref<HTMLElement>();

/** A video goes on small in the bar, where its cover would be. */
function place(): void {
    showVideo(video.value ? screen.value : undefined);
}

onMounted(place);
watch(video, place, { flush: "post" });
onBeforeUnmount(() => showVideo(undefined));
</script>

<template>
    <footer class="playing-bar" data-tv-group :aria-label="t('Player')">
        <div class="now">
            <button ref="screen" class="art" :class="{ video }" tabindex="-1" aria-hidden="true" @click="player.open = true">
                <CoverImage
                    v-if="!video"
                    :id="item.id"
                    :picture="item.cover ?? item.still"
                    :blur="item.coverBlur"
                    :ratio="1"
                    :width="56"
                />
            </button>
            <div class="text">
                <button class="title" @click="player.open = true">{{ item.title }}</button>
                <!-- Where it plays tells more than what it is of, while that is not here. -->
                <div v-if="remote.elsewhere" class="subtitle there">
                    <Cast :size="12" /> {{ t("Playing on {name}", { name: remote.elsewhere }) }}
                </div>
                <div v-else class="subtitle"><ItemSubtitle :item="item" /></div>
            </div>
            <button class="icon-button up" :aria-label="t('Open the player')" @click="player.open = true">
                <ChevronUp :size="18" />
            </button>
        </div>
        <div class="middle">
            <div class="buttons">
                <button
                    class="icon-button"
                    :aria-label="t('Previous')"
                    :disabled="!player.state?.hasPrevious"
                    @click="player.previous()"
                >
                    <SkipBack :size="20" fill="currentColor" />
                </button>
                <button
                    class="main"
                    data-tv-start
                    :aria-label="player.playing!.paused ? t('Play') : t('Pause')"
                    @click="player.playPause()"
                >
                    <LoaderCircle v-if="player.playing!.loading" class="spin" :size="22" />
                    <Play v-else-if="player.playing!.paused" :size="22" fill="currentColor" />
                    <Pause v-else :size="22" fill="currentColor" />
                </button>
                <button
                    class="icon-button"
                    :aria-label="t('Next')"
                    :disabled="!player.state?.hasNext"
                    @click="player.next()"
                >
                    <SkipForward :size="20" fill="currentColor" />
                </button>
            </div>
            <SeekBar
                class="seek"
                times
                :position-ms="player.playing!.positionMs"
                :duration-ms="player.durationMs"
                @seek="player.seekTo"
            />
        </div>
        <div class="end">
            <VolumeControl v-if="!tv" />
            <button class="icon-button" :aria-label="t('Stop')" @click="player.stop()">
                <Square :size="18" fill="currentColor" />
            </button>
        </div>
    </footer>
</template>

<style scoped>
.playing-bar {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1.4fr) minmax(0, 1fr);
    align-items: center;
    gap: var(--gap-4);
    min-height: var(--player-height);
    padding: var(--gap-2) var(--gap-4);
    background: var(--surface);
    border-top: 1px solid var(--line);
}

.now {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-width: 0;
}

.art {
    flex: none;
    width: 52px;
}

.art.video {
    width: auto;
    height: 52px;
    aspect-ratio: 16 / 9;
    overflow: hidden;
    border-radius: var(--radius);
}

.text {
    min-width: 0;
}

.title,
.subtitle {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.title {
    display: block;
    max-width: 100%;
    text-align: start;
    font-weight: 650;
    font-size: var(--text-s);
}

.title:hover {
    text-decoration: underline;
}

.subtitle {
    font-size: var(--text-xs);
    color: var(--text-dim);
}

.there {
    color: var(--accent);
}

.there svg {
    vertical-align: -1px;
}

.up {
    flex: none;
}

.middle {
    display: grid;
    gap: 2px;
    min-width: 0;
}

.buttons {
    display: flex;
    justify-content: center;
    align-items: center;
    gap: var(--gap-2);
}

.main {
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--text);
    color: var(--bg);
    transition: transform var(--quick) var(--ease);
}

.main:hover {
    transform: scale(1.06);
}

.main .spin {
    color: inherit;
}

.end {
    display: flex;
    justify-content: flex-end;
    align-items: center;
    gap: var(--gap-1);
}

/* On a television. */
:root[data-tv] .art {
    width: 3.25rem;
}

:root[data-tv] .art.video {
    width: auto;
    height: 3.25rem;
}

:root[data-tv] .main {
    width: 2.75rem;
    height: 2.75rem;
}

:root[data-tv] .main:focus {
    border-radius: 50%;
    outline-offset: 0.25rem;
}

:root[data-tv] .title:focus {
    outline-offset: 0.25rem;
}

@media (max-width: 860px) {
    .playing-bar {
        grid-template-columns: minmax(0, 1fr) auto;
        position: relative;
        padding-bottom: var(--gap-3);
    }

    .end,
    .up,
    .buttons .icon-button:first-child {
        display: none;
    }

    .middle {
        display: contents;
    }

    .seek {
        position: absolute;
        inset: auto var(--gap-2) -6px;
    }

    .seek :deep(.time) {
        display: none;
    }
}
</style>
