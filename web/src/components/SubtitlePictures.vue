<script setup lang="ts">
// Subtitles that are pictures (of a disc), laid over the video where the
// stream says. The core tells which ones show now.
import type { SubtitlePictures } from "@/core/bridge";

defineProps<{ pictures: SubtitlePictures }>();
</script>

<template>
    <svg
        class="pictures"
        :viewBox="`0 0 ${pictures.canvasWidth} ${pictures.canvasHeight}`"
        preserveAspectRatio="xMidYMid meet"
        aria-hidden="true"
    >
        <svg
            v-for="(one, index) in pictures.pictures"
            :key="index"
            :x="one.x"
            :y="one.y"
            :width="one.width"
            :height="one.height"
            :viewBox="`${one.sheetX} ${one.sheetY} ${one.width} ${one.height}`"
        >
            <image :href="one.sheetUrl" />
        </svg>
    </svg>
</template>

<style scoped>
.pictures {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    pointer-events: none;
}
</style>
