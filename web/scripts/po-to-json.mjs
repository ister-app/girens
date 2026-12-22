// Writes the translations of the desktop application as JSON the page can
// load: src/i18n/catalogs/<language>.json, a message with its forms.
//
//     node scripts/po-to-json.mjs
import { mkdirSync, readdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import gettextParser from "gettext-parser";

const here = dirname(fileURLToPath(import.meta.url));
const po = join(here, "../../po");
const out = join(here, "../src/i18n/catalogs");
mkdirSync(out, { recursive: true });

const languages = [];
for (const file of readdirSync(po).filter((name) => name.endsWith(".po")).sort()) {
    const language = file.slice(0, -3);
    const parsed = gettextParser.po.parse(readFileSync(join(po, file)));
    const messages = {};
    for (const context of Object.values(parsed.translations)) {
        for (const entry of Object.values(context)) {
            if (!entry.msgid || entry.comments?.flag?.includes("fuzzy")) continue;
            if (entry.msgstr.every((form) => form === "")) continue;
            messages[entry.msgid] = entry.msgstr.length === 1 ? entry.msgstr[0] : entry.msgstr;
        }
    }
    // `nplurals=2; plural=(n != 1);`
    const plural = /plural=([^;]+)/.exec(parsed.headers["Plural-Forms"] ?? "")?.[1] ?? "(n != 1)";
    writeFileSync(join(out, `${language}.json`), JSON.stringify({ plural, messages }));
    languages.push(language);
}
writeFileSync(join(out, "index.json"), JSON.stringify(languages));
console.log(`${languages.length} languages: ${languages.join(" ")}`);
