<script setup lang="ts">
// What the user prefers, in the groups every application of Girens has:
// how things play, in which languages, how this browser looks, who sees
// what plays, who is signed in, the server for who runs it, and Girens.
import { computed, onMounted, reactive, ref, shallowRef } from "vue";
import { ChevronRight, ChevronUp, MonitorPlay, Stethoscope, Server, Upload, X } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { AccountSettings, Attribution, ControlScope, Resolution, SharingSettings, VisibleScope } from "@/core/bridge";
import { languageChoices, languageName } from "@/core/languages";
import { t } from "@/i18n";
import { give } from "@/core/spatial";
import { setTv, television, tv } from "@/core/tv";
import { useSession } from "@/stores/session";
import DeviceList from "@/components/DeviceList.vue";
import ProfileDialog from "@/components/ProfileDialog.vue";

const PROJECT = "https://github.com/ister-app/girens";
const version = __APP_VERSION__;

const session = useSession();
const values = reactive<Record<string, string>>({});
const keys = ["color-scheme", "play-media-direct", "transcode-media-to-resolution", "prefer-music-clips"];
const resolutions = shallowRef<Resolution[]>([]);
/** Kept with the account, by a server that does so. */
const account = shallowRef<AccountSettings>();
const sharing = shallowRef<SharingSettings>();
const sources = shallowRef<Attribution[]>([]);
const choosesProfile = ref(false);

const plex = computed(() => session.account?.kind === "plex");

/** The groups there are for this server, as the list at the side names them. */
const groups = computed(() =>
    [
        { id: "playback", title: t("Playback"), shown: true },
        { id: "languages", title: t("Language and subtitles"), shown: !!account.value },
        { id: "device", title: t("This device"), shown: true },
        { id: "sharing", title: t("Sharing and devices"), shown: !!sharing.value || !!session.server?.hasDevices },
        { id: "account", title: t("Account"), shown: true },
        // Running a server asks for a keyboard and files: not on a television.
        { id: "server", title: t("Server management"), shown: session.admin && !television },
        { id: "about", title: t("About"), shown: true },
    ].filter((group) => group.shown),
);

onMounted(async () => {
    resolutions.value = bridge().transcodeResolutions();
    for (const key of keys) values[key] = await bridge().setting(key);
    if (session.server?.hasAccountSettings) {
        account.value = await bridge()
            .accountSettings()
            .catch(() => undefined);
        sharing.value = await bridge()
            .sharingSettings()
            .catch(() => undefined);
    }
    sources.value = await bridge()
        .attributions()
        .catch(() => []);
});

async function set(key: string, value: string): Promise<void> {
    values[key] = value;
    await session.guarded(() => bridge().setSetting(key, value));
    if (key === "color-scheme") {
        if (value === "auto") delete document.documentElement.dataset.theme;
        else document.documentElement.dataset.theme = value;
    }
}

function toggle(key: string): void {
    void set(key, values[key] === "true" ? "false" : "true");
}

/** The size in the list that is what was kept, or the nearest to it: another application may have kept one that is not offered here. */
const resolution = computed(() => {
    const kept = values["transcode-media-to-resolution"] ?? "";
    if (resolutions.value.some((one) => one.value === kept)) return kept;
    const height = Number(kept.split("x")[1]) || 1080;
    const heightOf = (one: Resolution) => Number(one.value.split("x")[1]);
    return [...resolutions.value].sort((a, b) => Math.abs(heightOf(a) - height) - Math.abs(heightOf(b) - height))[0]?.value ?? kept;
});

function saveAccount(changed: AccountSettings): void {
    account.value = changed;
    void session.guarded(() => bridge().setAccountSettings(changed));
}

function saveSharing(changed: SharingSettings): void {
    sharing.value = changed;
    void session.guarded(() => bridge().setSharingSettings(changed));
}

type Languages = "audioLanguages" | "subtitleLanguages";

const languageLists = computed<{ key: Languages; title: string; hint: string }[]>(() => [
    { key: "audioLanguages", title: t("Spoken language"), hint: t("The languages to hear, the most wanted first.") },
    {
        key: "subtitleLanguages",
        title: t("Subtitles"),
        hint: t("The languages to read, the most wanted first. Without any, subtitles do not come up by themselves."),
    },
]);

function setLanguages(key: Languages, to: string[]): void {
    if (account.value) saveAccount({ ...account.value, [key]: to });
}

function moveUp(key: Languages, index: number): void {
    const now = [...(account.value?.[key] ?? [])];
    now.splice(index - 1, 0, ...now.splice(index, 1));
    setLanguages(key, now);
}

