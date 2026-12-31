<script setup lang="ts">
// The pictures of an item, for who runs the server to choose between: the
// ones the server has and the ones it is offered. One can be sent from
// this device, taken out of the video, and what was added removed again.
import { ref, shallowRef, watch } from "vue";
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { Check, Film, Trash2, Upload } from "@lucide/vue";
import { bridge, failureText } from "@/core/bridge";
import type { Item } from "@/core/bridge";
import type { ArtworkChoice } from "@/core/pkg/girens_bridge";
import { coverUrl, forgetCovers } from "@/core/covers";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import { useToasts } from "@/stores/toasts";
import PageState from "./PageState.vue";

const props = defineProps<{ item: Item }>();
const emit = defineEmits<{ close: []; changed: [] }>();
const session = useSession();
const toasts = useToasts();

/** The server takes no larger picture. */
const LARGEST = 20 * 1024 * 1024;
const KINDS = ["image/jpeg", "image/png", "image/webp"];

const background = ref(false);
const choices = shallowRef<(ArtworkChoice & { shown?: string })[]>([]);
const loading = ref(true);
const error = ref<string>();
const busy = ref(false);
const picker = ref<HTMLInputElement>();
const framed = bridge().hasFrameArtwork(props.item.id);
const position = ref("0:01:00");
const asksPosition = ref(false);
let asked = 0;

async function load(): Promise<void> {
    const mine = ++asked;
    loading.value = true;
    try {
        const found = await bridge().artwork(props.item.id, background.value);
        if (mine !== asked) return;
        // One the server has is fetched as the cover of an item is.
        choices.value = await Promise.all(
            found.map(async (one) => ({
                ...one,
                shown: one.stored
                    ? await coverUrl(props.item.id, one.url, background.value ? 320 : 160, background.value ? 180 : 240)
                    : one.url,
            })),
        );
        error.value = undefined;
    } catch (failure) {
        if (mine !== asked) return;
        error.value = failureText(failure);
    } finally {
        if (mine === asked) loading.value = false;
    }
}

watch(background, load, { immediate: true });

/** Does `work`, and shows what the server has after it. */
async function change(work: () => Promise<unknown>): Promise<void> {
    if (busy.value) return;
    busy.value = true;
    const done = await session.guarded(work);
    busy.value = false;
    if (!done) return;
    // The picture of the item is another now.
    forgetCovers();
    session.changed();
    emit("changed");
    await load();
}

async function send(event: Event): Promise<void> {
    const input = event.target as HTMLInputElement;
    const file = input.files?.[0];
    input.value = "";
    if (!file) return;
    if (!KINDS.includes(file.type)) {
        toasts.show(t("Choose a JPEG, PNG or WebP picture"));
        return;
    }
    if (file.size > LARGEST) {
        toasts.show(t("The picture is larger than 20 MB"));
        return;
    }
    const bytes = new Uint8Array(await file.arrayBuffer());
    await change(() => bridge().uploadArtwork(props.item.id, background.value, file.type, bytes));
}

/** `1:02:03`, `2:03` or `45` as milliseconds; nothing for what is no time. */
function milliseconds(text: string): number | undefined {
    const parts = text.trim().split(":").map((part) => part.trim());
    if (!parts.length || parts.length > 3 || parts.some((part) => !/^\d+(\.\d+)?$/.test(part))) return undefined;
    const seconds = parts.reduce((sum, part) => sum * 60 + Number(part), 0);
    return Math.round(seconds * 1000);
}

async function takeFrame(): Promise<void> {
    const at = milliseconds(position.value);
    if (at === undefined) {
        toasts.show(t("Type a time as hours:minutes:seconds"));
        return;
    }
    asksPosition.value = false;
    await change(() => bridge().frameArtwork(props.item.id, background.value, at));
}

