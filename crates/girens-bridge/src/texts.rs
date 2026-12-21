//! The messages of the core in the language of the user. The translations
//! are those of the desktop application, built in: an application on the
//! bridge has no gettext to find them with.

use std::collections::HashMap;

use girens_core::i18n::Translator;

/// The translations there are, by the name of their file in `po/`.
const CATALOGS: &[(&str, &str)] = &[
    ("de", include_str!("../../../po/de.po")),
    ("es", include_str!("../../../po/es.po")),
    ("fi", include_str!("../../../po/fi.po")),
    ("fr", include_str!("../../../po/fr.po")),
    ("it", include_str!("../../../po/it.po")),
    ("nb", include_str!("../../../po/nb.po")),
    ("nl", include_str!("../../../po/nl.po")),
    ("pt", include_str!("../../../po/pt.po")),
    ("pt_BR", include_str!("../../../po/pt_BR.po")),
    ("ru", include_str!("../../../po/ru.po")),
    ("sv", include_str!("../../../po/sv.po")),
    ("ta", include_str!("../../../po/ta.po")),
    ("tr", include_str!("../../../po/tr.po")),
];

/// The messages of one language.
#[derive(Debug, Default)]
pub struct Texts {
    /// A message and its forms: one, or one for each count the language
    /// tells apart.
    known: HashMap<String, Vec<String>>,
}

impl Texts {
    /// The translations for the first of `languages` (`nl_NL`, `pt-BR`)
    /// there are any for; none when English comes before that.
    pub fn for_languages(languages: &[String]) -> Option<Self> {
        for language in languages {
            let language = language.replace('-', "_");
            let short = language.split('_').next().unwrap_or_default();
            if short == "en" {
                return None;
            }
            let found = CATALOGS
                .iter()
                .find(|(name, _)| *name == language)
                .or_else(|| CATALOGS.iter().find(|(name, _)| *name == short));
            if let Some((_, catalog)) = found {
                return Some(Self::read(catalog));
            }
        }
        None
    }

    /// Reads a `.po` file. A message that is marked as a guess, or that has
    /// no translation, is left out: it then shows in English.
    pub fn read(catalog: &str) -> Self {
        #[derive(Default)]
        struct Entry {
            id: String,
            forms: Vec<String>,
            fuzzy: bool,
            context: bool,
        }
        enum Part {
            Id,
            Form(usize),
            Other,
        }
        let mut known = HashMap::new();
        let mut keep = |entry: Entry| {
            let translated = entry.forms.first().is_some_and(|form| !form.is_empty());
            if !entry.id.is_empty() && translated && !entry.fuzzy && !entry.context {
                known.insert(entry.id, entry.forms);
            }
        };
        let mut entry = Entry::default();
        let mut part = Part::Other;
        for line in catalog.lines().map(str::trim) {
            if line.is_empty() {
                keep(std::mem::take(&mut entry));
                part = Part::Other;
            } else if let Some(flags) = line.strip_prefix("#,") {
                entry.fuzzy |= flags.contains("fuzzy");
            } else if line.starts_with('#') {
            } else if let Some(rest) = line.strip_prefix("msgctxt") {
                entry.context = !unquoted(rest).is_empty();
                part = Part::Other;
            } else if let Some(rest) = line.strip_prefix("msgid_plural") {
                let _ = rest;
                part = Part::Other;
            } else if let Some(rest) = line.strip_prefix("msgid") {
                entry.id = unquoted(rest);
                part = Part::Id;
            } else if let Some(rest) = line.strip_prefix("msgstr[") {
                let (index, text) = rest.split_once(']').unwrap_or(("0", rest));
                let index = index.parse().unwrap_or(0);
                if entry.forms.len() <= index {
                    entry.forms.resize(index + 1, String::new());
                }
                entry.forms[index] = unquoted(text);
                part = Part::Form(index);
            } else if let Some(rest) = line.strip_prefix("msgstr") {
                entry.forms = vec![unquoted(rest)];
                part = Part::Form(0);
            } else if line.starts_with('"') {
                // A long text goes on over the next lines.
                match part {
                    Part::Id => entry.id.push_str(&unquoted(line)),
                    Part::Form(index) => entry.forms[index].push_str(&unquoted(line)),
                    Part::Other => {}
                }
            }
        }
        keep(entry);
        Self { known }
    }
}

