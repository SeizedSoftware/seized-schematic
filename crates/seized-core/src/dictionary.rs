//! The dictionary (ADR-0091; spec TRN-001…011): keywords with their per-language texts, the
//! do-not-translate and AutoCorrect lists, and the lookup that translates a text.
//!
//! A [`Dictionary`] is loaded whole from its file (`seized-store`); an [`Index`] built from
//! it for one source and one target language answers the lookups. Every rule of the lookup
//! (segmentation, numbers and placeholders, end-of-sentence marks, case) lives here.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// The file extension of dictionaries.
pub const EXTENSION: &str = "sdict";

/// User settings (TRN-001): the current dictionary file and the recently opened ones, one
/// path a line, most recent first.
pub const CURRENT_SETTING: &str = "user.translation.dictionary";
pub const RECENT_SETTING: &str = "user.translation.recent_dictionaries";
/// How many dictionaries the recent list keeps.
pub const MAX_RECENT: usize = 15;
/// User settings (TRN-001, ADR-0262): whether the dictionary is a file or in a database on an
/// SQL Server, that database and its login, and the databases used last, one a line. The
/// password is never stored.
pub const SOURCE_SETTING: &str = "user.translation.dictionary_source";
pub const SOURCE_FILE: &str = "file";
pub const SOURCE_SERVER: &str = "server";
pub const SOURCES: [&str; 2] = [SOURCE_FILE, SOURCE_SERVER];
pub const SQL_SERVER_SETTING: &str = "user.translation.sql_server";
pub const SQL_CATALOG_SETTING: &str = "user.translation.sql_catalog";
pub const SQL_LOGIN_SETTING: &str = "user.translation.sql_login";
pub const SQL_USER_SETTING: &str = "user.translation.sql_user";
pub const RECENT_SERVERS_SETTING: &str = "user.translation.recent_servers";
/// Project settings (TRN-005, TRN-006): the segmentation, whether a trailing end-of-sentence
/// mark is dropped for the lookup, and the additional word separators.
pub const SEGMENTATION_SETTING: &str = "project.translation.segmentation";
pub const REMOVE_END_MARK_SETTING: &str = "project.translation.remove_end_of_sentence";
pub const SEPARATORS_SETTING: &str = "project.translation.separators";
/// User settings (TRN-007): pure numbers looked up as text, and decimal number detection.
pub const NUMBERS_AS_TEXT_SETTING: &str = "user.translation.numbers_as_text";
pub const DECIMAL_NUMBERS_SETTING: &str = "user.translation.decimal_numbers";

/// The separator suggestion of stored texts (TRN-009) and what it becomes in output: a
/// zero-width space, where wrapped text may break.
pub const SEPARATOR: char = '|';
pub const BREAK: char = '\u{200B}';

/// The marks that end a sentence (TRN-005).
const END_MARKS: [char; 3] = ['.', '!', '?'];
/// Punctuation that delimits words in word segmentation (TRN-006).
const PUNCTUATION: &str = ",;:.!?()[]{}\"'";
/// A unit with more digits than this keeps them all (TRN-007).
const MAX_DIGITS: usize = 10;
/// Placeholders a keyword may hold: `%0` to `%99` (TRN-004).
const MAX_PLACEHOLDERS: usize = 100;

/// A keyword (TRN-003): its text per language code and a comment telling apart keywords of
/// the same text.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Keyword {
    /// The row id in the dictionary file; 0 for a keyword not yet saved.
    pub id: i64,
    pub comment: String,
    pub texts: BTreeMap<String, String>,
}

impl Keyword {
    /// The keyword's text in language `lang`; empty when it has none.
    pub fn text(&self, lang: &str) -> &str {
        self.texts.get(lang).map_or("", String::as_str)
    }
}

/// A dictionary as loaded from its file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Dictionary {
    /// The managed languages (TRN-002), as language codes.
    pub languages: Vec<String>,
    pub keywords: Vec<Keyword>,
    /// Words never translated (TRN-010).
    pub do_not_translate: BTreeSet<String>,
    /// Word to replace → replacement (TRN-011).
    pub autocorrect: BTreeMap<String, String>,
}

/// Refuses a keyword text the editor may not store (TRN-005): line breaks and tabs.
pub fn check_text(text: &str) -> Result<(), String> {
    if text.contains(['\n', '\r', '\t']) {
        return Err("A keyword may not contain line breaks or tabs".into());
    }
    Ok(())
}

/// The unit a lookup and a missing-word list work in (TRN-006).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Segmentation {
    #[default]
    Word,
    Sentence,
    Entry,
}

impl Segmentation {
    pub const KEYS: [&'static str; 3] = ["word", "sentence", "entry"];

    pub fn key(self) -> &'static str {
        match self {
            Segmentation::Word => "word",
            Segmentation::Sentence => "sentence",
            Segmentation::Entry => "entry",
        }
    }

    pub fn from_key(k: &str) -> Segmentation {
        match k {
            "sentence" => Segmentation::Sentence,
            "entry" => Segmentation::Entry,
            _ => Segmentation::Word,
        }
    }
}

/// The lookup options (TRN-005…007, TRN-017).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Options {
    pub segmentation: Segmentation,
    /// A unit's trailing end-of-sentence mark is dropped for the lookup (TRN-005).
    pub remove_end_mark: bool,
    /// Keywords match only in the same case (TRN-003); off folds both sides (TRN-017).
    pub match_case: bool,
    /// Pure numbers are looked up instead of passing through (TRN-007).
    pub numbers_as_text: bool,
    /// Signs, comma, point and slash belong to numbers (TRN-007).
    pub decimal_numbers: bool,
    /// Additional characters that split words in word segmentation (TRN-006).
    pub separators: Vec<char>,
}

impl Options {
    /// The options the settings give; `match_case` is the project's (TRN-017).
    pub fn of(settings: &crate::settings::Settings) -> Options {
        Options {
            segmentation: Segmentation::from_key(&settings.text(SEGMENTATION_SETTING)),
            remove_end_mark: settings.bool(REMOVE_END_MARK_SETTING),
            match_case: true,
            numbers_as_text: settings.bool(NUMBERS_AS_TEXT_SETTING),
            decimal_numbers: settings.bool(DECIMAL_NUMBERS_SETTING),
            separators: settings
                .text(SEPARATORS_SETTING)
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect(),
        }
    }
}

