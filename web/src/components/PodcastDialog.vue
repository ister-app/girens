<script setup lang="ts">
// Looks for a podcast to have the server follow.
import { ref, shallowRef } from "vue";
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { LoaderCircle, Plus } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { FoundPodcast } from "@/core/bridge";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import { useToasts } from "@/stores/toasts";

const emit = defineEmits<{ close: []; followed: [] }>();
const session = useSession();
const toasts = useToasts();
const term = ref("");
const found = shallowRef<FoundPodcast[]>();
const busy = ref(false);

async function search(): Promise<void> {
    if (!term.value.trim()) return;
    busy.value = true;
    await session.guarded(async () => {
        found.value = await bridge().findPodcasts(term.value.trim());
    });
    busy.value = false;
}

async function follow(podcast: FoundPodcast): Promise<void> {
    busy.value = true;
    const done = await session.guarded(() => bridge().followPodcast(podcast.feedUrl));
    busy.value = false;
    if (done) {
        toasts.show(t("The server now follows {name}", { name: podcast.name ?? podcast.feedUrl }));
        session.changed();
        emit("followed");
        emit("close");
    }
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">{{ t("Add a podcast") }}</DialogTitle>
                <form class="form" @submit.prevent="search">
                    <input v-model="term" class="field" type="search" :placeholder="t('Name of a podcast')" autofocus />
                    <button class="button primary" :disabled="busy">{{ t("Search") }}</button>
                </form>
                <LoaderCircle v-if="busy" class="spin wait" :size="28" />
                <ul v-if="found">
                    <li v-for="podcast in found" :key="podcast.feedUrl">
                        <img v-if="podcast.artworkUrl" :src="podcast.artworkUrl" alt="" referrerpolicy="no-referrer" />
                        <div>
                            <strong>{{ podcast.name ?? podcast.feedUrl }}</strong>
                            <span>{{ podcast.author }}</span>
                        </div>
                        <button class="icon-button" :aria-label="t('Follow')" :disabled="busy" @click="follow(podcast)"><Plus :size="20" /></button>
                    </li>
                    <li v-if="!found.length" class="none">{{ t("Nothing found") }}</li>
                </ul>
                <div class="dialog-actions"><DialogClose class="button">{{ t("Close") }}</DialogClose></div>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>

<style scoped>
.form {
    display: flex;
    gap: var(--gap-2);
}

.wait {
    display: block;
    margin: var(--gap-4) auto 0;
}

ul {
    list-style: none;
    margin: var(--gap-3) 0 0;
    padding: 0;
}

li {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 60px;
}

li img {
    width: 48px;
    height: 48px;
    border-radius: var(--radius-s);
}

li div {
    flex: 1;
    min-width: 0;
    display: grid;
}

li span,
.none {
    font-size: var(--text-s);
    color: var(--text-dim);
}
</style>
