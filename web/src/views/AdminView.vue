<script setup lang="ts">
// For who runs an Ister server: its libraries, who may see them, and what
// it is busy with.
import { onBeforeUnmount, onMounted, shallowRef } from "vue";
import { ChevronLeft, RefreshCw, Stethoscope, Upload } from "@lucide/vue";
import type { ServerActivity } from "@/core/pkg/girens_bridge";
import { bridge } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { n, t } from "@/i18n";
import { useSession } from "@/stores/session";
import { useToasts } from "@/stores/toasts";
import { useUpload } from "@/stores/upload";
import BoneLines from "@/components/BoneLines.vue";
import PageState from "@/components/PageState.vue";
import ReportSections from "@/components/ReportSections.vue";

const session = useSession();
const toasts = useToasts();
const details = useLoaded(() => bridge().serverDetails());
const libraries = useLoaded(() => bridge().adminLibraries());
const users = useLoaded(() => bridge().adminUsers());
const upload = useUpload();
// The folders of the photos, with who each is for; none on a server
// without photos, or one that does not tell.
const folders = useLoaded(() =>
    bridge()
        .photoFolderOwners()
        .catch(() => []),
);
// What the server is busy with, as it tells of every change.
const activity = shallowRef<ServerActivity>();
let watching = true;

async function watch(): Promise<void> {
    while (watching) {
        try {
            const told = await bridge().watchServerActivity();
            if (!told) break;
            if (watching) activity.value = told;
        } catch (failure) {
            console.warn(failure);
            break;
        }
    }
}

onMounted(() => void watch());
onBeforeUnmount(() => {
    watching = false;
    void bridge().unwatchServerActivity();
});

async function run(work: () => Promise<unknown>, done: string): Promise<void> {
    if (await session.guarded(work)) toasts.show(done);
}

/** What the choice of who a folder is for is called: a user, everybody or nobody. */
function ownerOf(folder: { ownerId?: string; forAll: boolean }): string {
    return folder.forAll ? "*" : (folder.ownerId ?? "");
}

async function giveFolder(folder: string, to: string): Promise<void> {
    await session.guarded(() => bridge().setPhotoFolderOwner(folder, to && to !== "*" ? to : undefined, to === "*"));
    void folders.reload();
}

async function forAll(id: string, to: boolean): Promise<void> {
    await session.guarded(() => bridge().setLibraryForAll(id, to));
    void libraries.reload();
}

async function grant(user: string, library: string, to: boolean): Promise<void> {
    await session.guarded(() => bridge().setUserLibraryAccess(user, library, to));
    void users.reload();
}
</script>