impl Default for Options {
    fn default() -> Self {
        Options {
            segmentation: Segmentation::Word,
            remove_end_mark: true,
            match_case: true,
            numbers_as_text: false,
            decimal_numbers: false,
            separators: Vec::new(),
        }
    }
}

/// The object property holding the text fragments its texts exclude from translation
/// (TRN-004, ADR-0262): per property key and slot the fragments, as JSON. They are beside the
/// texts, not marks in them, so nothing that shows, prints or exports a text has to know.
pub const EXCLUDED_FRAGMENTS_KEY: &str = "excluded_fragments";

fn fragment_key(key: &str, slot: u16) -> String {
    if slot == 0 {
        key.to_string()
    } else {
        format!("{key}#{slot}")
    }
}

type FragmentMap = BTreeMap<String, Vec<String>>;

fn fragment_map(o: &crate::object::Object) -> FragmentMap {
    match o.text(EXCLUDED_FRAGMENTS_KEY) {
        "" => FragmentMap::new(),
        text => serde_json::from_str(text).unwrap_or_default(),
    }
}

/// The fragments of `o`'s text `key`, `slot` excluded from translation (TRN-004).
pub fn fragments(o: &crate::object::Object, key: &str, slot: u16) -> Vec<String> {
    fragment_map(o)
        .remove(&fragment_key(key, slot))
        .unwrap_or_default()
}

/// The value of [`EXCLUDED_FRAGMENTS_KEY`] that makes `fragments` the excluded ones of `o`'s
/// text `key`, `slot`; `None` when `o` has none left.
pub fn fragments_value(
    o: &crate::object::Object,
    key: &str,
    slot: u16,
    fragments: &[String],
) -> Option<crate::value::Value> {
    let mut map = fragment_map(o);
    if fragments.is_empty() {
        map.remove(&fragment_key(key, slot));
    } else {
        map.insert(fragment_key(key, slot), fragments.to_vec());
    }
    (!map.is_empty()).then(|| {
        crate::value::Value::Text(serde_json::to_string(&map).expect("fragments serialise"))
    })
}

/// A character of private use standing for excluded fragment `n` during a lookup.
fn mark(n: usize) -> Option<char> {
    char::from_u32(0xF0000 + u32::try_from(n).ok()?)
}

fn marked(c: char) -> Option<usize> {
    let n = (c as u32).checked_sub(0xF0000)? as usize;
    (n < MAX_PLACEHOLDERS).then_some(n)
}

/// `text` with each of `fragments` replaced by one character: a lookup then takes it as one
/// value, whatever blanks, digits or punctuation it holds. The longest go first, so a
/// fragment inside another does not split it.
pub(crate) fn mask(text: &str, fragments: &[String]) -> String {
    let mut order: Vec<usize> = (0..fragments.len().min(MAX_PLACEHOLDERS))
        .filter(|n| !fragments[*n].is_empty())
        .collect();
    order.sort_by_key(|n| std::cmp::Reverse(fragments[*n].len()));
    let mut out = text.to_string();
    for n in order {
        if let Some(m) = mark(n) {
            out = out.replace(&fragments[n], &m.to_string());
        }
    }
    out
}

/// `text` as a keyword that covers it whatever its excluded `fragments` are (TRN-004): they
/// and the numbers as placeholders. Without fragments the text as it is.
pub fn with_placeholders(text: &str, fragments: &[String]) -> String {
    let masked = mask(text, fragments);
    if masked == text {
        return text.to_string();
    }
    pattern(&masked, false).map_or_else(|| text.to_string(), |(p, _)| p)
}

/// [`mask`] undone.
pub(crate) fn unmask(text: &str, fragments: &[String]) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match marked(c).and_then(|n| fragments.get(n)) {
            Some(f) => out.push_str(f),
            None => out.push(c),
        }
    }
    out
}

/// The byte ranges of the numbers in `text`, in order (TRN-007). Without `decimal` each digit
/// run is a number; with it, a run of digits, signs, comma, point and slash holding a digit,
/// without a trailing sign or separator (in "1-pole" only 1) or a leading separator. A masked
/// fragment is a value of its own (TRN-004).
pub fn numbers(text: &str, decimal: bool) -> Vec<(usize, usize)> {
    let part = |c: char| c.is_ascii_digit() || (decimal && "+-,./".contains(c));
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut k = 0;
    while k < chars.len() {
        if marked(chars[k].1).is_some() {
            let end = chars.get(k + 1).map_or(text.len(), |(i, _)| *i);
            out.push((chars[k].0, end));
            k += 1;
            continue;
        }
        if !part(chars[k].1) {
            k += 1;
            continue;
        }
        let start = k;
        while k < chars.len() && part(chars[k].1) {
            k += 1;
        }
        let (mut a, mut b) = (start, k);
        while b > a && !chars[b - 1].1.is_ascii_digit() {
            b -= 1;
        }
        while a < b && ",./".contains(chars[a].1) {
            a += 1;
        }
        if a < b && chars[a..b].iter().any(|(_, c)| c.is_ascii_digit()) {
            let end = chars.get(b).map_or(text.len(), |(i, _)| *i);
            out.push((chars[a].0, end));
        }
    }
    out
}

/// `text` with its numbers replaced by `%0`, `%1`, … and the numbers (TRN-004, TRN-007);
/// `None` when it has no number, more than ten digits or more numbers than placeholders.
pub fn pattern(text: &str, decimal: bool) -> Option<(String, Vec<String>)> {
    let found = numbers(text, decimal);
    let digits = text.chars().filter(char::is_ascii_digit).count();
    if found.is_empty() || digits > MAX_DIGITS || found.len() > MAX_PLACEHOLDERS {
        return None;
    }
    let mut out = String::new();
    let mut values = Vec::new();
    let mut at = 0;
    for (n, (a, b)) in found.into_iter().enumerate() {
        out.push_str(&text[at..a]);
        out.push_str(&format!("%{n}"));
        values.push(text[a..b].to_string());
        at = b;
    }
    out.push_str(&text[at..]);
    Some((out, values))
}

