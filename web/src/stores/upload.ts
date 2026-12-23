// Files that are being sent into a library of an Ister server. Kept apart
// from the page that started it, so that it goes on while the user looks
// at something else in Girens.

import { defineStore } from "pinia";
import { computed, ref, shallowRef } from "vue";
import { bridge, failureText } from "@/core/bridge";
import type { UploadPlan, UploadSession } from "@/core/pkg/girens_bridge";
import { t } from "@/i18n";

export type UploadState = "idle" | "running" | "done" | "stopped" | "failed";

export const useUpload = defineStore("upload", () => {
    const state = ref<UploadState>("idle");
    /** What it is called on the server, to say what is being sent. */
    const name = ref("");
    const files = ref(0);
    const filesDone = ref(0);
    const bytes = ref(0);
    const bytesDone = ref(0);
    /** The file that is on its way. */
    const current = ref<string>();
    const error = ref<string>();
    const session = shallowRef<UploadSession>();
    let node: string | undefined;
    let stopping = false;

    const running = computed(() => state.value === "running");
    const progress = computed(() => (bytes.value ? Math.min(1, bytesDone.value / bytes.value) : 0));
    const text = computed(() => {
        try {
            return bridge().uploadProgressText(filesDone.value, files.value, bytesDone.value, bytes.value);
        } catch {
            return "";
        }
    });

    function warn(event: BeforeUnloadEvent): void {
        event.preventDefault();
    }

    /**
     * Sends the files of `plan`, each found in `sources` by its place in
     * the folder. Comes back when all are sent, or it stopped or failed.
     */
    async function start(plan: UploadPlan, sources: Map<string, File>, called: string): Promise<void> {
        if (running.value) return;
        state.value = "running";
        name.value = called;
        error.value = undefined;
        current.value = undefined;
        files.value = filesDone.value = bytes.value = bytesDone.value = 0;
        session.value = undefined;
        stopping = false;
        node = plan.node;
        window.addEventListener("beforeunload", warn);
        try {
            const core = bridge();
            const taken = await core.startUpload(plan);
            session.value = taken;
            const open = taken.files.filter((file) => file.open);
            files.value = open.length;
            bytes.value = open.reduce((sum, file) => sum + file.size, 0);
            bytesDone.value = open.reduce((sum, file) => sum + Math.min(file.received, file.size), 0);
            for (const file of open) {
                const source = sources.get(file.path);
                if (!source) throw new Error(t("The file {name} is not there any more", { name: file.path }));
                current.value = file.path;
                let offset = Math.min(file.received, file.size);
                while (offset < file.size) {
                    if (stopping) return;
                    const end = Math.min(file.size, offset + file.piece);
                    const piece = new Uint8Array(await source.slice(offset, end).arrayBuffer());
                    // Where the server says the file goes on, which is not
                    // always right after this piece.
                    const next = Math.min(await core.uploadPiece(node, taken.id, file.id, offset, piece), file.size);
                    bytesDone.value += next - offset;
                    offset = next;
                }
                if (stopping) return;
                await core.finishUploadFile(node, taken.id, file.id);
                filesDone.value++;
            }
            current.value = undefined;
            state.value = "done";
        } catch (failure) {
            console.warn(failure);
            if (!stopping) {
                error.value = failureText(failure);
                state.value = "failed";
                // What was sent of unfinished files is of no use to anybody.
                const left = session.value;
                if (left) void bridge().stopUpload(node, left.id).catch(() => undefined);
            }
        } finally {
            window.removeEventListener("beforeunload", warn);
        }
    }

    /** Stops what is being sent; the server throws away the files that were not finished. */
    async function stop(): Promise<void> {
        if (!running.value) return;
        stopping = true;
        state.value = "stopped";
        const left = session.value;
        if (left) await bridge().stopUpload(node, left.id).catch((failure) => console.warn(failure));
    }

    /** Forgets an upload that is over, to start another. */
    function clear(): void {
        if (!running.value) state.value = "idle";
    }

    return { state, name, files, filesDone, bytes, bytesDone, current, error, running, progress, text, start, stop, clear };
});
