<script setup lang="ts">
// The place of a tile that is not there yet, as large as the tile will be.
import { tv } from "@/core/tv";

defineProps<{ shape?: "poster" | "square" | "wide"; round?: boolean; plain?: boolean }>();
</script>

<template>
    <!-- With a remote one can walk over it, or it would stand still at the edge of what is there. -->
    <div class="bone-tile" :tabindex="tv ? 0 : undefined" :aria-hidden="tv ? undefined : 'true'">
        <div class="bone picture" :class="[shape ?? 'poster', { round }]" />
        <div class="text">
            <div class="title"><span class="bone">&nbsp;</span></div>
            <div v-if="!plain" class="subtitle"><span class="bone">&nbsp;</span></div>
        </div>
    </div>
</template>

<style scoped>
.bone-tile {
    min-width: 0;
}

.picture {
    border-radius: var(--radius);
}

.picture::before {
    content: "";
    display: block;
    padding-top: 150%;
}

.picture.square::before {
    padding-top: 100%;
}

.picture.wide::before {
    padding-top: 56.25%;
}

.picture.round {
    border-radius: 50%;
}

.text {
    padding: var(--gap-2) 2px 0;
}

.title {
    font-size: var(--text-s);
    line-height: 1.3;
}

.subtitle {
    font-size: var(--text-xs);
}

.title .bone,
.subtitle .bone {
    display: inline-block;
    width: 80%;
    line-height: 1;
}

.subtitle .bone {
    width: 45%;
}
</style>