function addLanguage(key: Languages, event: Event): void {
    const select = event.target as HTMLSelectElement;
    if (select.value) setLanguages(key, [...(account.value?.[key] ?? []), select.value]);
    select.value = "";
}

function choicesFor(key: Languages): { code: string; name: string }[] {
    const taken = account.value?.[key] ?? [];
    return languageChoices().filter((one) => !taken.includes(one.code));
}

const visibleScopes = computed<{ value: VisibleScope; name: string }[]>(() => [
    { value: "everyone", name: t("Everyone") },
    { value: "people", name: t("People I choose") },
    { value: "nobody", name: t("Nobody") },
]);

const controlScopes = computed<{ value: ControlScope; name: string }[]>(() => [
    { value: "nobody", name: t("Only me") },
    { value: "whoeverSees", name: t("Whoever sees it") },
    { value: "everyone", name: t("Everyone") },
    { value: "people", name: t("People I choose") },
]);

function tick(list: "visibleTo" | "controlledBy", id: string, on: boolean): void {
    const now = sharing.value;
    if (!now) return;
    const others = now[list].filter((one) => one !== id);
    saveSharing({ ...now, [list]: on ? [...others, id] : others });
}

function signOut(): void {
    const name = session.server?.name ?? session.server?.host ?? "";
    const about = t("The server and the sign-in kept in this browser are forgotten. Nothing changes on the server itself.");
    if (confirm(`${t("Sign out of {name}?", { name })}\n\n${about}`)) void session.signOut();
}

function show(id: string): void {
    const group = document.getElementById(`settings-${id}`);
    // A remote goes along, to the first thing of the group.
    const first = tv.value ? group?.querySelector<HTMLElement>("input, select, button, a[href]") : undefined;
    if (first) give(first);
    else group?.scrollIntoView({ behavior: "smooth", block: "start" });
}
</script>

