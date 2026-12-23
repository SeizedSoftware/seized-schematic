//! Translating projects (ADR-0091; spec TRN-016, TRN-017, TRN-019, TRN-020, TRN-023, TRN-024,
//! TRN-029): a translation run fills the target languages of the project's multilingual
//! texts from the dictionary, in place.
//!
//! A multilingual text with one language is *language-neutral*; with more it is
//! *language-dependent*. A run looks a text up by its source-language text (a neutral text's
//! only text counts as source). Where the dictionary has a translation for a target language
//! the text gets it, and so becomes language-dependent. Where it has none for any target,
//! the text stays as it was.

use std::collections::BTreeSet;

use crate::command::Change;
use crate::dictionary::{self as dict, Dictionary, Index, Segmentation};
use crate::object::{Document, Object, ObjectId};
use crate::props::{PropertyRegistry, class};
use crate::settings::Settings;
use crate::value::{Lang, MlText, Value, ValueType};

/// Project settings (TRN-017, TRN-019, TRN-020, TRN-023, TRN-024).
pub const LANGUAGES_SETTING: &str = "project.translation.languages";
pub const MATCH_CASE_SETTING: &str = "project.translation.match_case";
pub const CHANGE_TRANSLATED_SETTING: &str = "project.translation.change_translated";
pub const LETTER_CASE_SETTING: &str = "project.translation.letter_case";
pub const TEXT_BREAKS_SETTING: &str = "project.translation.text_based_breaks";
pub const FREE_TEXTS_SETTING: &str = "project.translation.free_texts";
/// The page types not translated, as page type keys, comma-separated (TRN-024).
pub const EXCLUDED_PAGE_TYPES_SETTING: &str = "project.translation.excluded_page_types";
/// The properties not translated, as `class.key`, comma-separated (TRN-023).
pub const EXCLUDED_PROPERTIES_SETTING: &str = "project.translation.excluded_properties";
/// Project setting (TRN-017): texts are translated as they are typed.
pub const ON_INPUT_SETTING: &str = "project.translation.on_input";
/// The project's source language (TRN-017).
pub const SOURCE_SETTING: &str = "project.language.source";

/// Project settings (TRN-018): the languages pages show, in order (`dialog` for the dialog
/// language; empty for the dialog language alone), the language of texts showing one
/// language (a language, `dialog` or `display1`…`display5`), and the missing-translation
/// marker.
pub const DISPLAY_LANGUAGES_SETTING: &str = "project.translation.display_languages";
pub const VARIABLE_LANGUAGE_SETTING: &str = "project.translation.variable_language";
pub const SHOW_MISSING_SETTING: &str = "project.translation.show_missing";
pub const MISSING_TEXT_SETTING: &str = "project.translation.missing_text";
/// The pseudo-language that follows the dialog language (TRN-017, TRN-018).
pub const DIALOG: &str = "dialog";
/// Project setting (PAGE-050): the alternative output languages of PDF export, in order,
/// comma-separated, chosen from the translation languages; empty for the display languages.
pub const PDF_LANGUAGES_SETTING: &str = "project.pdf.languages";
/// The languages offered wherever one is chosen (TRN-002, TRN-017), as code and English name;
/// a country variant where texts differ (NEWS-012). A code beside these stays usable: files and
/// settings may bring others.
pub const LANGUAGES: [(&str, &str); 53] = [
    ("ar", "Arabic"),
    ("bg", "Bulgarian"),
    ("ca", "Catalan"),
    ("cs", "Czech"),
    ("da", "Danish"),
    ("de", "German"),
    ("de_AT", "German (Austria)"),
    ("de_CH", "German (Switzerland)"),
    ("el", "Greek"),
    ("en", "English"),
    ("en_GB", "English (United Kingdom)"),
    ("en_US", "English (United States)"),
    ("es", "Spanish"),
    ("es_MX", "Spanish (Mexico)"),
    ("et", "Estonian"),
    ("fa", "Persian"),
    ("fi", "Finnish"),
    ("fr", "French"),
    ("fr_BE", "French (Belgium)"),
    ("fr_CA", "French (Canada)"),
    ("fr_CH", "French (Switzerland)"),
    ("he", "Hebrew"),
    ("hi", "Hindi"),
    ("hr", "Croatian"),
    ("hu", "Hungarian"),
    ("id", "Indonesian"),
    ("is", "Icelandic"),
    ("it", "Italian"),
    ("it_CH", "Italian (Switzerland)"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("lt", "Lithuanian"),
    ("lv", "Latvian"),
    ("ms", "Malay"),
    ("nl", "Dutch"),
    ("nl_BE", "Dutch (Belgium)"),
    ("no", "Norwegian"),
    ("pl", "Polish"),
    ("pt", "Portuguese"),
    ("pt_BR", "Portuguese (Brazil)"),
    ("ro", "Romanian"),
    ("ru", "Russian"),
    ("sk", "Slovak"),
    ("sl", "Slovenian"),
    ("sr", "Serbian"),
    ("sv", "Swedish"),
    ("th", "Thai"),
    ("tr", "Turkish"),
    ("uk", "Ukrainian"),
    ("vi", "Vietnamese"),
    ("zh", "Chinese"),
    ("zh_CN", "Chinese (simplified)"),
    ("zh_TW", "Chinese (traditional)"),
];

/// The English name of language `code`; of a country variant [`LANGUAGES`] lacks (`de_DE`),
/// the language's own.
pub fn language_name(code: &str) -> Option<&'static str> {
    let named = |code: &str| LANGUAGES.iter().find(|(c, _)| *c == code).map(|(_, n)| *n);
    named(code).or_else(|| named(base_language(code)))
}

