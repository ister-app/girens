<script setup lang="ts">
import { onMounted, ref } from "vue";
import { TabsContent, TabsList, TabsRoot, TabsTrigger } from "reka-ui";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import { looksLikeHost } from "@/core/server-key";
import StagePage from "@/components/StagePage.vue";

const session = useSession();
const url = ref("");
const token = ref("");
const login = ref("");
const password = ref("");
const code = ref("");

// A link to a server nobody is signed in to here: that is what to sign in
// to. A host is an Ister server; anything else is the id of a Plex one.
const linked = session.asked && looksLikeHost(session.asked) ? session.asked : undefined;
const address = ref(linked ?? "");
const tab = ref(linked ? "ister" : "plex");

// The Ister server this page is served with, offered first, once.
const offered = ref<{ name: string; host: string }>();
onMounted(async () => (offered.value = await session.proposal()));

function pass(): void {
    session.passProposal();
    offered.value = undefined;
}
</script>

<template>
    <StagePage
        :title="t('Sign in')"
        :text="t('Play the movies, shows and music of your Plex or Ister server')"
    >
        <section v-if="offered" class="way offered">
            <h2>{{ t("Sign in to {name}", { name: offered.name }) }}</h2>
            <p>{{ t("The server at {host}, where this page is from", { host: offered.host }) }}</p>
            <button class="button primary" :disabled="session.busy" @click="session.signInIster(offered.host)">
                {{ t("Sign in to {name}", { name: offered.name }) }}
            </button>
            <button class="later" @click="pass">{{ t("Another server") }}</button>
        </section>
        <p v-if="linked" class="hint">{{ t("Sign in to {name} to open this link", { name: linked }) }}</p>
        <TabsRoot v-if="!offered" v-model="tab" class="tabs">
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

.offered {
    box-shadow: inset 0 0 0 2px var(--accent);
}

.later {
    justify-self: center;
    color: var(--text-dim);
    font-size: var(--text-s);
}

.later:hover {
    color: var(--text);
    text-decoration: underline;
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
