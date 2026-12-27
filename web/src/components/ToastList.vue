<script setup lang="ts">
import { useToasts } from "@/stores/toasts";

const toasts = useToasts();
</script>

<template>
    <div class="toasts" role="status" aria-live="polite">
        <TransitionGroup name="toast">
            <button
                v-for="toast in toasts.toasts"
                :key="toast.id"
                class="toast"
                @click="toasts.dismiss(toast.id)"
            >
                {{ toast.text }}
            </button>
        </TransitionGroup>
    </div>
</template>

<style scoped>
.toasts {
    position: fixed;
    z-index: 90;
    inset: auto 0 calc(var(--player-height) + var(--gap-4)) 0;
    display: grid;
    justify-items: center;
    gap: var(--gap-2);
    pointer-events: none;
    padding-inline: var(--gap-4);
}

.toast {
    pointer-events: auto;
    max-width: 520px;
    padding: var(--gap-3) var(--gap-4);
    border-radius: var(--radius);
    background: var(--text);
    color: var(--bg);
    font-weight: 600;
    font-size: var(--text-s);
    box-shadow: var(--shadow);
    text-align: start;
}

.toast-enter-active,
.toast-leave-active {
    transition: opacity 180ms var(--ease), transform 180ms var(--ease);
}

.toast-enter-from,
.toast-leave-to {
    opacity: 0;
    transform: translate(0, 10px);
}
</style>
