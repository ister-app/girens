<script setup lang="ts">
// A photo as a small square, fetched when it comes into view.
import { onBeforeUnmount, onMounted, ref } from "vue";
import { Heart, Play } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Photo } from "@/core/bridge";
import { blurUrl } from "@/core/covers";

const props = defineProps<{ photo: Photo }>();
const root = ref<HTMLElement>();
const url = ref<string>();
const loaded = ref(false);
let observer: IntersectionObserver | undefined;

onMounted(() => {
    observer = new IntersectionObserver(
        (entries) => {
            if (!entries.some((entry) => entry.isIntersecting)) return;
            observer?.disconnect();
            void bridge()
                .photoPicture(props.photo.id, props.photo.nodeUrl, 320)
                .then((found) => (url.value = found))
                .catch(() => {});
        },
        { rootMargin: "400px" },
    );
    if (root.value) observer.observe(root.value);
});
onBeforeUnmount(() => observer?.disconnect());
</script>

<template>
    <button
        ref="root"
        class="thumb"
        :style="{ backgroundImage: blurUrl(photo.blurHash) ? `url(${blurUrl(photo.blurHash)})` : undefined }"
        :aria-label="photo.fileName"
    >
        <img v-if="url" :src="url" alt="" :class="{ loaded }" @load="loaded = true" />
        <Play v-if="photo.kind !== 'image'" class="mark video" :size="16" fill="currentColor" />
        <Heart v-if="photo.favorite" class="mark heart" :size="14" fill="currentColor" />
    </button>
</template>

<style scoped>
.thumb {
    position: relative;
    aspect-ratio: 1;
    overflow: hidden;
    border-radius: var(--radius-s);
    background: var(--surface-2) center / cover;
}

img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 200ms var(--ease), scale 200ms var(--ease);
}

img.loaded {
    opacity: 1;
}

.thumb:hover img {
    scale: 1.04;
}

.mark {
    position: absolute;
    color: #fff;
    filter: drop-shadow(0 1px 2px rgb(0 0 0 / 0.7));
}

.video {
    top: 6px;
    inset-inline-end: 6px;
}

.heart {
    bottom: 6px;
    inset-inline-start: 6px;
}
</style>
