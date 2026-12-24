//! User-interface translations (T0.4, spec UI-049).
//!
//! Gettext style: the English text is the key. The files of a language (`i18n/<lang>/*.toml`)
//! map English strings to translations; missing entries fall back to English. Work that adds
//! many texts brings a file of its own, so that parallel branches do not meet in one file.

use std::collections::HashMap;

// Bundled translations, `BUNDLES`: (language code, TOML sources), written by build.rs.
include!(concat!(env!("OUT_DIR"), "/i18n.rs"));

#[derive(Debug, Clone, Default)]
pub struct I18n {
    lang: String,
    map: HashMap<String, String>,
}

impl I18n {
    /// Loads the bundle for `lang`; English (or an unknown language) means no translation.
    pub fn new(lang: &str) -> Self {
        let map = BUNDLES
            .iter()
            .find(|(code, _)| *code == lang)
            .map(|(_, files)| parse(files).expect("bundled translation is valid TOML"))
            .unwrap_or_default();
        Self {
            lang: lang.to_string(),
            map,
        }
    }

    /// The languages with dialogs: English and every bundle.
    pub fn languages() -> Vec<&'static str> {
        std::iter::once("en")
            .chain(BUNDLES.iter().map(|(code, _)| *code))
            .collect()
    }

    /// Whether the program has dialogs in `lang` (English, or a bundled translation).
    pub fn is_available(lang: &str) -> bool {
        lang == "en" || BUNDLES.iter().any(|(code, _)| *code == lang)
    }

    pub fn lang(&self) -> &str {
        &self.lang
    }

    /// Translates an English UI string.
    pub fn tr<'a>(&'a self, english: &'a str) -> &'a str {
        self.map.get(english).map(String::as_str).unwrap_or(english)
    }

    /// Whether the bundle has an entry for `english` (even if the translation is identical).
    #[cfg(test)]
    pub fn has(&self, english: &str) -> bool {
        self.map.contains_key(english)
    }
}

/// `english` in `lang` from the bundled translations; English when the program has no
/// dialogs in `lang`. For texts output in a language other than the dialog's (EDT-052).
pub fn translate(lang: &str, english: &str) -> String {
    static BUNDLED: std::sync::OnceLock<Vec<I18n>> = std::sync::OnceLock::new();
    BUNDLED
        .get_or_init(|| BUNDLES.iter().map(|(code, _)| I18n::new(code)).collect())
        .iter()
        .find(|b| b.lang == lang)
        .map_or(english, |b| b.tr(english))
        .to_string()
}

/// The text of every bundled file.
#[cfg(test)]
pub fn sources() -> impl Iterator<Item = &'static str> {
    BUNDLES.iter().flat_map(|(_, files)| files.iter().copied())
}

/// One map of all files. Two of them may translate a text alike; tools/check_i18n.py finds those
/// that differ.
fn parse(files: &[&str]) -> Result<HashMap<String, String>, String> {
    let mut map = HashMap::new();
    for src in files {
        let table: toml::Table = toml::from_str(src).map_err(|e| e.to_string())?;
        for (k, v) in table {
            match v {
                toml::Value::String(s) => map.insert(k, s),
                other => return Err(format!("'{k}': expected a string, got {other}")),
            };
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_of_a_language_are_one_bundle() {
        let map = parse(&["a = \"1\"\nb = \"2\"", "b = \"2\"\nc = \"3\""]).unwrap();
        assert_eq!(map.len(), 3);
        assert_eq!(map["c"], "3");
    }

    #[test]
    fn bundles_parse_and_translate() {
        for (code, files) in BUNDLES {
            let map = parse(files).unwrap_or_else(|e| panic!("{code}: {e}"));
            assert!(map.len() > 40, "{code} bundle is suspiciously small");
            for (k, v) in &map {
                assert!(!v.trim().is_empty(), "{code}: empty translation for '{k}'");
                assert_eq!(
                    k.ends_with('…'),
                    v.ends_with('…'),
                    "{code}: ellipsis mismatch for '{k}'"
                );
            }
        }
        let de = I18n::new("de");
        assert_eq!(de.tr("New project…"), "Neues Projekt…");
        assert_eq!(de.tr("Untranslated text"), "Untranslated text");
        assert_eq!(I18n::new("en").tr("New project…"), "New project…");
    }

    #[test]
    fn menu_and_action_labels_are_translated_in_german() {
        let de = I18n::new("de");
        let ribbon = crate::actions::default_ribbon();
        let mut texts = vec!["File"];
        for t in &ribbon.tabs {
            texts.push(&t.title);
            for g in &t.groups {
                texts.push(&g.title);
            }
        }
        for (_, _, e) in ribbon.entries() {
            texts.extend(e.label.as_deref());
        }
        let missing: Vec<_> = texts.into_iter().filter(|t| !de.has(t)).collect();
        assert!(missing.is_empty(), "ribbon texts lack German: {missing:?}");
        let reg = crate::actions::build_registry();
        let missing: Vec<_> = reg
            .defs()
            .filter(|d| !de.has(d.label))
            .map(|d| d.label)
            .collect();
        assert!(
            missing.is_empty(),
            "untranslated action labels: {missing:?}"
        );
    }
}
