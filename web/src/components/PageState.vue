<script setup lang="ts">
// What a page shows while it has nothing yet: that it waits, or what failed.
import { CircleAlert, LoaderCircle } from "@lucide/vue";
import { t } from "@/i18n";

defineProps<{ loading?: boolean; error?: string; empty?: string }>();
defineEmits<{ retry: [] }>();
</script>

<template>
    <div class="state" :aria-busy="loading">
        <LoaderCircle v-if="loading" class="spin" :size="32" />
        <template v-else-if="error">
            <CircleAlert :size="32" />
            <p>{{ error }}</p>
            <button class="button" @click="$emit('retry')">{{ t("Try again") }}</button>
        </template>
        <p v-else-if="empty">{{ empty }}</p>
    </div>
</template>

<style scoped>
.state {
    display: grid;
    justify-items: center;
    gap: var(--gap-3);
    padding: var(--gap-7) var(--gap-5);
    color: var(--text-dim);
    text-align: center;
}
</style>
