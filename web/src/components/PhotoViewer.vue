<script setup lang="ts">
// One photo over the whole page, and the way to the ones beside it.
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import { ArrowLeft, ChevronLeft, ChevronRight, Heart, Info, LoaderCircle, RotateCcw, Trash2 } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Photo, PhotoInfo } from "@/core/bridge";
import { blurUrl } from "@/core/covers";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

const props = defineProps<{ photos: Photo[]; index: number }>();
const emit = defineEmits<{ close: []; "update:index": [index: number]; changed: [] }>();
const session = useSession();

const photo = computed(() => props.photos[props.index]);
const picture = ref<string>();
const video = ref<string>();
const loading = ref(true);
const zoomed = ref(false);
const info = shallowRef<PhotoInfo>();
const showInfo = ref(false);
const favorite = ref(false);

watch(
    photo,
    async (now) => {
        picture.value = undefined;
        video.value = undefined;
        info.value = undefined;
        zoomed.value = false;
        if (!now) return emit("close");
        loading.value = true;
        favorite.value = now.favorite;
        const core = bridge();
        if (now.kind === "video" && now.videoFile) {
            const url = await core.photoVideo(now.videoFile, now.nodeUrl).catch(() => undefined);
            if (photo.value === now) video.value = url;
        }
        const url = await core.photoPicture(now.id, now.nodeUrl, 0).catch(() => undefined);
        if (photo.value !== now) return;
        picture.value = url;
        if (!url) loading.value = false;
        if (showInfo.value) void loadInfo();
    },
    { immediate: true },
);

async function loadInfo(): Promise<void> {
    const now = photo.value;
    if (!now) return;
    const found = await bridge()
        .photoInfo(now.id)
        .catch(() => undefined);
    if (photo.value === now) info.value = found;
}

function toggleInfo(): void {
    showInfo.value = !showInfo.value;
    if (showInfo.value && !info.value) void loadInfo();
}

function step(by: number): void {
    const to = props.index + by;
    if (to >= 0 && to < props.photos.length) emit("update:index", to);
}

async function toggleFavorite(): Promise<void> {
    const now = photo.value;
    const to = !favorite.value;
    favorite.value = to;
    if (await session.guarded(() => bridge().setPhotosFavorite([now.id], to))) {
        now.favorite = to;
        emit("changed");
    }
}

async function trash(): Promise<void> {
    const now = photo.value;
    const work = now.trashed ? () => bridge().restorePhotos([now.id]) : () => bridge().trashPhotos([now.id]);
    if (await session.guarded(work)) emit("changed");
}

function key(event: KeyboardEvent): void {
    if (event.key === "ArrowLeft") step(-1);
    else if (event.key === "ArrowRight") step(1);
    else if (event.key === "Escape") emit("close");
    else if (event.key === "i") toggleInfo();
    else return;
    event.preventDefault();
}

onMounted(() => window.addEventListener("keydown", key));
onBeforeUnmount(() => window.removeEventListener("keydown", key));

const taken = computed(() => {
    const at = photo.value ? new Date(photo.value.takenAt) : undefined;
    return at && !Number.isNaN(at.getTime())
        ? at.toLocaleString([], { dateStyle: "long", timeStyle: "short" })
        : "";
});

function size(bytes: number): string {
    return bytes > 1048576 ? `${(bytes / 1048576).toFixed(1)} MB` : `${Math.round(bytes / 1024)} kB`;
}
</script>

