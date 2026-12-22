<script setup lang="ts">
import { ExternalLink, LoaderCircle } from "@lucide/vue";
import type { BrowserLogin } from "@/core/bridge";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import StagePage from "@/components/StagePage.vue";

defineProps<{ login: BrowserLogin }>();
const session = useSession();
</script>

<template>
    <StagePage :title="t('Sign in on plex.tv')" :text="t('Finish signing in on the page that opened.')">
        <LoaderCircle class="spin wait" :size="32" />
        <a class="button" :href="login.url" target="_blank" rel="noopener">
            <ExternalLink :size="18" /> {{ t("Open the page again") }}
        </a>
        <p v-if="login.linkCode && login.linkPage" class="code">
            {{ t("Or type this code at {page}", { page: login.linkPage.replace("https://", "") }) }}
            <strong>{{ login.linkCode }}</strong>
        </p>
        <button class="button quiet" @click="session.cancelSignIn()">{{ t("Cancel") }}</button>
    </StagePage>
</template>

<style scoped>
.wait {
    justify-self: center;
}

.code {
    text-align: center;
    color: var(--text-dim);
    font-size: var(--text-s);
}

.code strong {
    display: block;
    margin-top: var(--gap-2);
    font-size: var(--text-xl);
    letter-spacing: 0.25em;
    color: var(--text);
}
</style>
