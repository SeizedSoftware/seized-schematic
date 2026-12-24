//! The harness translation file (T10.83, ADR-0171; spec HDOC-049): one column per language,
//! one row per text, looked up when a report or drawing shows its captions.

use crate::object::{Object, ObjectId};
use crate::value::Value;

/// The file, a user setting (HDOC-063).
pub const FILE_SETTING: &str = "user.harness.translation_file";
/// A report's or drawing's user-defined translation and its language (HDOC-075).
pub const ENABLED_KEY: &str = "harness_document.user_translation";
pub const LANGUAGE_KEY: &str = "harness_document.translation_language";
/// A drawing's copy of the file: its tables are part of the page, which has to come out the
/// same on a computer without the file.
pub const TEXTS_KEY: &str = "harness_document.translations";

/// A translation file: its languages and its texts, a cell per language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Translations {
    pub languages: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Translations {
    /// New: a file with one language and no texts.
    pub fn new(language: &str) -> Self {
        Translations {
            languages: vec![language.trim().to_string()],
            rows: Vec::new(),
        }
    }

    /// Reads a file's text: the header row names the languages; rows are cut or padded to
    /// them.
    pub fn parse(text: &str) -> Result<Self, String> {
        let mut rows = crate::csv::parse(text).into_iter();
        let languages: Vec<String> = rows
            .next()
            .ok_or("The translation file is empty")?
            .into_iter()
            .map(|l| l.trim().to_string())
            .collect();
        if languages.iter().any(String::is_empty) {
            return Err("The translation file names a language without a name".into());
        }
        let n = languages.len();
        Ok(Translations {
            rows: rows
                .filter(|r| r.iter().any(|c| !c.is_empty()))
                .map(|mut r| {
                    r.resize(n, String::new());
                    r
                })
                .collect(),
            languages,
        })
    }

    /// The file's text (`,`-separated).
    pub fn write(&self) -> String {
        let mut all = vec![self.languages.clone()];
        all.extend(self.rows.iter().cloned());
        crate::csv::write(&all, ',')
    }

    pub fn language(&self, name: &str) -> Option<usize> {
        self.languages
            .iter()
            .position(|l| l.eq_ignore_ascii_case(name.trim()))
    }

    /// Add language (HDOC-049): `name` at the end, its cells empty or copied from language
    /// `copy_from`; refused for an empty or taken name.
    pub fn add_language(&mut self, name: &str, copy_from: Option<usize>) -> Result<usize, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("The language needs a name".into());
        }
        if self.language(name).is_some() {
            return Err(format!("The file has the language {name} already"));
        }
        self.languages.push(name.to_string());
        for r in &mut self.rows {
            let v = copy_from
                .and_then(|k| r.get(k).cloned())
                .unwrap_or_default();
            r.push(v);
        }
        Ok(self.languages.len() - 1)
    }

    /// Remove language `k` with its cells; the file keeps at least one.
    pub fn remove_language(&mut self, k: usize) -> Result<(), String> {
        if k >= self.languages.len() {
            return Err("No such language".into());
        }
        if self.languages.len() == 1 {
            return Err("A translation file keeps one language".into());
        }
        self.languages.remove(k);
        for r in &mut self.rows {
            r.remove(k);
        }
        Ok(())
    }

    /// `text` in `language`: the cell of the row holding `text` in any language, unless
    /// empty; none when the file does not translate it.
    pub fn translate(&self, text: &str, language: &str) -> Option<&str> {
        let k = self.language(language)?;
        let t = text.trim();
        if t.is_empty() {
            return None;
        }
        self.rows
            .iter()
            .find(|r| r.iter().any(|c| c.trim() == t))
            .map(|r| r[k].as_str())
            .filter(|v| !v.trim().is_empty())
    }
}

/// Document `o`'s translation language, when user-defined translation is on.
pub fn language_of(o: &Object) -> Option<&str> {
    (o.get(ENABLED_KEY).and_then(Value::as_bool) == Some(true))
        .then(|| o.text(LANGUAGE_KEY).trim())
        .filter(|l| !l.is_empty())
}

