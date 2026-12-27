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
// The address of a Jellyfin server whose session ran out comes with its
// scheme, which no link to an Ister server has.
const again = session.asked && /^https?:\/\//.test(session.asked) ? session.asked : undefined;
const jellyfin = ref(again ?? "");
const jellyfinName = ref("");
const jellyfinPassword = ref("");
const tab = ref(again ? "jellyfin" : linked ? "ister" : "plex");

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
        :text="t('Play the movies, shows and music of your Plex, Ister or Jellyfin server')"
    >
        <section v-if="offered" class="way offered">
            <h2>{{ t("Sign in to {name}", { name: offered.name }) }}</h2>
            <p>{{ t("The server at {host}, where this page is from", { host: offered.host }) }}</p>
            <button class="button primary" :disabled="session.busy" @click="session.signInIster(offered.host)">
                {{ t("Sign in to {name}", { name: offered.name }) }}
            </button>
            <button class="later" @click="pass">{{ t("Another server") }}</button>
        </section>
        <p v-if="linked && !again" class="hint">{{ t("Sign in to {name} to open this link", { name: linked }) }}</p>
        <TabsRoot v-if="!offered" v-model="tab" class="tabs">
            <TabsList class="list" :aria-label="t('Sign in')">
                <TabsTrigger class="tab" value="plex">Plex</TabsTrigger>
                <TabsTrigger class="tab" value="ister">Ister</TabsTrigger>
                <TabsTrigger class="tab" value="jellyfin">Jellyfin</TabsTrigger>
            </TabsList>
            <TabsContent value="plex" class="panel">
                <!-- The usual way is in view; the other two open when asked for,
                     one at a time, so the page stays low. -->
                <section class="way">
                    <h2>{{ t("Sign in on plex.tv") }}</h2>
                    <p>{{ t("Opens a page of plex.tv; also for accounts with two-factor authentication") }}</p>
                    <button class="button primary" :disabled="session.busy" @click="session.signInPlex()">
                        {{ t("Sign in on plex.tv") }}
                    </button>
                </section>
                <details class="way more" name="plex-way">
                    <summary>
                        <h2>{{ t("Username and password") }}</h2>
                        <p>{{ t("Sign in here, without the browser") }}</p>
                    </summary>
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
                </details>
                <details class="way more" name="plex-way">
                    <summary>
                        <h2>{{ t("Server address and token") }}</h2>
                        <p>{{ t("Without a plex.tv account") }}</p>
                    </summary>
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
            <TabsContent value="jellyfin" class="panel">
                <!-- A code that waits to be approved takes the place of the form. -->
                <section v-if="session.jellyfinCode" class="way code">
                    <h2>{{ t("Waiting for the code to be approved…") }}</h2>
                    <p>{{ t("Open Quick Connect on a device that is signed in to the server and enter this code:") }}</p>
                    <output class="digits">{{ session.jellyfinCode }}</output>
                    <button class="button" @click="session.cancelJellyfinCode()">{{ t("Cancel") }}</button>
                </section>
                <template v-else>
                    <form class="form" @submit.prevent="session.signInJellyfin(jellyfin, jellyfinName, jellyfinPassword)">
                        <label>
                            <span>{{ t("The address of the Jellyfin server") }}</span>
                            <input
                                v-model="jellyfin"
                                class="field"
                                required
                                inputmode="url"
                                autocapitalize="off"
                                spellcheck="false"
                                placeholder="jellyfin.example.org"
                            />
                        </label>
                        <label>
                            <span>{{ t("Username") }}</span>
                            <input v-model="jellyfinName" class="field" required autocomplete="username" autocapitalize="off" spellcheck="false" />
                        </label>
                        <label>
                            <span>{{ t("Password") }}</span>
                            <input v-model="jellyfinPassword" class="field" type="password" autocomplete="current-password" />
                        </label>
                        <button class="button primary" :disabled="session.busy">
                            {{ t("Sign in to a Jellyfin server") }}
                        </button>
                    </form>
                    <section class="way">
                        <h2>{{ t("Use a Code") }}</h2>
                        <p>{{ t("Sign in with Quick Connect: approve a code on a device that is signed in already") }}</p>
                        <button class="button" :disabled="session.busy || !jellyfin.trim()" @click="session.signInJellyfinCode(jellyfin)">
                            {{ t("Use a Code") }}
                        </button>
                    </section>
                </template>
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

:root[data-tv] .tab {
    min-height: 2.5rem;
}

:root[data-tv] .tab:focus {
    border-radius: var(--radius-pill);
}

:root[data-tv] .more summary:focus {
    border-radius: var(--radius);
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

/* A way that is closed shows its title and what it is for, and an arrow. */
.more {
    display: block;
}

.more summary {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: var(--gap-2) var(--gap-3);
    align-items: center;
    margin: calc(-1 * var(--gap-4));
    padding: var(--gap-4);
    border-radius: var(--radius);
    cursor: pointer;
    list-style: none;
}

.more summary::-webkit-details-marker {
    display: none;
}

.more summary::after {
    content: "";
    grid-area: 1 / 2 / span 2;
    width: 8px;
    height: 8px;
    border: solid var(--text-dim);
    border-width: 0 2px 2px 0;
    transform: rotate(45deg);
    transition: transform 0.15s;
}

.more[open] summary::after {
    transform: rotate(225deg);
}

.more summary h2,
.more summary p {
    grid-column: 1;
}

.more[open] summary {
    margin-bottom: 0;
    padding-bottom: 0;
}

.more[open] .form {
    margin-top: var(--gap-4);
}

.offered {
    box-shadow: inset 0 0 0 2px var(--accent);
}

.code {
    justify-items: center;
    text-align: center;
}

.digits {
    font-family: ui-monospace, monospace;
    font-size: 2rem;
    font-weight: 700;
    letter-spacing: 0.3em;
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
