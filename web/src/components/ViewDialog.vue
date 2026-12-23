<script setup lang="ts">
// A view: rules that pick from a library what fits them, kept under a
// name. Unlike a dynamic playlist it can show artists, albums and shows
// too. To make one for the library `library`, or to change `known`.
import { computed, ref, shallowRef, watch } from "vue";
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { Plus, X } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { Kind } from "@/core/bridge";
import type { SavedView } from "@/core/pkg/girens_bridge";
import { n, t } from "@/i18n";
import { useSession } from "@/stores/session";

const props = defineProps<{ library: string; known?: SavedView }>();
const emit = defineEmits<{ close: []; saved: [view: SavedView] }>();
const session = useSession();

type Sort = "text" | "number" | "date" | "flag" | "minutes";
interface Rule {
    field: string;
    /** The place of the way to compare in the list of its field. */
    how: number;
    value: string;
}

const kinds = bridge().viewKinds(props.library);
const kindNames: Partial<Record<Kind, () => string>> = {
    movie: () => t("Movies"),
    show: () => t("Shows"),
    episode: () => t("Episodes"),
    artist: () => t("Artists"),
    album: () => t("Albums"),
    track: () => t("Tracks"),
};

const name = ref(props.known?.name ?? "");
const holds = ref<Kind>(props.known?.holds ?? kinds[0] ?? "movie");
const any = ref(props.known?.any ?? false);
const limit = ref(props.known?.limit ?? 0);
const sort = ref(props.known?.sort ?? "titleSort:asc");
const busy = ref(false);

/** What a rule can look at for each kind, by the name the server knows it by. */
const all = (): Record<string, { name: string; sort: Sort; of: Kind[] }> => ({
    TITLE: { name: t("Title"), sort: "text", of: ["artist", "album", "track", "movie", "show", "episode"] },
    ARTIST_NAME: { name: t("Artist"), sort: "text", of: ["album", "track"] },
    ALBUM_NAME: { name: t("Album"), sort: "text", of: ["track"] },
    GENRE: { name: t("Genre"), sort: "text", of: ["artist", "album", "track", "movie", "show", "episode"] },
    RELEASE_YEAR: { name: t("Year"), sort: "number", of: ["album", "track", "movie", "show", "episode"] },
    BIRTH_YEAR: { name: t("Year of birth"), sort: "number", of: ["artist"] },
    RATING: { name: t("My rating (1 to 10)"), sort: "number", of: ["album", "track", "movie", "show", "episode"] },
    PLAY_COUNT: { name: t("Times played"), sort: "number", of: ["track"] },
    LAST_PLAYED_AT: { name: t("Last played"), sort: "date", of: ["track"] },
    DURATION: { name: t("Length in minutes"), sort: "minutes", of: ["track", "movie", "episode"] },
    WATCHED: { name: t("Watched"), sort: "flag", of: ["movie", "episode"] },
    DATE_ADDED: { name: t("Added"), sort: "date", of: ["artist", "album", "track", "movie", "show", "episode"] },
});
const fields = computed(() =>
    Object.entries(all())
        .filter(([, field]) => field.of.includes(holds.value))
        .map(([id, field]) => ({ id, ...field })),
);

/** How something can be compared; `fixed` is the value that goes with it. */
function ways(of: Sort): { id: string; name: string; fixed?: string }[] {
    switch (of) {
        case "text":
            return [
                { id: "CONTAINS", name: t("contains") },
                { id: "NOT_CONTAINS", name: t("does not contain") },
                { id: "EQUALS", name: t("is") },
                { id: "NOT_EQUALS", name: t("is not") },
            ];
        case "number":
            return [
                { id: "EQUALS", name: t("is") },
                { id: "GREATER_THAN", name: t("is more than") },
                { id: "LESS_THAN", name: t("is less than") },
            ];
        case "minutes":
            return [
                { id: "GREATER_THAN", name: t("is more than") },
                { id: "LESS_THAN", name: t("is less than") },
            ];
        case "date":
            return [
                { id: "IN_LAST_DAYS", name: t("in the last days") },
                { id: "AFTER", name: t("after (year-month-day)") },
                { id: "BEFORE", name: t("before (year-month-day)") },
            ];
        case "flag":
            return [
                { id: "EQUALS", name: t("yes"), fixed: "true" },
                { id: "EQUALS", name: t("no"), fixed: "false" },
            ];
    }
}