<template>
    <div class="admin">
        <RouterLink class="back" :to="{ name: 'settings' }"><ChevronLeft :size="18" /> {{ t("Preferences") }}</RouterLink>
        <header class="top">
            <h1>{{ details.value.value?.name ?? t("Server") }}</h1>
            <div class="actions">
                <RouterLink class="button" :to="{ name: 'upload' }">
                    <Upload :size="18" /> {{ upload.running ? t("Uploading…") : t("Upload") }}
                </RouterLink>
                <RouterLink v-if="session.diagnostics" class="button" :to="{ name: 'diagnostics' }">
                    <Stethoscope :size="18" /> {{ t("Diagnostics") }}
                </RouterLink>
            </div>
        </header>
        <PageState v-if="details.error.value" :error="details.error.value" @retry="details.reload" />

        <section v-if="details.value.value || details.loading.value">
            <h2>{{ t("Nodes") }}</h2>
            <BoneLines v-if="!details.value.value" look="cards" :count="1" open />
            <ul v-else class="list">
                <li v-for="node in details.value.value.nodes" :key="node.id">
                    <div class="names"><strong>{{ node.name }}</strong><span>{{ node.url }}</span></div>
                    <span class="dim">{{ node.version }}</span>
                </li>
            </ul>
        </section>

        <section>
            <h2>{{ t("Libraries") }}</h2>
            <div class="actions">
                <button class="button" @click="run(() => bridge().scanLibraries(undefined), t('The libraries are being scanned'))">
                    <RefreshCw :size="18" /> {{ t("Scan all libraries") }}
                </button>
                <button class="button" @click="run(() => bridge().fetchMissingMetadata(undefined), t('Missing details are being looked up'))">
                    {{ t("Look up missing details") }}
                </button>
                <button class="button" @click="run(() => bridge().rebuildSearchIndex(), t('The search index is being rebuilt'))">
                    {{ t("Rebuild the search index") }}
                </button>
                <button class="button" @click="run(() => bridge().refreshPodcasts(), t('The server is looking for new episodes'))">
                    {{ t("Look for new podcast episodes") }}
                </button>
            </div>
            <BoneLines v-if="!libraries.value.value && libraries.loading.value" look="cards" />
            <ul v-else class="list">
                <li v-for="library in libraries.value.value ?? []" :key="library.id">
                    <div class="names"><strong>{{ library.title }}</strong><span>{{ library.kind }}</span></div>
                    <label class="check">
                        <input type="checkbox" :checked="library.forAll" @change="forAll(library.id, ($event.target as HTMLInputElement).checked)" />
                        {{ t("For everyone") }}
                    </label>
                    <button class="icon-button" :aria-label="t('Scan')" :title="t('Scan')" @click="run(() => bridge().scanLibraries(library.id), t('The library is being scanned'))">
                        <RefreshCw :size="18" />
                    </button>
                </li>
            </ul>
        </section>

        <section v-if="users.value.value?.length || (!users.value.value && users.loading.value)">
            <h2>{{ t("People") }}</h2>
            <BoneLines v-if="!users.value.value" look="cards" :count="2" open />
            <ul v-else class="list">
                <li v-for="user in users.value.value" :key="user.id" class="user">
                    <div class="names">
                        <strong>{{ user.name ?? user.email ?? user.id }}</strong>
                        <span>{{ user.admin ? t("Runs the server") : user.email }}</span>
                    </div>
                    <div v-if="!user.admin" class="grants">
                        <label v-for="library in (libraries.value.value ?? []).filter((one) => !one.forAll)" :key="library.id" class="check">
                            <input
                                type="checkbox"
                                :checked="user.libraries.includes(library.id)"
                                @change="grant(user.id, library.id, ($event.target as HTMLInputElement).checked)"
                            />
                            {{ library.title }}
                        </label>
                    </div>
                </li>
            </ul>
        </section>

        <section v-if="folders.value.value?.length">
            <h2>{{ t("Photo folders") }}</h2>
            <ul class="list">
                <li v-for="folder in folders.value.value" :key="folder.id">
                    <div class="names">
                        <strong>{{ folder.name || t("Photos in no folder") }}</strong>
                        <span>{{ [folder.place, n("{count} photo", "{count} photos", folder.photos)].join(" · ") }}</span>
                    </div>
                    <!-- The folder of an album belongs to the album. -->
                    <span v-if="folder.album" class="dim">{{ t("Of the album {name}", { name: folder.album }) }}</span>
                    <select
                        v-else
                        class="field owner"
                        :value="ownerOf(folder)"
                        :aria-label="t('Who {name} is for', { name: folder.name || t('Photos in no folder') })"
                        @change="giveFolder(folder.id, ($event.target as HTMLSelectElement).value)"
                    >
                        <option value="">{{ t("Nobody") }}</option>
                        <option value="*">{{ t("Everybody") }}</option>
                        <option v-for="user in users.value.value ?? []" :key="user.id" :value="user.id">
                            {{ user.name ?? user.email ?? user.id }}
                        </option>
                    </select>
                </li>
            </ul>
        </section>

        <section v-if="activity">
            <h2>{{ t("Activity") }}</h2>
            <ul class="list">
                <li v-for="node in activity.nodes" :key="node.node">
                    <div class="names">
                        <strong>{{ node.node }}</strong>
                        <span>
                            {{ node.workingOn.length ? n("{count} task running", "{count} tasks running", node.workingOn.length) : t("Idle") }}
                        </span>
                        <span v-if="node.about" :class="{ warned: node.about.tone !== 'plain' }">{{ node.about.text }}</span>
                    </div>
                    <span class="dim">{{ [node.done !== undefined ? `✓ ${node.done}` : "", node.failed ? `✗ ${node.failed}` : ""].filter(Boolean).join("  ") }}</span>
                </li>
                <li v-for="queue in activity.queues.filter((one) => one.waiting > 0)" :key="queue.name">
                    <div class="names"><strong>{{ queue.name }}</strong></div>
                    <span class="dim">{{ n("{count} waiting", "{count} waiting", queue.waiting) }}</span>
                </li>
                <li v-for="(one, index) in activity.transcodes" :key="`t${index}`">
                    <div class="names">
                        <strong>{{ one.title ?? t("Converting") }}</strong>
                        <span>{{ [one.node, one.quality, one.progress].filter(Boolean).join(" · ") }}</span>
                    </div>
                </li>
                <li v-for="(failure, index) in activity.failures.slice(0, 10)" :key="`f${index}`" class="failed">
                    <div class="names"><strong>{{ failure.kind ?? t("Failed") }}</strong><span>{{ failure.message }}</span></div>
                    <span class="dim">{{ failure.node }}</span>
                </li>
            </ul>
            <ReportSections :sections="activity.more" />
        </section>
    </div>
</template>

<style scoped>
.back {
    display: inline-flex;
    align-items: center;
    gap: var(--gap-1);
    justify-self: start;
    color: var(--text-dim);
    font-size: var(--text-s);
    text-decoration: none;
}

.back:hover {
    color: var(--text);
}

.admin {
    max-width: 820px;
    display: grid;
    gap: var(--gap-6);
    padding: var(--gap-4) var(--page-pad);
}

.top {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap-3);
}

section {
    display: grid;
    gap: var(--gap-3);
}

.warned {
    color: var(--danger);
}

.actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
}

.list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--gap-2);
}

.list li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap-3);
    min-height: 56px;
    padding: var(--gap-2) var(--gap-4);
    border-radius: var(--radius);
    background: var(--surface);
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
}

.names span,
.dim {
    font-size: var(--text-s);
    color: var(--text-dim);
    overflow-wrap: anywhere;
}

.check {
    display: inline-flex;
    align-items: center;
    gap: var(--gap-2);
    font-size: var(--text-s);
}

.check input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
}

.grants {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2) var(--gap-4);
    flex-basis: 100%;
    padding-bottom: var(--gap-2);
}

.owner {
    width: auto;
    max-width: 240px;
}

.failed strong {
    color: var(--danger);
}
</style>
