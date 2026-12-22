<script setup lang="ts">
import { ref } from "vue";
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from "reka-ui";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import StagePage from "@/components/StagePage.vue";

const session = useSession();
const address = ref("");
const url = ref("");
const token = ref("");
</script>

<template>
    <StagePage
        :title="t('Sign in')"
        :text="t('Play the movies, shows and music of your Plex or Ister server')"
    >
        <TabsRoot default-value="plex" class="tabs">
            <TabsList class="list" :aria-label="t('Sign in')">
                <TabsTrigger class="tab" value="plex">Plex</TabsTrigger>
                <TabsTrigger class="tab" value="ister">Ister</TabsTrigger>
            </TabsList>
            <TabsContent value="plex" class="panel">
                <button class="button primary" :disabled="session.busy" @click="session.signInPlex()">
                    {{ t("Sign in on plex.tv") }}
                </button>
                <p class="hint">{{ t("Opens a page of plex.tv; also for accounts with two-factor authentication") }}</p>
                <details>
                    <summary>{{ t("Server address and token") }}</summary>
                    <form class="form" @submit.prevent="session.connectWithToken(url, token)">
                        <label>
                            <span>{{ t("The URL to the Plex server with the port number") }}</span>
                            <input v-model="url" class="field" type="url" required placeholder="https://plex.example.org:32400" />
                        </label>
                        <label>
                            <span>{{ t("Token") }}</span>
                            <input v-model="token" class="field" type="password" required autocomplete="off" />
                        </label>
                        <button class="button" :disabled="session.busy">{{ t("Connect") }}</button>
                    </form>
                </details>
            </TabsContent>
            <TabsContent value="ister" class="panel">
                <form class="form" @submit.prevent="session.signInIster(address)">
                    <label>
                        <span>{{ t("The address of the Ister server") }}</span>
                        <input
                            v-model="address"
                            class="field"
                            required
                            inputmode="url"
                            autocapitalize="off"
                            spellcheck="false"
                            placeholder="media.example.org"
                        />
                    </label>
                    <button class="button primary" :disabled="session.busy">
                        {{ t("Sign in to an Ister server") }}
                    </button>
                </form>
                <p class="hint">{{ t("You sign in at the server and come back here") }}</p>
            </TabsContent>
        </TabsRoot>
    </StagePage>
</template>

<style scoped>
.tabs,
.panel,
.form {
    display: grid;
    gap: var(--gap-4);
}

.list {
    display: grid;
    grid-auto-flow: column;
    grid-auto-columns: 1fr;
    padding: 4px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
}

.tab {
    min-height: 36px;
    border-radius: var(--radius-pill);
    font-weight: 600;
    color: var(--text-dim);
}

.tab[data-state="active"] {
    background: var(--bg);
    color: var(--text);
}

label {
    display: grid;
    gap: var(--gap-2);
    font-size: var(--text-s);
    color: var(--text-dim);
}

.hint {
    font-size: var(--text-s);
    color: var(--text-faint);
    text-align: center;
}

details {
    border-top: 1px solid var(--line);
    padding-top: var(--gap-3);
}

summary {
    cursor: pointer;
    color: var(--text-dim);
    font-size: var(--text-s);
    margin-bottom: var(--gap-3);
}
</style>