/// The language of `code` without its country (`de` of `de_DE`).
fn base_language(code: &str) -> &str {
    code.split_once(['_', '-']).map_or(code, |(l, _)| l)
}

/// The one of `languages` that stands for `wanted`: itself, else a variant of the same
/// language, else the first.
pub fn nearest_language<'a>(languages: &'a [String], wanted: &str) -> Option<&'a String> {
    languages
        .iter()
        .find(|l| *l == wanted)
        .or_else(|| {
            languages
                .iter()
                .find(|l| base_language(l) == base_language(wanted))
        })
        .or(languages.first())
}

/// How many languages pages show at most (TRN-018).
pub const MAX_DISPLAYED: usize = 5;

/// The languages drawn texts show (TRN-018).
#[derive(Debug, Clone, PartialEq)]
pub struct Display {
    /// The display languages, in order, at most [`MAX_DISPLAYED`].
    pub languages: Vec<Lang>,
    /// The language of texts showing one language (variable).
    pub variable: Lang,
    /// What a text lacking a display language shows; `None` shows nothing for it.
    pub missing: Option<String>,
    pub source: Lang,
}

impl Display {
    /// The display of the project settings; `dialog` is the dialog language.
    pub fn of(settings: &Settings, dialog: &Lang) -> Display {
        let resolve = |k: &str| {
            if k == DIALOG {
                dialog.clone()
            } else {
                Lang::new(k)
            }
        };
        let mut languages: Vec<Lang> = Vec::new();
        for l in list(&settings.text(DISPLAY_LANGUAGES_SETTING)) {
            let l = resolve(&l);
            if !languages.contains(&l) && languages.len() < MAX_DISPLAYED {
                languages.push(l);
            }
        }
        if languages.is_empty() {
            languages.push(dialog.clone());
        }
        let v = settings.text(VARIABLE_LANGUAGE_SETTING);
        let variable = match v
            .strip_prefix("display")
            .and_then(|n| n.parse::<usize>().ok())
        {
            Some(n) => languages
                .get(n.saturating_sub(1))
                .unwrap_or(&languages[0])
                .clone(),
            None if v.is_empty() => languages[0].clone(),
            None => resolve(&v),
        };
        Display {
            languages,
            variable,
            missing: settings
                .bool(SHOW_MISSING_SETTING)
                .then(|| settings.text(MISSING_TEXT_SETTING)),
            source: Lang::new(settings.text(SOURCE_SETTING)),
        }
    }

    /// One language, without a marker (outputs that show one language).
    pub fn single(lang: Lang) -> Display {
        Display {
            languages: vec![lang.clone()],
            variable: lang.clone(),
            missing: None,
            source: lang,
        }
    }

    /// What multilingual text `ml` shows (TRN-018): a neutral text its only text; else a
    /// line per display language (or the variable language alone, `one`), the marker where
    /// a language is missing. With no marker and none of the languages, the source text.
    pub fn text(&self, ml: &MlText, one: bool) -> String {
        if ml.0.len() <= 1 {
            return ml.0.values().next().cloned().unwrap_or_default();
        }
        let langs = if one {
            std::slice::from_ref(&self.variable)
        } else {
            self.languages.as_slice()
        };
        let mut lines: Vec<&str> = Vec::new();
        let mut found = false;
        for l in langs {
            match ml.get_exact(l).filter(|t| !t.is_empty()) {
                Some(t) => {
                    lines.push(t);
                    found = true;
                }
                None => {
                    if let Some(m) = &self.missing {
                        lines.push(m);
                    }
                }
            }
        }
        if !found && self.missing.is_none() {
            return crate::text::in_language(ml, &self.source);
        }
        lines.join("\n")
    }
}

/// The language options of placed texts (DEV-054, GED-055): one language (variable) and the
/// language-neutral source text; empty is every display language, anything else a code.
pub const VARIABLE: &str = "variable";
pub const NEUTRAL: &str = "neutral";

/// What multilingual value `ml` shows as placed with `language` (see [`VARIABLE`],
/// [`NEUTRAL`]); the display languages side by side when `horizontal`.
pub fn shown_in(display: &Display, ml: &MlText, language: &str, horizontal: bool) -> String {
    match language {
        "" => {
            let t = display.text(ml, false);
            if horizontal {
                t.replace('\n', " / ")
            } else {
                t
            }
        }
        VARIABLE => display.text(ml, true),
        NEUTRAL => crate::text::in_language(ml, &display.source),
        code => ml
            .get_exact(&Lang::new(code))
            .map(str::to_string)
            .or_else(|| display.missing.clone())
            .unwrap_or_default(),
    }
}

