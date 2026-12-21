//! Translation helpers. The message ids are the ones the Python version
//! used, so the existing translations keep working.
//!
//! The application hands in how a message is translated; until it does,
//! messages stay in English.

use std::sync::OnceLock;

/// How the application translates.
pub trait Translator: Send + Sync {
    /// The message `msgid` in the language of the user.
    fn gettext(&self, msgid: &str) -> String;
    /// The form of a message that belongs to `count`.
    fn ngettext(&self, singular: &str, plural: &str, count: u32) -> String;
    /// The name of a language in the language of the user, for its English
    /// name in ISO 639-3.
    fn language_name(&self, english: &str) -> String;
}

static TRANSLATOR: OnceLock<Box<dyn Translator>> = OnceLock::new();

/// Hands in the translations. Called once; a later call changes nothing.
pub fn set_translator(translator: impl Translator + 'static) {
    let _ = TRANSLATOR.set(Box::new(translator));
}

/// The message `msgid` in the language of the user.
pub fn gettext(msgid: &str) -> String {
    match TRANSLATOR.get() {
        Some(translator) => translator.gettext(msgid),
        None => msgid.to_owned(),
    }
}

/// Translates the form of a message that belongs to `count` and fills that
/// number in for `{}`.
pub fn ngettext_f(singular: &str, plural: &str, count: u32) -> String {
    let text = match TRANSLATOR.get() {
        Some(translator) => translator.ngettext(singular, plural, count),
        None if count == 1 => singular.to_owned(),
        None => plural.to_owned(),
    };
    text.replacen("{}", &count.to_string(), 1)
}

/// Translates `msgid` and fills in its positional placeholders: `{}` takes
/// the first argument, `{0}`, `{1}`, … the argument with that index.
pub fn gettext_f(msgid: &str, args: &[&str]) -> String {
    let mut text = gettext(msgid);
    if let Some(first) = args.first() {
        text = text.replacen("{}", first, 1);
    }
    for (index, arg) in args.iter().enumerate() {
        text = text.replace(&format!("{{{index}}}"), arg);
    }
    text
}

/// The name of a language in the language of the user, for its three-letter
/// code; the code itself for one that is not known here.
pub fn language_name(code: &str) -> String {
    let english = match code {
        "eng" => "English",
        "nld" => "Dutch",
        "deu" => "German",
        "fra" => "French",
        "spa" => "Spanish",
        "ita" => "Italian",
        "por" => "Portuguese",
        "swe" => "Swedish",
        "dan" => "Danish",
        "nor" => "Norwegian",
        "fin" => "Finnish",
        "pol" => "Polish",
        "rus" => "Russian",
        "tur" => "Turkish",
        "jpn" => "Japanese",
        "kor" => "Korean",
        "zho" => "Chinese",
        "ces" => "Czech",
        "ell" => "Modern Greek (1453-)",
        "hun" => "Hungarian",
        "ron" => "Romanian",
        "ukr" => "Ukrainian",
        "ara" => "Arabic",
        "heb" => "Hebrew",
        "hin" => "Hindi",
        other => return other.to_owned(),
    };
    match TRANSLATOR.get() {
        Some(translator) => translator.language_name(english),
        None => english.to_owned(),
    }
}
