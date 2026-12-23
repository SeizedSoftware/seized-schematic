//! Dictionary files (ADR-0091; spec TRN-001, TRN-002, TRN-008, TRN-010, TRN-011): a SQLite
//! file of its own, loaded whole into a [`Dictionary`]; every edit is written through at once.

use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use seized_core::dictionary::{Dictionary, Keyword};

use crate::{Result, StoreError};

/// What marks a SQLite file as a dictionary.
const FORMAT: &str = "seized-dictionary";
const VERSION: i64 = 1;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS language (code TEXT PRIMARY KEY, position INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS keyword (id INTEGER PRIMARY KEY, comment TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS text (
    keyword INTEGER NOT NULL REFERENCES keyword(id) ON DELETE CASCADE,
    language TEXT NOT NULL,
    text TEXT NOT NULL,
    PRIMARY KEY (keyword, language)
);
CREATE TABLE IF NOT EXISTS do_not_translate (word TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS autocorrect (word TEXT PRIMARY KEY, replacement TEXT NOT NULL);
";

/// Where an open dictionary is kept: a file, or a database on a server (ADR-0262). Every edit
/// is written through at once.
pub trait DictionaryStore {
    /// The whole dictionary: languages in their order, keywords by id.
    fn load(&self) -> Result<Dictionary>;

    /// Adds language `code` to the managed languages (TRN-002), last.
    fn add_language(&mut self, code: &str) -> Result<()>;

    /// Removes language `code` and every keyword text in it (TRN-002).
    fn remove_language(&mut self, code: &str) -> Result<()>;

    /// Deletes keywords `ids` with their texts (TRN-008).
    fn delete_keywords(&mut self, ids: &[i64]) -> Result<()>;

    fn delete_do_not_translate(&mut self, word: &str) -> Result<()>;

    fn delete_autocorrect(&mut self, word: &str) -> Result<()>;

    /// [`DictionaryStore::save_keywords`] of texts already checked.
    fn write_keywords(&mut self, keywords: &[Keyword]) -> Result<Vec<i64>>;

    /// [`DictionaryStore::save_do_not_translate`] of a word already checked.
    fn write_do_not_translate(&mut self, old: Option<&str>, word: &str) -> Result<()>;

    /// [`DictionaryStore::save_autocorrect`] of words already checked.
    fn write_autocorrect(&mut self, old: Option<&str>, word: &str, replacement: &str)
    -> Result<()>;

    /// Saves `k` (TRN-008): a new keyword when its id is 0, else its comment and texts
    /// replaced; empty texts are dropped. Returns its id. Refuses texts with line breaks or
    /// tabs.
    fn save_keyword(&mut self, k: &Keyword) -> Result<i64> {
        Ok(self.save_keywords(std::slice::from_ref(k))?[0])
    }

    /// Saves `keywords` as [`DictionaryStore::save_keyword`] does, in one transaction (an
    /// import, TRN-012…014). Returns their ids.
    fn save_keywords(&mut self, keywords: &[Keyword]) -> Result<Vec<i64>> {
        check(keywords.iter().flat_map(|k| k.texts.values()))?;
        self.write_keywords(keywords)
    }

    /// Puts `word` on the do-not-translate list (TRN-010), replacing `old` when given.
    fn save_do_not_translate(&mut self, old: Option<&str>, word: &str) -> Result<()> {
        check([word])?;
        self.write_do_not_translate(old, word)
    }

    /// Saves AutoCorrect entry `word` → `replacement` (TRN-011), replacing `old` when given.
    fn save_autocorrect(&mut self, old: Option<&str>, word: &str, replacement: &str) -> Result<()> {
        check([word, replacement])?;
        self.write_autocorrect(old, word, replacement)
    }
}

/// Refuses texts a dictionary cannot hold (TRN-005).
fn check(texts: impl IntoIterator<Item = impl AsRef<str>>) -> Result<()> {
    texts
        .into_iter()
        .try_for_each(|t| seized_core::dictionary::check_text(t.as_ref()))
        .map_err(StoreError::Corrupt)
}

/// An open dictionary file.
pub struct DictionaryFile {
    conn: Connection,
}

impl DictionaryFile {
    /// Creates dictionary `path` managing `languages` (TRN-001); refused when the file
    /// exists.
    pub fn create(path: &Path, languages: &[String]) -> Result<DictionaryFile> {
        if path.exists() {
            return Err(StoreError::Corrupt(format!(
                "{} already exists",
                path.display()
            )));
        }
        let conn = Connection::open(path)?;
        conn.execute_batch(SCHEMA)?;
        conn.execute(
            "INSERT INTO meta (key, value) VALUES ('format', ?1), ('version', ?2)",
            params![FORMAT, VERSION.to_string()],
        )?;
        let mut f = DictionaryFile { conn };
        for l in languages {
            f.add_language(l)?;
        }
        Ok(f)
    }

    /// Opens dictionary `path`; refused when it is not a dictionary.
    pub fn open(path: &Path) -> Result<DictionaryFile> {
        if !path.is_file() {
            return Err(StoreError::Corrupt(format!(
                "{} does not exist",
                path.display()
            )));
        }
        let conn = Connection::open(path)?;
        conn.execute_batch("PRAGMA foreign_keys = ON")?;
        let not_one = || StoreError::Corrupt(format!("{} is not a dictionary", path.display()));
        let format: Option<String> = conn
            .query_row("SELECT value FROM meta WHERE key = 'format'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|_| not_one())?;
        if format.as_deref() != Some(FORMAT) {
            return Err(not_one());
        }
        let version: i64 = conn
            .query_row("SELECT value FROM meta WHERE key = 'version'", [], |r| {
                r.get::<_, String>(0)
            })?
            .parse()
            .map_err(|_| not_one())?;
        if version > VERSION {
            return Err(StoreError::TooNew {
                found: version,
                supported: VERSION,
            });
        }
        Ok(DictionaryFile { conn })
    }
}

impl DictionaryStore for DictionaryFile {
    fn load(&self) -> Result<Dictionary> {
        let mut d = Dictionary::default();
        let mut s = self
            .conn
            .prepare("SELECT code FROM language ORDER BY position, code")?;
        d.languages = s
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        let mut s = self
            .conn
            .prepare("SELECT id, comment FROM keyword ORDER BY id")?;
        d.keywords = s
            .query_map([], |r| {
                Ok(Keyword {
                    id: r.get(0)?,
                    comment: r.get(1)?,
                    texts: Default::default(),
                })
            })?
            .collect::<std::result::Result<_, _>>()?;
        let at: std::collections::HashMap<i64, usize> = d
            .keywords
            .iter()
            .enumerate()
            .map(|(n, k)| (k.id, n))
            .collect();
        let mut s = self
            .conn
            .prepare("SELECT keyword, language, text FROM text")?;
        let rows = s.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?;
        for row in rows {
            let (k, lang, text) = row?;
            if let Some(n) = at.get(&k) {
                d.keywords[*n].texts.insert(lang, text);
            }
        }
        let mut s = self.conn.prepare("SELECT word FROM do_not_translate")?;
        d.do_not_translate = s
            .query_map([], |r| r.get(0))?
            .collect::<std::result::Result<_, _>>()?;
        let mut s = self
            .conn
            .prepare("SELECT word, replacement FROM autocorrect")?;
        d.autocorrect = s
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect::<std::result::Result<_, _>>()?;
        Ok(d)
    }

    fn add_language(&mut self, code: &str) -> Result<()> {
        self.conn.execute(
            "INSERT OR IGNORE INTO language (code, position)
             VALUES (?1, (SELECT COALESCE(MAX(position), 0) + 1 FROM language))",
            params![code],
        )?;
        Ok(())
    }

    fn remove_language(&mut self, code: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute("DELETE FROM language WHERE code = ?1", params![code])?;
        tx.execute("DELETE FROM text WHERE language = ?1", params![code])?;
        tx.commit()?;
        Ok(())
    }

    fn write_keywords(&mut self, keywords: &[Keyword]) -> Result<Vec<i64>> {
        let tx = self.conn.transaction()?;
        let mut ids = Vec::with_capacity(keywords.len());
        for k in keywords {
            let id = if k.id == 0 {
                tx.execute(
                    "INSERT INTO keyword (comment) VALUES (?1)",
                    params![k.comment],
                )?;
                tx.last_insert_rowid()
            } else {
                tx.execute(
                    "UPDATE keyword SET comment = ?1 WHERE id = ?2",
                    params![k.comment, k.id],
                )?;
                tx.execute("DELETE FROM text WHERE keyword = ?1", params![k.id])?;
                k.id
            };
            for (lang, text) in k.texts.iter().filter(|(_, t)| !t.is_empty()) {
                tx.execute(
                    "INSERT INTO text (keyword, language, text) VALUES (?1, ?2, ?3)",
                    params![id, lang, text],
                )?;
            }
            ids.push(id);
        }
        tx.commit()?;
        Ok(ids)
    }

    fn delete_keywords(&mut self, ids: &[i64]) -> Result<()> {
        let tx = self.conn.transaction()?;
        for id in ids {
            tx.execute("DELETE FROM text WHERE keyword = ?1", params![id])?;
            tx.execute("DELETE FROM keyword WHERE id = ?1", params![id])?;
        }
        tx.commit()?;
        Ok(())
    }

    fn write_do_not_translate(&mut self, old: Option<&str>, word: &str) -> Result<()> {
        let tx = self.conn.transaction()?;
        if let Some(o) = old {
            tx.execute("DELETE FROM do_not_translate WHERE word = ?1", params![o])?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO do_not_translate (word) VALUES (?1)",
            params![word],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn delete_do_not_translate(&mut self, word: &str) -> Result<()> {
        self.conn.execute(
            "DELETE FROM do_not_translate WHERE word = ?1",
            params![word],
        )?;
        Ok(())
    }

    fn write_autocorrect(
        &mut self,
        old: Option<&str>,
        word: &str,
        replacement: &str,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        if let Some(o) = old {
            tx.execute("DELETE FROM autocorrect WHERE word = ?1", params![o])?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO autocorrect (word, replacement) VALUES (?1, ?2)",
            params![word, replacement],
        )?;
        tx.commit()?;
        Ok(())
    }

    fn delete_autocorrect(&mut self, word: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM autocorrect WHERE word = ?1", params![word])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dictionary_file_round_trips() {
        // TRN-001, TRN-002, TRN-008, TRN-010, TRN-011.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("d.sdict");
        let mut f = DictionaryFile::create(&path, &["en".into(), "fr".into()]).unwrap();
        assert!(DictionaryFile::create(&path, &[]).is_err(), "exists");
        let mut k = Keyword {
            id: 0,
            comment: "Symbol".into(),
            texts: [
                ("en".to_string(), "Relay".to_string()),
                ("fr".into(), "Relais".into()),
            ]
            .into_iter()
            .collect(),
        };
        k.id = f.save_keyword(&k).unwrap();
        f.save_do_not_translate(None, "PLC").unwrap();
        f.save_autocorrect(None, "breaker", "switch").unwrap();
        f.add_language("de").unwrap();
        drop(f);
        let mut f = DictionaryFile::open(&path).unwrap();
        let d = f.load().unwrap();
        assert_eq!(d.languages, ["en", "fr", "de"]);
        assert_eq!(d.keywords, [k.clone()]);
        assert!(d.do_not_translate.contains("PLC"));
        assert_eq!(d.autocorrect["breaker"], "switch");
        // An edit replaces the texts; removing a language drops its texts.
        k.texts.insert("de".into(), "Relais".into());
        k.texts.insert("fr".into(), String::new());
        f.save_keyword(&k).unwrap();
        assert_eq!(f.load().unwrap().keywords[0].texts.len(), 2);
        f.remove_language("de").unwrap();
        let d = f.load().unwrap();
        assert_eq!(d.languages, ["en", "fr"]);
        assert_eq!(d.keywords[0].texts.len(), 1);
        let bad = Keyword {
            texts: [("en".to_string(), "a\nb".to_string())]
                .into_iter()
                .collect(),
            ..Default::default()
        };
        assert!(f.save_keyword(&bad).is_err());
        f.delete_keywords(&[k.id]).unwrap();
        f.delete_do_not_translate("PLC").unwrap();
        f.delete_autocorrect("breaker").unwrap();
        let d = f.load().unwrap();
        assert!(d.keywords.is_empty() && d.do_not_translate.is_empty());
        assert!(d.autocorrect.is_empty());
        // Another SQLite file is refused.
        let other = tmp.path().join("o.sdict");
        Connection::open(&other)
            .unwrap()
            .execute_batch("CREATE TABLE x (a)")
            .unwrap();
        assert!(DictionaryFile::open(&other).is_err());
    }
}
