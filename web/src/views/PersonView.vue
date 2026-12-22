<script setup lang="ts">
import { useRoute } from "vue-router";
import { bridge } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { t } from "@/i18n";
import ItemGrid from "@/components/ItemGrid.vue";
import PageState from "@/components/PageState.vue";

const props = defineProps<{ id: string }>();
const route = useRoute();
const credits = useLoaded(() => bridge().personCredits(props.id), [() => props.id]);
</script>

<template>
    <div>
        <h1 class="heading">{{ route.query.name ?? t("Cast") }}</h1>
        <ItemGrid :items="credits.value.value ?? []" />
        <PageState
            v-if="!credits.value.value?.length"
            :loading="credits.loading.value"
            :error="credits.error.value"
            :empty="t('There is nothing here yet')"
            @retry="credits.reload"
        />
    </div>
</template>

<style scoped>
.heading {
    padding: var(--gap-4) var(--page-pad) var(--gap-5);
}
</style>
