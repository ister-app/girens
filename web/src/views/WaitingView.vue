<script setup lang="ts">
import { computed, onBeforeUnmount } from "vue";
import { ExternalLink, LoaderCircle } from "@lucide/vue";
import type { BrowserLogin } from "@/core/bridge";
import { onRemoteKey } from "@/core/spatial";
import { television } from "@/core/tv";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import QrCode from "@/components/QrCode.vue";
import StagePage from "@/components/StagePage.vue";

const props = defineProps<{ login: BrowserLogin; ister?: boolean }>();
const session = useSession();
// Without the scheme, as it is typed over.
const page = computed(() => props.login.linkPage?.replace(/^https?:\/\//, ""));
// "Back" on a remote gives the sign-in up.
onBeforeUnmount(
    onRemoteKey((key) => {
        if (key !== "back") return false;
        void session.cancelSignIn();
        return true;
    }),
);
</script>

<template>
    <!-- A television opens no page: the code is typed on another device. -->
    <StagePage
        :title="ister ? t('Sign in to an Ister server') : t('Sign in on plex.tv')"
        :text="television && login.linkCode ? undefined : t('Finish signing in on the page that opened.')"
    >
        <!-- The address in the picture has the code in it already. -->
        <div v-if="television && login.linkCode && page" class="ways">
            <QrCode class="scan" :text="login.url" :label="t('Scan this with your phone to sign in')" />
            <div class="told">
                <p>{{ t("Scan this with your phone to sign in") }}</p>
                <p class="code large">
                    {{ t("Or type this code at {page}", { page }) }}
                    <strong>{{ login.linkCode }}</strong>
                </p>
            </div>
        </div>
        <LoaderCircle class="spin wait" :size="32" />
        <template v-if="!television">
            <a class="button" :href="login.url" target="_blank" rel="noopener">
                <ExternalLink :size="18" /> {{ t("Open the page again") }}
            </a>
            <p v-if="login.linkCode && page" class="code">
                {{ t("Or type this code at {page}", { page }) }}
                <strong>{{ login.linkCode }}</strong>
            </p>
        </template>
        <button class="button quiet" data-tv-start @click="session.cancelSignIn()">{{ t("Cancel") }}</button>
    </StagePage>
</template>

<style scoped>
.wait {
    justify-self: center;
}

.ways {
    display: flex;
    align-items: center;
    gap: var(--gap-5);
}

.scan {
    flex: none;
    width: 13rem;
    height: 13rem;
}

.told {
    flex: 1;
    min-width: 0;
    display: grid;
    gap: var(--gap-4);
    text-align: center;
    overflow-wrap: anywhere;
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

.code.large {
    font-size: var(--text-m);
}

.code.large strong {
    font-size: var(--text-xxl);
    /* The code of an Ister server is nine long, and stays on one line beside the picture. */
    letter-spacing: 0.1em;
    white-space: nowrap;
}
</style>