function remove(choice: ArtworkChoice): void {
    if (!confirm(t("Remove this picture from the server?"))) return;
    void change(() => bridge().deleteArtwork(choice.key));
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog wide" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">{{ t("Choose artwork") }}</DialogTitle>
                <div class="top">
                    <div class="which" role="tablist">
                        <button class="button" :class="{ primary: !background }" role="tab" :aria-selected="!background" @click="background = false">
                            {{ t("Cover") }}
                        </button>
                        <button class="button" :class="{ primary: background }" role="tab" :aria-selected="background" @click="background = true">
                            {{ t("Background") }}
                        </button>
                    </div>
                    <button class="button" :disabled="busy" @click="picker?.click()"><Upload :size="18" /> {{ t("Upload a picture…") }}</button>
                    <button v-if="framed" class="button" :disabled="busy" @click="asksPosition = !asksPosition">
                        <Film :size="18" /> {{ t("Take from the video…") }}
                    </button>
                    <input ref="picker" class="hidden" type="file" accept="image/jpeg,image/png,image/webp" :aria-label="t('Upload a picture…')" @change="send" />
                </div>
                <form v-if="asksPosition" class="frame" @submit.prevent="takeFrame">
                    <label>
                        <span>{{ t("Where in the video (hours:minutes:seconds)") }}</span>
                        <input v-model="position" class="field" inputmode="numeric" />
                    </label>
                    <button class="button primary" type="submit" :disabled="busy">{{ t("Take this picture") }}</button>
                </form>
                <ul class="choices" :class="{ wide: background }" :aria-busy="loading || undefined">
                    <template v-if="loading && !choices.length">
                        <li v-for="place in 6" :key="place" aria-hidden="true"><div class="bone pick" /></li>
                    </template>
                    <li v-for="choice in choices" :key="choice.key" :class="{ chosen: choice.selected }">
                        <button class="pick" :disabled="busy" :aria-pressed="choice.selected" @click="change(() => bridge().chooseArtwork(props.item.id, background, choice.key))">
                            <img v-if="choice.shown" :src="choice.shown" alt="" loading="lazy" referrerpolicy="no-referrer" />
                            <Check v-if="choice.selected" class="mark" :size="22" />
                        </button>
                        <div class="about">
                            <span>{{
                                [
                                    choice.added ? t("Added here") : choice.stored ? t("On the server") : undefined,
                                    choice.width && choice.height ? `${choice.width}×${choice.height}` : undefined,
                                    choice.language,
                                ]
                                    .filter(Boolean)
                                    .join(" · ")
                            }}</span>
                            <button v-if="choice.added" class="icon-button" :aria-label="t('Remove this picture')" :title="t('Remove this picture')" :disabled="busy" @click="remove(choice)">
                                <Trash2 :size="16" />
                            </button>
                        </div>
                    </li>
                </ul>
                <PageState v-if="!loading && (error || !choices.length)" :error="error" :empty="t('There are no pictures to choose from')" @retry="load" />
                <div class="dialog-actions">
                    <button class="button" :disabled="busy" @click="change(() => bridge().resetArtwork(props.item.id, background))">
                        {{ t("Let the server choose") }}
                    </button>
                    <DialogClose class="button primary">{{ t("Close") }}</DialogClose>
                </div>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>

<style scoped>
.top,
.which,
.frame {
    display: flex;
    flex-wrap: wrap;
    align-items: end;
    gap: var(--gap-2);
}

.top {
    margin-bottom: var(--gap-4);
}

.which {
    margin-inline-end: auto;
}

.frame {
    margin-bottom: var(--gap-4);
}

.frame label {
    display: grid;
    gap: var(--gap-1);
    font-size: var(--text-s);
    color: var(--text-dim);
}

.hidden {
    display: none;
}

.choices {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(120px, 1fr));
    gap: var(--gap-3);
    max-height: 55vh;
    overflow-y: auto;
}

.choices.wide {
    grid-template-columns: repeat(auto-fill, minmax(220px, 1fr));
}

.pick {
    position: relative;
    display: block;
    width: 100%;
    aspect-ratio: 2 / 3;
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--surface-2);
    outline: 2px solid transparent;
}

.wide .pick {
    aspect-ratio: 16 / 9;
}

.chosen .pick {
    outline-color: var(--accent);
}

.pick img {
    width: 100%;
    height: 100%;
    object-fit: cover;
}

.mark {
    position: absolute;
    top: 6px;
    right: 6px;
    padding: 2px;
    border-radius: 50%;
    background: var(--accent);
    color: var(--on-accent);
}

.about {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
    font-size: var(--text-s);
    color: var(--text-dim);
}
</style>