/// `target` with its placeholders `%n` replaced by `values[n]` (TRN-004); a placeholder
/// without a value stays.
pub fn substitute(target: &str, values: &[String]) -> String {
    let mut out = String::new();
    let mut chars = target.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut digits = String::new();
        while digits.len() < 2 && chars.peek().is_some_and(char::is_ascii_digit) {
            digits.push(chars.next().unwrap_or('0'));
        }
        let index = |d: &str| d.parse::<usize>().ok().filter(|n| *n < values.len());
        match (index(&digits), digits.len()) {
            (Some(n), _) => out.push_str(&values[n]),
            // "%12" with one value: %1 is the placeholder, 2 a digit after it.
            (None, 2) if index(&digits[..1]).is_some() => {
                out.push_str(&values[index(&digits[..1]).unwrap_or(0)]);
                out.push_str(&digits[1..]);
            }
            _ => {
                out.push('%');
                out.push_str(&digits);
            }
        }
    }
    out
}

/// A text a keyword translates to, with the keyword's comment (TRN-003, TRN-027).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub text: String,
    pub comment: String,
}

/// The result of translating a text: the text (untranslated units kept as they were) and the
/// units missing from the dictionary, as a missing-word list writes them (TRN-006, TRN-007).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Translation {
    pub text: String,
    pub missing: Vec<String>,
}

impl Translation {
    pub fn complete(&self) -> bool {
        self.missing.is_empty()
    }
}

/// A piece of a sentence in word segmentation: a word or the delimiters between words.
#[derive(Debug, PartialEq)]
enum Token<'a> {
    Word(&'a str),
    Gap(&'a str),
}

/// `text`'s sentences, each with the blanks after it (TRN-005): a sentence ends at an
/// end-of-sentence mark followed by a blank or a line break.
fn sentences(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let chars: Vec<(usize, char)> = text.char_indices().collect();
    let mut start = 0;
    let mut k = 0;
    while k < chars.len() {
        let (i, c) = chars[k];
        if END_MARKS.contains(&c) && chars.get(k + 1).is_some_and(|(_, n)| n.is_whitespace()) {
            let end = i + c.len_utf8();
            let mut j = k + 1;
            while j < chars.len() && chars[j].1.is_whitespace() {
                j += 1;
            }
            let next = chars.get(j).map_or(text.len(), |(i, _)| *i);
            out.push((&text[start..end], &text[end..next]));
            start = next;
            k = j;
            continue;
        }
        k += 1;
    }
    if start < text.len() {
        out.push((&text[start..], ""));
    }
    out
}

/// `sentence` cut into words and the delimiters between them (TRN-006): blanks, line breaks,
/// punctuation and `separators`; a point, comma or separator between two digits stays in the
/// number.
fn tokens<'a>(sentence: &'a str, separators: &[char]) -> Vec<Token<'a>> {
    let chars: Vec<(usize, char)> = sentence.char_indices().collect();
    let delimits = |k: usize| {
        let c = chars[k].1;
        if c.is_whitespace() {
            return true;
        }
        if !PUNCTUATION.contains(c) && !separators.contains(&c) {
            return false;
        }
        let digit = |j: Option<usize>| {
            j.and_then(|j| chars.get(j))
                .is_some_and(|(_, c)| c.is_ascii_digit())
        };
        !(digit(k.checked_sub(1)) && digit(Some(k + 1)))
    };
    let mut out = Vec::new();
    let mut k = 0;
    while k < chars.len() {
        let gap = delimits(k);
        let start = k;
        while k < chars.len() && delimits(k) == gap {
            k += 1;
        }
        let a = chars[start].0;
        let b = chars.get(k).map_or(sentence.len(), |(i, _)| *i);
        let s = &sentence[a..b];
        out.push(if gap { Token::Gap(s) } else { Token::Word(s) });
    }
    out
}

/// Whether `text` is a number alone (TRN-007).
fn is_number(text: &str, decimal: bool) -> bool {
    matches!(numbers(text, decimal).as_slice(), [(0, b)] if *b == text.len())
}

/// The lookup of one dictionary for one source and one target language (ADR-0091).
pub struct Index {
    options: Options,
    map: HashMap<String, Vec<Candidate>>,
    do_not_translate: HashSet<String>,
}

impl Index {
    /// The index of `dict`'s keywords that have a `source` and a `target` text, in keyword
    /// order (the first of several meanings is the one translations take).
    pub fn new(dict: &Dictionary, source: &str, target: &str, options: Options) -> Index {
        let mut map: HashMap<String, Vec<Candidate>> = HashMap::new();
        for k in &dict.keywords {
            let (s, t) = (k.text(source), k.text(target));
            if s.is_empty() || t.is_empty() {
                continue;
            }
            map.entry(fold(s, options.match_case))
                .or_default()
                .push(Candidate {
                    text: t.to_string(),
                    comment: k.comment.clone(),
                });
        }
        Index {
            map,
            do_not_translate: dict.do_not_translate.iter().cloned().collect(),
            options,
        }
    }

    pub fn options(&self) -> &Options {
        &self.options
    }

    /// Every translation of `unit` (TRN-003, TRN-004): its exact keywords, else its
    /// placeholder keywords with the numbers put in.
    pub fn candidates(&self, unit: &str) -> Vec<Candidate> {
        self.lookup(unit, &[])
    }

