<script setup lang="ts">
// For who runs an Ister server: finding out what went wrong on it. The
// work that kept failing, what is incomplete in the libraries, what the
// upkeep found, why a file is or is not in a library, and the settings a
// node really runs with.
import { computed, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { ChevronDown, Copy, RefreshCw, RotateCcw, Trash2 } from "@lucide/vue";
import type { FailedWork, Finding, PathReport, ReportSection } from "@/core/pkg/girens_bridge";
import { bridge, failureText } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { n, t } from "@/i18n";
import { useToasts } from "@/stores/toasts";
import BoneLines from "@/components/BoneLines.vue";
import PageState from "@/components/PageState.vue";
import ReportSections from "@/components/ReportSections.vue";

type Part = "failed" | "incomplete" | "upkeep" | "file" | "settings";

const route = useRoute();
const toasts = useToasts();

/** What the server answers; nothing, and a word about it, when it refuses. */
async function ask<T>(work: () => Promise<T>): Promise<T | undefined> {
    try {
        return await work();
    } catch (failure) {
        console.warn(failure);
        toasts.show(failureText(failure));
        return undefined;
    }
}

const parts: [Part, string][] = [
    ["failed", "Failed Work"],
    ["incomplete", "Incomplete in the Libraries"],
    ["upkeep", "What the Upkeep Found"],
    ["file", "A File"],
    ["settings", "Settings of the Nodes"],
];
// A page that was asked for with a file to look at opens on that file.
const part = ref<Part>(route.query.item || route.query.path ? "file" : "failed");

// ---- Work that kept failing ----

const failed = useLoaded(() => bridge().failedWork());
// How much there is, told on the tab before it is opened.
const failedCount = useLoaded(() =>
    bridge()
        .failedWorkCount()
        .catch(() => undefined),
);
const open = ref<string>();

async function settle(discard: boolean, ids: string[] | undefined, kind: string | undefined): Promise<void> {
    const core = bridge();
    const count = await ask(() =>
        discard ? core.discardFailedWork(ids, kind) : core.retryFailedWork(ids, kind),
    );
    if (count !== undefined) {
        toasts.show(
            discard
                ? n("{count} was thrown away", "{count} were thrown away", count)
                : n("{count} is tried again", "{count} are tried again", count),
        );
    }
    void failed.reload();
    void failedCount.reload();
}

function discardOne(work: FailedWork): void {
    if (!confirm(t("Throw this work away? The server will not try it again."))) return;
    void settle(true, [work.id], undefined);
}

function retryAll(): void {
    if (!confirm(t("Try everything again? What fails again comes back here."))) return;
    void settle(false, undefined, undefined);
}

function discardAll(): void {
    if (!confirm(t("Throw everything away? The server will not try any of this work again."))) return;
    void settle(true, undefined, undefined);
}

function copy(text: string): void {
    void navigator.clipboard?.writeText(text);
}

// ---- What is incomplete in the libraries ----

const checks = bridge().libraryChecks();
const check = ref(checks[0]?.id ?? "");
const library = ref("");
const libraries = useLoaded(() => bridge().adminLibraries());
const findings = useLoaded(
    () => bridge().libraryFindings(check.value, library.value || undefined),
    [check, library],
);
const checkAbout = computed(() => checks.find((one) => one.id === check.value)?.description ?? "");

async function redo(items: Finding[]): Promise<void> {
    // Each kind with what the server does again for it.
    const byRedo = new Map<string, string[]>();
    for (const item of items) {
        if (item.redo) byRedo.set(item.redo, [...(byRedo.get(item.redo) ?? []), item.id]);
    }
    let started = 0;
    for (const [what, ids] of byRedo) {
        const done = await ask(() => bridge().redoFor(what, ids));
        if (!done) return;
        started += done.started;
    }
    toasts.show(n("Started again for {count} item", "Started again for {count} items", started));
}

// ---- What the upkeep found ----

const upkeep = useLoaded(() => bridge().maintenanceReport());

// The directories of the libraries, to have one checked for files that
// are gone. Asked for when the upkeep is looked at.
const directories = useLoaded(async () => (part.value === "upkeep" ? bridge().serverDirectories(undefined) : undefined), [part]);
const toCheck = ref("");

async function checkChosen(): Promise<void> {
    const chosen = directories.value.value?.find((one) => one.id === toCheck.value);
    if (!chosen) return;
    const started = await ask(() => bridge().checkMissingFiles(chosen.node, chosen.id));
    if (started === undefined) return;
    toasts.show(
        started
            ? t("Checking; what is found comes under what the upkeep found")
            : t("The directory is being checked already"),
    );
}

// ---- A file ----

const typed = ref(typeof route.query.path === "string" ? route.query.path : "");
const file = ref<PathReport>();
const fileError = ref<string>();
const fileLoading = ref(false);
const conversion = ref<ReportSection[]>();
const choices = ref<{ id: string; path: string }[]>([]);

async function look(get: () => Promise<PathReport>): Promise<void> {
    fileLoading.value = true;
    fileError.value = undefined;
    conversion.value = undefined;
    file.value = await ask(get);
    fileLoading.value = false;
}

function lookAtPath(): void {
    const path = typed.value.trim();
    if (path) void look(() => bridge().pathReport(path));
}

async function lookAtItem(item: string): Promise<void> {
    fileLoading.value = true;
    const files = (await ask(() => bridge().serverFiles(item))) ?? [];
    fileLoading.value = false;
    choices.value = files.length > 1 ? files : [];
    if (files.length === 1) void look(() => bridge().fileReport(files[0].id));
    else if (!files.length) fileError.value = t("The Server Has No File for This");
}

async function showConversion(): Promise<void> {
    const id = file.value?.file;
    if (id) conversion.value = await ask(() => bridge().transcodeReport(id));
}

async function lookAgain(): Promise<void> {
    const id = file.value?.file;
    if (!id) return;
    const done = await ask(() => bridge().lookAtFileAgain(id));
    if (done) toasts.show(n("Started again for {count} item", "Started again for {count} items", done.started));
}

async function checkDirectory(): Promise<void> {
    const found = file.value;
    if (!found?.directory) return;
    const started = await ask(() => bridge().checkMissingFiles(found.node, found.directory!));
    if (started === undefined) return;
    toasts.show(
        started
            ? t("Checking; what is found comes under what the upkeep found")
            : t("The directory is being checked already"),
    );
}

watch(
    () => [route.query.item, route.query.path],
    ([item, path]) => {
        if (typeof item === "string") void lookAtItem(item);
        else if (typeof path === "string") lookAtPath();
    },
    { immediate: true },
);

// ---- The settings of a node ----

const details = useLoaded(() => bridge().serverDetails());
const node = ref<string>();
const wanted = ref("");
const settings = useLoaded(() => bridge().nodeConfig(node.value), [node]);
</script>

<template>
    <div class="diagnostics">
        <h1>{{ t("Diagnostics") }}</h1>
        <nav class="parts">
            <button
                v-for="[id, title] in parts"
                :key="id"
                class="part"
                :aria-pressed="part === id"
                @click="part = id"
            >
                {{ t(title) }}
                <span v-if="id === 'failed' && failedCount.value.value" class="badge">{{ failedCount.value.value }}</span>
            </button>
        </nav>

        <section v-if="part === 'failed'">
            <p class="about">{{ t("Work the server gave up on after trying a few times, the oldest first. Try it again when what made it fail is solved.") }}</p>
            <BoneLines v-if="!failed.value.value && failed.loading.value" />
            <PageState v-else-if="!failed.value.value" :error="failed.error.value" @retry="failed.reload" />
            <PageState v-else-if="!failed.value.value.length" :empty="t('Nothing Failed')" />
            <template v-else>
                <div class="actions all">
                    <button class="button quiet" @click="retryAll"><RotateCcw :size="18" />{{ t("Try Everything Again") }}</button>
                    <button class="button quiet danger" @click="discardAll"><Trash2 :size="18" />{{ t("Throw Everything Away…") }}</button>
                </div>
                <ul class="list">
                    <li v-for="work in failed.value.value" :key="work.id" class="work" :class="{ opened: open === work.id }">
                        <button class="summary" :aria-expanded="open === work.id" @click="open = open === work.id ? undefined : work.id">
                            <div class="names">
                                <strong>{{ work.kind ?? t("Unknown work") }}</strong>
                                <span v-if="work.message" class="message">{{ work.message }}</span>
                            </div>
                            <span v-if="work.ago" class="ago">{{ work.ago }}</span>
                            <ChevronDown :size="20" :class="{ turned: open === work.id }" />
                        </button>
                        <div v-if="open === work.id" class="more">
                            <div v-if="work.queue" class="names"><span>{{ t("Failed in") }}</span>{{ work.queue }}</div>
                            <div v-if="work.payload" class="long">
                                <div class="names"><span>{{ t("What it was about") }}</span></div>
                                <button class="icon-button" :aria-label="t('Copy')" :title="t('Copy')" @click="copy(work.payload)"><Copy :size="18" /></button>
                                <pre>{{ work.payload }}</pre>
                            </div>
                            <div v-if="work.trace" class="long">
                                <div class="names"><span>{{ t("Where it failed") }}</span></div>
                                <button class="icon-button" :aria-label="t('Copy')" :title="t('Copy')" @click="copy(work.trace)"><Copy :size="18" /></button>
                                <pre>{{ work.trace }}</pre>
                            </div>
                            <div class="actions">
                                <button class="button" @click="settle(false, [work.id], undefined)">{{ t("Try Again") }}</button>
                                <button v-if="work.kind" class="button" @click="settle(false, undefined, work.kind)">
                                    {{ t("Try all of {kind} again", { kind: work.kind }) }}
                                </button>
                                <button class="button danger" @click="discardOne(work)">{{ t("Throw Away…") }}</button>
                            </div>
                        </div>
                    </li>
                </ul>
            </template>
        </section>

        <section v-else-if="part === 'incomplete'">
            <div class="choose">
                <select v-model="check" class="field" :aria-label="t('Incomplete in the Libraries')">
                    <option v-for="one in checks" :key="one.id" :value="one.id">{{ one.title }}</option>
                </select>
                <select v-model="library" class="field" :aria-label="t('Library')">
                    <option value="">{{ t("All Libraries") }}</option>
                    <option v-for="one in (libraries.value.value ?? []).filter((one) => one.kind !== 'PHOTO')" :key="one.id" :value="one.id">
                        {{ one.title }}
                    </option>
                </select>
            </div>
            <p class="about">{{ checkAbout }}</p>
            <BoneLines v-if="!findings.value.value && findings.loading.value" />
            <PageState v-else-if="!findings.value.value" :error="findings.error.value" @retry="findings.reload" />
            <template v-else>
                <h2>
                    {{
                        findings.value.value.total > findings.value.value.items.length
                            ? t("{total} found, the first {shown} shown", { total: findings.value.value.total, shown: findings.value.value.items.length })
                            : n("{count} found", "{count} found", findings.value.value.total)
                    }}
                </h2>
                <ul class="list">
                    <li v-for="item in findings.value.value.items" :key="item.id">
                        <div class="names">
                            <strong>{{ item.title ?? item.id }}</strong>
                            <span>{{ [item.kind, item.detail].filter(Boolean).join(" · ") }}</span>
                        </div>
                        <button
                            v-if="item.redo"
                            class="icon-button"
                            :aria-label="t('Have the server try this one again')"
                            :title="t('Have the server try this one again')"
                            @click="redo([item])"
                        >
                            <RefreshCw :size="18" />
                        </button>
                    </li>
                </ul>
                <div v-if="check !== 'DuplicateTmdbIds' && findings.value.value.items.some((item) => item.redo)" class="actions">
                    <button class="button" @click="redo(findings.value.value.items)">{{ t("Have the Server Try All of These Again") }}</button>
                </div>
            </template>
        </section>

        <section v-else-if="part === 'upkeep'">
            <BoneLines v-if="!upkeep.value.value && upkeep.loading.value" open />
            <PageState v-else-if="!upkeep.value.value" :error="upkeep.error.value" @retry="upkeep.reload" />
            <PageState v-else-if="!upkeep.value.value.length" :empty="t('No Upkeep Job Ran Yet')" />
            <ReportSections v-else :sections="upkeep.value.value" />
            <form v-if="directories.value.value?.length" class="choose" @submit.prevent="checkChosen">
                <select v-model="toCheck" class="field" :aria-label="t('Directory to check')">
                    <option value="" disabled>{{ t("Check a directory for files that are gone…") }}</option>
                    <option v-for="one in directories.value.value" :key="one.id" :value="one.id">{{ one.name }} · {{ one.library }}</option>
                </select>
                <button class="button" type="submit" :disabled="!toCheck">{{ t("Check") }}</button>
            </form>
        </section>

        <section v-else-if="part === 'file'">
            <p class="about">{{ t("Why a file is or is not in a library: type its path as the server sees it. For a file that is in a library, the menu of its film or episode has the same.") }}</p>
            <form class="choose" @submit.prevent="lookAtPath">
                <input v-model="typed" class="field" :placeholder="t('Path on the server')" :aria-label="t('Path on the server')" />
                <button class="button primary" type="submit">{{ t("Look") }}</button>
            </form>
            <ul v-if="choices.length" class="list">
                <li v-for="one in choices" :key="one.id">
                    <button class="summary" @click="look(() => bridge().fileReport(one.id))">
                        <div class="names"><strong>{{ one.path }}</strong></div>
                    </button>
                </li>
            </ul>
            <BoneLines v-if="fileLoading" open />
            <PageState v-else-if="fileError" :empty="fileError" />
            <template v-else-if="file">
                <ReportSections :sections="file.sections" />
                <div class="actions">
                    <button v-if="file.file" class="button" @click="showConversion">{{ t("How Its Conversion Stands") }}</button>
                    <button v-if="file.file" class="button" @click="lookAgain">{{ t("Have the Server Look Into the File Again") }}</button>
                    <button v-if="file.directory" class="button" @click="checkDirectory">{{ t("Check Its Directory for Files That Are Gone") }}</button>
                </div>
                <template v-if="conversion">
                    <h2>{{ t("Conversion of the File") }}</h2>
                    <ReportSections :sections="conversion" />
                </template>
            </template>
        </section>

        <section v-else>
            <p class="about">{{ t("What the node really runs with, and where each value comes from. Secrets are hidden.") }}</p>
            <div class="choose">
                <select v-if="(details.value.value?.nodes.length ?? 0) > 1" v-model="node" class="field" :aria-label="t('Node')">
                    <option v-for="one in details.value.value?.nodes ?? []" :key="one.id" :value="one.url">{{ one.name }}</option>
                </select>
                <input v-model="wanted" class="field" type="search" :placeholder="t('Search settings')" :aria-label="t('Search settings')" />
            </div>
            <BoneLines v-if="!settings.value.value && settings.loading.value" :count="8" open />
            <PageState v-else-if="!settings.value.value" :error="settings.error.value" @retry="settings.reload" />
            <ReportSections v-else :sections="settings.value.value" :filter="wanted" />
        </section>
    </div>
</template>

<style scoped>
.diagnostics {
    max-width: 820px;
    display: grid;
    gap: var(--gap-5);
    padding: var(--gap-4) var(--page-pad);
}

section {
    display: grid;
    gap: var(--gap-3);
}

/* The parts of the page, one of them open. */
.parts {
    justify-self: start;
    max-width: 100%;
    display: flex;
    padding: 3px;
    border-radius: var(--radius-pill);
    background: var(--surface-2);
    overflow-x: auto;
}

.part {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    min-height: 34px;
    padding-inline: var(--gap-4);
    border-radius: var(--radius-pill);
    color: var(--text-dim);
    font-weight: 600;
    font-size: var(--text-s);
    white-space: nowrap;
    transition: background var(--quick) var(--ease), color var(--quick) var(--ease);
}

.part:hover {
    color: var(--text);
}

.part[aria-pressed="true"] {
    background: var(--accent);
    color: var(--on-accent);
}

.badge {
    min-width: 20px;
    padding: 0 6px;
    border-radius: var(--radius-pill);
    background: var(--danger);
    color: var(--bg);
    font-size: var(--text-xs);
    font-variant-numeric: tabular-nums;
    line-height: 20px;
    text-align: center;
}

.actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
}