function sortOf(field: string): Sort {
    return all()[field]?.sort ?? "text";
}

function waysOf(rule: Rule) {
    return ways(sortOf(rule.field));
}

/** The rules that are there already, as the form shows them. */
function shown(): Rule[] {
    return (props.known?.rules ?? []).map((rule) => {
        const of = sortOf(rule.field);
        const how = ways(of).findIndex(
            (way) => way.id === rule.operator && (way.fixed === undefined || way.fixed === rule.value),
        );
        // The server counts a length in milliseconds.
        const value = of === "minutes" && rule.value ? String(Number(rule.value) / 60_000) : (rule.value ?? "");
        return { field: rule.field, how: Math.max(0, how), value };
    });
}

// A view without rules shows all there is of its kind.
const rules = ref<Rule[]>(shown());

// Another kind has other things to look at: the rules start over.
watch(holds, () => (rules.value = []));

const orders = computed(() => [
    { id: "titleSort:asc", name: t("By name") },
    { id: "titleSort:desc", name: t("By name, last first") },
    { id: "addedAt:desc", name: t("Newest first") },
    { id: "addedAt:asc", name: t("Oldest first") },
    { id: "originallyAvailableAt:desc", name: t("By year, newest first") },
    { id: "originallyAvailableAt:asc", name: t("By year, oldest first") },
]);

/** What is asked for, or nothing while something is missing. */
const wanted = computed((): SavedView | undefined => {
    if (!name.value.trim()) return undefined;
    const asked = [];
    for (const rule of rules.value) {
        const way = waysOf(rule)[rule.how];
        let value = way?.fixed ?? rule.value.trim();
        if (!way || !value) return undefined;
        if (sortOf(rule.field) === "minutes") {
            if (!Number.isFinite(Number(value))) return undefined;
            value = String(Math.round(Number(value) * 60_000));
        }
        asked.push({ field: rule.field, operator: way.id, value });
    }
    return {
        id: props.known?.id ?? "",
        name: name.value.trim(),
        holds: holds.value,
        // A view over every library stays one.
        section: props.known ? props.known.section : props.library,
        any: any.value,
        rules: asked,
        limit: limit.value > 0 ? Math.floor(limit.value) : undefined,
        sort: sort.value,
        plain: true,
    };
});

// How much fits, while the rules are made.
const fits = shallowRef<number>();
let counted = 0;
async function count(): Promise<void> {
    const asked = wanted.value;
    if (!asked) return;
    const mine = ++counted;
    fits.value = undefined;
    let found: number | undefined;
    await session.guarded(async () => void (found = (await bridge().viewPreview(asked)).length));
    if (mine === counted) fits.value = found;
}
watch(wanted, () => {
    counted++;
    fits.value = undefined;
});