/// The letter case of translation output (TRN-019).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LetterCase {
    #[default]
    AsDictionary,
    Upper,
    Lower,
    FirstUpper,
    AllAsDictionary,
    AllUpper,
    AllLower,
    AllFirstUpper,
}

impl LetterCase {
    pub const KEYS: [&'static str; 8] = [
        "translation_as_dictionary",
        "translation_upper",
        "translation_lower",
        "translation_first_upper",
        "all_as_dictionary",
        "all_upper",
        "all_lower",
        "all_first_upper",
    ];
    const ALL: [LetterCase; 8] = [
        LetterCase::AsDictionary,
        LetterCase::Upper,
        LetterCase::Lower,
        LetterCase::FirstUpper,
        LetterCase::AllAsDictionary,
        LetterCase::AllUpper,
        LetterCase::AllLower,
        LetterCase::AllFirstUpper,
    ];

    pub fn from_key(k: &str) -> LetterCase {
        Self::KEYS
            .iter()
            .position(|x| *x == k)
            .map_or(LetterCase::AsDictionary, |n| Self::ALL[n])
    }

    /// Whether the source text changes too.
    fn all(self) -> bool {
        (self as usize) >= 4
    }

    /// `text` in this case; `entry` capitalises only the entry's first letter, else each
    /// sentence's.
    pub fn apply(self, text: &str, entry: bool) -> String {
        match self {
            LetterCase::AsDictionary | LetterCase::AllAsDictionary => text.to_string(),
            LetterCase::Upper | LetterCase::AllUpper => text.to_uppercase(),
            LetterCase::Lower | LetterCase::AllLower => text.to_lowercase(),
            LetterCase::FirstUpper | LetterCase::AllFirstUpper => first_upper(text, entry),
        }
    }
}

/// `text` with the first letter of each sentence (or of the entry) upper case.
fn first_upper(text: &str, entry: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if start && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            start = false;
        } else {
            out.push(c);
        }
        if !entry && matches!(c, '.' | '!' | '?') && chars.peek().is_some_and(|n| n.is_whitespace())
        {
            start = true;
        }
    }
    out
}

/// A project's translation settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Config {
    pub source: String,
    /// The translation languages other than the source.
    pub targets: Vec<String>,
    pub options: dict::Options,
    /// Existing translations are replaced (TRN-017: change translated texts).
    pub overwrite: bool,
    pub case: LetterCase,
    /// A line break between source words becomes one between their translations (TRN-020).
    pub text_breaks: bool,
    pub free_texts: bool,
    pub excluded_page_types: BTreeSet<String>,
    pub excluded_properties: BTreeSet<String>,
    /// Only these properties are translated (the parts' translatable properties, TRN-025);
    /// `None` for every multilingual property.
    pub only: Option<BTreeSet<String>>,
}

/// The comma-separated entries of `s`.
pub fn list(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(str::to_string)
        .collect()
}

impl Config {
    pub fn of(settings: &Settings) -> Config {
        let source = settings.text(SOURCE_SETTING);
        let mut options = dict::Options::of(settings);
        options.match_case = settings.bool(MATCH_CASE_SETTING);
        Config {
            targets: list(&settings.text(LANGUAGES_SETTING))
                .into_iter()
                .filter(|l| *l != source)
                .collect(),
            source,
            options,
            overwrite: settings.bool(CHANGE_TRANSLATED_SETTING),
            case: LetterCase::from_key(&settings.text(LETTER_CASE_SETTING)),
            text_breaks: settings.bool(TEXT_BREAKS_SETTING),
            free_texts: settings.bool(FREE_TEXTS_SETTING),
            excluded_page_types: list(&settings.text(EXCLUDED_PAGE_TYPES_SETTING))
                .into_iter()
                .collect(),
            excluded_properties: list(&settings.text(EXCLUDED_PROPERTIES_SETTING))
                .into_iter()
                .collect(),
            only: None,
        }
    }

    /// The project-independent settings (TRN-022), for part texts; `dialog` is the source
    /// language when the parts settings name none.
    pub fn of_parts(settings: &Settings, dialog: &Lang) -> Config {
        use crate::part_translation as pt;
        let parts = pt::Settings::of(
            &settings.text(pt::LANGUAGES_SETTING),
            &settings.text(pt::SOURCE_SETTING),
            &settings.text(pt::PROPERTIES_SETTING),
            dialog,
        );
        let mut options = dict::Options::of(settings);
        options.segmentation = Segmentation::from_key(&settings.text(pt::SEGMENTATION_SETTING));
        options.remove_end_mark = settings.bool(pt::REMOVE_END_MARK_SETTING);
        options.separators = settings
            .text(pt::SEPARATORS_SETTING)
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        options.match_case = settings.bool(pt::MATCH_CASE_SETTING);
        Config {
            source: parts.source.0.clone(),
            targets: parts.targets.iter().map(|l| l.0.clone()).collect(),
            options,
            overwrite: settings.bool(pt::CHANGE_TRANSLATED_SETTING),
            case: LetterCase::from_key(&settings.text(pt::LETTER_CASE_SETTING)),
            text_breaks: settings.bool(pt::TEXT_BREAKS_SETTING),
            free_texts: false,
            excluded_page_types: BTreeSet::new(),
            excluded_properties: BTreeSet::new(),
            only: Some(parts.properties.into_iter().collect()),
        }
    }
}

