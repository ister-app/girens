// The texts of the page in the language of the user.
//
// A text is written in English where it is used and looked up here, as
// gettext does. The translations are those of the desktop application
// (po/, see scripts/po-to-json.mjs); what only the page says is in extra/.

import { ref } from "vue";

interface Catalog {
    plural: string;
    messages: Record<string, string | string[]>;
}

const catalogs = import.meta.glob<Catalog>("./catalogs/*.json", { import: "default" });
const extras = import.meta.glob<Record<string, string | string[]>>("./extra/*.json", {
    import: "default",
});

let messages: Record<string, string | string[]> = {};
let pluralForm: (n: number) => number = (n) => (n !== 1 ? 1 : 0);

/** Changes when another language was loaded, so that what is shown follows. */
export const language = ref("en");

/** The languages the browser asks for, most wanted first: `nl-NL`, `en`. */
export function wantedLanguages(): string[] {
    return navigator.languages?.length ? [...navigator.languages] : [navigator.language || "en"];
}

function pluralRule(rule: string): (n: number) => number {
    // What gettext writes is C, which JavaScript reads the same; only what
    // such a rule can hold is let through.
    if (!/^[n0-9\s()!=<>&|?:%+*/-]+$/.test(rule)) return (n) => (n !== 1 ? 1 : 0);
    try {
        const form = new Function("n", `return Number(${rule});`) as (n: number) => number;
        form(1);
        return form;
    } catch {
        return (n) => (n !== 1 ? 1 : 0);
    }
}

/** Loads the first of the wanted languages there are texts for. */
export async function loadLanguage(wanted: string[] = wantedLanguages()): Promise<void> {
    for (const candidate of wanted) {
        const full = candidate.replace("-", "_");
        const short = full.split("_")[0];
        if (short === "en") break;
        for (const name of [full, short]) {
            const load = catalogs[`./catalogs/${name}.json`];
            if (!load) continue;
            const catalog = await load();
            const extra = (await extras[`./extra/${name}.json`]?.()) ?? {};
            messages = { ...catalog.messages, ...extra };
            pluralForm = pluralRule(catalog.plural);
            language.value = name;
            document.documentElement.lang = name.replace("_", "-");
            return;
        }
    }
    messages = {};
    language.value = "en";
}

function fill(text: string, values?: Record<string, string | number>): string {
    if (!values) return text;
    return text.replace(/\{(\w+)\}/g, (whole, name) =>
        name in values ? String(values[name]) : whole,
    );
}

/** `text` in the language of the user, with `{name}` replaced from `values`. */
export function t(text: string, values?: Record<string, string | number>): string {
    // Read, so that a template is drawn again when the language changes.
    void language.value;
    const found = messages[text];
    const translated = Array.isArray(found) ? found[0] : found;
    return fill(translated || text, values);
}

/** The form of a text for `count` things, with `{count}` replaced. */
export function n(
    one: string,
    many: string,
    count: number,
    values?: Record<string, string | number>,
): string {
    void language.value;
    const found = messages[one];
    let text: string | undefined;
    if (Array.isArray(found)) text = found[pluralForm(count)] || undefined;
    text ??= count === 1 ? one : many;
    return fill(text, { count, ...values });
}
