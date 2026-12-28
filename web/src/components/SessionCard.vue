<script setup lang="ts">
// Something that plays elsewhere: its cover, what and where it is, how far
// it is, and a button to pause it without opening it. Its head takes its
// controls: the player here then shows it, and what is pressed there is
// done where it plays. Under it what else can be done with it; what a
// server cannot do is not there, rather than greyed out.
import { computed, ref } from "vue";
import { ArrowDownToLine, Eye, MonitorSmartphone, Pause, Play, Square, Unplug, UserCog } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { RemoteSession } from "@/core/bridge";
import { subtitleOf } from "@/core/format";
import { useLoaded } from "@/core/loading";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { useRemote } from "@/stores/remote";
import { useSession } from "@/stores/session";
import CoverImage from "./CoverImage.vue";
import SessionSharingDialog from "./SessionSharingDialog.vue";

const props = defineProps<{ session: RemoteSession }>();
const signedIn = useSession();
const remote = useRemote();
const shares = ref(false);

/** What it plays, with its cover: the entry of the queue of its player that plays. */
const playing = useLoaded(async () => {
    const queue = await bridge().sessionQueue(props.session.id).catch(() => undefined);
    return queue?.playing === undefined ? undefined : queue.items[queue.playing];
}, [() => props.session.id, () => props.session.title]);
const item = computed(() => playing.value.value);

const following = computed(() => remote.state?.following === props.session.id);
const steered = computed(() => remote.state?.steered === props.session.id);
// A television is played on; it does not take the controls of another player.
const takes = computed(() => props.session.controllable && !tv.value);
/** Who may control it is for the user to say of a session of their own, on an Ister server. */
const shared = computed(() => props.session.ownUser && signedIn.isIster);
const about = computed(() => [props.session.ownUser ? undefined : props.session.userName, props.session.deviceName].filter(Boolean).join(" · "));
const played = computed(() => {
    const whole = props.session.durationMs ?? 0;
    return whole > 0 ? Math.min(1, props.session.positionMs / whole) : undefined;
});

function act(work: () => Promise<unknown>): void {
    void remote.act(work);
}
</script>

<template>
    <article class="card" :class="{ steered }">
        <div class="head">
            <component
                :is="takes ? 'button' : 'div'"
                class="open"
                :aria-label="takes ? t('Control {name}', { name: session.title ?? about }) : undefined"
                @click="takes && remote.steer(session.id)"
            >
                <span class="cover">
                    <CoverImage v-if="item" :id="item.id" :picture="item.cover ?? item.still" :blur="item.coverBlur" :ratio="1" :width="64" />
                    <MonitorSmartphone v-else :size="24" />
                </span>
                <span class="names">
                    <strong>{{ session.title ?? t("Nothing") }}</strong>
                    <span v-if="item && subtitleOf(item)">{{ subtitleOf(item) }}</span>
                    <span class="about">{{ about }}</span>
                    <span v-if="following || steered" class="state">{{ following ? t("You are watching along") : t("Controlled from here") }}</span>
                </span>
            </component>
            <button
                v-if="session.controllable"
                class="icon-button toggle"
                :aria-label="session.paused ? t('Play') : t('Pause')"
                @click="act(() => bridge().remoteControl(session.id, { type: session.paused ? 'play' : 'pause' }))"
            >
                <Play v-if="session.paused" :size="20" fill="currentColor" />
                <Pause v-else :size="20" fill="currentColor" />
            </button>
            <Pause v-else-if="session.paused" class="paused" :size="20" :aria-label="t('Paused')" />
        </div>
        <div v-if="played !== undefined" class="progress" role="progressbar" :aria-valuenow="Math.round(played * 100)" aria-valuemin="0" aria-valuemax="100">
            <span :style="{ width: `${played * 100}%` }" />
        </div>
        <div v-if="remote.state?.canFollow || session.canFetch || steered || shared || session.controllable" class="actions">
            <template v-if="remote.state?.canFollow">
                <button v-if="following" class="button primary" @click="act(() => bridge().stopFollowing())">{{ t("Stop watching along") }}</button>
                <button v-else class="button" @click="act(() => bridge().follow(session.id))"><Eye :size="18" /> {{ t("Watch along") }}</button>
            </template>
            <button v-if="session.canFetch" class="button" @click="act(() => (steered ? bridge().playHere() : bridge().fetch(session.id)))">
                <ArrowDownToLine :size="18" /> {{ t("Continue here") }}
            </button>
            <!-- Hands the controls back; it plays on where it plays. -->
            <button v-if="steered" class="button" @click="remote.disconnect()"><Unplug :size="18" /> {{ t("Disconnect") }}</button>
            <button v-if="shared" class="button" @click="shares = true"><UserCog :size="18" /> {{ t("Who may control this") }}</button>
            <button v-if="session.controllable" class="button" @click="act(() => bridge().remoteControl(session.id, { type: 'stop' }))">
                <Square :size="16" fill="currentColor" /> {{ t("Stop") }}
            </button>
        </div>
        <SessionSharingDialog v-if="shares" :session="session.id" @close="shares = false" />
    </article>
</template>

<style scoped>
.card {
    overflow: hidden;
    border-radius: var(--radius);
    border: 1px solid transparent;
    background: var(--surface);
}

.card.steered {
    border-color: var(--accent);
}

.head {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    padding: var(--gap-3);
}

.open {
    flex: 1;
    min-width: 0;
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    text-align: start;
    border-radius: var(--radius-s);
}

.cover {
    flex: none;
    display: grid;
    place-items: center;
    width: 64px;
    height: 64px;
    overflow: hidden;
    border-radius: var(--radius-s);
    background: var(--surface-2);
    color: var(--text-dim);
}

.cover > :deep(*:not(svg)) {
    width: 100%;
}

.names {
    flex: 1;
    min-width: 0;
    display: grid;
}

.names > * {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.names span {
    font-size: var(--text-s);
}

.names .about {
    color: var(--text-dim);
}

.names .state {
    font-weight: 600;
    color: var(--accent);
}

.toggle {
    flex: none;
    background: var(--surface-2);
    color: var(--text);
}

.paused {
    flex: none;
    margin-inline: var(--gap-2);
    color: var(--text-dim);
}

.progress {
    height: 3px;
    background: var(--surface-2);
}

.progress span {
    display: block;
    height: 100%;
    background: var(--accent);
}

.actions {
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
    padding: var(--gap-3);
}
</style>
