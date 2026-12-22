<script setup lang="ts">
import { Server } from "@lucide/vue";
import type { ServerChoice } from "@/core/bridge";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import StagePage from "@/components/StagePage.vue";

defineProps<{ servers: ServerChoice[] }>();
const session = useSession();
</script>

<template>
    <StagePage :title="t('Choose a server')">
        <ul class="list">
            <li v-for="server in servers" :key="server.id">
                <button class="row" :disabled="session.busy" @click="session.connect(server.id)">
                    <Server :size="22" />
                    <span class="name">{{ server.name }}</span>
                    <span v-if="!server.owned" class="tag">{{ t("Shared") }}</span>
                </button>
            </li>
        </ul>
    </StagePage>
</template>

<style scoped>
.list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--gap-2);
}

.row {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    width: 100%;
    min-height: 56px;
    padding: 0 var(--gap-4);
    border-radius: var(--radius);
    background: var(--surface-2);
    text-align: start;
}

.row:hover:not(:disabled) {
    background: var(--surface-3);
}

.name {
    flex: 1;
    font-weight: 600;
}

.tag {
    font-size: var(--text-xs);
    color: var(--text-dim);
}
</style>