<template>
    <div class="settings">
        <h1>{{ t("Preferences") }}</h1>

        <div class="jump" role="group" data-tv-group :aria-label="t('Preferences')">
            <button v-for="group in groups" :key="group.id" class="button quiet" @click="show(group.id)">{{ group.title }}</button>
        </div>

        <div class="groups" data-tv-group>
            <section id="settings-playback">
                <h2>{{ t("Playback") }}</h2>
                <div class="card">
                    <label class="row">
                        <span>
                            {{ t("Play media as it is") }}
                            <small>{{ t("Without converting it on the server; not every browser plays every file") }}</small>
                        </span>
                        <input type="checkbox" role="switch" :checked="values['play-media-direct'] === 'true'" @change="toggle('play-media-direct')" />
                    </label>
                    <label v-if="session.server?.canChooseResolution && values['play-media-direct'] !== 'true'" class="row">
                        <span>{{ t("Resolution when converting") }}</span>
                        <select class="field" :value="resolution" @change="set('transcode-media-to-resolution', ($event.target as HTMLSelectElement).value)">
                            <option v-for="one in resolutions" :key="one.value" :value="one.value">{{ one.name }}</option>
                        </select>
                    </label>
                    <label class="row">
                        <span>
                            {{ t("Prefer music clips") }}
                            <small>{{ t("Where a track has a clip, play that instead of the sound alone") }}</small>
                        </span>
                        <input type="checkbox" role="switch" :checked="values['prefer-music-clips'] === 'true'" @change="toggle('prefer-music-clips')" />
                    </label>
                    <label v-if="account" class="row">
                        <span>
                            {{ t("Skip intros") }}
                            <small>{{ t("Go past the intro of an episode without asking.") }}</small>
                        </span>
                        <input
                            type="checkbox"
                            role="switch"
                            :checked="account.autoSkipIntro"
                            @change="saveAccount({ ...account, autoSkipIntro: !account.autoSkipIntro })"
                        />
                    </label>
                </div>
            </section>

            <section v-if="account" id="settings-languages">
                <h2>{{ t("Language and subtitles") }}</h2>
                <p class="about">{{ t("Kept with your account: the same on every device you sign in on.") }}</p>
                <div class="card">
                    <div v-for="list in languageLists" :key="list.key" class="row block">
                        <span>
                            {{ list.title }}
                            <small>{{ list.hint }}</small>
                        </span>
                        <ol v-if="account[list.key].length" class="languages">
                            <li v-for="(code, index) in account[list.key]" :key="code">
                                <span class="name">{{ languageName(code) }}</span>
                                <button v-if="index > 0" class="icon-button" :aria-label="t('Move up')" @click="moveUp(list.key, index)">
                                    <ChevronUp :size="18" />
                                </button>
                                <button
                                    class="icon-button"
                                    :aria-label="t('Remove')"
                                    @click="setLanguages(list.key, account[list.key].filter((one) => one !== code))"
                                >
                                    <X :size="18" />
                                </button>
                            </li>
                        </ol>
                        <p v-else class="none">{{ t("No preference") }}</p>
                        <select class="field add" :aria-label="t('Add a language')" @change="addLanguage(list.key, $event)">
                            <option value="">{{ t("Add a language") }}…</option>
                            <option v-for="one in choicesFor(list.key)" :key="one.code" :value="one.code">{{ one.name }}</option>
                        </select>
                    </div>
                    <label class="row">
                        <span>
                            {{ t("Not in the language that is spoken") }}
                            <small>{{ t("No subtitles when the sound is in a language you read.") }}</small>
                        </span>
                        <input
                            type="checkbox"
                            role="switch"
                            :checked="account.hideSubtitlesMatchingAudio"
                            @change="saveAccount({ ...account, hideSubtitlesMatchingAudio: !account.hideSubtitlesMatchingAudio })"
                        />
                    </label>
                </div>
            </section>

            <section id="settings-device">
                <h2>{{ t("This device") }}</h2>
                <div class="card">
                    <label class="row">
                        <span>{{ t("Colour scheme") }}</span>
                        <select class="field" :value="values['color-scheme']" @change="set('color-scheme', ($event.target as HTMLSelectElement).value)">
                            <option value="auto">{{ t("Follow the system") }}</option>
                            <option value="light">{{ t("Light") }}</option>
                            <option value="dark">{{ t("Dark") }}</option>
                        </select>
                    </label>
                    <!-- A television shows the page no other way. -->
                    <label v-if="!television" class="row">
                        <span>
                            {{ t("Television view") }}
                            <small>{{ t("Larger, for a screen that stands far off, and walked through with the arrow keys.") }}</small>
                        </span>
                        <input type="checkbox" role="switch" :checked="tv" @change="setTv(!tv)" />
                    </label>
                    <RouterLink class="row link" :to="{ name: 'plays' }">
                        <MonitorPlay :size="20" />
                        <span>
                            {{ t("What this screen plays") }}
                            <small>{{ t("The formats of video and sound that play here as they are in a file") }}</small>
                        </span>
                        <ChevronRight :size="18" />
                    </RouterLink>
                </div>
            </section>

            <section v-if="sharing || session.server?.hasDevices" id="settings-sharing">
                <h2>{{ t("Sharing and devices") }}</h2>
                <template v-if="sharing">
                    <p class="about">{{ t("Other people on this server can see what you play, and control it, as far as you let them.") }}</p>
                    <div class="card">
                        <label class="row">
                            <span>{{ t("Who sees what I play") }}</span>
                            <select
                                class="field"
                                :value="sharing.visible"
                                @change="saveSharing({ ...sharing, visible: ($event.target as HTMLSelectElement).value as VisibleScope })"
                            >
                                <option v-for="scope in visibleScopes" :key="scope.value" :value="scope.value">{{ scope.name }}</option>
                            </select>
                        </label>
                        <div v-if="sharing.visible === 'people'" class="row block people">
                            <label v-for="person in sharing.people" :key="person.id">
                                <input type="checkbox" :checked="sharing.visibleTo.includes(person.id)" @change="tick('visibleTo', person.id, ($event.target as HTMLInputElement).checked)" />
                                {{ person.name }}
                            </label>
                            <p v-if="!sharing.people.length" class="none">{{ t("There is nobody else on this server yet.") }}</p>
                        </div>
                        <label class="row">
                            <span>
                                {{ t("Who may control what I play") }}
                                <small>{{ t("Whoever may control it may also play along.") }}</small>
                            </span>
                            <select
                                class="field"
                                :value="sharing.control"
                                @change="saveSharing({ ...sharing, control: ($event.target as HTMLSelectElement).value as ControlScope })"
                            >
                                <option v-for="scope in controlScopes" :key="scope.value" :value="scope.value">{{ scope.name }}</option>
                            </select>
                        </label>
                        <div v-if="sharing.control === 'people'" class="row block people">
                            <label v-for="person in sharing.people" :key="person.id">
                                <input
                                    type="checkbox"
                                    :checked="sharing.controlledBy.includes(person.id)"
                                    @change="tick('controlledBy', person.id, ($event.target as HTMLInputElement).checked)"
                                />
                                {{ person.name }}
                            </label>
                            <p v-if="!sharing.people.length" class="none">{{ t("There is nobody else on this server yet.") }}</p>
                        </div>
                    </div>
                </template>
                <template v-if="session.server?.hasDevices">
                    <h3>{{ t("Your devices") }}</h3>
                    <p class="about">{{ t("Where your account is signed in to this server. Removing one signs it out.") }}</p>
                    <div class="card devices">
                        <DeviceList />
                    </div>
                </template>
            </section>

            <section id="settings-account">
                <h2>{{ t("Account") }}</h2>
                <div class="card">
                    <div class="row">
                        <span>
                            {{ session.account?.name }}
                            <small>{{ session.server?.name ?? session.server?.host }}</small>
                        </span>
                        <button class="button" @click="session.toOverview()">{{ t("Accounts") }}</button>
                    </div>
                    <div v-if="plex" class="row">
                        <span>
                            {{ t("Switch profile") }}
                            <small>{{ t("Go on as someone else of the Plex Home") }}</small>
                        </span>
                        <button class="button" @click="choosesProfile = true">{{ t("Switch profile") }}</button>
                    </div>
                    <div v-if="plex" class="row">
                        <span>
                            {{ t("Other server") }}
                            <small>{{ t("Another server of this account") }}</small>
                        </span>
                        <button class="button" @click="session.otherServer()">{{ t("Other server") }}</button>
                    </div>
                    <div class="row">
                        <span>
                            {{ t("Sign out") }}
                            <small>{{ t("Forgets this account in this browser") }}</small>
                        </span>
                        <button class="button danger" @click="signOut">{{ t("Sign out") }}</button>
                    </div>
                </div>
            </section>

            <section v-if="session.admin && !television" id="settings-server">
                <h2>{{ t("Server management") }}</h2>
                <div class="card">
                    <RouterLink class="row link" :to="{ name: 'server' }">
                        <Server :size="20" />
                        <span>
                            {{ t("Server and libraries") }}
                            <small>{{ t("The libraries, who may see them, and what the server is busy with") }}</small>
                        </span>
                        <ChevronRight :size="18" />
                    </RouterLink>
                    <RouterLink class="row link" :to="{ name: 'upload' }">
                        <Upload :size="20" />
                        <span>
                            {{ t("Upload to a library") }}
                            <small>{{ t("Send a show, an album or a folder full of them to the server.") }}</small>
                        </span>
                        <ChevronRight :size="18" />
                    </RouterLink>
                    <RouterLink v-if="session.diagnostics" class="row link" :to="{ name: 'diagnostics' }">
                        <Stethoscope :size="20" />
                        <span>
                            {{ t("Diagnostics") }}
                            <small>{{ t("What went wrong on the server, and why") }}</small>
                        </span>
                        <ChevronRight :size="18" />
                    </RouterLink>
                </div>
            </section>

            <section id="settings-about">
                <h2>{{ t("About") }}</h2>
                <div class="card">
                    <div class="row">
                        <span>
                            Girens
                            <small>{{ t("Version {version}", { version }) }}</small>
                        </span>
                        <a class="button" :href="PROJECT" target="_blank" rel="noopener">{{ t("Website") }}</a>
                        <a class="button" :href="`${PROJECT}/issues`" target="_blank" rel="noopener">{{ t("Report a problem") }}</a>
                    </div>
                    <details v-if="sources.length" class="row block">
                        <summary>
                            <span>
                                {{ t("Sources") }}
                                <small>{{ t("Where the server gets what it knows from.") }}</small>
                            </span>
                            <ChevronRight class="turn" :size="18" />
                        </summary>
                        <ul class="sources">
                            <li v-for="source in sources" :key="source.name">
                                <a v-if="source.url" :href="source.url" target="_blank" rel="noopener">{{ source.name }}</a>
                                <strong v-else>{{ source.name }}</strong>
                                <small v-if="source.license">{{ source.license }}</small>
                                <small v-if="source.notice">{{ source.notice }}</small>
                            </li>
                        </ul>
                    </details>
                </div>
            </section>
        </div>

        <ProfileDialog v-if="choosesProfile" @close="choosesProfile = false" />
    </div>
