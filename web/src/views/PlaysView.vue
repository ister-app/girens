<script setup lang="ts">
// What this screen plays as it is in a file: what the browser answers
// when asked about every format, what a television tells about itself,
// and what the player makes of the two. For finding out why something is
// converted, or is not and then does not play.
import { onMounted, shallowRef } from "vue";
import { askTelevision, hdrFacts, played, probes, screenFacts, televisionAnswers, webosVersion } from "@/core/plays";
import type { Played, Probe, Probes } from "@/core/plays";
import { television } from "@/core/tv";
import { t } from "@/i18n";

const agent = navigator.userAgent;
const version = webosVersion(agent);
const asked = shallowRef<Probes>();
const screen = shallowRef<[string, string][]>([]);
const hdr = shallowRef<[string, string][]>([]);
const answers = shallowRef<[string, string][]>();
const told = shallowRef<Played>();

/** The answers about one format, one for each holder it was asked in. */
interface Row {
    name: string;
    cells: (Probe | undefined)[];
}

interface Part {
    title: string;
    holders: string[];
    rows: Row[];
}

/** The formats down and the holders across: `HEVC · MKV` is the row HEVC under MKV. */
function part(title: string, list: Probe[]): Part {
    const split = (probe: Probe) => probe.name.split(" · ");
    const holders = [...new Set(list.map((probe) => split(probe)[1] ?? ""))];
    const names = [...new Set(list.map((probe) => split(probe)[0]))];
    const rows = names.map((name) => ({
        name,
        cells: holders.map((holder) => list.find((probe) => split(probe)[0] === name && (split(probe)[1] ?? "") === holder)),
    }));
    return { title, holders, rows };
}

function parts(): Part[] {
    const all = asked.value;
    if (!all) return [];
    return [part(t("Video"), all.video), part(t("Sound"), all.sound), part(t("Streams"), all.lists)];
}

/** What the element says, and a dot where it can also be fed in short files. */
function answer(probe: Probe | undefined): string {
    if (!probe) return "";
    return `${probe.element || "–"}${probe.fed ? " ●" : ""}`;
}

onMounted(async () => {
    asked.value = probes();
    screen.value = screenFacts();
    hdr.value = await hdrFacts();
    await askTelevision();
    told.value = played();
    answers.value = await televisionAnswers();
    // All of it at once, for who reads along from another device.
    console.info(
        "What this screen plays:",
        JSON.stringify({ agent, version, told: told.value, screen: screen.value, hdr: hdr.value, asked: asked.value, answers: answers.value }),
    );
});
</script>

<template>
    <div class="plays" data-tv-group>
        <h1>{{ t("What this screen plays") }}</h1>
        <p class="about">{{ t("What the browser answers when it is asked about every format, and what the player makes of it.") }}</p>

        <section class="card" tabindex="0" data-tv-start>
            <h2>{{ t("What the player goes by") }}</h2>
            <dl v-if="told">
                <dt>{{ t("Video") }}</dt>
                <dd class="told-video">{{ told.video.join(", ") }}</dd>
                <dt>{{ t("Sound") }}</dt>
                <dd class="told-sound">{{ told.sound.join(", ") }}</dd>
            </dl>
            <p v-else class="none">{{ t("Nothing is known of this browser: what it cannot play as it is, is converted after it failed.") }}</p>
            <dl class="browser">
                <dt>{{ t("Browser") }}</dt>
                <dd class="agent">{{ agent }}</dd>
                <template v-if="television === 'webos'">
                    <dt>webOS</dt>
                    <dd>{{ version ?? "?" }}</dd>
                </template>
            </dl>
        </section>

        <section class="card" tabindex="0">
            <h2>{{ t("Screen") }}</h2>
            <dl>
                <template v-for="[name, value] in [...screen, ...hdr]" :key="name">
                    <dt>{{ name }}</dt>
                    <dd>{{ value }}</dd>
                </template>
            </dl>
        </section>

        <section v-if="television === 'webos'" class="card" tabindex="0">
            <h2>{{ t("What the television says") }}</h2>
            <p v-if="!answers" class="none">{{ t("Loading…") }}</p>
            <dl v-else class="answers">
                <template v-for="[name, value] in answers" :key="name">
                    <dt>{{ name }}</dt>
                    <dd>{{ value }}</dd>
                </template>
            </dl>
        </section>

        <section v-for="one in parts()" :key="one.title" class="card" tabindex="0">
            <h2>{{ one.title }}</h2>
            <table>
                <thead>
                    <tr>
                        <th>{{ t("Format") }}</th>
                        <th v-for="holder in one.holders" :key="holder">{{ holder }}</th>
                    </tr>
                </thead>
                <tbody>
                    <tr v-for="row in one.rows" :key="row.name">
                        <td>{{ row.name }}</td>
                        <td v-for="(probe, index) in row.cells" :key="index" :class="{ can: probe?.element || probe?.fed }" :title="probe?.type">
                            {{ answer(probe) }}
                        </td>
                    </tr>
                </tbody>
            </table>
            <p class="none">{{ t("● can also be played from short files, as a stream is") }}</p>
        </section>
    </div>
</template>

<style scoped>
.plays {
    display: grid;
    gap: var(--gap-4);
    max-width: 1100px;
}

.about,
.none {
    margin: 0;
    color: var(--text-dim);
}

.card {
    display: grid;
    gap: var(--gap-2);
    padding: var(--gap-4);
    border-radius: var(--radius);
    background: var(--surface);
    scroll-margin-top: calc(var(--bar-height) + var(--gap-4));
}

h2 {
    font-size: var(--text-m);
}

dl {
    display: grid;
    grid-template-columns: minmax(8em, max-content) minmax(0, 1fr);
    gap: var(--gap-1) var(--gap-4);
    margin: 0;
}

dt {
    color: var(--text-dim);
}

dd {
    margin: 0;
    overflow-wrap: anywhere;
}

.answers dd,
.agent {
    font-family: ui-monospace, monospace;
    font-size: var(--text-s);
}

/* Three formats side by side: a television shows them all on few screens. */
table {
    width: 100%;
    border-collapse: collapse;
    font-size: var(--text-s);
}

th {
    text-align: start;
    font-weight: 600;
    color: var(--text-dim);
}

th,
td {
    padding: 2px var(--gap-2) 2px 0;
}

tbody td + td {
    color: var(--text-dim);
}

tbody td.can {
    color: inherit;
    font-weight: 600;
}
</style>
