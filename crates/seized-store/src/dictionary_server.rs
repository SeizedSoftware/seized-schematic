//! Dictionaries on an SQL Server (ADR-0262; spec TRN-001): the tables of a dictionary file
//! in a database of the server, loaded whole into a [`Dictionary`] and written through at
//! once, each edit in one transaction.

use std::collections::HashMap;

use seized_core::dictionary::{Dictionary, Keyword};

use crate::dictionary_store::DictionaryStore;
use crate::sql_server::{Connection, Kind, Server, run, sql};
use crate::{Result, StoreError};

/// How many keywords one statement writes: a statement takes 2,100 parameters at most.
const BATCH: usize = 400;

/// A dictionary in a database of a server. It connects for every operation, so a server that
/// restarts or a laptop that sleeps in between does not leave a dead connection behind.
pub struct DictionaryServer {
    server: Server,
}

fn failed(e: String) -> StoreError {
    StoreError::Corrupt(e)
}

impl DictionaryServer {
    /// The dictionary in the database `server` names; refused when it holds something else
    /// or was written by a newer program.
    pub fn open(server: Server) -> Result<DictionaryServer> {
        let d = DictionaryServer { server };
        let catalog = d.catalog();
        let version = d.with(async |client| {
            let rows = client
                .simple_query("SELECT [key], value FROM meta")
                .await
                .map_err(sql)?
                .into_first_result()
                .await
                .map_err(|_| format!("{catalog} is not a dictionary"))?;
            let meta: HashMap<&str, &str> = rows
                .iter()
                .filter_map(|r| Some((r.get::<&str, _>(0)?, r.get::<&str, _>(1)?)))
                .collect();
            if meta.get("kind") != Some(&"dictionary") {
                return Err(format!("{catalog} is not a dictionary"));
            }
            Ok(meta
                .get("schema_version")
                .and_then(|v| v.parse::<i64>().ok()))
        })?;
        match version {
            Some(v) if v > crate::SCHEMA_VERSION => Err(StoreError::TooNew {
                found: v,
                supported: crate::SCHEMA_VERSION,
            }),
            _ => Ok(d),
        }
    }

    /// Creates the database `server` names as a dictionary managing `languages` (TRN-001).
    pub fn create(server: Server, languages: &[String]) -> Result<DictionaryServer> {
        server.create(Kind::Dictionary, "").map_err(failed)?;
        let mut d = DictionaryServer { server };
        for l in languages {
            d.add_language(l)?;
        }
        Ok(d)
    }

    fn catalog(&self) -> String {
        self.server.catalog.trim().to_string()
    }

    fn with<T>(
        &self,
        f: impl AsyncFnOnce(&mut Connection) -> std::result::Result<T, String>,
    ) -> Result<T> {
        run(async {
            let mut client = self.server.connect(&self.catalog()).await?;
            f(&mut client).await
        })
        .map_err(failed)
    }

    /// Runs `f` in a transaction; an error undoes it.
    fn transaction<T>(
        &self,
        f: impl AsyncFnOnce(&mut Connection) -> std::result::Result<T, String>,
    ) -> Result<T> {
        self.with(async |client| {
            batch(client, "SET XACT_ABORT ON; BEGIN TRANSACTION").await?;
            let result = f(client).await;
            let end = if result.is_ok() {
                "COMMIT"
            } else {
                "IF @@TRANCOUNT > 0 ROLLBACK"
            };
            let ended = batch(client, end).await;
            // The first error tells the reason; one ending the transaction only follows it.
            result.and_then(|v| ended.map(|()| v))
        })
    }
}

async fn batch(client: &mut Connection, text: &str) -> std::result::Result<(), String> {
    client
        .simple_query(text)
        .await
        .map_err(sql)?
        .into_results()
        .await
        .map_err(sql)?;
    Ok(())
}

async fn rows(
    client: &mut Connection,
    query: &str,
) -> std::result::Result<Vec<tiberius::Row>, String> {
    client
        .simple_query(query)
        .await
        .map_err(sql)?
        .into_first_result()
        .await
        .map_err(sql)
}

async fn execute(
    client: &mut Connection,
    statement: &str,
    params: &[&dyn tiberius::ToSql],
) -> std::result::Result<(), String> {
    client.execute(statement, params).await.map_err(sql)?;
    Ok(())
}

