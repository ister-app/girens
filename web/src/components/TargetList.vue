<script setup lang="ts">
// What there is to play on instead of this page, each with the button that
// connects to it or lets go of it. Players that are off are not here: those
// are with the devices in the preferences.
import { computed, ref } from "vue";
import { LoaderCircle, MonitorSmartphone } from "@lucide/vue";
import { platformName } from "@/core/format";
import type { RemoteTarget } from "@/core/bridge";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useRemote } from "@/stores/remote";

const player = usePlayer();
const remote = useRemote();
/** The target that is being connected to, which takes a moment. */
const busy = ref<string>();

/** A session of someone else whose controls were taken: no target of the list plays it. */
const loose = computed(() => (remote.target ? undefined : remote.steered));
// What plays there can go on here: of a target what the player shows, of a
// session only what its server hands over.
const comesHere = computed(() => (remote.target ? !!player.playing : !!remote.steered?.canFetch));

function kindOf(target: RemoteTarget): string {
    return ["Girens", platformName(target.detail)].filter(Boolean).join(" · ");
}

async function toggle(target: RemoteTarget): Promise<void> {
    busy.value = target.id;
    // Letting go leaves it playing there.
    if (target.chosen) await remote.disconnect();
    else await remote.connect(target.id);
    busy.value = undefined;
}
</script>

<template>
    <div class="targets">
        <p v-if="!remote.targets.length && !loose" class="none">{{ t("None of your other devices is on.") }}</p>
        <ul v-else>
            <li v-if="loose" class="on">
                <span class="mark"><MonitorSmartphone :size="20" /></span>
                <div class="names">
                    <strong>{{ remote.elsewhere }}</strong>
                    <span>{{ t("Controlled from here") }}</span>
                </div>
                <button class="button" @click="remote.disconnect()">{{ t("Disconnect") }}</button>
            </li>
            <li v-for="target in remote.targets" :key="target.id" :class="{ on: target.chosen }">
                <span class="mark"><MonitorSmartphone :size="20" /></span>
                <div class="names">
                    <strong>{{ target.name }}</strong>
                    <span v-if="busy === target.id && !target.chosen">{{ t("Connecting…") }}</span>
                    <span v-else-if="target.chosen">{{ t("Connected") }}</span>
                    <span v-else>{{ kindOf(target) }}</span>
                </div>
                <LoaderCircle v-if="busy === target.id" class="spin" :size="22" />
                <button v-else-if="target.chosen" class="button" :disabled="!!busy" @click="toggle(target)">{{ t("Disconnect") }}</button>
                <button v-else class="button primary" :disabled="!!busy" @click="toggle(target)">{{ t("Connect") }}</button>
            </li>
        </ul>
        <!-- The two ways out, told apart. -->
        <template v-if="remote.elsewhere && comesHere">
            <p class="about">{{ t("Disconnect leaves it playing there. Continue here brings it to this device.") }}</p>
            <button class="button quiet" @click="remote.continueHere()">{{ t("Continue here") }}</button>
        </template>
    </div>
</template>

<style scoped>
.targets {
    display: grid;
    justify-items: start;
}

ul {
    justify-self: stretch;
    list-style: none;
    margin: 0;
    padding: 0;
}

li {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 60px;
    padding: var(--gap-2) var(--gap-4);
}

li + li {
    border-top: 1px solid var(--line);
}

.mark {
    flex: none;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    background: var(--surface-2);
    color: var(--text-dim);
}

.on .mark {
    background: var(--accent-soft);
    color: var(--accent);
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
}

.names strong,
.names span {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.names span {
    font-size: var(--text-s);
    color: var(--text-dim);
}

.on .names span {
    color: var(--accent);
}

.spin {
    flex: none;
    margin-inline: var(--gap-4);
}

.none,
.about {
    padding: var(--gap-3) var(--gap-4);
    font-size: var(--text-s);
    color: var(--text-dim);
}

.about {
    padding-bottom: 0;
}

.button.quiet {
    margin: var(--gap-1) var(--gap-2) var(--gap-2);
}
</style>