/// `translated` broken where `source` was (TRN-020, text-based breaks off): each break of
/// the source moves to the break opportunity (blank, hyphen, separator suggestion) nearest
/// its relative position; none when the translation is no longer than the longest source
/// line.
pub fn rebreak(source: &str, translated: &str) -> String {
    let lines: Vec<&str> = source.split('\n').collect();
    let longest = lines.iter().map(|l| l.chars().count()).max().unwrap_or(0);
    let chars: Vec<char> = translated.chars().collect();
    if lines.len() < 2 || chars.len() <= longest {
        return translated.to_string();
    }
    let total: usize = lines
        .iter()
        .map(|l| l.chars().count())
        .sum::<usize>()
        .max(1);
    let opportunities: Vec<usize> = chars
        .iter()
        .enumerate()
        .filter(|(_, c)| matches!(**c, ' ' | '-' | dict::BREAK))
        .map(|(n, _)| n)
        .collect();
    let mut cuts = BTreeSet::new();
    let mut at = 0;
    for l in &lines[..lines.len() - 1] {
        at += l.chars().count();
        let want = at * chars.len() / total;
        if let Some(n) = opportunities
            .iter()
            .filter(|n| !cuts.contains(*n))
            .min_by_key(|n| n.abs_diff(want))
        {
            cuts.insert(*n);
        }
    }
    let mut out = String::new();
    for (n, c) in chars.iter().enumerate() {
        match (cuts.contains(&n), c) {
            (true, ' ') => out.push('\n'),
            (true, _) => {
                if *c != dict::BREAK {
                    out.push(*c);
                }
                out.push('\n');
            }
            _ => out.push(*c),
        }
    }
    out
}

/// The indexes of a run, one per target language.
pub struct Translator {
    config: Config,
    indexes: Vec<(String, Index)>,
    /// The units missing from the dictionary, in export form.
    pub missing: BTreeSet<String>,
}

impl Translator {
    pub fn new(d: &Dictionary, config: Config) -> Translator {
        let indexes = config
            .targets
            .iter()
            .map(|t| {
                (
                    t.clone(),
                    Index::new(d, &config.source, t, config.options.clone()),
                )
            })
            .collect();
        Translator {
            config,
            indexes,
            missing: BTreeSet::new(),
        }
    }

    pub fn config(&self) -> &Config {
        &self.config
    }

    /// `ml` translated (TRN-016): `None` when nothing changes. A neutral text's only text
    /// is its source text; it stays neutral unless a target is found.
    pub fn text(&mut self, ml: &MlText) -> Option<MlText> {
        self.text_excluding(ml, &[])
    }

    /// [`Translator::text`] leaving the `excluded` fragments as they are (TRN-004).
    pub fn text_excluding(&mut self, ml: &MlText, excluded: &[String]) -> Option<MlText> {
        let mut missing = std::mem::take(&mut self.missing);
        let out = self.text_into(ml, excluded, &mut missing);
        self.missing = missing;
        out
    }

    /// [`Translator::text`], the missing units going to `missing`.
    fn text_into(
        &self,
        ml: &MlText,
        excluded: &[String],
        missing: &mut BTreeSet<String>,
    ) -> Option<MlText> {
        let source = Lang::new(self.config.source.as_str());
        let neutral = ml.0.len() == 1;
        let text = match ml.get_exact(&source) {
            Some(t) => t.to_string(),
            None if neutral => ml.0.values().next()?.clone(),
            None => return None,
        };
        if text.trim().is_empty() {
            return None;
        }
        let entry = self.config.options.segmentation == Segmentation::Entry;
        let mut out = ml.clone();
        if neutral && ml.get_exact(&source).is_none() {
            out = MlText::single(source.clone(), text.clone());
        }
        // Masked until the end: neither breaks nor letter case reach an excluded fragment.
        let text = dict::mask(&text, excluded);
        let mut found = false;
        for (target, index) in &self.indexes {
            let lang = Lang::new(target.as_str());
            if !self.config.overwrite && ml.get_exact(&lang).is_some_and(|t| !t.is_empty()) {
                continue;
            }
            let flat = text.contains('\n')
                && !(self.config.text_breaks
                    && self.config.options.segmentation == Segmentation::Word);
            let t = if flat {
                index.translate_masked(&text.replace('\n', " "), excluded)
            } else {
                index.translate_masked(&text, excluded)
            };
            if !t.complete() {
                missing.extend(t.missing);
                continue;
            }
            let result = if flat {
                rebreak(&text, &t.text)
            } else {
                t.text
            };
            let cased = self.config.case.apply(&result, entry);
            out.set(lang, dict::unmask(&cased, excluded));
            found = true;
        }
        if !found && neutral {
            return None;
        }
        if self.config.case.all() {
            let cased = self.config.case.apply(&text, entry);
            out.set(source, dict::unmask(&cased, excluded));
        }
        (out != *ml).then_some(out)
    }

