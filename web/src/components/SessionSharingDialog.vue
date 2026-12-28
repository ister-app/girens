<script setup lang="ts">
// Who may control one session of the user, whatever is set for the others:
// as the preferences say, everyone, nobody else, or the people ticked.
import { ref } from "vue";
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { bridge } from "@/core/bridge";
import type { ControlScope } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

const props = defineProps<{ session: string }>();
const emit = defineEmits<{ close: [] }>();
const session = useSession();
const people = useLoaded(async () => (await bridge().sharingSettings().catch(() => undefined))?.people ?? []);
// What was chosen is not told back: the dialog starts at what the preferences say.
const scope = ref<ControlScope>();
const chosen = ref<string[]>([]);

function tick(id: string, on: boolean): void {
    chosen.value = on ? [...chosen.value, id] : chosen.value.filter((one) => one !== id);
}

async function save(): Promise<void> {
    await session.guarded(() => bridge().setSessionSharing(props.session, scope.value, [...chosen.value]));
    emit("close");
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">{{ t("Who may control this") }}</DialogTitle>
                <div class="choices">
                    <label><input v-model="scope" type="radio" :value="undefined" /> {{ t("As set in the preferences") }}</label>
                    <label><input v-model="scope" type="radio" value="everyone" /> {{ t("Everyone") }}</label>
                    <label><input v-model="scope" type="radio" value="nobody" /> {{ t("Only me") }}</label>
                    <template v-if="people.value.value?.length">
                        <label><input v-model="scope" type="radio" value="people" /> {{ t("People I choose") }}</label>
                        <template v-if="scope === 'people'">
                            <label v-for="person in people.value.value" :key="person.id" class="person">
                                <input type="checkbox" :checked="chosen.includes(person.id)" @change="tick(person.id, ($event.target as HTMLInputElement).checked)" />
                                {{ person.name }}
                            </label>
                        </template>
                    </template>
                </div>
                <div class="dialog-actions">
                    <DialogClose class="button quiet">{{ t("Cancel") }}</DialogClose>
                    <button class="button primary" @click="save">{{ t("Save") }}</button>
                </div>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>

<style scoped>
.choices {
    display: grid;
}

label {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 40px;
}

.person {
    padding-inline-start: var(--gap-6);
}
</style>
