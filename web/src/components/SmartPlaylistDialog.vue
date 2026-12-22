<script setup lang="ts">
// The rules of a dynamic playlist, which holds whatever fits them: to make
// one, or to change the one with `id`. With `filter` it only asks for the
// rules, to show what in the library `library` fits them.
import { computed, ref, watch } from "vue";
import { DialogClose, DialogContent, DialogOverlay, DialogPortal, DialogRoot, DialogTitle } from "reka-ui";
import { Plus, X } from "@lucide/vue";
import { bridge } from "@/core/bridge";
import type { SmartPlaylist } from "@/core/bridge";
import { t } from "@/i18n";
import { useSession } from "@/stores/session";

const props = defineProps<{ id?: string; known?: SmartPlaylist; filter?: boolean; library?: string }>();
const emit = defineEmits<{ close: []; saved: [id: string]; chosen: [rules: SmartPlaylist] }>();
const session = useSession();

type Sort = "text" | "number" | "date" | "flag";
interface Rule {
    field: string;
    /** The place of the way to compare in the list of its field. */
    how: number;
    value: string;
}

/** The libraries that can have such a playlist: films, shows and music. */
const libraries = computed(() => session.sections.filter((section) => /^(movie|show|artist)-/.test(section.id)));

const name = ref(props.known?.name ?? "");
const section = ref(props.known?.section ?? props.library ?? libraries.value[0]?.id ?? "");
const any = ref(props.known?.any ?? false);
const limit = ref(props.known?.limit ?? 0);
const sort = ref(props.known?.sort ?? "titleSort:asc");
const busy = ref(false);

const music = computed(() => section.value.startsWith("artist-"));

/** What a rule can look at, by the name the server knows it by. */
const fields = computed((): { id: string; name: string; sort: Sort }[] => [
    { id: "TITLE", name: t("Title"), sort: "text" },
    ...(music.value
        ? [
              { id: "ARTIST_NAME", name: t("Artist"), sort: "text" as Sort },
              { id: "ALBUM_NAME", name: t("Album"), sort: "text" as Sort },
          ]
        : []),
    { id: "GENRE", name: t("Genre"), sort: "text" },
    { id: "RELEASE_YEAR", name: t("Year"), sort: "number" },
    { id: "RATING", name: t("My rating (1 to 10)"), sort: "number" },
    ...(music.value
        ? [
              { id: "PLAY_COUNT", name: t("Times played"), sort: "number" as Sort },
              { id: "LAST_PLAYED_AT", name: t("Last played"), sort: "date" as Sort },
          ]
        : [{ id: "WATCHED", name: t("Watched"), sort: "flag" as Sort }]),
    { id: "DATE_ADDED", name: t("Added"), sort: "date" },
]);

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

function waysOf(rule: Rule) {
    return ways(fields.value.find((field) => field.id === rule.field)?.sort ?? "text");
}

/** The rules that are there already, as the form shows them. */
function shown(): Rule[] {
    const rules = (props.known?.rules ?? []).map((rule) => {
        const how = ways(fields.value.find((field) => field.id === rule.field)?.sort ?? "text").findIndex(
            (way) => way.id === rule.operator && (way.fixed === undefined || way.fixed === rule.value),
        );
        return { field: rule.field, how: Math.max(0, how), value: rule.value ?? "" };
    });
    return rules.length ? rules : [{ field: "TITLE", how: 0, value: "" }];
}

const rules = ref<Rule[]>(shown());

// Another library holds other things: the rules start over.
watch(section, () => (rules.value = [{ field: "TITLE", how: 0, value: "" }]));

const orders = computed(() => [
    { id: "titleSort:asc", name: t("By name") },
    { id: "titleSort:desc", name: t("By name, last first") },
    { id: "addedAt:desc", name: t("Newest first") },
    { id: "addedAt:asc", name: t("Oldest first") },
    { id: "year:desc", name: t("By year, newest first") },
    { id: "year:asc", name: t("By year, oldest first") },
]);

