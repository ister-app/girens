<script setup lang="ts">
// Where playback is, to drag it elsewhere.
import { ref, watch } from "vue";
import { SliderRange, SliderRoot, SliderThumb, SliderTrack } from "reka-ui";
import { clock } from "@/core/format";
import { tv } from "@/core/tv";
import { t } from "@/i18n";

const props = defineProps<{ positionMs: number; durationMs: number; times?: boolean }>();
const emit = defineEmits<{ seek: [positionMs: number] }>();

/** While dragging, what the thumb shows instead of where playback is. */
const dragged = ref<number>();
const shown = ref([0]);

watch(
    () => [props.positionMs, dragged.value] as const,
    ([position, drag]) => {
        shown.value = [drag ?? position];
    },
    { immediate: true },
);

function commit(value: number[]): void {
    dragged.value = undefined;
    emit("seek", value[0]);
}

/** With a remote the arrows on the bar move as far as they do elsewhere, not a second. */
function key(event: KeyboardEvent): void {
    if (!tv.value) return;
    const by = event.key === "ArrowLeft" ? -10_000 : event.key === "ArrowRight" ? 30_000 : 0;
    if (!by) return;
    event.preventDefault();
    event.stopPropagation();
    emit("seek", Math.min(Math.max(0, props.positionMs + by), Math.max(0, props.durationMs - 1000)));
}
</script>

<template>
    <div class="seek" @keydown.capture="key">
        <span v-if="times" class="time">{{ clock(dragged ?? positionMs) }}</span>
        <SliderRoot
            class="slider"
            data-tv-box
            :model-value="shown"
            :max="Math.max(durationMs, 1)"
            :step="1000"
            :disabled="durationMs <= 0"
            @update:model-value="(value) => (dragged = value?.[0])"
            @value-commit="commit"
        >
            <SliderTrack class="track"><SliderRange class="range" /></SliderTrack>
            <SliderThumb class="thumb" :aria-label="t('Position')" />
        </SliderRoot>
        <span v-if="times" class="time">{{ clock(durationMs) }}</span>
    </div>
</template>

<style scoped>
.seek {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-width: 0;
}

.time {
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    color: var(--text-dim);
    min-width: 4ch;
    text-align: center;
}

.slider {
    position: relative;
    flex: 1;
    display: flex;
    align-items: center;
    height: 20px;
    touch-action: none;
    user-select: none;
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
    background: var(--accent);
}

.thumb {
    display: block;
    width: 14px;
    height: 14px;
    border-radius: 50%;
    background: var(--accent);
    scale: 0;
    transition: scale var(--quick) var(--ease);
}

.slider:hover .thumb,
.thumb:focus-visible {
    scale: 1;
}

@media (hover: none) {
    .thumb {
        scale: 1;
    }
}

:root[data-tv] .slider {
    height: 1.5rem;
}

:root[data-tv] .track {
    height: 0.375rem;
}

/* Always there: the remote has to find it. */
:root[data-tv] .thumb {
    width: 1.125rem;
    height: 1.125rem;
    scale: 1;
}

:root[data-tv] .thumb:focus {
    scale: 1;
    border-radius: 50%;
    outline-offset: 0.1875rem;
}
</style>