    /// [`Index::candidates`] of a unit in which `fragments` are masked (TRN-004): the exact
    /// keyword has them in full, a placeholder one takes each as one value.
    fn lookup(&self, unit: &str, fragments: &[String]) -> Vec<Candidate> {
        let exact = unmask(unit, fragments);
        if let Some(c) = self.map.get(&fold(&exact, self.options.match_case)) {
            return c.clone();
        }
        let Some((p, values)) = pattern(unit, self.options.decimal_numbers) else {
            return Vec::new();
        };
        self.map
            .get(&fold(&p, self.options.match_case))
            .map(|cs| {
                cs.iter()
                    .map(|c| Candidate {
                        text: substitute(&c.text, &values),
                        comment: c.comment.clone(),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// The translation of one unit (a word, sentence or entry), separator suggestions turned
    /// into break opportunities; `None` when it is missing. A pure number passes through
    /// unless numbers are text, and the end mark is kept out of the lookup when the options
    /// say so.
    fn unit(&self, unit: &str, fragments: &[String]) -> Option<String> {
        // Excluded fragments and what joins them have nothing to translate.
        if unit.chars().any(|c| marked(c).is_some())
            && !unit
                .chars()
                .any(|c| marked(c).is_none() && c.is_alphanumeric())
        {
            return Some(unit.to_string());
        }
        if unit.trim().is_empty() {
            return Some(unit.to_string());
        }
        if !self.options.numbers_as_text && is_number(unit, self.options.decimal_numbers) {
            return Some(unit.to_string());
        }
        let (core, mark) = self.split_mark(unit);
        let found = self.lookup(core, fragments).into_iter().next()?;
        let mut out = found.text.replace(SEPARATOR, &BREAK.to_string());
        if !mark.is_empty() && !out.ends_with(END_MARKS) {
            out.push_str(mark);
        }
        Some(out)
    }

    /// `unit` without and with its trailing end-of-sentence mark, when that is dropped.
    fn split_mark<'a>(&self, unit: &'a str) -> (&'a str, &'a str) {
        match unit.char_indices().last() {
            Some((i, c)) if self.options.remove_end_mark && END_MARKS.contains(&c) => {
                (&unit[..i], &unit[i..])
            }
            _ => (unit, ""),
        }
    }

    /// `unit` as a missing-word list writes it (TRN-005, TRN-007): without its end mark when
    /// that is dropped, numbers as placeholders.
    pub fn export_form(&self, unit: &str) -> String {
        let (core, _) = self.split_mark(unit);
        pattern(core, self.options.decimal_numbers)
            .map(|(p, _)| p)
            .unwrap_or_else(|| core.to_string())
    }

    /// Translates `text` (TRN-004…007, TRN-010).
    pub fn translate(&self, text: &str) -> Translation {
        self.translate_masked(text, &[])
    }

    /// [`Index::translate`] leaving `fragments` of `text` as they are (TRN-004).
    pub fn translate_excluding(&self, text: &str, fragments: &[String]) -> Translation {
        let mut t = self.translate_masked(&mask(text, fragments), fragments);
        t.text = unmask(&t.text, fragments);
        t
    }

    /// Translates a text in which `fragments` are masked; they stay masked in the result, so
    /// a change of letter case cannot reach them.
    pub(crate) fn translate_masked(&self, text: &str, fragments: &[String]) -> Translation {
        let mut t = Translation::default();
        match self.options.segmentation {
            Segmentation::Entry => self.entry(text, fragments, &mut t),
            Segmentation::Sentence => {
                for (s, gap) in sentences(text) {
                    self.entry(s, fragments, &mut t);
                    t.text.push_str(gap);
                }
            }
            Segmentation::Word => {
                for (s, gap) in sentences(text) {
                    self.words(s, fragments, &mut t);
                    t.text.push_str(gap);
                }
            }
        }
        t
    }

    /// Translates `unit` as a whole, its leading and trailing blanks kept.
    fn entry(&self, unit: &str, fragments: &[String], t: &mut Translation) {
        let core = unit.trim();
        let lead = &unit[..unit.len() - unit.trim_start().len()];
        let trail = &unit[unit.trim_end().len()..];
        t.text.push_str(lead);
        match self.unit(core, fragments) {
            Some(s) => t.text.push_str(&s),
            None => {
                t.text.push_str(core);
                t.missing.push(self.export_form(core));
            }
        }
        t.text.push_str(trail);
    }

    /// Word segmentation of one sentence (TRN-006): the sentence as a keyword, else word by
    /// word; with a word missing the sentence stays as it is.
    fn words(&self, sentence: &str, fragments: &[String], t: &mut Translation) {
        if let Some(s) = self.unit(sentence.trim(), fragments) {
            let lead = &sentence[..sentence.len() - sentence.trim_start().len()];
            let trail = &sentence[sentence.trim_end().len()..];
            t.text.push_str(lead);
            t.text.push_str(&s);
            t.text.push_str(trail);
            return;
        }
        let mut out = String::new();
        let mut missing = Vec::new();
        for token in tokens(sentence, &self.options.separators) {
            match token {
                Token::Gap(g) => out.push_str(g),
                Token::Word(w) if self.do_not_translate.contains(w) => out.push_str(w),
                Token::Word(w) => match self.unit(w, fragments) {
                    Some(s) => out.push_str(&s),
                    None => {
                        missing.push(self.export_form(w));
                        out.push_str(w);
                    }
                },
            }
        }
        if missing.is_empty() {
            t.text.push_str(&out);
        } else {
            t.text.push_str(sentence);
            t.missing.extend(missing);
        }
    }
}

/// The units of `text` a missing-word list holds (TRN-006, TRN-007), in export form: the
/// entry, its sentences or its words; pure numbers only when they are text, and in word
/// segmentation no do-not-translate words or separators listed there.
pub fn segments(text: &str, dict: &Dictionary, options: &Options) -> Vec<String> {
    let index = Index {
        options: options.clone(),
        map: HashMap::new(),
        do_not_translate: HashSet::new(),
    };
    let keep = |u: &str| {
        !u.trim().is_empty() && (options.numbers_as_text || !is_number(u, options.decimal_numbers))
    };
    let units: Vec<&str> = match options.segmentation {
        Segmentation::Entry => vec![text.trim()],
        Segmentation::Sentence => sentences(text).into_iter().map(|(s, _)| s.trim()).collect(),
        Segmentation::Word => sentences(text)
            .into_iter()
            .flat_map(|(s, _)| tokens(s, &options.separators))
            .filter_map(|t| match t {
                Token::Word(w) if !dict.do_not_translate.contains(w) => Some(w),
                // A configured separator is a segment of its own unless it is listed as not
                // translated.
                Token::Gap(g)
                    if g.chars().count() == 1
                        && g.chars().all(|c| options.separators.contains(&c))
                        && !dict.do_not_translate.contains(g) =>
                {
                    Some(g)
                }
                _ => None,
            })
            .collect(),
    };
    units
        .into_iter()
        .filter(|u| keep(u))
        .map(|u| index.export_form(u))
        .collect()
}

/// `text` with the words of `dict`'s AutoCorrect list replaced (TRN-011): whole words only,
/// matched in their case.
pub fn autocorrect(dict: &Dictionary, text: &str) -> String {
    if dict.autocorrect.is_empty() {
        return text.to_string();
    }
    let mut out = String::new();
    for (s, gap) in sentences(text) {
        for t in tokens(s, &[]) {
            match t {
                Token::Gap(g) => out.push_str(g),
                Token::Word(w) => out.push_str(dict.autocorrect.get(w).map_or(w, String::as_str)),
            }
        }
        out.push_str(gap);
    }
    out
}

/// User settings (TRN-021): words completed from the dictionary while typing, and the
/// AutoCorrect list applied to typed source texts.
pub const AUTOCOMPLETE_SETTING: &str = "user.translation.autocomplete";
pub const AUTOCORRECT_SETTING: &str = "user.translation.autocorrect";

/// The completions of the word `text` ends with (TRN-021: AutoComplete): the dictionary's
/// `lang` words and keywords that begin with it, case-insensitively, in their dictionary
/// case; at most `limit`, shortest first. Nothing for an empty word.
pub fn completions(d: &Dictionary, lang: &str, text: &str, limit: usize) -> Vec<String> {
    let word = text
        .rsplit(|c: char| c.is_whitespace())
        .next()
        .unwrap_or("")
        .to_lowercase();
    if word.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<String> = d
        .keywords
        .iter()
        .map(|k| k.text(lang))
        .filter(|t| t.to_lowercase().starts_with(&word) && t.to_lowercase() != word)
        .map(str::to_string)
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    out.sort_by_key(|t| (t.chars().count(), t.clone()));
    out.truncate(limit);
    out
}

/// `text` with its last word replaced by `completion` (TRN-021: the case adapts to the
/// dictionary).
pub fn complete(text: &str, completion: &str) -> String {
    let cut = text
        .char_indices()
        .rev()
        .find(|(_, c)| c.is_whitespace())
        .map_or(0, |(i, c)| i + c.len_utf8());
    format!("{}{completion}", &text[..cut])
}

/// The keywords whose `lang` text is `text` or begins with it, case-insensitively (TRN-027:
/// the found-words list), exact matches first.
pub fn found_words<'a>(d: &'a Dictionary, lang: &str, text: &str) -> Vec<&'a Keyword> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return Vec::new();
    }
    let mut out: Vec<&Keyword> = d
        .keywords
        .iter()
        .filter(|k| k.text(lang).to_lowercase().starts_with(&t))
        .collect();
    out.sort_by_key(|k| (k.text(lang).to_lowercase() != t, k.text(lang).len(), k.id));
    out
}

/// `recent` (one path a line) with `path` put first, at most [`MAX_RECENT`] entries
/// (TRN-001: the oldest falls off).
pub fn push_recent(recent: &str, path: &str) -> String {
    let mut list: Vec<&str> = vec![path];
    list.extend(recent.lines().filter(|l| !l.is_empty() && *l != path));
    list.truncate(MAX_RECENT);
    list.join("\n")
}

/// User settings (TRN-014): whether an import adds keywords the dictionary lacks, and what it
/// does with a keyword whose translation differs.
pub const APPEND_NEW_SETTING: &str = "user.translation.import_append_new";
pub const EXISTING_SETTING: &str = "user.translation.import_existing";

/// What an import does with a keyword the dictionary has with another translation (TRN-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Existing {
    /// The keyword is replaced with all its languages, also those the file lacks.
    Overwrite,
    /// The dictionary's translations stay; only the languages it lacks are filled.
    #[default]
    Keep,
    /// The user decides per keyword.
    Prompt,
    /// The incoming keyword is added as another meaning.
    Multiple,
}

