<script setup lang="ts">
// A text as a QR code, dark on white whatever the theme: a camera reads it that way.
import { computed } from "vue";
import { encode } from "uqr";

const props = defineProps<{ text: string; label: string }>();
const code = computed(() => encode(props.text, { ecc: "M", border: 4 }));
/** All dark squares as one shape, so that no lines show between them. */
const squares = computed(() =>
    code.value.data.map((row, y) => row.map((dark, x) => (dark ? `M${x} ${y}h1v1h-1z` : "")).join("")).join(""),
);
</script>

<template>
    <svg class="qr" :viewBox="`0 0 ${code.size} ${code.size}`" shape-rendering="crispEdges" role="img" :aria-label="label">
        <rect width="100%" height="100%" fill="#fff" />
        <path :d="squares" fill="#000" />
    </svg>
</template>

<style scoped>
.qr {
    display: block;
    border-radius: var(--radius);
}
</style>
