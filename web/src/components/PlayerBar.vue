<script setup lang="ts">
// What plays, at the bottom of every page.
import { computed } from "vue";
import { ChevronUp, LoaderCircle, Pause, Play, SkipBack, SkipForward, Square } from "@lucide/vue";
import { subtitleOf } from "@/core/format";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import CoverImage from "./CoverImage.vue";
import SeekBar from "./SeekBar.vue";
import VolumeControl from "./VolumeControl.vue";

const player = usePlayer();
const item = computed(() => player.playing!.item);
</script>

<template>
    <footer class="bar" :aria-label="t('Player')">
        <button class="now" :aria-label="t('Open the player')" @click="player.open = true">
            <div class="art">
                <CoverImage
                    :id="item.id"
                    :picture="item.cover ?? item.still"
                    :blur="item.coverBlur"
                    :ratio="1"
                    :width="56"
                />
            </div>
            <div class="text">
                <div class="title">{{ item.title }}</div>
                <div class="subtitle">{{ subtitleOf(item) }}</div>
            </div>
            <ChevronUp class="up" :size="18" />
        </button>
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
            <VolumeControl />
            <button class="icon-button" :aria-label="t('Stop')" @click="player.stop()">
                <Square :size="18" fill="currentColor" />
            </button>
        </div>
    </footer>
</template>

<style scoped>
.bar {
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
    text-align: start;
    border-radius: var(--radius);
    padding: 4px;
}

.now:hover {
    background: var(--surface-2);
}

.art {
    flex: none;
    width: 52px;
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
    font-weight: 650;
    font-size: var(--text-s);
}

.subtitle {
    font-size: var(--text-xs);
    color: var(--text-dim);
}

.up {
    flex: none;
    color: var(--text-faint);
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
    transition: scale var(--quick) var(--ease);
}

.main:hover {
    scale: 1.06;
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

@media (max-width: 860px) {
    .bar {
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
