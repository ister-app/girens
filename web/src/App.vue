<script setup lang="ts">
import { nextTick, onMounted, watch } from "vue";
import { LoaderCircle } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import { forgetCovers } from "@/core/covers";
import { settleStart } from "@/core/spatial";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { usePlayer } from "@/stores/player";
import { useRemote } from "@/stores/remote";
import { useSession } from "@/stores/session";
import AppShell from "@/components/AppShell.vue";
import ToastList from "@/components/ToastList.vue";
import SignInView from "@/views/SignInView.vue";
import WaitingView from "@/views/WaitingView.vue";
import ChooseServerView from "@/views/ChooseServerView.vue";
import ServersView from "@/views/ServersView.vue";

const session = useSession();
const player = usePlayer();
const remote = useRemote();

function applyTheme(scheme: string): void {
    if (scheme === "light" || scheme === "dark") document.documentElement.dataset.theme = scheme;
    // A television is watched in the dark, whatever it says of itself.
    else if (tv.value) document.documentElement.dataset.theme = "dark";
    else delete document.documentElement.dataset.theme;
}

// Before the core tells what was chosen: no flash of a light page on a television.
if (tv.value) document.documentElement.dataset.theme = "dark";

// What comes before the pages of a server (signing in, choosing a server)
// has no address: the remote starts anew on each of them.
watch(
    () => session.stage.is,
    () => void nextTick(settleStart),
);

onMounted(async () => {
    await session.boot();
    if (session.stage.is === "failed") return;
    player.listen();
    remote.listen();
    applyTheme(await bridge().setting("color-scheme"));
    // Where playback stopped is told when the page goes.
    window.addEventListener("pagehide", () => void bridge().shutdown());
});

watch(
    () => session.server?.id,
    (id) => {
        forgetCovers();
        if (id) void remote.refresh();
    },
);
</script>

<template>
    <main v-if="session.stage.is === 'starting'" class="center" aria-busy="true">
        <LoaderCircle class="spin" :size="36" />
        <span class="visually-hidden">{{ t("Loading") }}</span>
    </main>
    <main v-else-if="session.stage.is === 'failed'" class="center">
        <h1>Girens</h1>
        <p>{{ t("Girens could not start in this browser.") }}</p>
        <p class="reason">{{ session.stage.reason }}</p>
    </main>
    <SignInView v-else-if="session.stage.is === 'signIn'" />
    <WaitingView
        v-else-if="session.stage.is === 'waiting'"
        :login="session.stage.login"
        :ister="session.stage.ister"
    />
    <ChooseServerView
        v-else-if="session.stage.is === 'chooseServer'"
        :servers="session.stage.servers"
    />
    <ServersView v-else-if="session.stage.is === 'servers'" />
    <AppShell v-else />
    <ToastList />
</template>

<style scoped>
.center {
    height: 100%;
    display: grid;
    place-content: center;
    justify-items: center;
    gap: var(--gap-3);
    padding: var(--gap-5);
    text-align: center;
    color: var(--text-dim);
}

.center h1 {
    color: var(--text);
}

.reason {
    font-size: var(--text-s);
    color: var(--text-faint);
}
</style>

<style>
.spin {
    animation: spin 0.9s linear infinite;
    color: var(--accent);
}

@keyframes spin {
    to {
        transform: rotate(360deg);
    }
}
</style>
