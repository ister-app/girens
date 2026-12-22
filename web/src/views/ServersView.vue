<script setup lang="ts">
import { Plus, Trash2 } from "@lucide/vue";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import StagePage from "@/components/StagePage.vue";

const session = useSession();

function kind(name: string): string {
    return name === "ister" ? "Ister" : "Plex";
}
</script>

<template>
    <StagePage :title="t('Accounts')">
        <ul class="list">
            <li v-for="account in session.accounts" :key="account.id" class="entry">
                <button class="row" @click="session.openAccount(account)">
                    <span
                        class="dot"
                        :class="{
                            on: session.reachable[account.id] === true,
                            off: session.reachable[account.id] === false,
                        }"
                    />
                    <span class="name">
                        {{ account.name }}
                        <small>{{ account.serverUrl ?? "plex.tv" }} · {{ kind(account.kind) }}</small>
                    </span>
                </button>
                <button
                    class="icon-button"
                    :aria-label="t('Sign out')"
                    :title="t('Sign out')"
                    @click="session.removeAccount(account)"
                >
                    <Trash2 :size="18" />
                </button>
            </li>
        </ul>
        <button class="button" @click="session.addServer()">
            <Plus :size="18" /> {{ t("Add an account") }}
        </button>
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

.entry {
    display: flex;
    align-items: center;
    gap: var(--gap-1);
    border-radius: var(--radius);
    background: var(--surface-2);
    padding-inline-end: var(--gap-2);
}

.row {
    flex: 1;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 60px;
    padding: 0 var(--gap-4);
    text-align: start;
    border-radius: var(--radius);
}

.row:hover {
    background: var(--surface-3);
}

.dot {
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--text-faint);
}

.dot.on {
    background: var(--ok);
}

.dot.off {
    background: var(--danger);
}

.name {
    display: grid;
    font-weight: 600;
}

small {
    font-weight: 400;
    color: var(--text-dim);
    font-size: var(--text-xs);
}
</style>
