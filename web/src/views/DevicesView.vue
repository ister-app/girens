<script setup lang="ts">
// What plays on the server now, to take over the controls of, and under it
// what there is to play on: the other players of the user that are on.
// Players that are off are with the devices in the preferences.
import { onMounted } from "vue";
import { tv } from "@/core/tv";
import { t } from "@/i18n";
import { useRemote } from "@/stores/remote";
import PageState from "@/components/PageState.vue";
import SessionCard from "@/components/SessionCard.vue";
import TargetList from "@/components/TargetList.vue";

const remote = useRemote();

onMounted(() => void remote.refresh());
</script>

<template>
    <div class="devices">
        <h1>{{ t("Now playing") }}</h1>

        <section>
            <PageState v-if="!remote.others.length" :empty="t('Nothing is playing on another device')" />
            <SessionCard v-for="one in remote.others" :key="one.id" :session="one" />
        </section>

        <!-- A television is played on; it does not send what it plays elsewhere. -->
        <section v-if="!tv">
            <h2>{{ t("Play on") }}</h2>
            <div class="card"><TargetList /></div>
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
    border-radius: var(--radius);
    background: var(--surface);
}
</style>
