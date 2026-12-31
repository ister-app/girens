<script setup lang="ts">
// Who an album of photos is shared with and what each may do there, for
// who the album belongs to and for its managers.
import { ref } from "vue";
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { Trash2 } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { PhotoAlbum } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import BoneLines from "./BoneLines.vue";
import PageState from "./PageState.vue";

const props = defineProps<{ album: PhotoAlbum }>();
const emit = defineEmits<{ close: [] }>();
const session = useSession();
const found = useLoaded(() => bridge().photoAlbumMembers(props.album.id), [() => props.album.id]);
const adds = ref("");
const addsAs = ref("VIEWER");

const roles = (): [string, string][] => [
    ["VIEWER", t("May look")],
    ["CONTRIBUTOR", t("May add photos")],
    ["MANAGER", t("May add photos and say who is in it")],
];

async function set(user: string, role: string | undefined): Promise<void> {
    await session.guarded(() => bridge().setPhotoAlbumMember(props.album.id, user, role));
    await found.reload();
}

async function add(): Promise<void> {
    if (!adds.value) return;
    await set(adds.value, addsAs.value);
    adds.value = "";
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog wide" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">{{ t("Members of {name}", { name: props.album.name }) }}</DialogTitle>
                <ul class="members">
                    <li v-for="member in found.value.value?.members ?? []" :key="member.id">
                        <strong>{{ member.name }}</strong>
                        <select class="field" :value="member.role" :aria-label="t('What {name} may do', { name: member.name })" @change="set(member.id, ($event.target as HTMLSelectElement).value)">
                            <option v-for="[id, name] in roles()" :key="id" :value="id">{{ name }}</option>
                        </select>
                        <button class="icon-button" :aria-label="t('Take {name} out of the album', { name: member.name })" :title="t('Take {name} out of the album', { name: member.name })" @click="set(member.id, undefined)">
                            <Trash2 :size="18" />
                        </button>
                    </li>
                </ul>
                <BoneLines v-if="!found.value.value && found.loading.value" look="bare" plain :count="3" />
                <PageState
                    v-else-if="!found.value.value?.members.length"
                    :loading="found.loading.value"
                    :error="found.error.value"
                    :empty="t('The album is shared with nobody yet')"
                    @retry="found.reload"
                />
                <form v-if="found.value.value?.others.length" class="add" @submit.prevent="add">
                    <select v-model="adds" class="field" :aria-label="t('Add somebody')">
                        <option value="" disabled>{{ t("Add somebody") }}</option>
                        <option v-for="other in found.value.value.others" :key="other.id" :value="other.id">{{ other.name }}</option>
                    </select>
                    <select v-model="addsAs" class="field" :aria-label="t('What they may do')">
                        <option v-for="[id, name] in roles()" :key="id" :value="id">{{ name }}</option>
                    </select>
                    <button class="button primary" type="submit" :disabled="!adds">{{ t("Add") }}</button>
                </form>
                <div class="dialog-actions">
                    <DialogClose class="button">{{ t("Close") }}</DialogClose>
                </div>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>

<style scoped>
.members {
    list-style: none;
    margin: 0;
    padding: 0;
}

.members li,
.add {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: var(--gap-2);
    min-height: 52px;
}

.members li {
    border-bottom: 1px solid var(--line);
}

.members strong {
    flex: 1 1 140px;
}

.field {
    flex: 1 1 180px;
    width: auto;
}

.add {
    margin-top: var(--gap-4);
}
</style>
