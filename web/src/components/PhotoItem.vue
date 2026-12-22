<script setup lang="ts">
// What a library of photos of a Plex server holds: an album as a grid of
// what is in it, a photo as large as it fits with the ones around it one
// step away. (The photos of an Ister server have pages of their own.)
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { useRouter } from "vue-router";
import { ChevronLeft, ChevronRight } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Item } from "@/core/bridge";
import { coverUrl } from "@/core/covers";
import { t } from "@/i18n";
import ItemGrid from "./ItemGrid.vue";
import PageState from "./PageState.vue";

const PAGE = 100;

const props = defineProps<{ item: Item }>();
const router = useRouter();

// An album: what is in it, a page at a time.
const held = ref<Item[]>([]);
const total = ref<number>();
const loading = ref(false);
const failed = ref<string>();
const end = ref<HTMLElement>();
let asked = 0;
let observer: IntersectionObserver | undefined;

async function more(): Promise<void> {
    if (!props.item.photoAlbum || loading.value) return;
    if (total.value !== undefined && held.value.length >= total.value) return;
    const mine = asked;
    loading.value = true;
    try {
        const page = await bridge().childrenPage(props.item.id, held.value.length, PAGE);
        if (mine !== asked) return;
        held.value = [...held.value, ...page.items];
        // A page that is not full is the last, whatever the server counted.
        total.value = page.items.length < PAGE ? held.value.length : Math.max(page.total, held.value.length);
        failed.value = undefined;
    } catch (error) {
        if (mine !== asked) return;
        failed.value = String((error as Error)?.message ?? error);
        total.value ??= 0;
    } finally {
        if (mine === asked) loading.value = false;
    }
    // The sentinel may still be in view after a short page.
    if (end.value && end.value.getBoundingClientRect().top < window.innerHeight + 400) void more();
}

// A photo: the ones of its album, to step through.
const around = ref<Item[]>([]);
const picture = ref<string>();
const at = computed(() => around.value.findIndex((one) => one.id === props.item.id));
const before = computed(() => around.value[at.value - 1]);
const after = computed(() => (at.value < 0 ? undefined : around.value[at.value + 1]));

function go(to: Item | undefined): void {
    // Stepping does not fill the history: back leaves the photos.
    if (to) void router.replace({ name: "item", params: { id: to.id } });
}

function key(event: KeyboardEvent): void {
    if (props.item.photoAlbum) return;
    if (event.key === "ArrowLeft") go(before.value);
    else if (event.key === "ArrowRight") go(after.value);
}

watch(
    () => props.item.id,
    async () => {
        asked++;
        held.value = [];
        total.value = undefined;
        loading.value = false;
        picture.value = undefined;
        const item = props.item;
        if (item.photoAlbum) return void more();
        if (item.cover) picture.value = await coverUrl(item.id, item.cover, 1600, 1600);
        if (item.parentId && !around.value.some((one) => one.id === item.id)) {
            const mine = asked;
            const all = await bridge()
                .children(item.parentId)
                .catch(() => []);
            if (mine === asked) around.value = all.filter((one) => one.kind === "photo" && !one.photoAlbum);
        }
    },
    { immediate: true },
);

onMounted(() => {
    observer = new IntersectionObserver((entries) => entries.some((one) => one.isIntersecting) && void more(), {
        rootMargin: "600px",
    });
    if (end.value) observer.observe(end.value);
    window.addEventListener("keydown", key);
});
onBeforeUnmount(() => {
    observer?.disconnect();
    window.removeEventListener("keydown", key);
});
</script>

<template>
    <article v-if="item.photoAlbum" class="album">
        <h1>{{ item.title }}</h1>
        <ItemGrid :items="held" />
        <PageState
            v-if="loading || failed || total === 0"
            :loading="loading"
            :error="failed"
            :empty="total === 0 && !failed ? t('There is nothing here yet') : undefined"
            @retry="more"
        />
    </article>
    <article v-else class="photo">
        <h1>{{ item.title }}</h1>
        <div class="stage">
            <button class="icon-button step" :aria-label="t('Previous')" :disabled="!before" @click="go(before)">
                <ChevronLeft :size="28" />
            </button>
            <img v-if="picture" :key="picture" :src="picture" :alt="item.title" />
            <PageState v-else loading />
            <button class="icon-button step" :aria-label="t('Next')" :disabled="!after" @click="go(after)">
                <ChevronRight :size="28" />
            </button>
        </div>
        <p v-if="at >= 0" class="count">{{ at + 1 }} / {{ around.length }}</p>
    </article>
    <div ref="end" />
</template>

<style scoped>
h1 {
    margin: 0;
    padding: var(--gap-5) var(--page-pad) var(--gap-4);
    font-size: var(--text-xl, 1.5rem);
    overflow-wrap: anywhere;
}

.stage {
    display: grid;
    grid-template-columns: auto minmax(0, 1fr) auto;
    align-items: center;
    gap: var(--gap-2);
    padding-inline: var(--gap-2);
}

img {
    display: block;
    margin-inline: auto;
    max-width: 100%;
    /* The whole photo in view, under the bar and the name. */
    max-height: calc(100dvh - 220px);
    border-radius: var(--radius);
    object-fit: contain;
}

.step:disabled {
    opacity: 0.25;
}

.count {
    text-align: center;
    color: var(--text-dim);
    font-size: var(--text-s);
    font-variant-numeric: tabular-nums;
}
</style>