impl Existing {
    pub const KEYS: [&'static str; 4] = ["overwrite", "keep", "prompt", "multiple"];

    pub fn key(self) -> &'static str {
        Self::KEYS[self as usize]
    }

    pub fn from_key(k: &str) -> Existing {
        match k {
            "overwrite" => Existing::Overwrite,
            "prompt" => Existing::Prompt,
            "multiple" => Existing::Multiple,
            _ => Existing::Keep,
        }
    }
}

/// What importing keywords changes (TRN-012…014): keywords added, keywords saved over existing
/// ones (their ids kept), and the differing ones the user decides on.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ImportPlan {
    pub add: Vec<Keyword>,
    pub replace: Vec<Keyword>,
    /// The existing keyword and the incoming one (with the existing id), when prompting.
    pub conflicts: Vec<(Keyword, Keyword)>,
    pub unchanged: usize,
}

/// The plan of importing `incoming` into `dict` (TRN-014): keywords match on their `source`
/// text; one that matches no keyword is added when `append_new`; one whose texts all agree
/// (or fill languages the keyword lacks) changes nothing (or fills them); a differing one
/// follows `existing`.
pub fn plan_import(
    dict: &Dictionary,
    incoming: &[Keyword],
    source: &str,
    append_new: bool,
    existing: Existing,
) -> ImportPlan {
    let mut plan = ImportPlan::default();
    let mut added: Vec<Keyword> = Vec::new();
    for k in incoming {
        let s = k.text(source);
        if s.is_empty() {
            continue;
        }
        let matches: Vec<&Keyword> = dict
            .keywords
            .iter()
            .chain(added.iter())
            .filter(|e| e.text(source) == s)
            .collect();
        let agrees = |e: &Keyword| {
            k.texts
                .iter()
                .filter(|(_, t)| !t.is_empty())
                .all(|(l, t)| e.text(l).is_empty() || e.text(l) == t)
        };
        let fill = |e: &Keyword| {
            let mut m = e.clone();
            for (l, t) in k.texts.iter().filter(|(_, t)| !t.is_empty()) {
                let slot = m.texts.entry(l.clone()).or_default();
                if slot.is_empty() {
                    slot.clone_from(t);
                }
            }
            m
        };
        let Some(first) = matches.first() else {
            if append_new {
                added.push(k.clone());
            }
            continue;
        };
        if let Some(e) = matches.iter().find(|e| agrees(e)) {
            let m = fill(e);
            if m == **e {
                plan.unchanged += 1;
            } else if e.id == 0 {
                // A keyword this import adds: filled in place.
                if let Some(a) = added.iter_mut().find(|a| a.text(source) == s) {
                    *a = m;
                }
            } else {
                plan.replace.push(m);
            }
            continue;
        }
        let e = (*first).clone();
        match existing {
            Existing::Overwrite => plan.replace.push(Keyword {
                id: e.id,
                comment: if k.comment.is_empty() {
                    e.comment.clone()
                } else {
                    k.comment.clone()
                },
                texts: k.texts.clone(),
            }),
            Existing::Keep => {
                let m = fill(&e);
                if m == e {
                    plan.unchanged += 1;
                } else {
                    plan.replace.push(m);
                }
            }
            Existing::Prompt => {
                let mut k = k.clone();
                k.id = e.id;
                plan.conflicts.push((e, k));
            }
            Existing::Multiple => added.push(Keyword { id: 0, ..k.clone() }),
        }
    }
    plan.add = added;
    plan
}

