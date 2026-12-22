<script setup lang="ts">
import { bridge } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import ItemGrid from "@/components/ItemGrid.vue";
import PageState from "@/components/PageState.vue";

const session = useSession();
const lists = useLoaded(() => bridge().playlists(), [() => session.version]);
</script>

<template>
    <div>
        <h1 class="heading">{{ t("Playlists") }}</h1>
        <ItemGrid :items="lists.value.value ?? []" />
        <PageState
            v-if="!lists.value.value?.length"
            :loading="lists.loading.value"
            :error="lists.error.value"
            :empty="t('There is nothing here yet')"
            @retry="lists.reload"
        />
    </div>
</template>

<style scoped>
.heading {
    padding: var(--gap-4) var(--page-pad) var(--gap-5);
}
</style>
