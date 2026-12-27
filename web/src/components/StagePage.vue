<script setup lang="ts">
const logo = `${import.meta.env.BASE_URL}girens.svg`;
// The page around signing in and choosing a server.
import { ArrowLeft } from "@lucide/vue";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

defineProps<{ title: string; text?: string }>();
const session = useSession();
</script>

<template>
    <main class="stage">
        <div class="card">
            <button
                v-if="session.behindOverview"
                class="icon-button back"
                :aria-label="t('Back')"
                @click="session.leaveOverview()"
            >
                <ArrowLeft :size="20" />
            </button>
            <img class="logo" :src="logo" alt="" width="72" height="72" />
            <h1>{{ title }}</h1>
            <p v-if="text" class="text">{{ text }}</p>
            <slot />
        </div>
    </main>
</template>

<style scoped>
.stage {
    height: 100%;
    overflow-y: auto;
    display: grid;
    place-items: center;
    padding: var(--gap-5);
    background:
        radial-gradient(900px 500px at 80% -10%, var(--accent-soft), transparent 70%), var(--bg);
}

.card {
    position: relative;
    width: min(460px, 100%);
    display: grid;
    gap: var(--gap-4);
    padding: var(--gap-6) var(--gap-5);
    border-radius: var(--radius-l);
    border: 1px solid var(--line);
    background: var(--surface);
    box-shadow: var(--shadow);
}

.back {
    position: absolute;
    top: var(--gap-3);
    inset-inline-start: var(--gap-3);
}

.logo {
    justify-self: center;
}

h1 {
    text-align: center;
    font-size: var(--text-xl);
}

.text {
    text-align: center;
    color: var(--text-dim);
}

:root[data-tv] .card {
    width: min(34rem, 100%);
}

:root[data-tv] .logo {
    width: 4.5rem;
    height: 4.5rem;
}
</style>