    /// Whether property `key` of `o` is translated (TRN-023): a writable multilingual
    /// property not excluded; a free text's content when free texts are.
    fn translates(&self, reg: &PropertyRegistry, o: &Object, key: &str) -> bool {
        if let Some(only) = &self.config.only {
            return only.contains(key);
        }
        if o.class == class::TEXT && key == crate::text::CONTENT_KEY {
            return self.config.free_texts;
        }
        reg.get(&o.class, key)
            .is_some_and(|d| d.value_type == ValueType::MlText && !d.read_only && !d.internal)
            && !self
                .config
                .excluded_properties
                .contains(&format!("{}.{key}", o.class))
    }

    /// The changes translating the objects `scope` of `doc` (TRN-016): pages of excluded
    /// types and the objects on them are skipped (TRN-024).
    pub fn run(
        &mut self,
        doc: &Document,
        reg: &PropertyRegistry,
        scope: impl IntoIterator<Item = ObjectId>,
    ) -> Vec<Change> {
        let mut out = Vec::new();
        for o in scope.into_iter().filter_map(|id| doc.get(id)) {
            let excluded = crate::compare::page_of(doc, o)
                .and_then(|p| doc.get(p))
                .is_some_and(|p| {
                    self.config
                        .excluded_page_types
                        .contains(p.text("page_type"))
                });
            if excluded {
                continue;
            }
            // GED-042: "do not translate automatically".
            if matches!(
                o.get(crate::text::NO_TRANSLATE_KEY),
                Some(Value::Bool(true))
            ) {
                continue;
            }
            for (key, slot, v) in o.props.iter() {
                let Some(ml) = v.as_ml() else {
                    continue;
                };
                if !self.translates(reg, o, key) {
                    continue;
                }
                if let Some(t) = self.text_excluding(ml, &dict::fragments(o, key, slot)) {
                    out.push(Change::SetProp {
                        id: o.id,
                        key: key.to_string(),
                        slot,
                        value: Some(Value::MlText(t)),
                    });
                }
            }
        }
        out
    }
}

/// What happens to typed texts (TRN-011, TRN-017, TRN-026): the session rule that applies
/// the AutoCorrect list to the source text an edit writes, then translates it as a run
/// would, in the same undoable step.
pub struct OnInput {
    translator: Translator,
    translate: bool,
    /// The AutoCorrect list, when it applies.
    autocorrect: Option<Dictionary>,
    registry: PropertyRegistry,
}

impl OnInput {
    /// The rule for a session whose properties `registry` describes (user-defined ones
    /// included, EDT-054).
    pub fn new(
        d: &Dictionary,
        config: Config,
        registry: PropertyRegistry,
        translate: bool,
        autocorrect: bool,
    ) -> OnInput {
        OnInput {
            translator: Translator::new(d, config),
            translate,
            autocorrect: autocorrect.then(|| Dictionary {
                autocorrect: d.autocorrect.clone(),
                ..Default::default()
            }),
            registry,
        }
    }

    /// `ml` as typing leaves it: corrected, then translated; `None` when unchanged.
    fn input(
        &self,
        ml: &MlText,
        excluded: &[String],
        missing: &mut BTreeSet<String>,
    ) -> Option<MlText> {
        let mut out = ml.clone();
        if let Some(d) = &self.autocorrect {
            let source = Lang::new(self.translator.config.source.as_str());
            if let Some(t) = ml.get_exact(&source) {
                let corrected = dict::autocorrect(d, &dict::mask(t, excluded));
                out.set(source, dict::unmask(&corrected, excluded));
            }
        }
        if self.translate
            && let Some(t) = self.translator.text_into(&out, excluded, missing)
        {
            out = t;
        }
        (out != *ml).then_some(out)
    }
}

