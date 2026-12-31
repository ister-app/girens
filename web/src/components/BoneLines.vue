<script setup lang="ts">
// The places of lines of text that are not there yet: a name with
// something under it, and what can be done with it at the end.
withDefaults(
    defineProps<{
        count?: number;
        /** On one sheet, each on a card of its own, or on nothing, as in a dialogue. */
        look?: "sheet" | "cards" | "bare";
        /** Nothing under the name. */
        plain?: boolean;
        /** Nothing at the end. */
        open?: boolean;
    }>(),
    { count: 4, look: "sheet" },
);
</script>

<template>
    <ul class="lines" :class="look" aria-busy="true">
        <li v-for="place in count" :key="place" aria-hidden="true">
            <div class="names">
                <div><span class="bone" :style="{ width: `${26 + ((place * 17) % 30)}%` }">&nbsp;</span></div>
                <div v-if="!plain" class="under"><span class="bone" :style="{ width: `${14 + ((place * 11) % 16)}%` }">&nbsp;</span></div>
            </div>
            <span v-if="!open" class="bone end" />
        </li>
    </ul>
</template>

<style scoped>
.lines {
    list-style: none;
    margin: 0;
    padding: 0;
}

.sheet {
    overflow: hidden;
    border-radius: var(--radius);
    background: var(--surface);
}

.cards {
    display: grid;
    gap: var(--gap-2);
}

li {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    min-height: 56px;
    padding: var(--gap-2) var(--gap-4);
}

.cards li {
    border-radius: var(--radius);
    background: var(--surface);
}

.bare li {
    min-height: 52px;
    padding: 0;
    border-bottom: 1px solid var(--line);
}

.sheet li + li {
    border-top: 1px solid var(--line);
}

.names {
    flex: 1;
    min-width: 0;
}

.names .bone {
    display: inline-block;
    line-height: 1;
}

.under {
    font-size: var(--text-s);
}

.end {
    flex: none;
    width: 24px;
    height: 24px;
}
</style>
