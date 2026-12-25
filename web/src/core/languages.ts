// The languages a server knows by three letters, by what they are called
// in the language of the user.

import { language } from "@/i18n";

/** Three letters as a server writes them, with the two a browser names a language by. */
const CODES: Record<string, string> = {
    afr: "af", ara: "ar", bul: "bg", ben: "bn", cat: "ca", ces: "cs", cym: "cy", dan: "da", deu: "de", ell: "el",
    eng: "en", spa: "es", est: "et", eus: "eu", fas: "fa", fin: "fi", fra: "fr", gle: "ga", glg: "gl", heb: "he",
    hin: "hi", hrv: "hr", hun: "hu", hye: "hy", ind: "id", isl: "is", ita: "it", jpn: "ja", kat: "ka", kor: "ko",
    lat: "la", lit: "lt", lav: "lv", mkd: "mk", msa: "ms", nld: "nl", nor: "no", pol: "pl", por: "pt", ron: "ro",
    rus: "ru", slk: "sk", slv: "sl", sqi: "sq", srp: "sr", swe: "sv", tam: "ta", tha: "th", tur: "tr", ukr: "uk",
    urd: "ur", vie: "vi", zho: "zh", fry: "fy", ltz: "lb",
};

/** Other ways the same languages are written down. */
const ALSO: Record<string, string> = { dut: "nld", ger: "deu", fre: "fra", chi: "zho", cze: "ces", gre: "ell", per: "fas", rum: "ron" };

function names(): Intl.DisplayNames | undefined {
    try {
        return new Intl.DisplayNames([language.value.replace("_", "-")], { type: "language" });
    } catch {
        return undefined;
    }
}

/** What a language is called here; its code when nothing knows it. */
export function languageName(code: string): string {
    const known = CODES[ALSO[code] ?? code] ?? code;
    try {
        const name = names()?.of(known);
        if (name && name !== known) return name.charAt(0).toUpperCase() + name.slice(1);
    } catch {
        // Not a code a browser reads.
    }
    return code;
}

/** Every language there is to choose, by name. */
export function languageChoices(): { code: string; name: string }[] {
    return Object.keys(CODES)
        .map((code) => ({ code, name: languageName(code) }))
        .sort((a, b) => a.name.localeCompare(b.name));
}
