<script setup lang="ts">
// For who runs an Ister server: sending a folder or files into a library.
// The server first tells what it would make of every file; then they go
// in pieces to the node that has the directory.
import { computed, ref, shallowRef, watch } from "vue";
import { FolderUp, FileUp, Square } from "@lucide/vue";
import { bridge, failureText } from "@/core/bridge";
import type { ServerDirectory, UploadPlan, UploadPreview } from "@/core/pkg/girens_bridge";
import { useLoaded } from "@/core/loading";
import { n, t } from "@/i18n";
import { useToasts } from "@/stores/toasts";
import { useUpload } from "@/stores/upload";
import PageState from "@/components/PageState.vue";
import ReportSections from "@/components/ReportSections.vue";

const toasts = useToasts();
const upload = useUpload();

// The photos of a user come in through the photos themselves.
const directories = useLoaded(async () => (await bridge().serverDirectories(undefined)).filter((one) => one.kind !== "PHOTO"));
const chosen = ref("");
const directory = computed<ServerDirectory | undefined>(() => directories.value.value?.find((one) => one.id === chosen.value));

/** What is sent: each file by its place in the folder that was chosen. */
const sources = shallowRef(new Map<string, File>());
/** What the folder that was chosen is called on this device. */
const picked = ref("");
const name = ref("");
const under = ref("");
const loose = ref(false);
const overwrite = ref(false);
const folderInput = ref<HTMLInputElement>();
const filesInput = ref<HTMLInputElement>();

const size = computed(() => [...sources.value.values()].reduce((sum, file) => sum + file.size, 0));

function take(event: Event, folder: boolean): void {
    const input = event.target as HTMLInputElement;
    const found = new Map<string, File>();
    let top = "";
    for (const file of input.files ?? []) {
        // A folder gives each file with the folder in front.
        const parts = (folder ? file.webkitRelativePath || file.name : file.name).split("/");
        if (folder && parts.length > 1) top = parts.shift() ?? "";
        // The server stores nothing that is hidden.
        if (parts.some((part) => part.startsWith("."))) continue;
        found.set(parts.join("/"), file);
    }
    input.value = "";
    if (!found.size) return;
    sources.value = found;
    picked.value = top;
    // Files without a folder get one named after the first of them.
    name.value = top || [...found.keys()][0].replace(/\.[^./]+$/, "");
    loose.value = false;
}

const plan = computed((): UploadPlan | undefined => {
    const to = directory.value;
    if (!to || !sources.value.size || (!loose.value && !name.value.trim())) return undefined;
    return {
        directory: to.id,
        node: to.node,
        under: under.value.trim() || undefined,
        name: loose.value ? undefined : name.value.trim(),
        overwrite: overwrite.value,
        entries: [...sources.value].map(([path, file]) => ({ path, size: file.size })),
    };
});

const preview = shallowRef<UploadPreview>();
const previewing = ref(false);
const onlyLeftOut = ref(false);
// What was asked about changed: what the server said holds no longer.
watch(plan, () => (preview.value = undefined));

async function look(): Promise<void> {
    const asked = plan.value;
    if (!asked) return;
    previewing.value = true;
    try {
        preview.value = await bridge().uploadPreview(asked);
    } catch (failure) {
        console.warn(failure);
        toasts.show(failureText(failure));
    } finally {
        previewing.value = false;
    }
}

const leftOut = computed(() => preview.value?.files.filter((line) => line.tone !== "good").length ?? 0);
const shownFiles = computed(() => {
    const files = preview.value?.files ?? [];
    return onlyLeftOut.value ? files.filter((line) => line.tone !== "good") : files;
});

async function send(): Promise<void> {
    const asked = plan.value;
    if (!asked || !preview.value?.count) return;
    const files = sources.value;
    const called = asked.name ?? picked.value ?? "";
    await upload.start(asked, files, called);
    if (upload.state === "done") toasts.show(t("Everything was sent; the server is looking at the files"));
}

function stop(): void {
    if (confirm(t("Stop sending? What was sent of unfinished files is thrown away."))) void upload.stop();
}

function again(): void {
    upload.clear();
    sources.value = new Map();
    preview.value = undefined;
    picked.value = name.value = under.value = "";
}

function megabytes(bytes: number): string {
    const units = ["B", "kB", "MB", "GB", "TB"];
    let value = bytes;
    let unit = 0;
    while (value >= 1000 && unit < units.length - 1) {
        value /= 1000;
        unit++;
    }
    return `${value.toFixed(unit && value < 100 ? 1 : 0)} ${units[unit]}`;
}
</script>

