//! The database data sources of the configurator (T11.25, ADR-0183; spec ECM-025, ECM-026):
//! SQLite files, office database documents, PostgreSQL, SQL Server and whatever has a Java driver,
//! queried with SQL passed through unchanged, so each server's identifier rules apply.
//! Connections are pooled per source.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use seized_core::config_source::{Kind, Request, Source, Table};

use crate::java_source::{Java, JavaConnection};
use crate::pool::{Pool, Settings};

enum Conn {
    Sqlite(rusqlite::Connection),
    Postgres(Box<postgres::Client>),
    SqlServer(Box<crate::sql_server::OpenConnection>),
    Java(Box<JavaConnection>),
}

/// The server of data source `s`.
fn sql_server(s: &Source) -> crate::sql_server::Server {
    crate::sql_server::Server {
        connection_string: s.url.clone(),
        login: crate::sql_server::Login::Server,
        user: s.user.clone(),
        password: s.password.clone(),
        ..Default::default()
    }
}

/// The statements replacing table `table` on an SQL Server. An INSERT takes at most 1000 rows.
fn sql_server_table(table: &str, columns: &[String], rows: &[Vec<String>]) -> Vec<String> {
    let name = |n: &str| format!("[{}]", n.replace(']', "]]"));
    let text = |t: &str| format!("N'{}'", t.replace('\'', "''"));
    let list = |v: Vec<String>| v.join(", ");
    let columns_as = |ty: &str| list(columns.iter().map(|c| name(c) + ty).collect());
    let mut out = vec![
        format!("DROP TABLE IF EXISTS {}", name(table)),
        format!(
            "CREATE TABLE {} ({})",
            name(table),
            columns_as(" NVARCHAR(MAX)")
        ),
    ];
    for part in rows.chunks(1000) {
        let values = part
            .iter()
            .map(|r| format!("({})", list(r.iter().map(|v| text(v)).collect())));
        out.push(format!(
            "INSERT INTO {} ({}) VALUES {}",
            name(table),
            columns_as(""),
            list(values.collect())
        ));
    }
    out
}

impl Conn {
    fn query(&mut self, sql: &str) -> Result<Table, String> {
        match self {
            Conn::Sqlite(c) => sqlite_query(c, sql),
            Conn::Postgres(c) => postgres_query(c, sql),
            Conn::SqlServer(c) => c.query(sql),
            Conn::Java(c) => c.query(sql),
        }
    }
}

/// The pools of the sources queried so far, one per source and connection.
#[derive(Default)]
pub struct Sources {
    pools: Mutex<HashMap<String, Arc<Pool<Conn>>>>,
    pub settings: Settings,
    /// The Java program that runs Java drivers; empty for the one on the search path.
    pub java: String,
}

/// The connection settings of PostgreSQL source `s`.
fn postgres_config(s: &Source) -> Result<postgres::Config, String> {
    let mut config: postgres::Config = s.url.parse().map_err(|e: postgres::Error| e.to_string())?;
    if !s.user.is_empty() {
        config.user(&s.user);
    }
    if !s.password.is_empty() {
        config.password(&s.password);
    }
    Ok(config)
}

fn select_all(table: &str) -> String {
    format!("SELECT * FROM {table}")
}

impl Sources {
    pub fn new(settings: Settings, java: String) -> Self {
        Sources {
            pools: Mutex::new(HashMap::new()),
            settings,
            java,
        }
    }

    /// Closes the connections to file `path` that are not in use (ECM-026: before it is edited).
    pub fn close_file(&self, path: &Path) {
        let mut pools = self.pools.lock().expect("the pools' lock");
        pools.retain(|key, _| !is_file_key(key, path));
    }

    fn pool(
        &self,
        key: String,
        connect: impl Fn() -> Result<Conn, String> + Send + Sync + 'static,
    ) -> Result<Arc<Pool<Conn>>, String> {
        let mut pools = self.pools.lock().expect("the pools' lock");
        if let Some(p) = pools.get(&key) {
            return Ok(p.clone());
        }
        let p = Arc::new(Pool::new(self.settings, connect)?);
        pools.insert(key, p.clone());
        Ok(p)
    }

