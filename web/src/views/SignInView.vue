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
const login = ref("");
const password = ref("");
const code = ref("");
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
                <!-- Every way to sign in is in view, each with what it is for. -->
                <section class="way">
                    <h2>{{ t("Sign in on plex.tv") }}</h2>
                    <p>{{ t("Opens a page of plex.tv; also for accounts with two-factor authentication") }}</p>
                    <button class="button primary" :disabled="session.busy" @click="session.signInPlex()">
                        {{ t("Sign in on plex.tv") }}
                    </button>
                </section>
                <section class="way">
                    <h2>{{ t("Username and password") }}</h2>
                    <p>{{ t("Sign in here, without the browser") }}</p>
                    <form class="form" @submit.prevent="session.signInWithPassword(login, password, code)">
                        <label>
                            <span>{{ t("Username or Email") }}</span>
                            <input v-model="login" class="field" required autocomplete="username" autocapitalize="off" spellcheck="false" />
                        </label>
                        <label>
                            <span>{{ t("Password") }}</span>
                            <input v-model="password" class="field" type="password" required autocomplete="current-password" />
                        </label>
                        <label>
                            <span>{{ t("Verification code") }}</span>
                            <input v-model="code" class="field" inputmode="numeric" autocomplete="one-time-code" />
                            <small>{{ t("Only for accounts with two-factor authentication") }}</small>
                        </label>
                        <button class="button" :disabled="session.busy">{{ t("Sign in") }}</button>
                    </form>
                </section>
                <section class="way">
                    <h2>{{ t("Server address and token") }}</h2>
                    <p>{{ t("Without a plex.tv account") }}</p>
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
                </section>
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

.way {
    display: grid;
    gap: var(--gap-3);
    padding: var(--gap-4);
    border-radius: var(--radius);
    background: var(--surface-2);
}

.way h2 {
    margin: 0;
    font-size: var(--text-m, 1rem);
}

.way p,
.way small {
    margin: 0;
    font-size: var(--text-s);
    color: var(--text-dim);
}
</style>
