<script setup lang="ts">
// The profiles of a Plex Home, to go on as another one of them.
import { ref } from "vue";
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { Lock } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Profile } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import PageState from "./PageState.vue";

const emit = defineEmits<{ close: [] }>();
const session = useSession();
const profiles = useLoaded(() => bridge().profiles());
const asked = ref<Profile>();
const pin = ref("");
const busy = ref(false);

async function choose(profile: Profile): Promise<void> {
    if (profile.protected && asked.value?.id !== profile.id) {
        asked.value = profile;
        pin.value = "";
        return;
    }
    busy.value = true;
    const done = await session.guarded(() => bridge().switchProfile(profile.id, profile.protected ? pin.value : undefined));
    busy.value = false;
    if (done) {
        await session.nowConnected();
        emit("close");
    } else pin.value = "";
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">{{ t("Who is watching?") }}</DialogTitle>
                <form v-if="asked" class="pin" @submit.prevent="choose(asked)">
                    <label>
                        {{ t("PIN of {name}", { name: asked.title }) }}
                        <input v-model="pin" class="field" type="password" inputmode="numeric" autocomplete="off" maxlength="4" autofocus />
                    </label>
                    <div class="dialog-actions">
                        <button type="button" class="button quiet" @click="asked = undefined">{{ t("Back") }}</button>
                        <button class="button primary" :disabled="busy || pin.length < 4">{{ t("Continue") }}</button>
                    </div>
                </form>
                <template v-else>
                    <div class="profiles">
                        <button v-for="profile in profiles.value.value ?? []" :key="profile.id" class="profile" :disabled="busy" @click="choose(profile)">
                            <span class="face">
                                <img v-if="profile.thumb" :src="profile.thumb" alt="" referrerpolicy="no-referrer" />
                                <Lock v-if="profile.protected" class="lock" :size="14" />
                            </span>
                            {{ profile.title }}
                        </button>
                    </div>
                    <PageState v-if="!profiles.value.value?.length" :loading="profiles.loading.value" :error="profiles.error.value" @retry="profiles.reload" />
                    <div class="dialog-actions"><DialogClose class="button">{{ t("Close") }}</DialogClose></div>
                </template>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>

<style scoped>
.profiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(104px, 1fr));
    gap: var(--gap-4);
}

.profile {
    display: grid;
    justify-items: center;
    gap: var(--gap-2);
    padding: var(--gap-3);
    border-radius: var(--radius);
    font-weight: 600;
}

.profile:hover:not(:disabled) {
    background: var(--surface-2);
}

.face {
    position: relative;
    width: 72px;
    height: 72px;
    border-radius: 50%;
    background: var(--surface-3);
}

.face img {
    width: 100%;
    height: 100%;
    border-radius: 50%;
    object-fit: cover;
}

.lock {
    position: absolute;
    right: 0;
    bottom: 0;
    padding: 4px;
    box-sizing: content-box;
    border-radius: 50%;
    background: var(--surface);
}

.pin label {
    display: grid;
    gap: var(--gap-2);
    color: var(--text-dim);
}
</style>