    /// Source `s`'s answer to `request`; a file source's file lies relative to `base`.
    pub fn query(&self, base: &Path, s: &Source, request: &Request) -> Result<Table, String> {
        if s.kind == Kind::Csv {
            return seized_core::config_formula::csv_query(base, s, request);
        }
        let sql = match request {
            Request::Content(t) => {
                let t = t.as_deref().unwrap_or(&s.table);
                if t.trim().is_empty() {
                    return Err(format!(
                        "{}: name a table, or set its default table",
                        s.name
                    ));
                }
                select_all(t)
            }
            Request::Perform(q) => q.clone(),
            Request::Available => "SELECT 1".into(),
        };
        let r = self.run(base, s, &sql);
        match request {
            Request::Available => Ok(Table {
                columns: vec!["available".into()],
                rows: vec![vec![Some(r.is_ok().to_string())]],
            }),
            _ => r.map_err(|e| format!("{}: {e}", s.name)),
        }
    }

    /// Table `table` of data source `s` replaced by `columns` and `rows` (ECU-049: parts data
    /// mirrored into an SQL data source), in one transaction: dropped, created with text
    /// columns, filled. SQLite, PostgreSQL and SQL Server; the other kinds are read only.
    pub fn replace_table(
        &self,
        base: &Path,
        s: &Source,
        table: &str,
        columns: &[String],
        rows: &[Vec<String>],
    ) -> Result<(), String> {
        let quote = |n: &str| format!("\"{}\"", n.replace('"', "\"\""));
        if columns.is_empty() {
            return Err("A table needs columns".into());
        }
        let create = format!(
            "CREATE TABLE {} ({})",
            quote(table),
            columns
                .iter()
                .map(|c| format!("{} TEXT", quote(c)))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let drop = format!("DROP TABLE IF EXISTS {}", quote(table));
        let cols = columns
            .iter()
            .map(|c| quote(c))
            .collect::<Vec<_>>()
            .join(", ");
        match s.kind {
            Kind::Sqlite => {
                let path = base.join(&s.file);
                let mut c = rusqlite::Connection::open(&path)
                    .map_err(|e| format!("{}: {e}", path.display()))?;
                let tx = c.transaction().map_err(|e| e.to_string())?;
                tx.execute(&drop, []).map_err(|e| e.to_string())?;
                tx.execute(&create, []).map_err(|e| e.to_string())?;
                {
                    let marks = vec!["?"; columns.len()].join(", ");
                    let mut st = tx
                        .prepare(&format!(
                            "INSERT INTO {} ({cols}) VALUES ({marks})",
                            quote(table)
                        ))
                        .map_err(|e| e.to_string())?;
                    for r in rows {
                        st.execute(rusqlite::params_from_iter(r.iter()))
                            .map_err(|e| e.to_string())?;
                    }
                }
                tx.commit().map_err(|e| e.to_string())
            }
            Kind::Postgres => {
                let mut c = postgres_config(s)?
                    .connect(postgres::NoTls)
                    .map_err(|e| e.to_string())?;
                let mut tx = c.transaction().map_err(|e| e.to_string())?;
                tx.batch_execute(&format!("{drop}; {create}"))
                    .map_err(|e| e.to_string())?;
                let marks = (1..=columns.len())
                    .map(|k| format!("${k}"))
                    .collect::<Vec<_>>()
                    .join(", ");
                let st = tx
                    .prepare(&format!(
                        "INSERT INTO {} ({cols}) VALUES ({marks})",
                        quote(table)
                    ))
                    .map_err(|e| e.to_string())?;
                for r in rows {
                    let params: Vec<&(dyn postgres::types::ToSql + Sync)> = r
                        .iter()
                        .map(|v| v as &(dyn postgres::types::ToSql + Sync))
                        .collect();
                    tx.execute(&st, &params).map_err(|e| e.to_string())?;
                }
                tx.commit().map_err(|e| e.to_string())
            }
            Kind::SqlServer => crate::sql_server::OpenConnection::open(&sql_server(s))?
                .run_all(&sql_server_table(table, columns, rows)),
            Kind::Csv | Kind::Office | Kind::Java => Err(format!(
                "A {} data source is not written to; use SQLite, PostgreSQL or SQL Server",
                s.kind.key()
            )),
        }
    }

    fn run(&self, base: &Path, s: &Source, sql: &str) -> Result<Table, String> {
        let source = s.clone();
        let java = Java {
            java: self.java.clone(),
            drivers: s
                .driver
                .split(';')
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(|d| base.join(d))
                .collect(),
        };
        let path = base.join(&s.file);
        let pool = match s.kind {
            Kind::Csv => unreachable!("answered above"),
            Kind::SqlServer => {
                let server = sql_server(s);
                self.pool(format!("sqlserver:{}:{}", s.url, s.user), move || {
                    crate::sql_server::OpenConnection::open(&server)
                        .map(|c| Conn::SqlServer(Box::new(c)))
                })?
            }
            Kind::Sqlite => self.pool(file_key(&path), move || {
                rusqlite::Connection::open_with_flags(
                    &path,
                    rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
                )
                .map(Conn::Sqlite)
                .map_err(|e| e.to_string())
            })?,
            Kind::Office => {
                // Each connection works on a copy of the document as it was: one saved since
                // is read anew.
                let key = file_key(&path);
                self.pools
                    .lock()
                    .expect("the pools' lock")
                    .retain(|k, _| *k == key || !is_file_key(k, &path));
                self.pool(key, move || {
                    JavaConnection::open_office(&java, &path).map(|c| Conn::Java(Box::new(c)))
                })?
            }
            Kind::Postgres => self.pool(format!("postgres:{}:{}", s.url, s.user), move || {
                postgres_config(&source)?
                    .connect(postgres::NoTls)
                    .map(|c| Conn::Postgres(Box::new(c)))
                    .map_err(|e| e.to_string())
            })?,
            Kind::Java => self.pool(
                format!("java:{}:{}:{}", s.driver, s.url, s.user),
                move || {
                    JavaConnection::open(&java, &source.url, &source.user, &source.password)
                        .map(|c| Conn::Java(Box::new(c)))
                },
            )?,
        };
        let mut lease = pool.get()?;
        let r = lease.query(sql);
        // The connection may be what is broken: a server restarted, a program ended.
        if r.is_err() && s.kind != Kind::Sqlite {
            lease.discard();
        }
        r
    }
}

/// The key of the pool for file `path`: its name and when it was last written.
fn file_key(path: &Path) -> String {
    let written = std::fs::metadata(path)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_nanos());
    format!("file:{written}:{}", path.display())
}