/// The text between the quotes of a line of a `.po` file.
fn unquoted(text: &str) -> String {
    let text = text.trim();
    let text = text.strip_prefix('"').unwrap_or(text);
    let text = text.strip_suffix('"').unwrap_or(text);
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

impl Translator for Texts {
    fn gettext(&self, msgid: &str) -> String {
        self.known
            .get(msgid)
            .and_then(|forms| forms.first())
            .cloned()
            .unwrap_or_else(|| msgid.to_owned())
    }

    fn ngettext(&self, singular: &str, plural: &str, count: u32) -> String {
        // The languages there are translations for all tell one from more,
        // or have forms enough that the last one is that for many.
        let translated = self.known.get(singular).and_then(|forms| {
            if count == 1 {
                forms.first()
            } else {
                forms.get(1).or_else(|| forms.last())
            }
        });
        match translated {
            Some(form) if !form.is_empty() => form.clone(),
            _ if count == 1 => singular.to_owned(),
            _ => plural.to_owned(),
        }
    }

    fn language_name(&self, english: &str) -> String {
        self.gettext(english)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DUTCH: &str = r#"
msgid ""
msgstr ""
"Language: nl\n"

#: somewhere.rs:1
msgid "Season {}"
msgstr "Seizoen {}"

#, fuzzy
msgid "Plays next"
msgstr "Speelt straks"

msgid "Not yet"
msgstr ""

msgid "A long "
"message"
msgstr ""
"Een lang \"bericht\"\n"
"over twee regels"

msgid "{} song"
msgid_plural "{} songs"
msgstr[0] "{} nummer"
msgstr[1] "{} nummers"
"#;

    #[test]
    fn a_catalog_gives_its_translations() {
        let texts = Texts::read(DUTCH);
        assert_eq!(texts.gettext("Season {}"), "Seizoen {}");
        assert_eq!(texts.gettext("A long message"), "Een lang \"bericht\"\nover twee regels");
    }

    #[test]
    fn what_is_a_guess_or_missing_stays_english() {
        let texts = Texts::read(DUTCH);
        assert_eq!(texts.gettext("Plays next"), "Plays next");
        assert_eq!(texts.gettext("Not yet"), "Not yet");
        assert_eq!(texts.gettext("Never heard of"), "Never heard of");
    }

    #[test]
    fn a_count_picks_its_form() {
        let texts = Texts::read(DUTCH);
        assert_eq!(texts.ngettext("{} song", "{} songs", 1), "{} nummer");
        assert_eq!(texts.ngettext("{} song", "{} songs", 3), "{} nummers");
        assert_eq!(texts.ngettext("{} thing", "{} things", 3), "{} things");
    }

    #[test]
    fn the_first_language_with_translations_is_used() {
        let languages = |list: &[&str]| list.iter().map(|one| one.to_string()).collect::<Vec<_>>();
        let dutch = Texts::for_languages(&languages(&["nl-NL", "en-US"])).unwrap();
        assert_eq!(dutch.gettext("Season {}"), "Seizoen {}");
        // A language nobody translated to is passed over.
        assert!(Texts::for_languages(&languages(&["xx", "nl"])).is_some());
        assert!(Texts::for_languages(&languages(&["en-GB", "nl"])).is_none());
        assert!(Texts::for_languages(&languages(&["pt_BR"])).is_some());
    }

    #[test]
    fn every_catalog_can_be_read() {
        // One that was only begun may hold nothing yet; the Dutch one is whole.
        let read: Vec<(&str, usize)> = CATALOGS
            .iter()
            .map(|(name, catalog)| (*name, Texts::read(catalog).known.len()))
            .collect();
        assert!(read.iter().any(|(name, known)| *name == "nl" && *known > 300), "{read:?}");
    }
}