<template>
    <div class="upload">
        <h1>{{ t("Upload to a library") }}</h1>

        <!-- An upload that is on its way, or that is over, comes first. -->
        <section v-if="upload.state !== 'idle'" class="running" aria-live="polite">
            <h2>
                {{
                    upload.state === "running"
                        ? t("Sending {name}", { name: upload.name })
                        : upload.state === "done"
                          ? t("{name} was sent", { name: upload.name })
                          : upload.state === "stopped"
                            ? t("Sending {name} was stopped", { name: upload.name })
                            : t("Sending {name} failed", { name: upload.name })
                }}
            </h2>
            <progress :value="upload.progress" max="1" />
            <p class="about">{{ upload.text }}</p>
            <p v-if="upload.current && upload.running" class="about">{{ upload.current }}</p>
            <p v-if="upload.error" class="failed">{{ upload.error }}</p>
            <div class="actions">
                <button v-if="upload.running" class="button danger" @click="stop"><Square :size="16" /> {{ t("Stop") }}</button>
                <button v-else class="button primary" @click="again">{{ t("Upload something else") }}</button>
            </div>
        </section>

        <template v-else>
            <p class="about">
                {{ t("A show, an album under its artist, a folder full of artists: the files land where the server looks for them and are picked up when they are complete.") }}
            </p>
            <section>
                <h2>{{ t("Where it goes") }}</h2>
                <PageState v-if="!directories.value.value" :loading="directories.loading.value" :error="directories.error.value" @retry="directories.reload" />
                <ul v-else class="list" role="radiogroup" :aria-label="t('Where it goes')">
                    <li v-for="one in directories.value.value" :key="one.id" :class="{ off: !one.writable }">
                        <label class="pick">
                            <input v-model="chosen" type="radio" name="directory" :value="one.id" :disabled="!one.writable" />
                            <div class="names">
                                <strong>{{ one.name }}</strong>
                                <span>{{ one.about }}</span>
                            </div>
                        </label>
                    </li>
                </ul>
            </section>

            <section>
                <h2>{{ t("What to send") }}</h2>
                <div class="actions">
                    <button class="button" @click="folderInput?.click()"><FolderUp :size="18" /> {{ t("Choose a folder…") }}</button>
                    <button class="button" @click="filesInput?.click()"><FileUp :size="18" /> {{ t("Choose files…") }}</button>
                    <input ref="folderInput" class="hidden" type="file" webkitdirectory multiple :aria-label="t('Choose a folder…')" @change="take($event, true)" />
                    <input ref="filesInput" class="hidden" type="file" multiple :aria-label="t('Choose files…')" @change="take($event, false)" />
                </div>
                <p v-if="sources.size" class="about">
                    {{ [picked, n("{count} file", "{count} files", sources.size), megabytes(size)].filter(Boolean).join(" · ") }}
                </p>
                <template v-if="sources.size">
                    <label class="check">
                        <input v-model="loose" type="checkbox" />
                        {{ t("Send what is in the folder, without the folder itself") }}
                    </label>
                    <label v-if="!loose" class="named">
                        <span>{{ t("Name of the folder on the server") }}</span>
                        <input v-model="name" class="field" />
                    </label>
                    <label class="named">
                        <span>{{ t("Under this folder of the directory (optional)") }}</span>
                        <input v-model="under" class="field" :placeholder="t('For an album: the folder of its artist')" />
                    </label>
                    <label class="check">
                        <input v-model="overwrite" type="checkbox" />
                        {{ t("Replace files that are there already") }}
                    </label>
                </template>
                <div class="actions">
                    <button class="button" :class="{ primary: !preview }" :disabled="!plan || previewing" @click="look">{{ t("Preview") }}</button>
                    <button class="button primary" :disabled="!preview?.count" @click="send">{{ t("Upload") }}</button>
                </div>
            </section>

            <section v-if="preview" class="preview">
                <h2>{{ t("What the server makes of it") }}</h2>
                <p class="summary">{{ preview.summary }}</p>
                <ReportSections :sections="[{ title: t('Folders'), lines: preview.folders }]" />
                <label v-if="leftOut" class="check">
                    <input v-model="onlyLeftOut" type="checkbox" />
                    {{ n("Only the {count} that is not sent", "Only the {count} that are not sent", leftOut) }}
                </label>
                <ReportSections :sections="[{ title: t('Files'), lines: shownFiles }]" />
            </section>
        </template>
    </div>
</template>

<style scoped>
.upload {
    max-width: 820px;
    display: grid;
    gap: var(--gap-5);
    padding: var(--gap-4) var(--page-pad);
}

section {
    display: grid;
    gap: var(--gap-3);
}

.about {
    color: var(--text-dim);
    overflow-wrap: anywhere;
}

.summary {
    font-weight: 600;
}

.failed {
    color: var(--danger);
}

.actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
}

.hidden {
    display: none;
}

.list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: var(--gap-2);
}

.list li {
    border-radius: var(--radius);
    background: var(--surface);
}

.list li.off {
    opacity: 0.6;
}

.pick {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 56px;
    padding: var(--gap-2) var(--gap-4);
    cursor: pointer;
}

.off .pick {
    cursor: default;
}

.pick input,
.check input {
    accent-color: var(--accent);
    width: 16px;
    height: 16px;
    flex: none;
}

.names {
    display: grid;
    min-width: 0;
}

.names span {
    font-size: var(--text-s);
    color: var(--text-dim);
    overflow-wrap: anywhere;
}

.check {
    display: inline-flex;
    align-items: center;
    gap: var(--gap-2);
}

.named {
    display: grid;
    gap: var(--gap-1);
}

.named span {
    font-size: var(--text-s);
    color: var(--text-dim);
}

progress {
    width: 100%;
    height: 8px;
    accent-color: var(--accent);
}
</style>