/// Keywords from texts (TRN-012, TRN-013): each multilingual text gives one keyword with its
/// texts in `langs`, each the entire entry with its numbers as placeholders and, when the
/// options drop it, without its end-of-sentence mark; duplicates once.
pub fn keywords_from_texts<'a>(
    texts: impl IntoIterator<Item = &'a SourceText>,
    langs: &[String],
    options: &Options,
) -> Vec<Keyword> {
    let index = Index {
        options: options.clone(),
        map: HashMap::new(),
        do_not_translate: HashSet::new(),
    };
    let mut seen: HashSet<BTreeMap<String, String>> = HashSet::new();
    let mut out = Vec::new();
    for t in texts {
        let mut k = Keyword::default();
        for l in langs {
            let Some(text) = t.text.get_exact(&crate::value::Lang::new(l.as_str())) else {
                continue;
            };
            let text = mask(text, &t.excluded);
            let text = text.trim();
            if text.is_empty() || check_text(text).is_err() {
                continue;
            }
            k.texts.insert(l.clone(), index.export_form(text));
        }
        if !k.texts.is_empty() && seen.insert(k.texts.clone()) {
            out.push(k);
        }
    }
    out
}

/// A multilingual text and its fragments excluded from translation (TRN-004).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SourceText {
    pub text: crate::value::MlText,
    pub excluded: Vec<String>,
}

impl From<crate::value::MlText> for SourceText {
    fn from(text: crate::value::MlText) -> SourceText {
        SourceText {
            text,
            excluded: Vec::new(),
        }
    }
}

/// The multilingual texts of `objects` (TRN-012): every multilingual property value of what
/// the project itself holds.
pub fn texts_of<'a>(
    objects: impl IntoIterator<Item = &'a crate::object::Object>,
) -> Vec<SourceText> {
    objects
        .into_iter()
        // A library's description came with its copy and is no text of the project.
        .filter(|o| o.class != crate::project_symbols::LIBRARY_CLASS)
        .flat_map(|o| o.props.iter().map(move |p| (o, p)))
        .filter_map(|(o, (key, slot, v))| {
            Some(SourceText {
                text: v.as_ml()?.clone(),
                excluded: fragments(o, key, slot),
            })
        })
        .collect()
}

/// The languages `texts` are written in (TRN-012: the languages offered for import).
pub fn languages_of<'a>(texts: impl IntoIterator<Item = &'a SourceText>) -> Vec<String> {
    let set: BTreeSet<String> = texts
        .into_iter()
        .flat_map(|t| t.text.languages())
        .map(|l| l.0.clone())
        .collect();
    set.into_iter().collect()
}

/// The missing-word list of `texts` (TRN-014): the units of their `source` text that the
/// indexes (one per target language) cannot translate, sorted, each once.
pub fn missing_words<'a>(
    texts: impl IntoIterator<Item = &'a SourceText>,
    source: &str,
    indexes: &[Index],
) -> Vec<String> {
    let lang = crate::value::Lang::new(source);
    let mut out = BTreeSet::new();
    for t in texts {
        let Some(text) = t.text.get_exact(&lang) else {
            continue;
        };
        for i in indexes {
            out.extend(i.translate_excluding(text, &t.excluded).missing);
        }
    }
    out.into_iter().collect()
}