/** What is asked for, or nothing while something is missing. */
const wanted = computed((): SmartPlaylist | undefined => {
    // What is only shown needs no name.
    if ((!name.value.trim() && !props.filter) || !section.value || !rules.value.length) return undefined;
    const asked = [];
    for (const rule of rules.value) {
        const way = waysOf(rule)[rule.how];
        const value = way?.fixed ?? rule.value.trim();
        if (!way || !value) return undefined;
        asked.push({ field: rule.field, operator: way.id, value });
    }
    return {
        name: name.value.trim(),
        section: section.value,
        any: any.value,
        rules: asked,
        limit: limit.value > 0 ? Math.floor(limit.value) : undefined,
        sort: sort.value,
    };
});

async function save(): Promise<void> {
    const asked = wanted.value;
    if (!asked || busy.value) return;
    if (props.filter) {
        emit("chosen", asked);
        return;
    }
    busy.value = true;
    let made: string | undefined;
    const done = await session.guarded(async () => {
        if (props.id) await bridge().updateSmartPlaylist(props.id, asked);
        else made = await bridge().createSmartPlaylist(asked);
    });
    busy.value = false;
    if (!done) return;
    session.changed();
    emit("saved", props.id ?? made ?? "");
}
</script>

<template>
    <DialogRoot open @update:open="(open) => !open && emit('close')">
        <DialogPortal>
            <DialogOverlay class="dialog-overlay" />
            <DialogContent class="dialog wide" :aria-describedby="undefined">
                <DialogTitle class="dialog-title">
                    {{ props.filter ? t("Filter") : props.id ? t("Edit dynamic playlist") : t("New dynamic playlist") }}
                </DialogTitle>
                <form class="form" @submit.prevent="save">
                    <label v-if="!props.filter">
                        <span>{{ t("Name") }}</span>
                        <input v-model="name" class="field" required />
                    </label>
                    <label>
                        <span>{{ t("Library") }}</span>
                        <!-- The library of a playlist is not changed afterwards. -->
                        <select v-model="section" class="field" :disabled="!!props.id || !!props.library">
                            <option v-for="library in libraries" :key="library.id" :value="library.id">{{ library.title }}</option>
                        </select>
                    </label>
                    <label>
                        <span>{{ t("Holds what fits") }}</span>
                        <select v-model="any" class="field">
                            <option :value="false">{{ t("All of the rules") }}</option>
                            <option :value="true">{{ t("Any of the rules") }}</option>
                        </select>
                    </label>
                    <fieldset>
                        <legend>{{ t("Rules") }}</legend>
                        <div v-for="(rule, index) in rules" :key="index" class="rule">
                            <!-- Under each other where there is no room for them side by side. -->
                            <div class="parts">
                                <select v-model="rule.field" class="field" :aria-label="t('Rules')" @change="rule.how = 0">
                                    <option v-for="field in fields" :key="field.id" :value="field.id">{{ field.name }}</option>
                                </select>
                                <select v-model="rule.how" class="field">
                                    <option v-for="(way, place) in waysOf(rule)" :key="place" :value="place">{{ way.name }}</option>
                                </select>
                                <input v-if="waysOf(rule)[rule.how]?.fixed === undefined" v-model="rule.value" class="field value" />
                            </div>
                            <button
                                type="button"
                                class="icon-button"
                                :aria-label="t('Remove this rule')"
                                :disabled="rules.length < 2"
                                @click="rules.splice(index, 1)"
                            >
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
                        <small>{{ t("How many it holds; 0 for all that fits") }}</small>
                    </label>
                    <label>
                        <span>{{ t("Order") }}</span>
                        <select v-model="sort" class="field">
                            <option v-for="order in orders" :key="order.id" :value="order.id">{{ order.name }}</option>
                        </select>
                    </label>
                    <div class="dialog-actions">
                        <DialogClose class="button" type="button">{{ t("Cancel") }}</DialogClose>
                        <button class="button primary" type="submit" :disabled="!wanted || busy">
                            {{ props.filter ? t("Show") : props.id ? t("Save") : t("Create") }}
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
</style>
