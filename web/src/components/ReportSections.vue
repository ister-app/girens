<script setup lang="ts">
// What the server tells about something, as the core put it into words:
// lines under a heading, each a name with what is known under it. The
// lines without a heading come first and say what to make of the rest.
import { computed } from "vue";
import { CircleAlert, CircleCheck, TriangleAlert } from "@lucide/vue";
import type { ReportSection } from "@/core/pkg/girens_bridge";

const props = defineProps<{ sections: ReportSection[]; filter?: string }>();

const shown = computed(() => {
    const wanted = props.filter?.trim().toLowerCase();
    if (!wanted) return props.sections;
    return props.sections
        .map((section) => ({
            ...section,
            lines: section.lines.filter((line) => `${line.title} ${line.text}`.toLowerCase().includes(wanted)),
        }))
        .filter((section) => section.lines.length);
});
</script>

<template>
    <div v-for="(section, at) in shown" :key="at" class="report">
        <h3 v-if="section.title">{{ section.title }}</h3>
        <ul>
            <li v-for="(line, index) in section.lines" :key="index" :class="[line.tone, { opening: !section.title }]">
                <div class="words">
                    <span class="name">{{ line.title }}</span>
                    <span v-if="line.text" class="known">{{ line.text }}</span>
                </div>
                <CircleCheck v-if="line.tone === 'good'" :size="20" />
                <TriangleAlert v-else-if="line.tone === 'warning'" :size="20" />
                <CircleAlert v-else-if="line.tone === 'bad'" :size="20" />
            </li>
        </ul>
    </div>
</template>

<style scoped>
.report {
    display: grid;
    gap: var(--gap-2);
}

h3 {
    font-size: var(--text-m);
    font-weight: 600;
}

ul {
    list-style: none;
    margin: 0;
    padding: 0;
    border-radius: var(--radius);
    background: var(--surface);
}

li {
    display: flex;
    align-items: center;
    gap: var(--gap-3);
    padding: var(--gap-2) var(--gap-4);
}

li + li {
    border-top: 1px solid var(--line);
}

.words {
    flex: 1;
    min-width: 0;
    display: grid;
}

.name {
    font-size: var(--text-s);
    color: var(--text-dim);
    overflow-wrap: anywhere;
}

.known {
    white-space: pre-line;
    overflow-wrap: anywhere;
}

/* What a report opens with is a sentence, with what to do under it. */
.opening .name {
    font-size: inherit;
    font-weight: 600;
    color: var(--text);
}

.opening .known {
    font-size: var(--text-s);
    color: var(--text-dim);
}

.good svg {
    color: var(--ok);
}

.warning svg,
.bad svg {
    color: var(--danger);
}
</style>