</template>

<style scoped>
.settings {
    max-width: 1000px;
    padding: var(--gap-4) var(--page-pad) var(--gap-7);
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: var(--gap-5);
}

.jump {
    display: none;
}

.groups {
    display: grid;
    gap: var(--gap-6);
    max-width: 720px;
    min-width: 0;
}

/* On a wide window the groups are listed at the side, to go to one at once. */
@media (min-width: 1100px) {
    .settings {
        grid-template-columns: 200px minmax(0, 1fr);
        column-gap: var(--gap-6);
    }

    h1 {
        grid-column: 1 / -1;
    }

    .jump {
        display: grid;
        gap: var(--gap-1);
        align-content: start;
        position: sticky;
        top: calc(var(--bar-height) + var(--gap-4));
        align-self: start;
    }

    .jump .button {
        justify-content: flex-start;
        text-align: start;
        min-height: 38px;
        color: var(--text-dim);
    }
}

section {
    display: grid;
    gap: var(--gap-2);
    scroll-margin-top: calc(var(--bar-height) + var(--gap-4));
}

h2 {
    margin-bottom: var(--gap-1);
}

h3 {
    margin-top: var(--gap-4);
    font-size: var(--text-m);
}

.about {
    margin: 0 0 var(--gap-1);
    font-size: var(--text-s);
    color: var(--text-dim);
}

