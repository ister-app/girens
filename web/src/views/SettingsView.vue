<script setup lang="ts">
// What the user prefers: how the page looks and how things are played.
import { onMounted, reactive } from "vue";
import { bridge } from "@/core/bridge";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

const session = useSession();
const values = reactive<Record<string, string>>({});
const keys = ["color-scheme", "play-media-direct", "transcode-media-to-resolution", "prefer-music-clips"];
const resolutions = ["3840x2160", "1920x1080", "1280x720", "720x480"];

onMounted(async () => {
    for (const key of keys) values[key] = await bridge().setting(key);
});

async function set(key: string, value: string): Promise<void> {
    values[key] = value;
    await session.guarded(() => bridge().setSetting(key, value));
    if (key === "color-scheme") {
        if (value === "auto") delete document.documentElement.dataset.theme;
        else document.documentElement.dataset.theme = value;
    }
}

function toggle(key: string): void {
    void set(key, values[key] === "true" ? "false" : "true");
}
</script>

<template>
    <div class="settings">
        <h1>{{ t("Preferences") }}</h1>

        <section>
            <h2>{{ t("Appearance") }}</h2>
            <label class="row">
                <span>{{ t("Colour scheme") }}</span>
                <select class="field" :value="values['color-scheme']" @change="set('color-scheme', ($event.target as HTMLSelectElement).value)">
                    <option value="auto">{{ t("Follow the system") }}</option>
                    <option value="light">{{ t("Light") }}</option>
                    <option value="dark">{{ t("Dark") }}</option>
                </select>
            </label>
        </section>

        <section>
            <h2>{{ t("Playback") }}</h2>
            <label class="row">
                <span>
                    {{ t("Play media as it is") }}
                    <small>{{ t("Without converting it on the server; not every browser plays every file") }}</small>
                </span>
                <input type="checkbox" role="switch" :checked="values['play-media-direct'] === 'true'" @change="toggle('play-media-direct')" />
            </label>
            <label v-if="session.server?.canChooseResolution" class="row">
                <span>{{ t("Resolution when converting") }}</span>
                <select
                    class="field"
                    :value="values['transcode-media-to-resolution']"
                    @change="set('transcode-media-to-resolution', ($event.target as HTMLSelectElement).value)"
                >
                    <option v-for="one in resolutions" :key="one" :value="one">{{ one.split("x")[1] }}p</option>
                </select>
            </label>
            <label class="row">
                <span>{{ t("Prefer music clips") }}</span>
                <input type="checkbox" role="switch" :checked="values['prefer-music-clips'] === 'true'" @change="toggle('prefer-music-clips')" />
            </label>
        </section>

        <section>
            <h2>{{ t("Account") }}</h2>
            <div class="row">
                <span>
                    {{ session.account?.name }}
                    <small>{{ session.server?.name ?? session.server?.host }}</small>
                </span>
                <button class="button" @click="session.toOverview()">{{ t("Accounts") }}</button>
                <button class="button danger" @click="session.signOut()">{{ t("Sign out") }}</button>
            </div>
        </section>
    </div>
</template>

<style scoped>
.settings {
    max-width: 720px;
    padding: var(--gap-4) var(--page-pad);
    display: grid;
    gap: var(--gap-6);
}

section {
    display: grid;
    gap: var(--gap-2);
}

h2 {
    margin-bottom: var(--gap-1);
}

.row {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 60px;
    padding: var(--gap-2) var(--gap-4);
    border-radius: var(--radius);
    background: var(--surface);
}

.row > span {
    flex: 1;
    display: grid;
    font-weight: 600;
}

small {
    font-weight: 400;
    font-size: var(--text-s);
    color: var(--text-dim);
}

.row .field {
    width: auto;
    min-height: 38px;
}

input[role="switch"] {
    appearance: none;
    flex: none;
    width: 44px;
    height: 26px;
    border-radius: 13px;
    background: var(--surface-3);
    position: relative;
    cursor: pointer;
    transition: background var(--quick) var(--ease);
}

input[role="switch"]::after {
    content: "";
    position: absolute;
    top: 3px;
    left: 3px;
    width: 20px;
    height: 20px;
    border-radius: 50%;
    background: var(--text);
    transition: translate var(--quick) var(--ease);
}

input[role="switch"]:checked {
    background: var(--accent);
}

input[role="switch"]:checked::after {
    translate: 18px 0;
    background: var(--on-accent);
}
</style>
