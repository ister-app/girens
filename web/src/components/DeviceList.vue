<script setup lang="ts">
// The devices the server knows of this user, to rename or to sign out from here.
import { Pencil, Trash2 } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

const session = useSession();
const known = useLoaded(() => bridge().myDevices().catch(() => []), [() => session.version]);

async function rename(id: string, name: string): Promise<void> {
    const to = prompt(t("Name of the device"), name);
    if (to?.trim() && (await session.guarded(() => bridge().renameDevice(id, to.trim())))) session.changed();
}

async function remove(id: string, name: string): Promise<void> {
    if (!confirm(t("Forget the device {name}?", { name }))) return;
    if (await session.guarded(() => bridge().removeDevice(id))) session.changed();
}

function seen(at: number | undefined): string {
    return at ? new Date(at * 1000).toLocaleString([], { dateStyle: "medium", timeStyle: "short" }) : "";
}
</script>

<template>
    <ul v-if="known.value.value?.length" class="list">
        <li v-for="device in known.value.value" :key="device.id">
            <span class="dot" :class="{ on: device.online }" />
            <div class="names">
                <strong>{{ device.name }}</strong>
                <span>{{ [device.platform, device.own ? t("This device") : seen(device.lastSeen)].filter(Boolean).join(" · ") }}</span>
            </div>
            <button class="icon-button" :aria-label="t('Rename')" @click="rename(device.id, device.name)"><Pencil :size="18" /></button>
            <button v-if="!device.own" class="icon-button" :aria-label="t('Remove')" @click="remove(device.id, device.name)"><Trash2 :size="18" /></button>
        </li>
    </ul>
</template>

<style scoped>
.list {
    list-style: none;
    margin: 0;
    padding: 0;
}

.list li {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 60px;
    padding: var(--gap-2) var(--gap-4);
}

.list li + li {
    border-top: 1px solid var(--line, color-mix(in oklab, var(--text) 10%, transparent));
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
}

.names span {
    font-size: var(--text-s);
    color: var(--text-dim);
}

.dot {
    flex: none;
    width: 10px;
    height: 10px;
    border-radius: 50%;
    background: var(--text-faint);
}

.dot.on {
    background: var(--ok);
}
</style>