<template>
    <div v-if="photo" class="viewer" role="dialog" aria-modal="true" :aria-label="photo.fileName">
        <header class="top">
            <button class="icon-button" :aria-label="t('Back')" @click="emit('close')"><ArrowLeft :size="20" /></button>
            <div class="when">{{ taken }}</div>
            <button class="icon-button" :aria-label="t('Favourite')" :aria-pressed="favorite" @click="toggleFavorite">
                <Heart :size="20" :fill="favorite ? 'currentColor' : 'none'" />
            </button>
            <button class="icon-button" :aria-label="t('Details')" :aria-pressed="showInfo" @click="toggleInfo"><Info :size="20" /></button>
            <button class="icon-button" :aria-label="photo.trashed ? t('Restore') : t('Move to the bin')" @click="trash">
                <RotateCcw v-if="photo.trashed" :size="20" />
                <Trash2 v-else :size="20" />
            </button>
        </header>
        <div class="stage" :class="{ zoomed }">
            <video v-if="video" :key="video" :src="video" :poster="picture" controls autoplay playsinline />
            <img
                v-else-if="picture"
                :key="picture"
                :src="picture"
                :alt="photo.fileName"
                :style="{ backgroundImage: blurUrl(photo.blurHash) ? `url(${blurUrl(photo.blurHash)})` : undefined }"
                @load="loading = false"
                @error="loading = false"
                @click="zoomed = !zoomed"
            />
            <LoaderCircle v-if="loading && !video" class="spin wait" :size="36" />
            <button v-if="index > 0" class="side previous" :aria-label="t('Previous')" @click="step(-1)"><ChevronLeft :size="28" /></button>
            <button v-if="index < photos.length - 1" class="side next" :aria-label="t('Next')" @click="step(1)"><ChevronRight :size="28" /></button>
        </div>
        <aside v-if="showInfo" class="info">
            <h2>{{ photo.fileName }}</h2>
            <dl v-if="info">
                <template v-if="info.folder"><dt>{{ t("Folder") }}</dt><dd>{{ info.folder }}</dd></template>
                <dt>{{ t("Size") }}</dt>
                <dd>{{ [photo.width && photo.height ? `${photo.width} × ${photo.height}` : "", size(info.sizeBytes)].filter(Boolean).join(" · ") }}</dd>
                <template v-if="info.camera"><dt>{{ t("Camera") }}</dt><dd>{{ [info.camera, info.lens].filter(Boolean).join(" · ") }}</dd></template>
                <template v-if="info.fNumber || info.exposureTime || info.iso">
                    <dt>{{ t("Exposure") }}</dt>
                    <dd>
                        {{ [info.fNumber ? `ƒ/${info.fNumber}` : "", info.exposureTime ? `${info.exposureTime} s` : "", info.iso ? `ISO ${info.iso}` : "", info.focalLength ? `${info.focalLength} mm` : ""].filter(Boolean).join(" · ") }}
                    </dd>
                </template>
                <template v-if="info.place"><dt>{{ t("Place") }}</dt><dd>{{ info.place }}</dd></template>
                <template v-if="info.albums.length"><dt>{{ t("Albums") }}</dt><dd>{{ info.albums.map((one) => one.name).join(", ") }}</dd></template>
                <template v-if="info.uploadedBy"><dt>{{ t("Uploaded by") }}</dt><dd>{{ info.uploadedBy }}</dd></template>
            </dl>
        </aside>
    </div>
</template>

<style scoped>
.viewer {
    position: fixed;
    inset: 0;
    z-index: 45;
    display: grid;
    grid-template: "top info" auto "stage info" minmax(0, 1fr) / minmax(0, 1fr) auto;
    background: #000;
    color: #fff;
    --text: #fff;
    --text-dim: rgb(255 255 255 / 0.75);
    --surface-2: rgb(255 255 255 / 0.14);
    --accent: #e9c320;
}

.top {
    grid-area: top;
    display: flex;
    align-items: center;
    gap: var(--gap-1);
    padding: var(--gap-2) var(--gap-3);
}

.when {
    flex: 1;
    padding-inline: var(--gap-2);
    font-weight: 600;
}

.stage {
    grid-area: stage;
    position: relative;
    min-height: 0;
    display: grid;
    place-items: center;
    overflow: auto;
}

.stage img,
.stage video {
    max-width: 100%;
    max-height: 100%;
    object-fit: contain;
    background: center / contain no-repeat;
    cursor: zoom-in;
}

.stage.zoomed {
    place-items: start;
}

.stage.zoomed img {
    max-width: none;
    max-height: none;
    cursor: zoom-out;
}

.wait {
    position: absolute;
}

.side {
    position: fixed;
    top: 50%;
    transform: translate(0, -50%);
    display: grid;
    place-items: center;
    width: 48px;
    height: 96px;
    border-radius: var(--radius);
    opacity: 0.5;
}

.side:hover {
    opacity: 1;
    background: var(--surface-2);
}

.previous {
    left: var(--gap-2);
}

.next {
    right: var(--gap-2);
}

.info {
    grid-area: info;
    width: min(320px, 100vw);
    overflow-y: auto;
    padding: var(--gap-4);
    background: #15130c;
    border-inline-start: 1px solid rgb(255 255 255 / 0.12);
}

.info h2 {
    font-size: var(--text-m);
    word-break: break-all;
    margin-bottom: var(--gap-4);
}

dl {
    margin: 0;
    display: grid;
    gap: 2px;
}

dt {
    font-size: var(--text-xs);
    color: var(--text-dim);
    margin-top: var(--gap-3);
}

dd {
    margin: 0;
}

.info ~ .stage .next {
    right: calc(min(320px, 100vw) + var(--gap-2));
}
</style>
