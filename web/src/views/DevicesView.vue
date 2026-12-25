<script setup lang="ts">
// What plays on other devices, to steer it or to take it over. The devices
// the server knows of this user are in the preferences.
import { onMounted } from "vue";
import { ArrowDownToLine, Eye, MonitorSmartphone, Pause, Play, SkipBack, SkipForward, Square } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { RemoteControl, RemoteSession } from "@/core/bridge";
import { clock } from "@/core/format";
import { t } from "@/i18n";
import { useRemote } from "@/stores/remote";
import { useSession } from "@/stores/session";
import PageState from "@/components/PageState.vue";
import SeekBar from "@/components/SeekBar.vue";

const session = useSession();
const remote = useRemote();

onMounted(() => void remote.refresh());

function tell(one: RemoteSession, control: RemoteControl): void {
    void session.guarded(() => bridge().remoteControl(one.id, control));
}

function act(work: () => Promise<unknown>): void {
    void session.guarded(work).then(() => remote.refresh());
}
</script>

<template>
    <div class="devices">
        <h1>{{ t("Now playing") }}</h1>

        <section>
            <PageState v-if="!remote.state?.sessions.length" :empty="t('Nothing is playing on another device')" />
            <article v-for="one in remote.state?.sessions ?? []" :key="one.id" class="card">
                <header>
                    <MonitorSmartphone :size="22" />
                    <div class="names">
                        <strong>{{ one.title ?? t("Nothing") }}</strong>
                        <span>{{ [one.deviceName, one.ownUser ? undefined : one.userName, one.own ? t("This device") : undefined].filter(Boolean).join(" · ") }}</span>
                    </div>
                </header>
                <SeekBar
                    v-if="one.durationMs"
                    times
                    :position-ms="one.positionMs"
                    :duration-ms="one.durationMs"
                    @seek="(to) => tell(one, { type: 'seek', positionMs: Math.round(to) })"
                />
                <div v-else class="time">{{ clock(one.positionMs) }}</div>
                <div v-if="!one.own" class="row">
                    <template v-if="one.controllable">
                        <button class="icon-button" :aria-label="t('Previous')" @click="tell(one, { type: 'previous' })"><SkipBack :size="20" /></button>
                        <button class="icon-button" :aria-label="one.paused ? t('Play') : t('Pause')" @click="tell(one, { type: one.paused ? 'play' : 'pause' })">
                            <Play v-if="one.paused" :size="20" fill="currentColor" />
                            <Pause v-else :size="20" fill="currentColor" />
                        </button>
                        <button class="icon-button" :aria-label="t('Next')" @click="tell(one, { type: 'next' })"><SkipForward :size="20" /></button>
                        <button class="icon-button" :aria-label="t('Stop')" @click="tell(one, { type: 'stop' })"><Square :size="18" fill="currentColor" /></button>
                    </template>
                    <span class="spacer" />
                    <button v-if="one.canFetch" class="button" @click="act(() => bridge().fetch(one.id))">
                        <ArrowDownToLine :size="18" /> {{ t("Play here") }}
                    </button>
                    <template v-if="remote.state?.canFollow">
                        <button v-if="remote.state.following === one.id" class="button primary" @click="act(() => bridge().stopFollowing())">
                            {{ t("Stop watching along") }}
                        </button>
                        <button v-else class="button" @click="act(() => bridge().follow(one.id))"><Eye :size="18" /> {{ t("Watch along") }}</button>
                    </template>
                </div>
            </article>
        </section>

        <section v-if="remote.state?.canMove && remote.devices.length">
            <h2>{{ t("Move what plays here to") }}</h2>
            <div class="chips">
                <button v-for="device in remote.devices" :key="device.id" class="button" @click="act(() => bridge().moveTo(device.id))">
                    {{ device.name }}
                </button>
            </div>
        </section>
    </div>
</template>

<style scoped>
.devices {
    max-width: 760px;
    display: grid;
    gap: var(--gap-6);
    padding: var(--gap-4) var(--page-pad);
}

section {
    display: grid;
    gap: var(--gap-3);
}

.card {
    display: grid;
    gap: var(--gap-3);
    padding: var(--gap-4);
    border-radius: var(--radius);
    background: var(--surface);
}

.card header,
.row {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
}

.names span,
.time {
    font-size: var(--text-s);
    color: var(--text-dim);
}

.spacer {
    flex: 1;
}

.row {
    flex-wrap: wrap;
}

.chips {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
}
</style>
