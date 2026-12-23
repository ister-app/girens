<script setup lang="ts">
import { Check, Plus, Trash2 } from "@lucide/vue";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import StagePage from "@/components/StagePage.vue";

const session = useSession();

function kind(name: string): string {
    return name === "ister" ? "Ister" : name === "jellyfin" ? "Jellyfin" : "Plex";
}
</script>

<template>
    <StagePage :title="t('Accounts')">
        <ul class="list">
            <li v-for="account in session.accounts" :key="account.id" class="entry" :class="{ current: account.active }">
                <button class="row" :aria-current="account.active || undefined" @click="session.openAccount(account)">
                    <span
                        class="dot"
                        :class="{
                            on: session.reachable[account.id] === true,
                            off: session.reachable[account.id] === false,
                        }"
                        :title="
                            session.reachable[account.id] === undefined
                                ? undefined
                                : session.reachable[account.id]
                                  ? t('Reachable')
                                  : t('Not reachable')
                        "
                    />
                    <span class="name">
                        {{ account.name }}
                        <small>{{ account.serverUrl ?? "plex.tv" }} · {{ kind(account.kind) }}</small>
                    </span>
                    <span v-if="account.active" class="using"><Check :size="14" :stroke-width="3" /> {{ t("In use") }}</span>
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

/* The one in use stands out: a line around it and a word that says so. */
.entry.current {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
}

.using {
    margin-inline-start: auto;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 2px var(--gap-3);
    border-radius: var(--radius-pill);
    background: var(--accent);
    color: var(--on-accent);
    font-size: var(--text-xs);
    font-weight: 650;
    white-space: nowrap;
}

.row {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 60px;
    padding: 0 var(--gap-4);
    text-align: start;
    border-radius: var(--radius);
}

/* The whole entry lights up, not only the part that opens it: a patch of
   another colour inside the line around it looked broken. */
.entry:has(.row:hover) {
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
    min-width: 0;
    overflow-wrap: anywhere;
    font-weight: 600;
}

small {
    font-weight: 400;
    color: var(--text-dim);
    font-size: var(--text-xs);
}
</style>