impl crate::command::Rules for OnInput {
    fn derive(&self, doc: &Document, applied: &[Change]) -> Vec<Change> {
        // The multilingual values the edit wrote: properties set, and those of objects
        // inserted (a new page with its typed description).
        let written: Vec<(ObjectId, &str, u16, &MlText)> = applied
            .iter()
            .flat_map(|c| -> Vec<(ObjectId, &str, u16, &MlText)> {
                match c {
                    Change::SetProp {
                        id,
                        key,
                        slot,
                        value: Some(Value::MlText(ml)),
                    } => vec![(*id, key.as_str(), *slot, ml)],
                    Change::Insert(o) => o
                        .props
                        .iter()
                        .filter_map(|(k, s, v)| v.as_ml().map(|m| (o.id, k, s, m)))
                        .collect(),
                    _ => Vec::new(),
                }
            })
            .collect();
        let mut missing = BTreeSet::new();
        let mut out = Vec::new();
        for (id, key, slot, ml) in written {
            let Some(o) = doc.get(id) else {
                continue;
            };
            if matches!(
                o.get(crate::text::NO_TRANSLATE_KEY),
                Some(Value::Bool(true))
            ) || !self.translator.translates(&self.registry, o, key)
            {
                continue;
            }
            if let Some(t) = self.input(ml, &dict::fragments(o, key, slot), &mut missing) {
                out.push(Change::SetProp {
                    id,
                    key: key.to_string(),
                    slot,
                    value: Some(Value::MlText(t)),
                });
            }
        }
        out
    }

    fn check(&self, _: &Document, _: &[Change]) -> Result<(), String> {
        Ok(())
    }
}

/// `ml` without its translations (TRN-016: Remove translation; PART-035): its source text
/// alone (else the first text it holds, as the source text), language-neutral.
pub fn neutral(ml: &MlText, source: &str) -> MlText {
    let source = Lang::new(source);
    match ml.get(&source, &source) {
        Some(t) => MlText::single(source, t),
        None => MlText::default(),
    }
}