.card {
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
}

.row {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 60px;
    padding: var(--gap-2) var(--gap-4);
}

.row + .row {
    border-top: 1px solid var(--line);
}

.row > span,
summary > span {
    flex: 1;
    min-width: 0;
    display: grid;
    font-weight: 600;
}

.row.block {
    display: grid;
    gap: var(--gap-2);
    padding-block: var(--gap-3);
}

.row.link {
    color: inherit;
    text-decoration: none;
    transition: background var(--quick) var(--ease);
}

.row.link:hover {
    background: var(--surface-2);
}

.row.link > svg {
    flex: none;
    color: var(--text-dim);
}

small {
    font-weight: 400;
    font-size: var(--text-s);
    color: var(--text-dim);
}

.row .field {
    width: auto;
    max-width: 50%;
    min-height: 38px;
    background: var(--bg);
}

.row .field.add {
    justify-self: start;
    max-width: 100%;
}

.languages {
    margin: 0;
    padding: 0;
    list-style: none;
    counter-reset: language;
    display: grid;
}

.languages li {
    counter-increment: language;
    display: flex;
    align-items: center;
    gap: var(--gap-1);
    min-height: 40px;
}

.languages li::before {
    content: counter(language) ".";
    width: 1.6em;
    color: var(--text-dim);
}

.languages .name {
    flex: 1;
}

.none {
    margin: 0;
    color: var(--text-dim);
}

.people label {
    display: flex;
    align-items: center;
    gap: var(--gap-2);
    min-height: 32px;
}

.people input {
    width: 18px;
    height: 18px;
    accent-color: var(--accent);
}

details summary {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    list-style: none;
    cursor: pointer;
}

details summary::-webkit-details-marker {
    display: none;
}

.turn {
    color: var(--text-dim);
    transition: transform var(--quick) var(--ease);
}

details[open] .turn {
    transform: rotate(90deg);
}

.sources {
    margin: 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: var(--gap-3);
}

.sources li {
    display: grid;
}

@media (max-width: 560px) {
    .row:not(.block):not(.link):has(.button) {
        flex-wrap: wrap;
    }

    .row .field {
        max-width: 60%;
    }
}

input[role="switch"] {
    appearance: none;
    flex: none;
    width: 44px;
    height: 26px;
    border-radius: 13px;
    background: var(--surface-3);
    position: relative;
    cursor: pointer;
    transition: background var(--quick) var(--ease);
}

input[role="switch"]::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--text);
    transition: transform var(--quick) var(--ease);
}

input[role="switch"]:checked {
    background: var(--accent);
}

input[role="switch"]:checked::after {
    transform: translate(18px, 0);
    background: var(--on-accent);
}

/* On a television: everything larger, and the list of groups always there. */
:root[data-tv] .settings {
    max-width: 68rem;
    grid-template-columns: 16rem minmax(0, 1fr);
    column-gap: var(--gap-6);
}

:root[data-tv] h1 {
    grid-column: 1 / -1;
}

:root[data-tv] .groups {
    max-width: 48rem;
}

:root[data-tv] .jump {
    display: grid;
    gap: var(--gap-1);
    align-content: start;
    position: sticky;
    top: var(--gap-4);
    align-self: start;
}

:root[data-tv] .jump .button {
    justify-content: flex-start;
    text-align: start;
    min-height: 2.75rem;
    color: var(--text-dim);
}

:root[data-tv] section {
    scroll-margin-top: var(--gap-4);
}

:root[data-tv] input[role="switch"] {
    zoom: var(--tv-scale);
}

:root[data-tv] .row:focus-within {
    background: var(--surface-2);
}
</style>
