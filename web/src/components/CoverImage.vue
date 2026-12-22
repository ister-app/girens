<script setup lang="ts">
// A picture of an item, in the size of its box, over a few of its colours
// until it is there.
import { computed, ref, watch } from "vue";
import { blurUrl, coverUrl } from "@/core/covers";
import { useQueuedPicture } from "@/core/queued-picture";

const props = withDefaults(
    defineProps<{
        id: string;
        picture?: string;
        blur?: string;
        /** Width over height of the box. */
        ratio?: number;
        /** How wide it is shown at most, in CSS pixels. */
        width?: number;
        alt?: string;
        round?: boolean;
    }>(),
    { ratio: 2 / 3, width: 200, alt: "" },
);

const url = ref<string>();
const root = ref<HTMLElement>();
// The address is known at once; the picture is fetched in its turn.
const picture = useQueuedPicture(root, url);
const loaded = ref(false);
const failed = ref(false);
const placeholder = computed(() => blurUrl(props.blur));

watch(
    () => [props.id, props.picture, props.width, props.ratio] as const,
    async ([id, picture, width, ratio]) => {
        loaded.value = false;
        failed.value = false;
        url.value = undefined;
        if (!picture) return;
        const found = await coverUrl(id, picture, width, Math.round(width / ratio));
        if (props.id === id && props.picture === picture) url.value = found;
    },
    { immediate: true },
);
</script>

<template>
    <div
        ref="root"
        class="cover"
        :class="{ round }"
        :style="{
            aspectRatio: String(ratio),
            backgroundImage: placeholder ? `url(${placeholder})` : undefined,
        }"
    >
        <img
            v-if="picture.src.value && !failed"
            :src="picture.src.value"
            :alt="alt"
            decoding="async"
            :class="{ loaded }"
            @load="((loaded = true), picture.settled())"
            @error="((failed = true), picture.settled())"
        />
        <div v-if="(!url || failed) && !placeholder" class="empty"><slot /></div>
    </div>
</template>

<style scoped>
.cover {
    position: relative;
    width: 100%;
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--surface-2) center / cover no-repeat;
}

.cover.round {
    border-radius: 50%;
}

img {
    width: 100%;
    height: 100%;
    object-fit: cover;
    opacity: 0;
    transition: opacity 220ms var(--ease);
}

img.loaded {
    opacity: 1;
}

.empty {
    position: absolute;
    inset: 0;
    display: grid;
    place-items: center;
    color: var(--text-faint);
}
</style>
