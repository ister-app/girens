<script setup lang="ts">
import { computed } from "vue";
import { SliderRange, SliderRoot, SliderThumb, SliderTrack } from "reka-ui";
import { Volume1, Volume2, VolumeX } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";

const player = usePlayer();
const muted = computed(() => player.state?.muted ?? false);
const volume = computed(() => player.state?.volume ?? 100);

function set(value: number[] | undefined): void {
    if (!value) return;
    player.act(async () => {
        await bridge().setVolume(Math.round(value[0]));
        await player.refresh();
    });
}

function toggle(): void {
    player.act(async () => {
        await bridge().setMuted(!muted.value);
        await player.refresh();
    });
}
</script>

<template>
    <div class="volume">
        <button class="icon-button" :aria-label="t('Mute')" :aria-pressed="muted" @click="toggle">
            <VolumeX v-if="muted || volume === 0" :size="20" />
            <Volume1 v-else-if="volume < 50" :size="20" />
            <Volume2 v-else :size="20" />
        </button>
        <SliderRoot class="slider"
            data-tv-box :model-value="[muted ? 0 : volume]" :max="100" @update:model-value="set">
            <SliderTrack class="track"><SliderRange class="range" /></SliderTrack>
            <SliderThumb class="thumb" :aria-label="t('Volume')" />
        </SliderRoot>
    </div>
</template>

<style scoped>
.volume {
    display: flex;
    align-items: center;
}

.slider {
    position: relative;
    display: flex;
    align-items: center;
    width: 96px;
    height: 20px;
    touch-action: none;
    cursor: pointer;
}

.track {
    position: relative;
    flex: 1;
    height: 4px;
    border-radius: 2px;
    background: rgb(128 128 128 / 0.4);
    background: color-mix(in oklab, currentColor 22%, transparent);
    overflow: hidden;
}

.range {
    position: absolute;
    height: 100%;
    background: currentColor;
}

.thumb {
    display: block;
    width: 12px;
    height: 12px;
    border-radius: 50%;
    background: currentColor;
}
</style>