/* What goes for all of the list stands over it, at its end. */
.actions.all {
    justify-content: flex-end;
}

.choose {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
}

.choose .field {
    flex: 1;
    min-width: 200px;
}

.about {
    color: var(--text-dim);
}

/* One sheet, a line between what is on it. */
.list {
    list-style: none;
    margin: 0;
    padding: 0;
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--surface);
}

.list li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 0 var(--gap-3);
    min-height: 56px;
    padding: var(--gap-2) var(--gap-4);
}

.list li + li {
    border-top: 1px solid var(--line);
}

/* A line to press is pressed anywhere on it. */
.list li:has(> .summary) {
    padding: 0;
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: 2px;
    text-align: start;
}

.names span {
    font-size: var(--text-s);
    color: var(--text-dim);
    overflow-wrap: anywhere;
}

.summary {
    flex: 1;
    min-width: 0;
    min-height: 56px;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    padding: var(--gap-3) var(--gap-4);
    transition: background var(--quick) var(--ease);
}

.summary:hover {
    background: var(--surface-2);
}

.summary:focus-visible {
    outline-offset: -2px;
    border-radius: var(--radius);
}

.summary svg {
    flex: none;
    color: var(--text-faint);
    transition: transform var(--quick) var(--ease);
}

.turned {
    transform: rotate(180deg);
}

/* Closed, a long message is cut after two lines. */
.work:not(.opened) .message {
    display: -webkit-box;
    -webkit-box-orient: vertical;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    overflow: hidden;
}

.ago {
    flex: none;
    font-size: var(--text-s);
    color: var(--text-faint);
    white-space: nowrap;
}

.more {
    flex-basis: 100%;
    display: grid;
    gap: var(--gap-3);
    padding: var(--gap-1) var(--gap-4) var(--gap-4);
}

.long {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
}

.long pre {
    flex-basis: 100%;
    max-height: 220px;
    margin: 0;
    padding: var(--gap-3);
    overflow: auto;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    font: var(--text-s) / 1.5 ui-monospace, "Adwaita Mono", monospace;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
}
</style>
