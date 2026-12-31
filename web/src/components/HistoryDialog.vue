<script setup lang="ts">
// The times the user played an item, to take one back.
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { Trash2 } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Item } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import BoneLines from "./BoneLines.vue";
import PageState from "./PageState.vue";

const props = defineProps<{ item: Item }>();
const emit = defineEmits<{ close: [] }>();
const session = useSession();
const plays = useLoaded(() => bridge().playHistory(props.item.id), [() => props.item.id]);

async function remove(id: string): Promise<void> {
    if (await session.guarded(() => bridge().deletePlay(id))) {
        session.changed();
        void plays.reload();
    }
}

function when(at: number | undefined): string {
    return at ? new Date(at * 1000).toLocaleString([], { dateStyle: "long", timeStyle: "short" }) : t("Unknown");
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">{{ t("Play history") }}</DialogTitle>
                <ul>
                    <li v-for="play in plays.value.value ?? []" :key="play.id">
                        <div>
                            <strong>{{ when(play.at) }}</strong>
                            <span>{{ [play.track, play.album, play.finished ? undefined : t("Not finished")].filter(Boolean).join(" · ") }}</span>
                        </div>
                        <button class="icon-button" :aria-label="t('Remove')" @click="remove(play.id)"><Trash2 :size="18" /></button>
                    </li>
                </ul>
                <BoneLines v-if="!plays.value.value && plays.loading.value" look="bare" :count="3" />
                <PageState
                    v-else-if="!plays.value.value?.length"
                    :loading="plays.loading.value"
                    :error="plays.error.value"
                    :empty="t('Not played yet')"
                    @retry="plays.reload"
                />
                <div class="dialog-actions">
                    <DialogClose class="button">{{ t("Close") }}</DialogClose>
                </div>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>

<style scoped>
ul {
    list-style: none;
    margin: 0;
    padding: 0;
}

li {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 52px;
    border-bottom: 1px solid var(--line);
}

li div {
    flex: 1;
    display: grid;
}

li span {
    font-size: var(--text-s);
    color: var(--text-dim);
}
</style>