/// The changes deleting every text in `langs` from `doc` (TRN-029). A text left with no
/// language is not touched: the languages removed never include its only one.
pub fn remove_languages(doc: &Document, langs: &[String]) -> Vec<Change> {
    let langs: BTreeSet<Lang> = langs.iter().map(|l| Lang::new(l.as_str())).collect();
    let mut out = Vec::new();
    for o in doc.iter() {
        for (key, slot, v) in o.props.iter() {
            let Some(ml) = v.as_ml() else {
                continue;
            };
            if !ml.0.keys().any(|l| langs.contains(l)) {
                continue;
            }
            let mut kept = ml.clone();
            kept.0.retain(|l, _| !langs.contains(l));
            if kept.0.is_empty() {
                continue;
            }
            out.push(Change::SetProp {
                id: o.id,
                key: key.to_string(),
                slot,
                value: Some(Value::MlText(kept)),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary::Keyword;

    fn d(words: &[(&str, &str, &str)]) -> Dictionary {
        Dictionary {
            languages: vec!["en".into(), "fr".into(), "de".into()],
            keywords: words
                .iter()
                .enumerate()
                .map(|(n, (en, fr, de))| Keyword {
                    id: n as i64 + 1,
                    comment: String::new(),
                    texts: [("en", en), ("fr", fr), ("de", de)]
                        .into_iter()
                        .filter(|(_, t)| !t.is_empty())
                        .map(|(l, t)| (l.to_string(), t.to_string()))
                        .collect(),
                })
                .collect(),
            ..Default::default()
        }
    }

    fn config() -> Config {
        Config {
            source: "en".into(),
            targets: vec!["fr".into(), "de".into()],
            options: dict::Options::default(),
            overwrite: false,
            case: LetterCase::AsDictionary,
            text_breaks: true,
            free_texts: true,
            excluded_page_types: BTreeSet::new(),
            excluded_properties: BTreeSet::new(),
            only: None,
        }
    }

    fn ml(pairs: &[(&str, &str)]) -> MlText {
        let mut m = MlText::new();
        for (l, t) in pairs {
            m.set(Lang::new(*l), *t);
        }
        m
    }

    #[test]
    fn a_run_leaves_excluded_fragments_alone() {
        // TRN-004 through a run, with TRN-019's letter case.
        let dict = d(&[("Motor %0", "Moteur %0", "")]);
        let mut c = config();
        c.targets = vec!["fr".into()];
        c.case = LetterCase::AllUpper;
        let mut t = Translator::new(&dict, c);
        let out = t
            .text_excluding(&ml(&[("en", "Motor xKa")]), &["xKa".into()])
            .unwrap();
        assert_eq!(out, ml(&[("en", "MOTOR xKa"), ("fr", "MOTEUR xKa")]));
    }

    #[test]
    fn a_run_fills_the_targets_and_keeps_translations() {
        // TRN-016 AC: a neutral text becomes language-dependent; TRN-017 AC: with change
        // translated texts off a translated text is unchanged.
        let dict = d(&[("Motor", "Moteur", "Motor"), ("Pump", "Pompe", "Pumpe")]);
        let mut t = Translator::new(&dict, config());
        let out = t.text(&ml(&[("en", "Motor")])).unwrap();
        assert_eq!(
            out,
            ml(&[("en", "Motor"), ("fr", "Moteur"), ("de", "Motor")])
        );
        let done = ml(&[("en", "Pump"), ("fr", "Pompe hydraulique")]);
        let out = t.text(&done).unwrap();
        assert_eq!(out.get_exact(&Lang::new("fr")), Some("Pompe hydraulique"));
        assert_eq!(out.get_exact(&Lang::new("de")), Some("Pumpe"));
        let mut c = config();
        c.overwrite = true;
        let out = Translator::new(&dict, c).text(&done).unwrap();
        assert_eq!(out.get_exact(&Lang::new("fr")), Some("Pompe"));
        // A neutral text without a translation stays as it is.
        assert_eq!(t.text(&ml(&[("en", "Fan")])), None);
        assert!(t.missing.contains("Fan"));
        // A neutral text typed in another language is the source text.
        let out = t.text(&ml(&[("de", "Motor")])).unwrap();
        assert_eq!(out.get_exact(&Lang::new("en")), Some("Motor"));
    }

    #[test]
    fn display_languages_and_the_missing_marker() {
        // TRN-018 AC: display zh only: pages show Chinese; a text lacking it shows the info
        // text; a neutral text shows its only text.
        let both = ml(&[("en", "Motor"), ("zh", "电机")]);
        let en_only = ml(&[("en", "Pump"), ("fr", "Pompe")]);
        let d = Display {
            languages: vec![Lang::new("zh")],
            variable: Lang::new("zh"),
            missing: Some("???".into()),
            source: Lang::new("en"),
        };
        assert_eq!(d.text(&both, false), "电机");
        assert_eq!(d.text(&en_only, false), "???");
        assert_eq!(d.text(&ml(&[("en", "Fan")]), false), "Fan");
        let two = Display {
            languages: vec![Lang::new("en"), Lang::new("zh")],
            missing: None,
            ..d.clone()
        };
        assert_eq!(two.text(&both, false), "Motor\n电机");
        assert_eq!(two.text(&both, true), "电机", "one language (variable)");
        assert_eq!(two.text(&en_only, false), "Pump");
        let none = Display {
            languages: vec![Lang::new("de")],
            missing: None,
            ..d
        };
        assert_eq!(
            none.text(&en_only, false),
            "Pump",
            "the source without a marker"
        );
    }

    #[test]
    fn translate_on_input() {
        // TRN-026 AC: entering an existing keyword gives the translated text on confirming.
        use crate::command::Session;
        let dict = d(&[("Motor", "Moteur", "Motor")]);
        let mut s =
            Session::new(Document::new(), PropertyRegistry::standard()).with_rules(Box::new(
                OnInput::new(&dict, config(), PropertyRegistry::standard(), true, false),
            ));
        let p = Object::new(class::PAGE);
        let id = p.id;
        s.commit("page", vec![Change::Insert(p)]).unwrap();
        s.commit(
            "typed",
            vec![Change::set(
                id,
                "page_description",
                Value::MlText(ml(&[("en", "Motor")])),
            )],
        )
        .unwrap();
        let v = s.doc.get(id).unwrap().get("page_description").cloned();
        assert_eq!(
            v,
            Some(Value::MlText(ml(&[
                ("en", "Motor"),
                ("fr", "Moteur"),
                ("de", "Motor")
            ])))
        );
        // One undo step takes the typed text and its translation back.
        s.undo().unwrap();
        assert!(s.doc.get(id).unwrap().get("page_description").is_none());
        // TRN-011 AC: with AutoCorrect, "breaker" becomes "switch" in the source language,
        // and its translation follows.
        let mut dict = d(&[("switch", "interrupteur", "")]);
        dict.autocorrect.insert("breaker".into(), "switch".into());
        s.set_rules(Some(Box::new(OnInput::new(
            &dict,
            config(),
            PropertyRegistry::standard(),
            true,
            true,
        ))));
        s.commit(
            "typed",
            vec![Change::set(
                id,
                "page_description",
                Value::MlText(ml(&[("en", "breaker")])),
            )],
        )
        .unwrap();
        let v = s.doc.get(id).unwrap().get("page_description").cloned();
        assert_eq!(
            v,
            Some(Value::MlText(ml(&[
                ("en", "switch"),
                ("fr", "interrupteur")
            ])))
        );
    }

    #[test]
    fn placed_property_languages() {
        // DEV-054: every display language (one under the other, or side by side), the
        // variable one, the source text, or one language.
        let both = ml(&[("en", "Motor"), ("de", "Motor DE"), ("fr", "Moteur")]);
        let d = Display {
            languages: vec![Lang::new("de"), Lang::new("fr")],
            variable: Lang::new("fr"),
            missing: None,
            source: Lang::new("en"),
        };
        assert_eq!(shown_in(&d, &both, "", false), "Motor DE\nMoteur");
        assert_eq!(shown_in(&d, &both, "", true), "Motor DE / Moteur");
        assert_eq!(shown_in(&d, &both, VARIABLE, false), "Moteur");
        assert_eq!(shown_in(&d, &both, NEUTRAL, false), "Motor");
        assert_eq!(shown_in(&d, &both, "de", false), "Motor DE");
        assert_eq!(shown_in(&d, &both, "it", false), "");
    }

    #[test]
    fn letter_case() {
        // TRN-019 AC: "translation upper case" leaves the source unchanged.
        let dict = d(&[("motor on. pump off", "moteur marche. pompe arrêt", "")]);
        let mut c = config();
        c.targets = vec!["fr".into()];
        c.options.segmentation = Segmentation::Entry;
        c.case = LetterCase::Upper;
        let out = Translator::new(&dict, c.clone())
            .text(&ml(&[("en", "motor on. pump off")]))
            .unwrap();
        assert_eq!(out.get_exact(&Lang::new("en")), Some("motor on. pump off"));
        assert_eq!(
            out.get_exact(&Lang::new("fr")),
            Some("MOTEUR MARCHE. POMPE ARRÊT")
        );
        c.case = LetterCase::AllFirstUpper;
        let out = Translator::new(&dict, c.clone())
            .text(&ml(&[("en", "motor on. pump off")]))
            .unwrap();
        assert_eq!(
            out.get_exact(&Lang::new("en")),
            Some("Motor on. pump off"),
            "entry"
        );
        assert_eq!(
            first_upper("motor on. pump off", false),
            "Motor on. Pump off"
        );
    }

    #[test]
    fn line_breaks() {
        // TRN-020 AC: with text-based breaks the break stays between the translated words;
        // off, it moves to a break opportunity near its position.
        let dict = d(&[
            ("Schematic", "Schéma", ""),
            ("Placeholder", "Espace réservé", ""),
            ("Schematic Placeholder", "Espace réservé du schéma", ""),
        ]);
        let mut c = config();
        c.targets = vec!["fr".into()];
        let src = ml(&[("en", "Schematic\nPlaceholder")]);
        let out = Translator::new(&dict, c.clone()).text(&src).unwrap();
        assert_eq!(
            out.get_exact(&Lang::new("fr")),
            Some("Schéma\nEspace réservé")
        );
        c.text_breaks = false;
        let out = Translator::new(&dict, c).text(&src).unwrap();
        assert_eq!(
            out.get_exact(&Lang::new("fr")),
            Some("Espace\nréservé du schéma")
        );
        assert_eq!(rebreak("ab\ncd", "xyz"), "xyz", "short enough");
    }

    #[test]
    fn runs_skip_excluded_page_types_and_properties_and_languages_are_removed() {
        // TRN-023 AC: an unchecked property is not changed; TRN-024 AC: report pages are left
        // alone; TRN-029 AC: removing fr leaves no French text.
        use crate::page::PageType;
        let reg = PropertyRegistry::standard();
        let mut doc = Document::new();
        let mut page = |t: PageType| {
            let mut p = Object::new(class::PAGE);
            p.props
                .insert_raw("page_type", 0, Value::Text(t.key().into()));
            p.props
                .insert_raw("page_description", 0, Value::MlText(ml(&[("en", "Motor")])));
            let id = p.id;
            doc.insert(p);
            id
        };
        let schematic = page(PageType::SchematicMultiLine);
        let report = page(PageType::Report);
        let dict = d(&[("Motor", "Moteur", "")]);
        let mut c = config();
        c.targets = vec!["fr".into()];
        c.excluded_page_types.insert(PageType::Report.key().into());
        let changes = Translator::new(&dict, c.clone()).run(&doc, &reg, [schematic, report]);
        assert_eq!(changes.len(), 1);
        assert!(matches!(&changes[0], Change::SetProp { id, .. } if *id == schematic));
        // GED-042: a text marked "do not translate automatically" is skipped.
        let mut text = Object::new(class::TEXT);
        text.parent = Some(schematic);
        text.props.insert_raw(
            crate::text::CONTENT_KEY,
            0,
            Value::MlText(ml(&[("en", "Motor")])),
        );
        text.props
            .insert_raw(crate::text::NO_TRANSLATE_KEY, 0, Value::Bool(true));
        let tid = text.id;
        doc.insert(text);
        assert!(
            Translator::new(&dict, c.clone())
                .run(&doc, &reg, [tid])
                .is_empty()
        );
        doc.get_mut(tid).unwrap().props.insert_raw(
            crate::text::NO_TRANSLATE_KEY,
            0,
            Value::Bool(false),
        );
        assert_eq!(
            Translator::new(&dict, c.clone())
                .run(&doc, &reg, [tid])
                .len(),
            1
        );
        c.excluded_properties.insert("page.page_description".into());
        assert!(
            Translator::new(&dict, c)
                .run(&doc, &reg, [schematic])
                .is_empty()
        );
        // Remove translation.
        let p = doc.get_mut(schematic).unwrap();
        p.props.insert_raw(
            "page_description",
            0,
            Value::MlText(ml(&[("en", "Motor"), ("fr", "Moteur")])),
        );
        let changes = remove_languages(&doc, &["fr".into()]);
        assert_eq!(changes.len(), 1);
        assert_eq!(
            neutral(&ml(&[("en", "Motor"), ("fr", "Moteur")]), "en"),
            ml(&[("en", "Motor")])
        );
        assert_eq!(
            neutral(&ml(&[("fr", "Moteur")]), "en"),
            ml(&[("en", "Moteur")])
        );
    }
}
