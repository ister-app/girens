<script setup lang="ts">
import { computed } from "vue";
import { bridge } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import ItemShelf from "@/components/ItemShelf.vue";
import PageState from "@/components/PageState.vue";

const session = useSession();
const version = () => session.version;
const deck = useLoaded(() => bridge().onDeck(), [version]);
const recent = useLoaded(() => bridge().recentlyAdded(), [version]);

const nothing = computed(
    () => !deck.value.value?.length && !recent.value.value?.length,
);
const waiting = computed(() => nothing.value && (deck.loading.value || recent.loading.value));

function reload(): void {
    void deck.reload();
    void recent.reload();
}
</script>

<template>
    <div class="home">
        <h1 class="visually-hidden">{{ t("Home") }}</h1>
        <PageState
            v-if="nothing"
            :loading="waiting"
            :error="deck.error.value ?? recent.error.value"
            :empty="t('There is nothing here yet')"
            @retry="reload"
        />
        <ItemShelf :title="t('Continue watching')" :items="deck.value.value ?? []" wide @changed="reload" />
        <ItemShelf :title="t('Recently added')" :items="recent.value.value ?? []" @changed="reload" />
    </div>
</template>

<style scoped>
.home {
    padding-top: var(--gap-4);
}
</style>
