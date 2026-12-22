// Lists the texts of the page that a language has no translation for:
//
//     node scripts/missing-texts.mjs nl
//
// What comes out belongs in src/i18n/extra/<language>.json, unless the
// desktop application gets the same text and with it a place in po/.

import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const language = process.argv[2] ?? "nl";
const root = new URL("../src/", import.meta.url).pathname;
const known = {
    ...JSON.parse(readFileSync(join(root, `i18n/catalogs/${language}.json`), "utf8")).messages,
    ...JSON.parse(readFileSync(join(root, `i18n/extra/${language}.json`), "utf8")),
};

function files(dir) {
    return readdirSync(dir).flatMap((name) => {
        const path = join(dir, name);
        if (statSync(path).isDirectory()) return name === "pkg" || name === "catalogs" ? [] : files(path);
        return /\.(vue|ts)$/.test(name) ? [path] : [];
    });
}

const text = `(?:"((?:[^"\\\\]|\\\\.)*)"|'((?:[^'\\\\]|\\\\.)*)')`;
const single = new RegExp(`\\bt\\(\\s*${text}`, "g");
const plural = new RegExp(`\\bn\\(\\s*${text}\\s*,\\s*${text}`, "g");
const missing = new Map();
for (const file of files(root)) {
    const source = readFileSync(file, "utf8");
    for (const found of source.matchAll(single)) {
        const key = found[1] ?? found[2];
        if (!known[key]) missing.set(key, "");
    }
    for (const found of source.matchAll(plural)) {
        const key = found[1] ?? found[2];
        if (!known[key]) missing.set(key, ["", ""]);
    }
}
console.log(JSON.stringify(Object.fromEntries([...missing].sort()), null, 4));