fn is_file_key(key: &str, path: &Path) -> bool {
    key.strip_prefix("file:")
        .and_then(|k| k.split_once(':'))
        .is_some_and(|(_, p)| Path::new(p) == path)
}

fn sqlite_query(c: &rusqlite::Connection, sql: &str) -> Result<Table, String> {
    let mut st = c.prepare(sql).map_err(|e| e.to_string())?;
    let columns: Vec<String> = st.column_names().map(String::from).collect();
    let n = columns.len();
    let rows = st
        .query_map([], |r| {
            (0..n)
                .map(|k| {
                    use rusqlite::types::ValueRef as V;
                    Ok(match r.get_ref(k)? {
                        V::Null => None,
                        V::Integer(i) => Some(i.to_string()),
                        V::Real(x) => Some(x.to_string()),
                        V::Text(t) => Some(String::from_utf8_lossy(t).into_owned()),
                        V::Blob(_) => Some("<binary>".into()),
                    })
                })
                .collect::<rusqlite::Result<Vec<_>>>()
        })
        .map_err(|e| e.to_string())?
        .collect::<rusqlite::Result<Vec<_>>>()
        .map_err(|e| e.to_string())?;
    Ok(Table { columns, rows })
}

fn postgres_query(c: &mut postgres::Client, sql: &str) -> Result<Table, String> {
    let mut columns = Vec::new();
    let mut rows = Vec::new();
    for m in c.simple_query(sql).map_err(|e| e.to_string())? {
        match m {
            postgres::SimpleQueryMessage::RowDescription(d) if columns.is_empty() => {
                columns = d.iter().map(|c| c.name().to_string()).collect();
            }
            postgres::SimpleQueryMessage::Row(r) => {
                if columns.is_empty() {
                    columns = r.columns().iter().map(|c| c.name().to_string()).collect();
                }
                rows.push((0..r.len()).map(|k| r.get(k).map(String::from)).collect());
            }
            _ => {}
        }
    }
    Ok(Table { columns, rows })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(kind: Kind) -> Source {
        Source {
            name: "L.S".into(),
            kind,
            file: String::new(),
            separator: ';',
            comment: None,
            encoding: String::new(),
            driver: String::new(),
            url: String::new(),
            user: String::new(),
            password: String::new(),
            table: String::new(),
            convert: false,
        }
    }

    #[test]
    fn a_table_for_an_sql_server_quotes_names_and_texts() {
        // ECU-049.
        let rows: Vec<Vec<String>> = (0..1001).map(|k| vec![format!("O'{k}")]).collect();
        let s = sql_server_table("my]parts", &["part number".into()], &rows);
        assert_eq!(s[0], "DROP TABLE IF EXISTS [my]]parts]");
        assert_eq!(
            s[1],
            "CREATE TABLE [my]]parts] ([part number] NVARCHAR(MAX))"
        );
        assert!(
            s[2].starts_with("INSERT INTO [my]]parts] ([part number]) VALUES (N'O''0'), (N'O''1')")
        );
        assert_eq!(s.len(), 4);
        assert!(s[3].ends_with("VALUES (N'O''1000')"));
    }

    #[test]
    fn sqlite_sources_answer_tables_and_queries() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("d.sqlite");
        let c = rusqlite::Connection::open(&file).unwrap();
        c.execute_batch("CREATE TABLE Projects (Name TEXT, Customer TEXT, Year INTEGER); INSERT INTO Projects VALUES ('P1', 'ACME', 2026), ('P2', NULL, 2025);")
            .unwrap();
        drop(c);
        let mut s = source(Kind::Sqlite);
        s.file = "d.sqlite".into();
        s.table = "Projects".into();
        let sources = Sources::new(
            Settings {
                pause: std::time::Duration::from_millis(1),
                ..Settings::default()
            },
            String::new(),
        );
        let t = sources
            .query(tmp.path(), &s, &Request::Content(None))
            .unwrap();
        assert_eq!(t.columns, ["Name", "Customer", "Year"]);
        assert_eq!(t.rows[1], [Some("P2".into()), None, Some("2025".into())]);
        let t = sources
            .query(
                tmp.path(),
                &s,
                &Request::Perform("SELECT Name FROM Projects WHERE Year > 2025".into()),
            )
            .unwrap();
        assert_eq!(t.rows, [[Some("P1".to_string())]]);
        let ok = sources.query(tmp.path(), &s, &Request::Available).unwrap();
        assert_eq!(ok.rows[0][0].as_deref(), Some("true"));
        s.file = "missing.sqlite".into();
        let no = sources.query(tmp.path(), &s, &Request::Available).unwrap();
        assert_eq!(no.rows[0][0].as_deref(), Some("false"));
    }

    /// ECM-025 with real drivers: `SEIZED_TEST_JAVA_DRIVERS` names the folder with the jar files
    /// of Java DB (`derby*.jar`) and of HSQLDB 1.8 (`hsqldb*.jar`); without it the test does
    /// nothing.
    #[test]
    fn databases_with_a_java_driver_answer() {
        let Ok(folder) = std::env::var("SEIZED_TEST_JAVA_DRIVERS") else {
            return;
        };
        let jar = |start: &str| {
            std::fs::read_dir(&folder)
                .unwrap()
                .map(|e| e.unwrap().path())
                .find(|p| p.file_name().unwrap().to_string_lossy().starts_with(start))
                .unwrap()
                .display()
                .to_string()
        };
        let sources = Sources::new(
            Settings {
                attempts: 1,
                maximum: 1,
                ..Settings::default()
            },
            String::new(),
        );
        let tmp = tempfile::tempdir().unwrap();
        let mut s = source(Kind::Java);
        s.driver = jar("derby");
        s.url = "jdbc:derby:memory:parts;create=true".into();
        let run = |s: &Source, q: &str| sources.query(tmp.path(), s, &Request::Perform(q.into()));
        run(&s, "CREATE TABLE \"Mixed\" (a INT, b VARCHAR(20))").unwrap();
        run(
            &s,
            "INSERT INTO \"Mixed\" VALUES (1, 'Ж'), (2, NULL), (3, '')",
        )
        .unwrap();
        let t = run(&s, "SELECT * FROM \"Mixed\" ORDER BY a").unwrap();
        assert_eq!(t.columns, ["A", "B"]);
        assert_eq!(
            t.rows,
            [
                [Some("1".to_string()), Some("Ж".to_string())],
                [Some("2".to_string()), None],
                [Some("3".to_string()), Some(String::new())],
            ]
        );
        let none = run(&s, "SELECT a FROM \"Mixed\" WHERE a > 9").unwrap();
        assert_eq!((none.columns.len(), none.rows.len()), (1, 0));
        let e = run(&s, "SELECT * FROM Mixed").unwrap_err();
        assert!(e.contains("MIXED"), "{e}");
        s.driver = "none.jar".into();
        assert!(run(&s, "VALUES 1").unwrap_err().contains("none.jar"));

        // A database document, as an office suite writes one: a database closed is a script
        // and, for its cached tables, a data file.
        let db = tmp.path().join("made");
        let mut h = source(Kind::Java);
        h.driver = jar("hsqldb");
        h.user = "SA".into();
        h.url = format!("jdbc:hsqldb:file:{}", db.display());
        run(
            &h,
            "CREATE CACHED TABLE \"Projects\" (NAME VARCHAR, \"Customer\" VARCHAR)",
        )
        .unwrap();
        run(&h, "INSERT INTO \"Projects\" VALUES ('P1', 'ACME')").unwrap();
        run(&h, "SHUTDOWN").unwrap();
        let file = tmp.path().join("projects.odb");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&file).unwrap());
        for part in ["script", "properties", "data", "backup"] {
            let Ok(bytes) = std::fs::read(db.with_extension(part)) else {
                continue;
            };
            z.start_file(
                format!("database/{part}"),
                zip::write::SimpleFileOptions::default(),
            )
            .unwrap();
            std::io::Write::write_all(&mut z, &bytes).unwrap();
        }
        z.finish().unwrap();
        let mut o = source(Kind::Office);
        o.driver = h.driver.clone();
        o.file = "projects.odb".into();
        o.table = "\"Projects\"".into();
        let t = sources
            .query(tmp.path(), &o, &Request::Content(None))
            .unwrap();
        assert_eq!(t.columns, ["NAME", "Customer"]);
        assert_eq!(t.rows, [[Some("P1".to_string()), Some("ACME".to_string())]]);
        sources.close_file(&file);
        assert!(
            sources
                .pools
                .lock()
                .unwrap()
                .keys()
                .all(|k| !is_file_key(k, &file))
        );
    }

    /// ECM-025 AC against a real server: `SEIZED_TEST_POSTGRES_URL` names it (with user and
    /// password); without it the test does nothing, as the Phase 11 plan has it.
    #[test]
    fn a_mixed_case_postgres_table_needs_quotes() {
        let Ok(url) = std::env::var("SEIZED_TEST_POSTGRES_URL") else {
            return;
        };
        let mut s = source(Kind::Postgres);
        s.url = url;
        let sources = Sources::default();
        let run = |q: &str| sources.query(Path::new("."), &s, &Request::Perform(q.into()));
        run(r#"DROP TABLE IF EXISTS "MixedCase"; CREATE TABLE "MixedCase" (a int); INSERT INTO "MixedCase" VALUES (1)"#)
            .unwrap();
        assert!(
            run("SELECT a FROM MixedCase").is_err(),
            "unquoted names fold to lower case"
        );
        assert_eq!(
            run(r#"SELECT a FROM "MixedCase""#).unwrap().rows,
            [[Some("1".to_string())]]
        );
    }

    /// ECM-025 against a real server: what a formula gets is what PostgreSQL would give.
    #[test]
    fn sql_server_values_come_as_plain_text() {
        let Some(server) = crate::sql_server::test_server("master") else {
            return;
        };
        let mut s = source(Kind::SqlServer);
        s.url = server.connection_string;
        let sources = Sources::default();
        let run =
            |s: &Source, q: &str| sources.query(Path::new("."), s, &Request::Perform(q.into()));
        let t = run(
            &s,
            "SELECT CAST(5 AS DECIMAL(9,0)) a, CAST(-0.5 AS DECIMAL(9,2)) b, \
             CAST('2026-12-24' AS DATE) c, CAST('2026-12-24T10:20:30' AS DATETIME) d, \
             CAST('2026-12-24T10:20:30.25' AS DATETIME2) e, CAST('10:20:30' AS TIME) f, \
             CAST('2026-12-24T10:20:30+01:00' AS DATETIMEOFFSET) g, \
             CAST('2026-12-24T10:20:00' AS SMALLDATETIME) h, CAST('<a/>' AS XML) i, \
             CAST(1 AS BIT) j, 0x01 k, N'Ж' l, 1.5e0 m, CAST(2.5 AS MONEY) n \
             UNION ALL SELECT NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, NULL, \
             NULL, NULL, NULL, NULL",
        )
        .unwrap();
        let row: Vec<&str> = t.rows[0].iter().flatten().map(String::as_str).collect();
        assert_eq!(
            row,
            [
                "5",
                "-0.50",
                "2026-12-24",
                "2026-12-24 10:20:30",
                "2026-12-24 10:20:30.250",
                "10:20:30",
                "2026-12-24 10:20:30 +01:00",
                "2026-12-24 10:20:00",
                "<a/>",
                "true",
                "<binary>",
                "Ж",
                "1.5",
                "2.5",
            ]
        );
        assert!(t.rows[1].iter().all(Option::is_none));
        let none = run(
            &s,
            "SELECT name, database_id FROM sys.databases WHERE 1 = 0",
        )
        .unwrap();
        assert_eq!(none.columns, ["name", "database_id"]);
        assert!(none.rows.is_empty());
        s.user = "nobody".into();
        s.password = "wrong".into();
        assert!(run(&s, "SELECT 1").is_err(), "the source's login counts");
    }
}