/// `(@P1, @P2), (@P3, @P4)`: `rows` rows of `columns` parameters.
fn placeholders(rows: usize, columns: usize) -> String {
    (0..rows)
        .map(|r| {
            let row: Vec<String> = (1..=columns)
                .map(|c| format!("@P{}", r * columns + c))
                .collect();
            format!("({})", row.join(", "))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// Inserts the texts of keywords `ids`, many a statement: an import holds thousands.
async fn insert_texts(
    client: &mut Connection,
    texts: &[(i64, &str, &str)],
) -> std::result::Result<(), String> {
    for part in texts.chunks(BATCH) {
        let statement = format!(
            "INSERT INTO text (keyword, language, text) VALUES {}",
            placeholders(part.len(), 3)
        );
        let params: Vec<&dyn tiberius::ToSql> = part
            .iter()
            .flat_map(|(k, l, t)| [k as &dyn tiberius::ToSql, l, t])
            .collect();
        execute(client, &statement, &params).await?;
    }
    Ok(())
}

impl DictionaryStore for DictionaryServer {
    fn load(&self) -> Result<Dictionary> {
        self.with(async |client| {
            let text =
                |r: &tiberius::Row, n: usize| r.get::<&str, _>(n).unwrap_or_default().to_string();
            let id = |r: &tiberius::Row| r.get::<i64, _>(0).unwrap_or_default();
            let mut d = Dictionary {
                languages: rows(client, "SELECT code FROM language ORDER BY position, code")
                    .await?
                    .iter()
                    .map(|r| text(r, 0))
                    .collect(),
                keywords: rows(client, "SELECT id, comment FROM keyword ORDER BY id")
                    .await?
                    .iter()
                    .map(|r| Keyword {
                        id: id(r),
                        comment: text(r, 1),
                        texts: Default::default(),
                    })
                    .collect(),
                do_not_translate: rows(client, "SELECT word FROM do_not_translate")
                    .await?
                    .iter()
                    .map(|r| text(r, 0))
                    .collect(),
                autocorrect: rows(client, "SELECT word, replacement FROM autocorrect")
                    .await?
                    .iter()
                    .map(|r| (text(r, 0), text(r, 1)))
                    .collect(),
            };
            let at: HashMap<i64, usize> = d
                .keywords
                .iter()
                .enumerate()
                .map(|(n, k)| (k.id, n))
                .collect();
            for r in rows(client, "SELECT keyword, language, text FROM text").await? {
                if let Some(n) = at.get(&id(&r)) {
                    d.keywords[*n].texts.insert(text(&r, 1), text(&r, 2));
                }
            }
            Ok(d)
        })
    }

    fn add_language(&mut self, code: &str) -> Result<()> {
        self.transaction(async |client| {
            execute(
                client,
                "INSERT INTO language (code, position)
                 SELECT @P1, (SELECT COALESCE(MAX(position), 0) + 1 FROM language)
                 WHERE NOT EXISTS (SELECT 1 FROM language WHERE code = @P1)",
                &[&code],
            )
            .await
        })
    }

    fn remove_language(&mut self, code: &str) -> Result<()> {
        self.transaction(async |client| {
            execute(client, "DELETE FROM language WHERE code = @P1", &[&code]).await?;
            execute(client, "DELETE FROM text WHERE language = @P1", &[&code]).await
        })
    }

    fn write_keywords(&mut self, keywords: &[Keyword]) -> Result<Vec<i64>> {
        self.transaction(async |client| {
            let mut ids = Vec::with_capacity(keywords.len());
            let mut texts = Vec::new();
            for k in keywords {
                let id = if k.id == 0 {
                    client
                        .query(
                            "INSERT INTO keyword (comment) OUTPUT INSERTED.id VALUES (@P1)",
                            &[&k.comment],
                        )
                        .await
                        .map_err(sql)?
                        .into_row()
                        .await
                        .map_err(sql)?
                        .and_then(|r| r.get::<i64, _>(0))
                        .ok_or("The server gave the keyword no id")?
                } else {
                    execute(
                        client,
                        "UPDATE keyword SET comment = @P1 WHERE id = @P2",
                        &[&k.comment, &k.id],
                    )
                    .await?;
                    execute(client, "DELETE FROM text WHERE keyword = @P1", &[&k.id]).await?;
                    k.id
                };
                texts.extend(
                    k.texts
                        .iter()
                        .filter(|(_, t)| !t.is_empty())
                        .map(|(l, t)| (id, l.as_str(), t.as_str())),
                );
                ids.push(id);
            }
            insert_texts(client, &texts).await?;
            Ok(ids)
        })
    }

    fn delete_keywords(&mut self, ids: &[i64]) -> Result<()> {
        self.transaction(async |client| {
            // The texts go with their keyword (ON DELETE CASCADE).
            for id in ids {
                execute(client, "DELETE FROM keyword WHERE id = @P1", &[id]).await?;
            }
            Ok(())
        })
    }

    fn write_do_not_translate(&mut self, old: Option<&str>, word: &str) -> Result<()> {
        self.transaction(async |client| {
            for w in old.into_iter().chain([word]) {
                execute(
                    client,
                    "DELETE FROM do_not_translate WHERE word = @P1",
                    &[&w],
                )
                .await?;
            }
            execute(
                client,
                "INSERT INTO do_not_translate (word) VALUES (@P1)",
                &[&word],
            )
            .await
        })
    }

    fn delete_do_not_translate(&mut self, word: &str) -> Result<()> {
        self.transaction(async |client| {
            execute(
                client,
                "DELETE FROM do_not_translate WHERE word = @P1",
                &[&word],
            )
            .await
        })
    }

    fn write_autocorrect(
        &mut self,
        old: Option<&str>,
        word: &str,
        replacement: &str,
    ) -> Result<()> {
        self.transaction(async |client| {
            for w in old.into_iter().chain([word]) {
                execute(client, "DELETE FROM autocorrect WHERE word = @P1", &[&w]).await?;
            }
            execute(
                client,
                "INSERT INTO autocorrect (word, replacement) VALUES (@P1, @P2)",
                &[&word, &replacement],
            )
            .await
        })
    }

    fn delete_autocorrect(&mut self, word: &str) -> Result<()> {
        self.transaction(async |client| {
            execute(client, "DELETE FROM autocorrect WHERE word = @P1", &[&word]).await
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dictionary_store::DictionaryFile;

    /// Every operation of a store, each seen by loading it anew.
    fn exercise(d: &mut dyn DictionaryStore) {
        let texts = |de: &str| {
            [
                ("en".to_string(), "Motor %0".to_string()),
                ("de".into(), de.into()),
            ]
            .into()
        };
        d.add_language("de").unwrap();
        d.add_language("de").unwrap();
        assert_eq!(d.load().unwrap().languages, ["en", "de"]);
        let mut k = Keyword {
            texts: texts("Мотор ä ' %0"),
            ..Keyword::default()
        };
        k.id = d.save_keyword(&k).unwrap();
        // More than one statement's worth.
        let many: Vec<Keyword> = (0..BATCH + 5)
            .map(|n| Keyword {
                texts: [("en".to_string(), format!("Word {n}"))].into(),
                ..Keyword::default()
            })
            .collect();
        let ids = d.save_keywords(&many).unwrap();
        assert_eq!(d.load().unwrap().keywords.len(), many.len() + 1);
        d.delete_keywords(&ids).unwrap();
        k.comment = "a comment".into();
        k.texts = texts("Antrieb %0");
        assert_eq!(d.save_keyword(&k).unwrap(), k.id);
        d.save_do_not_translate(None, "PE").unwrap();
        d.save_do_not_translate(Some("PE"), "PEN").unwrap();
        d.save_autocorrect(None, "teh", "the").unwrap();
        let now = d.load().unwrap();
        assert_eq!(now.keywords, [k.clone()]);
        d.remove_language("de").unwrap();
        d.delete_do_not_translate("PEN").unwrap();
        d.delete_autocorrect("teh").unwrap();
        let now = d.load().unwrap();
        assert_eq!(now.languages, ["en"]);
        assert_eq!(now.keywords[0].texts.len(), 1);
    }

    #[test]
    fn a_dictionary_file_does_what_every_store_does() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("D.sdict");
        exercise(&mut DictionaryFile::create(&file, &["en".to_string()]).unwrap());
    }

    /// TRN-001 against a real server: `SEIZED_TEST_SQL_SERVER` is an ADO connection string to
    /// a database that does not exist yet; without it the test does nothing.
    #[test]
    fn a_dictionary_on_a_server_does_the_same() {
        let Ok(text) = std::env::var("SEIZED_TEST_SQL_SERVER") else {
            return;
        };
        let server = Server {
            catalog: format!("SeizedDictionary{}", std::process::id()),
            connection_string: text,
            login: crate::sql_server::Login::Server,
            ..Server::default()
        };
        let mut d = DictionaryServer::create(server.clone(), &["en".to_string()]).unwrap();
        exercise(&mut d);
        assert!(DictionaryServer::open(server).is_ok());
    }
}
