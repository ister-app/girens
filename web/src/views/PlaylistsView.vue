<script setup lang="ts">
import { ref } from "vue";
import { useRouter } from "vue-router";
import { Plus } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import ItemGrid from "@/components/ItemGrid.vue";
import PageState from "@/components/PageState.vue";
import SmartPlaylistDialog from "@/components/SmartPlaylistDialog.vue";

const session = useSession();
const router = useRouter();
const lists = useLoaded(() => bridge().playlists(), [() => session.version]);
const making = ref(false);

function made(id: string): void {
    making.value = false;
    if (id) void router.push({ name: "item", params: { id } });
}
</script>

<template>
    <div>
        <div class="heading">
            <h1>{{ t("Playlists") }}</h1>
            <!-- A server that keeps playlists made by rules gets a button to make one. -->
            <button v-if="session.server?.canSmartPlaylists" class="button" @click="making = true">
                <Plus :size="18" /> {{ t("New dynamic playlist") }}
            </button>
        </div>
        <SmartPlaylistDialog v-if="making" @close="making = false" @saved="made" />
        <ItemGrid v-if="lists.value.value || lists.loading.value" :items="lists.value.value" like="square" />
        <PageState
            v-if="!lists.value.value?.length && (lists.value.value || !lists.loading.value)"
            :error="lists.error.value"
            :empty="t('There is nothing here yet')"
            @retry="lists.reload"
        />
    </div>
</template>

<style scoped>
.heading {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: var(--gap-3);
    padding: var(--gap-4) var(--page-pad) var(--gap-5);
}
</style>
