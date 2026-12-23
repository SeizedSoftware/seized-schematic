//! Multilingual part texts and the parts translation settings (T5.3; spec PART-035).
//!
//! The settings are the user's, independent of projects: the target languages, the source
//! language (empty: the dialog language) and the properties that are translated. A
//! translatable value holding one language is language-neutral; with more it is
//! language-dependent. Multilingual input types each target language's text by hand;
//! Remove translations keeps the source text alone. Looking texts up in the dictionary is
//! Phase 6's.

use crate::value::{Lang, MlText};

pub const LANGUAGES_SETTING: &str = "user.parts.translation.languages";
pub const SOURCE_SETTING: &str = "user.parts.translation.source";
pub const PROPERTIES_SETTING: &str = "user.parts.translation.properties";
/// The project-independent translation settings (TRN-022): as the project's, for part texts.
pub const SEGMENTATION_SETTING: &str = "user.parts.translation.segmentation";
pub const REMOVE_END_MARK_SETTING: &str = "user.parts.translation.remove_end_of_sentence";
pub const SEPARATORS_SETTING: &str = "user.parts.translation.separators";
pub const MATCH_CASE_SETTING: &str = "user.parts.translation.match_case";
pub const CHANGE_TRANSLATED_SETTING: &str = "user.parts.translation.change_translated";
pub const LETTER_CASE_SETTING: &str = "user.parts.translation.letter_case";
pub const TEXT_BREAKS_SETTING: &str = "user.parts.translation.text_based_breaks";
pub const ON_INPUT_SETTING: &str = "user.parts.translation.on_input";

/// The part texts translated unless the user configures others.
pub const DEFAULT_PROPERTIES: [&str; 4] = [
    "part.description",
    "part.part_designation_n",
    "part.part_variant_description",
    "part.external_document_designation",
];

/// The parts translation settings, read from their stored texts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub targets: Vec<Lang>,
    pub source: Lang,
    pub properties: Vec<String>,
}

fn list(s: &str) -> impl Iterator<Item = &str> {
    s.split(',').map(str::trim).filter(|x| !x.is_empty())
}

impl Settings {
    /// From the stored `languages`, `source` and `properties`; an empty source is the
    /// `dialog` language. The source is never also a target.
    pub fn of(languages: &str, source: &str, properties: &str, dialog: &Lang) -> Settings {
        let source = match source.trim() {
            "" => dialog.clone(),
            s => Lang::new(s),
        };
        let mut targets: Vec<Lang> = Vec::new();
        for l in list(languages).map(Lang::new) {
            if l != source && !targets.contains(&l) {
                targets.push(l);
            }
        }
        Settings {
            targets,
            source,
            properties: list(properties).map(str::to_string).collect(),
        }
    }

    pub fn translatable(&self, key: &str) -> bool {
        self.properties.iter().any(|p| p == key)
    }

    /// The source language, then the targets: the rows of Multilingual input.
    pub fn languages(&self) -> Vec<Lang> {
        std::iter::once(self.source.clone())
            .chain(self.targets.iter().cloned())
            .collect()
    }

    /// The stored languages text with `lang` added (once) or removed.
    pub fn with_target(languages: &str, lang: &str, add: bool) -> String {
        let lang = lang.trim();
        let mut v: Vec<&str> = list(languages).filter(|l| *l != lang).collect();
        if add && !lang.is_empty() {
            v.push(lang);
        }
        v.join(",")
    }
}

/// Whether `v` is language-dependent: it holds texts in more than one language.
pub fn dependent(v: &MlText) -> bool {
    v.languages().count() > 1
}

/// The rows of Multilingual input for `v`: each of `s`'s languages with its text, then the
/// languages `v` holds beyond them, so nothing typed before is hidden.
pub fn input_rows(v: &MlText, s: &Settings) -> Vec<(Lang, String)> {
    let mut langs = s.languages();
    for l in v.languages() {
        if !langs.contains(l) {
            langs.push(l.clone());
        }
    }
    langs
        .into_iter()
        .map(|l| {
            let t = v.get_exact(&l).unwrap_or("").to_string();
            (l, t)
        })
        .collect()
}

/// The text the rows of Multilingual input make; empty rows drop their language.
pub fn from_rows(rows: &[(Lang, String)]) -> MlText {
    let mut m = MlText::default();
    for (l, t) in rows {
        m.set(l.clone(), t.trim());
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    fn en() -> Lang {
        Lang::new("en")
    }

    #[test]
    fn settings_take_the_dialog_language_and_never_target_the_source() {
        let s = Settings::of("de, fr,de,en", "", &DEFAULT_PROPERTIES.join(","), &en());
        assert_eq!(s.source, en());
        assert_eq!(s.targets, vec![Lang::new("de"), Lang::new("fr")]);
        assert!(s.translatable("part.description"));
        assert!(!s.translatable("part.part_number"));
        let s = Settings::of("de", "fr", "", &en());
        assert_eq!(s.languages(), vec![Lang::new("fr"), Lang::new("de")]);
        assert_eq!(Settings::with_target("de,fr", "it", true), "de,fr,it");
        assert_eq!(Settings::with_target("de,fr,it", "fr", false), "de,it");
        assert_eq!(Settings::with_target("de", "de", true), "de");
    }

    #[test]
    fn multilingual_input_and_removing_translations() {
        // PART-035: translations are typed per target language; Remove translations makes
        // the value language-neutral again.
        let s = Settings::of("de,fr", "", "", &en());
        let v = MlText::single(en(), "Tacho");
        assert!(!dependent(&v));
        let mut rows = input_rows(&v, &s);
        assert_eq!(
            rows.iter().map(|(l, _)| l.0.as_str()).collect::<Vec<_>>(),
            ["en", "de", "fr"]
        );
        rows[1].1 = "Tachometer".into();
        let typed = from_rows(&rows);
        assert!(dependent(&typed));
        assert_eq!(typed.get_exact(&Lang::new("de")), Some("Tachometer"));
        assert_eq!(typed.get_exact(&Lang::new("fr")), None, "empty rows drop");
        assert_eq!(crate::translation::neutral(&typed, "en"), v);
        // A language held beyond the settings still shows.
        let mut it = typed.clone();
        it.set(Lang::new("it"), "Tachimetro");
        assert_eq!(input_rows(&it, &s).len(), 4);
    }
}