async function save(): Promise<void> {
    const asked = wanted.value;
    if (!asked || busy.value) return;
    busy.value = true;
    let kept: SavedView | undefined;
    await session.guarded(async () => void (kept = await bridge().saveView(asked)));
    busy.value = false;
    if (kept) emit("saved", kept);
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog wide" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">{{ props.known ? t("Edit view") : t("New view") }}</DialogTitle>
                <form class="form" @submit.prevent="save">
                    <label>
                        <span>{{ t("Name") }}</span>
                        <input v-model="name" class="field" required />
                    </label>
                    <label>
                        <span>{{ t("Shows") }}</span>
                        <!-- What a view shows is not changed afterwards: its rules are about that. -->
                        <select v-model="holds" class="field" :disabled="!!props.known || kinds.length < 2">
                            <option v-for="kind in props.known ? [props.known.holds] : kinds" :key="kind" :value="kind">
                                {{ kindNames[kind]?.() ?? kind }}
                            </option>
                        </select>
                    </label>
                    <label v-if="rules.length > 1">
                        <span>{{ t("Holds what fits") }}</span>
                        <select v-model="any" class="field">
                            <option :value="false">{{ t("All of the rules") }}</option>
                            <option :value="true">{{ t("Any of the rules") }}</option>
                        </select>
                    </label>
                    <fieldset>
                        <legend>{{ t("Rules") }}</legend>
                        <div v-for="(rule, index) in rules" :key="index" class="rule">
                            <div class="parts">
                                <select v-model="rule.field" class="field" :aria-label="t('Rules')" @change="rule.how = 0">
                                    <option v-for="field in fields" :key="field.id" :value="field.id">{{ field.name }}</option>
                                </select>
                                <select v-model="rule.how" class="field">
                                    <option v-for="(way, place) in waysOf(rule)" :key="place" :value="place">{{ way.name }}</option>
                                </select>
                                <input v-if="waysOf(rule)[rule.how]?.fixed === undefined" v-model="rule.value" class="field value" />
                            </div>
                            <button type="button" class="icon-button" :aria-label="t('Remove this rule')" @click="rules.splice(index, 1)">
                                <X :size="18" />
                            </button>
                        </div>
                        <button type="button" class="button" @click="rules.push({ field: 'TITLE', how: 0, value: '' })">
                            <Plus :size="18" /> {{ t("Add a rule") }}
                        </button>
                    </fieldset>
                    <label>
                        <span>{{ t("At most") }}</span>
                        <input v-model.number="limit" class="field" type="number" min="0" step="1" />
                        <small>{{ t("How many it shows; 0 for all that fits") }}</small>
                    </label>
                    <label>
                        <span>{{ t("Order") }}</span>
                        <select v-model="sort" class="field">
                            <option v-for="order in orders" :key="order.id" :value="order.id">{{ order.name }}</option>
                        </select>
                    </label>
                    <div class="dialog-actions">
                        <span v-if="fits !== undefined" class="fits">{{ n("{count} fits", "{count} fit", fits) }}</span>
                        <button class="button" type="button" :disabled="!wanted" @click="count">{{ t("Count what fits") }}</button>
                        <DialogClose class="button" type="button">{{ t("Cancel") }}</DialogClose>
                        <button class="button primary" type="submit" :disabled="!wanted || busy">
                            {{ props.known ? t("Save") : t("Create") }}
                        </button>
                    </div>
                </form>
            </DialogContent>
        </DialogPortal>
    </DialogRoot>
</template>

<style scoped>
.form {
    display: grid;
    gap: var(--gap-4);
}

label {
    display: grid;
    gap: var(--gap-1);
}

label > span,
legend {
    font-size: var(--text-s);
    color: var(--text-dim);
}

small {
    color: var(--text-faint);
}

fieldset {
    display: grid;
    gap: var(--gap-2);
    justify-items: start;
    margin: 0;
    padding: 0;
    border: 0;
}

.rule {
    display: flex;
    align-items: flex-start;
    gap: var(--gap-2);
    width: 100%;
}

.parts {
    flex: 1;
    display: flex;
    flex-wrap: wrap;
    gap: var(--gap-2);
    min-width: 0;
}

.rule .icon-button {
    flex: none;
}

.rule .field {
    flex: 1 1 140px;
    width: auto;
    min-width: 0;
}

.rule .value {
    flex: 2 1 160px;
}

.fits {
    margin-inline-end: auto;
    align-self: center;
    font-size: var(--text-s);
    color: var(--text-dim);
}
</style>
