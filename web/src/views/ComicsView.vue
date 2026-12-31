<script setup lang="ts">
// A library of comics: its series, and the volumes of one of them.
import { computed, watch } from "vue";
import { useRouter } from "vue-router";
import { bridge } from "@/core/bridge";
import type { ComicSeries } from "@/core/bridge";
import { useLoaded } from "@/core/loading";
import { usePages } from "@/core/pages";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";
import BoneTile from "@/components/BoneTile.vue";
import CoverImage from "@/components/CoverImage.vue";
import PageState from "@/components/PageState.vue";
import PlacedList from "@/components/PlacedList.vue";

const props = defineProps<{ library: string; series?: string }>();
const session = useSession();
const router = useRouter();
const title = computed(() => session.comicLibraries.find((one) => one.id === props.library)?.title ?? t("Comics"));
const all = usePages<ComicSeries>(async (offset, size) => {
    const page = await bridge().comicSeries(props.library, offset, size);
    return { items: page.series, total: page.total };
}, 60);
const found = all.items;
watch([() => props.library, () => props.series], () => void (props.series || all.restart()), { immediate: true });
const one = useLoaded(
    async () => (props.series ? bridge().comicSeriesDetails(props.series) : undefined),
    [() => props.series, () => session.version],
);

async function direction(): Promise<void> {
    const series = one.value.value;
    if (!series) return;
    await session.guarded(() => bridge().setComicDirection(series.id, !series.rightToLeft));
    void one.reload();
}
</script>

<template>
    <div v-if="series">
        <header class="head">
            <RouterLink class="parent" :to="{ name: 'comics', params: { library } }">{{ title }}</RouterLink>
            <h1>{{ one.value.value?.title }}</h1>
            <p v-if="one.value.value?.summary" class="summary">{{ one.value.value.summary }}</p>
            <button v-if="one.value.value" class="button" @click="direction">
                {{ one.value.value.rightToLeft ? t("Reads right to left") : t("Reads left to right") }}
            </button>
        </header>
        <div class="grid">
            <template v-if="!one.value.value && one.loading.value">
                <BoneTile v-for="place in 6" :key="place" plain />
            </template>
            <button
                v-for="book in one.value.value?.books ?? []"
                :key="book.item.id"
                class="volume"
                @click="router.push({ name: 'read', params: { id: book.item.id } })"
            >
                <CoverImage :id="book.item.id" :picture="book.item.cover" :blur="book.item.coverBlur" :width="180" />
                <span v-if="book.progress && !book.finished" class="progress"><span :style="{ width: `${book.progress * 100}%` }" /></span>
                <span class="name">{{ book.item.title }}</span>
            </button>
        </div>
        <PageState v-if="!one.value.value && !one.loading.value" :error="one.error.value" @retry="one.reload" />
    </div>
    <div v-else>
        <h1 class="head">{{ title }}</h1>
        <PageState
            v-if="all.error.value || found?.length === 0"
            :error="all.error.value"
            :empty="t('There is nothing here yet')"
            @retry="all.restart()"
        />
        <PlacedList v-else class="grid" :count="found?.length ?? 24" :aria-busy="found ? undefined : 'true'" @wanted="all.want">
            <template #default="{ place }">
                <RouterLink
                    v-if="found?.[place]"
                    class="volume"
                    :to="{ name: 'comic-series', params: { library, series: found[place]!.id } }"
                >
                    <CoverImage :id="found[place]!.id" :picture="found[place]!.cover" :blur="found[place]!.coverBlur" :width="180" />
                    <span class="name">{{ found[place]!.title }}</span>
                    <span class="by">{{ found[place]!.year ?? "\u00a0" }}</span>
                </RouterLink>
                <BoneTile v-else />
            </template>
        </PlacedList>
    </div>
</template>

<style scoped>
.head {
    display: grid;
    gap: var(--gap-3);
    justify-items: start;
    padding: var(--gap-4) var(--page-pad) var(--gap-5);
}

.parent {
    color: var(--accent);
    font-weight: 650;
}

.summary {
    max-width: 72ch;
    color: var(--text-dim);
}

.grid {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(var(--tile-width), 1fr));
    gap: var(--gap-5) var(--gap-4);
    padding-inline: var(--page-pad);
    align-items: start;
}

.volume {
    position: relative;
    display: grid;
    gap: 2px;
    text-align: start;
    min-width: 0;
}

.name {
    margin-top: var(--gap-2);
    font-weight: 600;
    font-size: var(--text-s);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
}

.by {
    font-size: var(--text-xs);
    color: var(--text-dim);
}

.progress {
    height: 4px;
    margin-top: -10px;
    margin-inline: 6px;
    border-radius: 2px;
    background: rgb(0 0 0 / 0.55);
    overflow: hidden;
    position: relative;
}

.progress span {
    display: block;
    height: 100%;
    background: var(--accent);
}
</style>
