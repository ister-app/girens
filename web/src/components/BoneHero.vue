<script setup lang="ts">
// The top of the page of an item, until it is known what the item is: a
// picture with a name, a few facts and buttons beside it.
defineProps<{ shape?: "poster" | "square" | "round" }>();
</script>

<template>
    <div class="hero" aria-busy="true">
        <div class="bone poster" :class="shape" />
        <div class="about" aria-hidden="true">
            <h1><span class="bone" style="width: min(420px, 70%)">&nbsp;</span></h1>
            <div class="facts"><span class="bone" style="width: min(220px, 45%)">&nbsp;</span></div>
            <div class="actions"><span class="bone button-bone" /><span class="bone button-bone short" /></div>
            <div class="words">
                <span v-for="width in [92, 97, 60]" :key="width" class="bone" :style="{ width: `${width}%` }">&nbsp;</span>
            </div>
        </div>
    </div>
</template>

<style scoped>
.hero {
    display: grid;
    grid-template-columns: minmax(140px, 240px) minmax(0, 1fr);
    gap: var(--gap-6);
    align-items: start;
    padding: var(--gap-7) var(--page-pad) var(--gap-6);
}

.poster {
    aspect-ratio: 2 / 3;
    border-radius: var(--radius);
}

.poster.square,
.poster.round {
    aspect-ratio: 1;
}

.poster.round {
    border-radius: 50%;
}

.about {
    display: grid;
    gap: var(--gap-3);
    min-width: 0;
}

.about .bone {
    display: inline-block;
    line-height: 1;
}

.facts {
    font-size: var(--text-s);
}

.actions {
    display: flex;
    gap: var(--gap-2);
    margin-top: var(--gap-2);
}

.button-bone {
    width: 140px;
    height: 46px;
    border-radius: var(--radius-pill);
}

.button-bone.short {
    width: 90px;
}

.words {
    max-width: 72ch;
    display: grid;
    gap: var(--gap-2);
}
:root[data-tv] .hero {
    grid-template-columns: 15rem minmax(0, 1fr);
    padding-top: var(--gap-6);
}

@media (max-width: 700px) {
    .hero {
        grid-template-columns: 1fr;
        padding-top: var(--gap-5);
        gap: var(--gap-4);
    }

    .poster {
        width: 150px;
    }
}
</style>