/// What a document shows `text` as: translated by `tr` into its language, else as it is.
pub fn shown(o: &Object, tr: Option<&Translations>, text: &str) -> String {
    tr.zip(language_of(o))
        .and_then(|(tr, l)| tr.translate(text, l))
        .unwrap_or(text)
        .to_string()
}

/// The file as drawing `o` was last updated with it.
pub fn kept(o: &Object) -> Option<Translations> {
    language_of(o)?;
    Translations::parse(o.text(TEXTS_KEY)).ok()
}

/// The change by which drawing `o` takes over `file`, where it translates and holds another.
pub fn keep(o: &Object, file: &Translations) -> Option<crate::command::Change> {
    language_of(o)?;
    let text = file.write();
    (o.text(TEXTS_KEY) != text)
        .then(|| crate::command::Change::set(o.id, TEXTS_KEY, Value::Text(text)))
}

/// The changes switching document `id`'s translation on into `language`, or off.
pub fn set(id: ObjectId, language: Option<&str>) -> Vec<crate::command::Change> {
    use crate::command::Change;
    match language {
        Some(l) => vec![
            Change::set(id, ENABLED_KEY, Value::Bool(true)),
            Change::set(id, LANGUAGE_KEY, Value::Text(l.trim().to_string())),
        ],
        None => vec![Change::set(id, ENABLED_KEY, Value::Bool(false))],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_reads_writes_and_translates_by_any_column() {
        let mut t =
            Translations::parse("en,de\nName,Name\nPart number,Artikelnummer\nType,\n").unwrap();
        assert_eq!(t.languages, ["en", "de"]);
        assert_eq!(t.translate("Part number", "de"), Some("Artikelnummer"));
        assert_eq!(t.translate("Artikelnummer", "EN"), Some("Part number"));
        // An empty cell or an unknown text stays as it is.
        assert_eq!(t.translate("Type", "de"), None);
        assert_eq!(t.translate("Length", "de"), None);
        assert_eq!(t.translate("Name", "fr"), None);
        let fr = t.add_language("fr", Some(0)).unwrap();
        assert_eq!(t.rows[1][fr], "Part number");
        assert!(t.add_language("DE", None).is_err());
        assert!(t.add_language(" ", None).is_err());
        t.add_language("it", None).unwrap();
        assert_eq!(t.rows[1][3], "");
        t.remove_language(3).unwrap();
        assert_eq!(Translations::parse(&t.write()).unwrap(), t);
        let mut one = Translations::new("en");
        assert!(one.remove_language(0).is_err());
        assert!(Translations::parse("").is_err());
    }

    #[test]
    fn a_translated_report_shows_its_type_column_in_its_language() {
        // HDOC-049: the column headers and the Type column; the data stays as it is.
        use crate::harness_reports::{self as rep, ReportType};
        let (mut doc, r) = rep::tests::slice();
        rep::tests::retype(&mut doc, r, ReportType::ConnectableObject, &[]);
        let tr = Translations::parse("en,de\nType,Typ\nConnector,Stecker\n").unwrap();
        let type_cells = |doc: &crate::object::Document| {
            rep::display_rows(&rep::tests::current(doc, r), Some(&tr))
                .into_iter()
                .map(|x| x.cells[3].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(type_cells(&doc), ["Connector", "Connector"]);
        crate::command::apply_raw(&mut doc, set(r, Some("de")));
        assert_eq!(type_cells(&doc), ["Stecker", "Stecker"]);
        assert_eq!(rep::header(&doc, doc.get(r).unwrap(), Some(&tr))[3], "Typ");
        // In XML too, where the element names stay for the programs that read it.
        let xml = rep::to_xml(&doc, &rep::tests::current(&doc, r), Some(&tr));
        assert!(xml.contains("<column>Typ</column>"), "{xml}");
        assert!(xml.contains("<type>Stecker</type>"), "{xml}");
        assert_eq!(
            rep::rows(&rep::tests::current(&doc, r))[0].cells[3],
            "Connector"
        );
    }
}