fn fold(s: &str, match_case: bool) -> String {
    if match_case {
        s.to_string()
    } else {
        s.to_lowercase()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kw(id: i64, en: &str, fr: &str, comment: &str) -> Keyword {
        Keyword {
            id,
            comment: comment.into(),
            texts: [("en".to_string(), en.to_string()), ("fr".into(), fr.into())]
                .into_iter()
                .collect(),
        }
    }

    fn dict(words: &[(&str, &str)]) -> Dictionary {
        Dictionary {
            languages: vec!["en".into(), "fr".into()],
            keywords: words
                .iter()
                .enumerate()
                .map(|(n, (e, f))| kw(n as i64 + 1, e, f, ""))
                .collect(),
            ..Default::default()
        }
    }

    fn with(seg: Segmentation) -> Options {
        Options {
            segmentation: seg,
            ..Default::default()
        }
    }

    #[test]
    fn an_excluded_fragment_is_one_placeholder_value() {
        // TRN-004: "Emergency stop %0" translates every flagged fragment untouched.
        let d = dict(&[
            ("Emergency stop %0", "Arrêt d'urgence %0"),
            ("Emergency stop +X", "Exact"),
            ("stop", "arrêt"),
        ]);
        let f = |t: &str| vec![t.to_string()];
        for seg in [
            Segmentation::Word,
            Segmentation::Sentence,
            Segmentation::Entry,
        ] {
            let i = Index::new(&d, "en", "fr", with(seg));
            for part in ["+A", "+B", "+AP", "cabinet no. 3"] {
                let t = i.translate_excluding(&format!("Emergency stop {part}"), &f(part));
                assert_eq!(t.text, format!("Arrêt d'urgence {part}"), "{seg:?}");
                assert!(t.complete());
            }
            // The exact keyword comes first.
            let t = i.translate_excluding("Emergency stop +X", &f("+X"));
            assert_eq!(t.text, "Exact");
            // Without a flag nothing covers the text.
            assert!(!i.translate("Emergency stop +A").complete());
        }
        // Word by word a fragment passes through, words around it are looked up.
        let i = Index::new(&d, "en", "fr", with(Segmentation::Word));
        let t = i.translate_excluding("stop Main cabinet", &f("Main cabinet"));
        assert_eq!(t.text, "arrêt Main cabinet");
        // A missing-word list names it as a placeholder.
        let i = Index::new(&d, "en", "fr", with(Segmentation::Entry));
        let t = i.translate_excluding("Reset +A 7", &f("+A"));
        assert_eq!(
            (t.text.as_str(), t.missing),
            ("Reset +A 7", f("Reset %0 %1"))
        );
    }

    #[test]
    fn excluded_fragments_are_stored_beside_their_text() {
        let mut o = crate::object::Object::new("page");
        let v = fragments_value(&o, "function_text", 2, &["+A".into()]).unwrap();
        o.props.insert_raw(EXCLUDED_FRAGMENTS_KEY, 0, v);
        assert_eq!(fragments(&o, "function_text", 2), ["+A"]);
        assert!(fragments(&o, "function_text", 0).is_empty());
        assert_eq!(fragments_value(&o, "function_text", 2, &[]), None);
    }

    #[test]
    fn a_placeholder_keyword_keeps_the_number() {
        // TRN-004 AC: "Terminal with 3 connectors" through "Terminal with %0 connectors".
        let d = dict(&[("Terminal with %0 connectors", "Borne avec %0 connecteurs")]);
        for seg in [
            Segmentation::Word,
            Segmentation::Sentence,
            Segmentation::Entry,
        ] {
            let t = Index::new(&d, "en", "fr", with(seg)).translate("Terminal with 3 connectors");
            assert_eq!(t.text, "Borne avec 3 connecteurs", "{seg:?}");
            assert!(t.complete());
        }
        // TRN-004: the exact keyword with its digits wins; placeholders may be reordered.
        let d = dict(&[
            ("Terminal with %0 connectors", "Borne avec %0 connecteurs"),
            ("Terminal with 2 connectors", "Borne double"),
            ("%0 of %1", "%1 : %0"),
        ]);
        let i = Index::new(&d, "en", "fr", with(Segmentation::Entry));
        assert_eq!(
            i.translate("Terminal with 2 connectors").text,
            "Borne double"
        );
        assert_eq!(i.translate("3 of 12").text, "12 : 3");
    }

    #[test]
    fn do_not_translate_words_stay() {
        // TRN-010 AC: "PLC" on the list stays while the surrounding words change.
        let mut d = dict(&[("fault", "défaut"), ("card", "carte")]);
        d.do_not_translate.insert("PLC".into());
        let t = Index::new(&d, "en", "fr", Options::default()).translate("PLC card fault");
        assert_eq!(t.text, "PLC carte défaut");
        // TRN-006: a missing word leaves the whole sentence; the word is reported.
        let t = Index::new(&d, "en", "fr", Options::default()).translate("PLC card error. card");
        assert_eq!(t.text, "PLC card error. carte");
        assert_eq!(t.missing, ["error"]);
    }

    #[test]
    fn end_of_sentence_marks() {
        // TRN-005 AC: with the option on and entire-entry segmentation the keyword without the
        // final period is found; off, the keyword must include it.
        let text = "Parts a. Devices. Part list.";
        let d = dict(&[("Parts a. Devices. Part list", "Pièces")]);
        let mut o = with(Segmentation::Entry);
        assert_eq!(
            Index::new(&d, "en", "fr", o.clone()).translate(text).text,
            "Pièces."
        );
        o.remove_end_mark = false;
        let t = Index::new(&d, "en", "fr", o.clone()).translate(text);
        assert_eq!((t.text.as_str(), t.missing.len()), (text, 1));
        let d = dict(&[("Parts a. Devices. Part list.", "Pièces.")]);
        assert_eq!(
            Index::new(&d, "en", "fr", o).translate(text).text,
            "Pièces."
        );
        // In sentence segmentation the marks inside end sentences.
        let d = dict(&[("Motor", "Moteur"), ("Pump", "Pompe")]);
        let t =
            Index::new(&d, "en", "fr", with(Segmentation::Sentence)).translate("Motor. Fan! Pump");
        assert_eq!(t.text, "Moteur. Fan! Pompe");
        assert_eq!(t.missing, ["Fan"]);
    }

    #[test]
    fn decimal_numbers() {
        // TRN-007 AC: with decimal detection "Voltage -12V" translates through "Voltage %0V".
        let d = dict(&[("Voltage %0V", "Tension %0V")]);
        let mut o = with(Segmentation::Entry);
        o.decimal_numbers = true;
        let i = Index::new(&d, "en", "fr", o.clone());
        for v in ["12", "2,5", "2.5", "+12", "-12", "+-2.5"] {
            assert_eq!(
                i.translate(&format!("Voltage {v}V")).text,
                format!("Tension {v}V")
            );
        }
        o.decimal_numbers = false;
        assert!(
            !Index::new(&d, "en", "fr", o)
                .translate("Voltage -12V")
                .complete()
        );
        assert_eq!(
            numbers("1-pole", true),
            [(0, 1)],
            "a trailing sign is no part"
        );
        assert_eq!(numbers("400V/230V", true), [(0, 3), (5, 8)]);
        assert_eq!(
            pattern("Order 12345678901", false),
            None,
            "more than ten digits"
        );
        assert_eq!(substitute("%12", &["a".into(), "b".into()]), "b2");
    }

    #[test]
    fn numbers_as_text_and_case() {
        // TRN-007: pure numbers pass through, or are looked up as text.
        let d = dict(&[("1", "un")]);
        let mut o = with(Segmentation::Entry);
        let t = Index::new(&d, "en", "fr", o.clone()).translate("2");
        assert_eq!((t.text.as_str(), t.complete()), ("2", true));
        o.numbers_as_text = true;
        let i = Index::new(&d, "en", "fr", o.clone());
        assert_eq!(i.translate("1").text, "un");
        assert_eq!(i.translate("2").missing, ["%0"]);
        // TRN-003: case-sensitive unless match case is off.
        let d = dict(&[("Motor", "Moteur")]);
        assert!(
            !Index::new(&d, "en", "fr", o.clone())
                .translate("motor")
                .complete()
        );
        o.match_case = false;
        assert_eq!(
            Index::new(&d, "en", "fr", o).translate("MOTOR").text,
            "Moteur"
        );
    }

    #[test]
    fn several_meanings_are_candidates_with_comments() {
        // TRN-003 AC: "Connector" twice, told apart by the comment.
        let d = Dictionary {
            keywords: vec![
                kw(1, "Connector", "Connecteur", "Function definition"),
                kw(2, "Connector", "Raccord", "Symbol"),
            ],
            ..Default::default()
        };
        let i = Index::new(&d, "en", "fr", Options::default());
        let c = i.candidates("Connector");
        assert_eq!(c.len(), 2);
        assert_eq!(c[1].comment, "Symbol");
        assert_eq!(i.translate("Connector").text, "Connecteur", "the first");
    }

    #[test]
    fn separator_suggestions_become_break_opportunities() {
        // TRN-009: "Tacho|meter" breaks there when wrapped; the pipe is not shown.
        let d = dict(&[("Speedometer", "Tacho|meter")]);
        let t = Index::new(&d, "en", "fr", Options::default()).translate("Speedometer");
        assert_eq!(t.text, "Tacho\u{200B}meter");
    }

    #[test]
    fn segments_per_mode() {
        // TRN-006 AC: one, several and one-per-word segments; separators split words.
        let text = "Motor 3 on. Not-Aus pressed";
        let mut d = Dictionary::default();
        let entry = segments(text, &d, &with(Segmentation::Entry));
        assert_eq!(entry, ["Motor %0 on. Not-Aus pressed"]);
        let sentence = segments(text, &d, &with(Segmentation::Sentence));
        assert_eq!(sentence, ["Motor %0 on", "Not-Aus pressed"]);
        let mut o = with(Segmentation::Word);
        assert_eq!(
            segments(text, &d, &o),
            ["Motor", "on", "Not-Aus", "pressed"]
        );
        o.separators = vec!['-'];
        assert_eq!(
            segments(text, &d, &o),
            ["Motor", "on", "Not", "-", "Aus", "pressed"]
        );
        d.do_not_translate.insert("-".into());
        d.do_not_translate.insert("Motor".into());
        assert_eq!(segments(text, &d, &o), ["on", "Not", "Aus", "pressed"]);
    }

    #[test]
    fn autocorrect_replaces_whole_words() {
        // TRN-011 AC: "breaker, switch" replaces "breaker".
        let mut d = Dictionary::default();
        d.autocorrect.insert("breaker".into(), "switch".into());
        assert_eq!(
            autocorrect(&d, "breaker, circuitbreaker"),
            "switch, circuitbreaker"
        );
    }

    #[test]
    fn project_texts_become_keywords_with_placeholders() {
        // TRN-012 AC: each distinct text a keyword, digits as %n; end marks dropped.
        use crate::value::{Lang, MlText};
        let mut a = MlText::single(Lang::new("en"), "Motor 3 on.");
        a.set(Lang::new("de"), "Motor 3 ein.");
        let b = MlText::single(Lang::new("en"), "Motor 3 on.");
        let c = MlText::single(Lang::new("fr"), "Moteur");
        let [a, b, c] = [a, b, c].map(SourceText::from);
        let k = keywords_from_texts([&a, &b, &c], &["en".into()], &Options::default());
        assert_eq!(k.len(), 1);
        assert_eq!(k[0].text("en"), "Motor %0 on");
        let both = keywords_from_texts([&a], &["en".into(), "de".into()], &Options::default());
        assert_eq!(both[0].text("de"), "Motor %0 ein");
        assert_eq!(languages_of([&a, &c]), ["de", "en", "fr"]);
    }

    #[test]
    fn imports_follow_the_policy() {
        // TRN-014 AC: with overwrite off only new keywords are added.
        let d = dict(&[("Motor", "Moteur"), ("Pump", "")]);
        let k = |e: &str, f: &str| kw(0, e, f, "");
        let incoming = [
            k("Motor", "Engin"),
            k("Pump", "Pompe"),
            k("Fan", "Ventilateur"),
        ];
        let p = plan_import(&d, &incoming, "en", true, Existing::Keep);
        assert_eq!(p.add.len(), 1);
        assert_eq!(p.add[0].text("en"), "Fan");
        assert_eq!(p.replace.len(), 1, "the missing French text is filled");
        assert_eq!((p.replace[0].id, p.replace[0].text("fr")), (2, "Pompe"));
        let p = plan_import(&d, &incoming, "en", false, Existing::Keep);
        assert!(p.add.is_empty());
        let p = plan_import(&d, &incoming, "en", true, Existing::Overwrite);
        assert_eq!(p.replace.len(), 2);
        assert_eq!(p.replace[0].text("fr"), "Engin");
        let p = plan_import(&d, &incoming, "en", true, Existing::Prompt);
        assert_eq!(p.conflicts.len(), 1);
        assert_eq!(p.conflicts[0].1.id, 1);
        let p = plan_import(&d, &incoming, "en", true, Existing::Multiple);
        assert_eq!(p.add.len(), 2, "another meaning of Motor, and Fan");
        let same = plan_import(&d, &[k("Motor", "Moteur")], "en", true, Existing::Overwrite);
        assert_eq!(same.unchanged, 1);
    }

    #[test]
    fn missing_words_of_texts() {
        // TRN-014: the units no target can translate, each once, numbers as placeholders.
        use crate::value::{Lang, MlText};
        let d = dict(&[("Motor", "Moteur")]);
        let i = Index::new(&d, "en", "fr", Options::default());
        let t = [
            MlText::single(Lang::new("en"), "Motor fan 3"),
            MlText::single(Lang::new("en"), "fan"),
        ]
        .map(SourceText::from);
        assert_eq!(missing_words(&t, "en", &[i]), ["fan"]);
    }

    #[test]
    fn autocomplete_and_found_words() {
        // TRN-021 AC: "tach" proposes the words beginning with it, in dictionary case.
        // TRN-027: "Coil" lists Coil, then the longer keywords beginning with it.
        let d = dict(&[
            ("Tachometer", ""),
            ("tacho generator", ""),
            ("Motor", ""),
            ("Coil", "Bobine"),
            ("coil voltage", "tension de bobine"),
            ("Coil, AC", "Bobine, CA"),
        ]);
        assert_eq!(
            completions(&d, "en", "Speed tach", 10),
            ["Tachometer", "tacho generator"]
        );
        assert!(completions(&d, "en", "Speed ", 10).is_empty());
        assert_eq!(complete("Speed tach", "Tachometer"), "Speed Tachometer");
        let f: Vec<&str> = found_words(&d, "en", "Coil")
            .into_iter()
            .map(|k| k.text("en"))
            .collect();
        assert_eq!(f, ["Coil", "Coil, AC", "coil voltage"]);
    }

    #[test]
    fn the_recent_list_keeps_fifteen() {
        // TRN-001 AC: the list never exceeds 15, the newest first.
        let mut r = String::new();
        for n in 0..20 {
            r = push_recent(&r, &format!("d{n}.sdict"));
        }
        assert_eq!(r.lines().count(), MAX_RECENT);
        assert_eq!(r.lines().next(), Some("d19.sdict"));
        assert_eq!(
            push_recent(&r, "d10.sdict").lines().next(),
            Some("d10.sdict")
        );
        assert_eq!(push_recent(&r, "d10.sdict").lines().count(), MAX_RECENT);
        assert!(check_text("a\tb").is_err());
    }
}
