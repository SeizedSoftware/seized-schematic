//! SQL Server databases for parts, dictionaries and project management (ADR-0105, ADR-0260;
//! spec PART-001, PART-002, PART-003, TRN-001, PRJ-016): the connection settings, the connection test, creating an empty
//! database of either kind, and a parts database session over the server.

use std::time::Duration;

use futures_util::TryStreamExt as _;
use seized_core::command::{Change, ChangeSink, Session, SinkError, Unit};
use seized_core::object::{Document, Object, ObjectId, PropertyBag};
use seized_core::parts;
use seized_core::props::PropertyRegistry;
use seized_core::value::Value;

use crate::parts_store::Format;
use tiberius::{AuthMethod, Client, Config, SqlBrowser as _};
use tokio::net::TcpStream;
use tokio_util::compat::{Compat, TokioAsyncWriteCompatExt};

/// How long connecting may take before the test fails.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(10);

/// The client every connection goes through (UI-053, ADR-0271): built in, so there is no
/// driver to install or to choose.
pub const DRIVER: &str = concat!("Seized Schematic ", env!("CARGO_PKG_VERSION"), " (TDS 7.3)");

/// The oldest SQL Server supported (PART-003), SQL Server 2017, by its major version.
pub const OLDEST_SUPPORTED: u32 = 14;

/// A connection to a server.
pub(crate) type Connection = Client<Compat<TcpStream>>;

/// How the connection logs in (AUTO-053 `SqlLogin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Login {
    /// The operating system's login (Windows only).
    #[default]
    Integrated,
    /// A login of the server, with user and password.
    Server,
}

/// Where a database lies and how to log in (PART-001, AUTO-053). A connection string, when
/// given, stands for everything else but a user given next to it, who logs in instead of its own.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct Server {
    /// `host`, `host,port`, `host\instance` or `host\instance,port`.
    pub server: String,
    /// The database (catalog).
    pub catalog: String,
    pub login: Login,
    pub user: String,
    /// Never stored (ADR-0105): held for the session only.
    pub password: String,
    /// An ADO connection string (`SqlFullName`), server login only.
    pub connection_string: String,
}

impl std::fmt::Debug for Server {
    // The password stays out of logs and test output.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Server")
            .field("server", &self.server)
            .field("catalog", &self.catalog)
            .field("login", &self.login)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// The kind of database `create` makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Parts,
    Dictionary,
    /// The lists of project management (PRJ-016, ADR-0260).
    Management,
}

impl Kind {
    /// What the database's `meta` table calls it.
    fn name(self) -> &'static str {
        match self {
            Kind::Parts => "parts",
            Kind::Dictionary => "dictionary",
            Kind::Management => "management",
        }
    }

    fn schema(self) -> &'static str {
        match self {
            Kind::Parts => PARTS_SCHEMA,
            Kind::Dictionary => DICTIONARY_SCHEMA,
            Kind::Management => MANAGEMENT_SCHEMA,
        }
    }
}

/// The schema of a parts database (the file format's tables, ADR-0003).
const PARTS_SCHEMA: &str = "
CREATE TABLE meta ([key] NVARCHAR(200) PRIMARY KEY, value NVARCHAR(MAX) NOT NULL);
CREATE TABLE objects (id BINARY(16) PRIMARY KEY, class NVARCHAR(200) NOT NULL, parent BINARY(16) NULL);
CREATE INDEX objects_class ON objects(class);
CREATE INDEX objects_parent ON objects(parent);
CREATE TABLE props (
    object_id BINARY(16) NOT NULL REFERENCES objects(id) ON DELETE CASCADE,
    [key] NVARCHAR(200) NOT NULL,
    slot INT NOT NULL,
    value NVARCHAR(MAX) NOT NULL,
    PRIMARY KEY (object_id, [key], slot)
);
CREATE INDEX props_key ON props([key]);
CREATE TABLE settings ([key] NVARCHAR(200) PRIMARY KEY, value NVARCHAR(MAX) NOT NULL);
";

/// The schema of a dictionary (the dictionary file's tables, ADR-0091). Words are compared
/// letter by letter, as a file does: most servers would take "PLC" and "plc" for one word.
const DICTIONARY_SCHEMA: &str = "
CREATE TABLE meta ([key] NVARCHAR(200) PRIMARY KEY, value NVARCHAR(MAX) NOT NULL);
CREATE TABLE language (code NVARCHAR(20) COLLATE Latin1_General_100_BIN2 PRIMARY KEY, position INT NOT NULL);
CREATE TABLE keyword (id BIGINT IDENTITY(1,1) PRIMARY KEY, comment NVARCHAR(MAX) NOT NULL DEFAULT '');
CREATE TABLE text (
    keyword BIGINT NOT NULL REFERENCES keyword(id) ON DELETE CASCADE,
    language NVARCHAR(20) COLLATE Latin1_General_100_BIN2 NOT NULL,
    text NVARCHAR(MAX) NOT NULL,
    PRIMARY KEY (keyword, language)
);
CREATE TABLE do_not_translate (word NVARCHAR(450) COLLATE Latin1_General_100_BIN2 PRIMARY KEY);
CREATE TABLE autocorrect (
    word NVARCHAR(450) COLLATE Latin1_General_100_BIN2 PRIMARY KEY,
    replacement NVARCHAR(MAX) NOT NULL
);
";

/// The schema of a project management database. A server compares texts without case by
/// default, but `Plant` and `plant` are two directories on most file servers; 850 characters
/// are the longest key an index takes.
const MANAGEMENT_SCHEMA: &str = "
CREATE TABLE meta ([key] NVARCHAR(200) PRIMARY KEY, value NVARCHAR(MAX) NOT NULL);
CREATE TABLE directories (
    path NVARCHAR(850) COLLATE Latin1_General_100_BIN2 NOT NULL PRIMARY KEY NONCLUSTERED,
    below BIT NOT NULL
);
CREATE TABLE projects (
    path NVARCHAR(850) COLLATE Latin1_General_100_BIN2 NOT NULL PRIMARY KEY NONCLUSTERED,
    directory NVARCHAR(850) COLLATE Latin1_General_100_BIN2 NOT NULL,
    properties NVARCHAR(MAX) NOT NULL
);
";

impl Server {
    /// The client configuration for database `catalog` (empty: the server's default).
    fn config(&self, catalog: &str) -> Result<Config, String> {
        if !self.connection_string.trim().is_empty() {
            if self.login != Login::Server {
                return Err("A connection string needs the server login".into());
            }
            let mut c = Config::from_ado_string(self.connection_string.trim())
                .map_err(|e| format!("The connection string: {e}"))?;
            if !self.user.trim().is_empty() {
                c.authentication(AuthMethod::sql_server(self.user.trim(), &self.password));
            }
            if !catalog.is_empty() {
                c.database(catalog);
            }
            return Ok(c);
        }
        let mut c = Config::new();
        let address = Address::parse(&self.server)?;
        c.host(address.host);
        match address.at {
            At::Port(port) => c.port(port),
            At::Instance(name) => c.instance_name(name),
        }
        if !catalog.is_empty() {
            c.database(catalog);
        }
        match self.login {
            Login::Server => {
                if self.user.trim().is_empty() {
                    return Err("The server login needs a user name".into());
                }
                c.authentication(AuthMethod::sql_server(self.user.trim(), &self.password));
            }
            Login::Integrated => c.authentication(integrated()?),
        }
        // A company server's certificate is usually its own: trusted as the connection's.
        c.trust_cert();
        Ok(c)
    }

    /// Whether nothing is left to enter before connecting to the database.
    pub fn is_complete(&self) -> bool {
        !self.connection_string.trim().is_empty()
            || (!self.server.trim().is_empty()
                && !self.catalog.trim().is_empty()
                && (self.login == Login::Integrated || !self.password.is_empty()))
    }

    /// The connection test (PART-003): the server and its master database answer, the server
    /// is of a supported version, and the database named, if any, is reached.
    pub fn test(&self) -> Result<Tested, String> {
        let catalog = self.catalog.trim().to_string();
        run(async move {
            let mut master = self.connect("master").await?;
            let row = master
                .simple_query(
                    "SELECT CAST(SERVERPROPERTY('ProductVersion') AS NVARCHAR(128)), \
                     CAST(SERVERPROPERTY('Edition') AS NVARCHAR(128))",
                )
                .await
                .map_err(sql)?
                .into_row()
                .await
                .map_err(sql)?
                .ok_or("The server does not tell its version")?;
            let version = row.get::<&str, _>(0).unwrap_or_default().to_string();
            let edition = row.get::<&str, _>(1).unwrap_or_default().to_string();
            check_supported(&version, &edition)?;
            drop(master);
            if !catalog.is_empty() {
                self.connect(&catalog).await?;
            }
            Ok(Tested {
                driver: DRIVER.into(),
                server: format!("{version} {edition}").trim().to_string(),
            })
        })
    }

    /// The databases of the server that the login may open, by name (PART-003), without the
    /// server's own.
    pub fn databases(&self) -> Result<Vec<String>, String> {
        run(async move {
            let mut master = self.connect("master").await?;
            let rows = master
                .simple_query(
                    "SELECT name FROM sys.databases \
                     WHERE database_id > 4 AND HAS_DBACCESS(name) = 1 ORDER BY name",
                )
                .await
                .map_err(sql)?
                .into_first_result()
                .await
                .map_err(sql)?;
            Ok(rows
                .iter()
                .filter_map(|r| r.get::<&str, _>(0))
                .map(str::to_string)
                .collect())
        })
    }

    /// Creates the database (catalog) empty, as `kind` (PART-002, TRN-001); a parts database
    /// gets its root named `name`. Refused when the catalog exists.
    pub fn create(&self, kind: Kind, name: &str) -> Result<(), String> {
        let catalog = self.catalog.trim().to_string();
        if catalog.is_empty() {
            return Err("Name the database to create".into());
        }
        if !valid_identifier(&catalog) {
            return Err(format!("{catalog} cannot name a database"));
        }
        let name = name.to_string();
        run(async move {
            let mut master = self.connect("master").await?;
            let exists = master
                .query("SELECT 1 FROM sys.databases WHERE name = @P1", &[&catalog])
                .await
                .map_err(sql)?
                .into_first_result()
                .await
                .map_err(sql)?;
            if !exists.is_empty() {
                return Err(format!("The database {catalog} exists"));
            }
            master
                .simple_query(format!("CREATE DATABASE [{catalog}]"))
                .await
                .map_err(sql)?
                .into_results()
                .await
                .map_err(sql)?;
            drop(master);
            let mut client = self.connect(&catalog).await?;
            client
                .simple_query(kind.schema())
                .await
                .map_err(sql)?
                .into_results()
                .await
                .map_err(sql)?;
            client
                .execute(
                    "INSERT INTO meta([key], value) VALUES ('kind', @P1), ('schema_version', @P2)",
                    &[&kind.name(), &crate::SCHEMA_VERSION.to_string()],
                )
                .await
                .map_err(sql)?;
            if kind == Kind::Parts {
                write_changes(&mut client, &[Change::Insert(parts::new_database(&name))]).await?;
            }
            Ok(())
        })
    }

    pub(crate) async fn connect(&self, catalog: &str) -> Result<Connection, String> {
        let config = self.config(catalog)?;
        let addr = config.get_addr();
        let connect = async {
            // A named instance without a port is looked up through the SQL Server Browser.
            let tcp = TcpStream::connect_named(&config)
                .await
                .map_err(|e| format!("{addr}: {e}"))?;
            Client::connect(config, tcp.compat_write())
                .await
                .map_err(sql)
        };
        tokio::time::timeout(CONNECT_TIMEOUT, connect)
            .await
            .map_err(|_| format!("{addr}: no answer within {} s", CONNECT_TIMEOUT.as_secs()))?
    }
}

/// A connection kept open between queries (ADR-0183: a configurator data source), with the
/// runtime its network traffic runs on.
pub struct OpenConnection {
    runtime: tokio::runtime::Runtime,
    client: Connection,
}

impl OpenConnection {
    /// Connects to `server` and its database.
    pub fn open(server: &Server) -> Result<OpenConnection, String> {
        let runtime = runtime()?;
        let client = runtime.block_on(server.connect(server.catalog.trim()))?;
        Ok(OpenConnection { runtime, client })
    }

    /// Runs query `sql` and returns its first result set: the column names and the values as
    /// text, none for NULL.
    pub fn query(&mut self, sql_text: &str) -> Result<seized_core::config_source::Table, String> {
        let client = &mut self.client;
        self.runtime.block_on(async move {
            let mut stream = client.simple_query(sql_text).await.map_err(sql)?;
            // Asked of the result, not of its first row: an empty one has columns too.
            let columns = stream.columns().await.map_err(sql)?.unwrap_or_default();
            let columns = columns.iter().map(|c| c.name().to_string()).collect();
            let rows = stream.into_first_result().await.map_err(sql)?;
            let rows = rows
                .into_iter()
                .map(|r| r.into_iter().map(column_text).collect())
                .collect::<Result<_, _>>()?;
            Ok(seized_core::config_source::Table { columns, rows })
        })
    }
}

impl OpenConnection {
    /// Runs `statements` in one transaction: all of them, or none.
    pub fn run_all(&mut self, statements: &[String]) -> Result<(), String> {
        let client = &mut self.client;
        self.runtime.block_on(transaction(client, async |client| {
            for s in statements {
                let results = client.simple_query(s).await.map_err(sql)?;
                results.into_results().await.map_err(sql)?;
            }
            Ok(())
        }))
    }
}

/// What a successful connection test tells (PART-003).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tested {
    pub driver: String,
    /// The server's version and edition.
    pub server: String,
}

/// Refuses a server older than [`OLDEST_SUPPORTED`] (PART-003). Azure SQL reports version 12
/// whatever it runs, so it goes by its edition.
fn check_supported(version: &str, edition: &str) -> Result<(), String> {
    let major: u32 = version
        .split('.')
        .next()
        .and_then(|m| m.parse().ok())
        .ok_or_else(|| format!("The server's version {version} is not understood"))?;
    if major < OLDEST_SUPPORTED && !edition.contains("Azure") {
        return Err(format!(
            "SQL Server {version} is not supported: version {OLDEST_SUPPORTED} (SQL Server 2017) \
             or newer is needed"
        ));
    }
    Ok(())
}

/// How a server is found on its host.
#[derive(Debug, PartialEq, Eq)]
enum At {
    Port(u16),
    /// The instance's port, asked of the host's SQL Server Browser.
    Instance(String),
}

#[derive(Debug, PartialEq, Eq)]
struct Address {
    host: String,
    at: At,
}

impl Address {
    /// `host`, `host,port`, `host\instance` or `host\instance,port`. A port given is used as it
    /// is; without port and instance it is 1433.
    fn parse(server: &str) -> Result<Address, String> {
        let server = server.trim().trim_start_matches("tcp:");
        let (name, port) = match server.split_once(',') {
            Some((n, p)) => {
                let p = p.trim();
                let port = p.parse::<u16>().map_err(|_| format!("{p} is no port"))?;
                (n.trim(), Some(port))
            }
            None => (server, None),
        };
        let (host, instance) = match name.split_once('\\') {
            Some((h, i)) => (h.trim(), i.trim()),
            None => (name, ""),
        };
        if host.is_empty() {
            return Err("Name the server".into());
        }
        let at = match port {
            Some(p) => At::Port(p),
            None if instance.is_empty() => At::Port(1433),
            None => At::Instance(instance.into()),
        };
        Ok(Address {
            host: host.into(),
            at,
        })
    }
}

/// A database name used in a statement: letters, digits, `_`, `-`, `.` and spaces only.
fn valid_identifier(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-' | '.' | ' '))
}

#[cfg(windows)]
fn integrated() -> Result<AuthMethod, String> {
    Ok(AuthMethod::Integrated)
}

#[cfg(not(windows))]
fn integrated() -> Result<AuthMethod, String> {
    Err("The operating system's login is available on Windows only: use the server login".into())
}

/// A SQL Server value as text, none for NULL: dates and times as PostgreSQL writes them.
fn column_text(c: tiberius::ColumnData<'static>) -> Result<Option<String>, String> {
    use tiberius::ColumnData as C;
    use tiberius::time::chrono as time;
    fn converted<T: tiberius::FromSqlOwned + ToString>(
        c: C<'static>,
    ) -> Result<Option<String>, String> {
        Ok(T::from_sql_owned(c).map_err(sql)?.map(|x: T| x.to_string()))
    }
    Ok(match c {
        C::U8(v) => v.map(|x| x.to_string()),
        C::I16(v) => v.map(|x| x.to_string()),
        C::I32(v) => v.map(|x| x.to_string()),
        C::I64(v) => v.map(|x| x.to_string()),
        C::F32(v) => v.map(|x| x.to_string()),
        C::F64(v) => v.map(|x| x.to_string()),
        C::Bit(v) => v.map(|x| x.to_string()),
        C::String(v) => v.map(|x| x.into_owned()),
        C::Guid(v) => v.map(|x| x.to_string()),
        // The client writes a whole number with ".0".
        C::Numeric(v) => v.map(|x| match x.scale() {
            0 => x.value().to_string(),
            _ => x.to_string(),
        }),
        C::Xml(v) => v.map(|x| x.to_string()),
        C::Binary(v) => v.map(|_| "<binary>".to_string()),
        C::Date(_) => converted::<time::NaiveDate>(c)?,
        C::Time(_) => converted::<time::NaiveTime>(c)?,
        C::DateTime(_) | C::SmallDateTime(_) | C::DateTime2(_) => {
            converted::<time::NaiveDateTime>(c)?
        }
        C::DateTimeOffset(_) => converted::<time::DateTime<time::FixedOffset>>(c)?,
    })
}

pub(crate) fn sql(e: tiberius::error::Error) -> String {
    e.to_string()
}

/// Runs `f` to completion on a runtime of its own: the application is synchronous.
pub(crate) fn run<T>(f: impl std::future::Future<Output = Result<T, String>>) -> Result<T, String> {
    runtime()?.block_on(f)
}

fn runtime() -> Result<tokio::runtime::Runtime, String> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())
}

async fn write_changes(
    client: &mut Client<Compat<TcpStream>>,
    changes: &[Change],
) -> Result<(), String> {
    transaction(client, async |client| {
        for c in changes {
            write_change(client, c).await?;
        }
        Ok(())
    })
    .await
}

/// Runs `f` in a transaction of `client`: all it does, or nothing.
async fn transaction(
    client: &mut Client<Compat<TcpStream>>,
    f: impl AsyncFnOnce(&mut Client<Compat<TcpStream>>) -> Result<(), String>,
) -> Result<(), String> {
    let run = async |client: &mut Client<Compat<TcpStream>>, statement: &str| {
        let results = client.simple_query(statement).await.map_err(sql)?;
        results.into_results().await.map_err(sql)
    };
    run(client, "BEGIN TRANSACTION").await?;
    let result = f(client).await;
    let end = if result.is_ok() { "COMMIT" } else { "ROLLBACK" };
    run(client, end).await?;
    result
}

fn json(v: &Value) -> Result<String, String> {
    serde_json::to_string(v).map_err(|e| e.to_string())
}

/// One change, as the file format writes it (ADR-0003).
async fn write_change(client: &mut Client<Compat<TcpStream>>, c: &Change) -> Result<(), String> {
    let idb = |id: ObjectId| id.0.as_bytes().to_vec();
    match c {
        Change::Insert(o) => {
            let parent = o.parent.map(idb);
            client
                .execute(
                    "INSERT INTO objects(id, class, parent) VALUES (@P1, @P2, @P3)",
                    &[&idb(o.id), &o.class, &parent],
                )
                .await
                .map_err(sql)?;
            for (key, slot, value) in o.props.iter() {
                client
                    .execute(
                        "INSERT INTO props(object_id, [key], slot, value) VALUES (@P1, @P2, @P3, @P4)",
                        &[&idb(o.id), &key, &i32::from(slot), &json(value)?],
                    )
                    .await
                    .map_err(sql)?;
            }
        }
        Change::Remove(id) => {
            client
                .execute("DELETE FROM objects WHERE id = @P1", &[&idb(*id)])
                .await
                .map_err(sql)?;
        }
        Change::SetProp {
            id,
            key,
            slot,
            value,
        } => {
            client
                .execute(
                    "DELETE FROM props WHERE object_id = @P1 AND [key] = @P2 AND slot = @P3",
                    &[&idb(*id), &key.as_str(), &i32::from(*slot)],
                )
                .await
                .map_err(sql)?;
            if let Some(v) = value {
                client
                    .execute(
                        "INSERT INTO props(object_id, [key], slot, value) VALUES (@P1, @P2, @P3, @P4)",
                        &[&idb(*id), &key.as_str(), &i32::from(*slot), &json(v)?],
                    )
                    .await
                    .map_err(sql)?;
            }
        }
        Change::SetParent { id, parent } => {
            let parent = parent.map(idb);
            client
                .execute(
                    "UPDATE objects SET parent = @P2 WHERE id = @P1",
                    &[&idb(*id), &parent],
                )
                .await
                .map_err(sql)?;
        }
    }
    Ok(())
}

fn id_from(bytes: &[u8]) -> Result<ObjectId, String> {
    let arr: [u8; 16] = bytes
        .try_into()
        .map_err(|_| "an object id is not 16 bytes".to_string())?;
    Ok(ObjectId(seized_core::uuid::Uuid::from_bytes(arr)))
}

/// A parts database on a server (ADR-0105): loads the document and writes committed units.
pub struct ServerDb {
    server: Server,
}

impl ServerDb {
    pub fn new(server: Server) -> ServerDb {
        ServerDb { server }
    }

    /// The format the database was written in.
    fn version(&self) -> Result<i64, String> {
        let catalog = self.server.catalog.trim().to_string();
        run(async move {
            let mut client = self.server.connect(&catalog).await?;
            let row = client
                .simple_query("SELECT value FROM meta WHERE [key] = 'schema_version'")
                .await
                .map_err(sql)?
                .into_row()
                .await
                .map_err(sql)?;
            row.as_ref()
                .and_then(|r| r.get::<&str, _>(0))
                .and_then(|v| v.parse().ok())
                .ok_or_else(|| format!("{catalog} is not a parts database"))
        })
    }

    /// Every object of the database, as the file format loads it.
    pub fn load(&self) -> Result<Document, String> {
        let catalog = self.server.catalog.trim().to_string();
        run(async move {
            let mut client = self.server.connect(&catalog).await?;
            let mut doc = Document::new();
            let mut rows = client
                .simple_query("SELECT id, class, parent FROM objects")
                .await
                .map_err(sql)?
                .into_row_stream();
            while let Some(r) = rows.try_next().await.map_err(sql)? {
                let id = id_from(r.get::<&[u8], _>(0).ok_or("an object without id")?)?;
                let class = r.get::<&str, _>(1).unwrap_or_default().to_string();
                let parent = r.get::<&[u8], _>(2).map(id_from).transpose()?;
                doc.insert(Object {
                    id,
                    class,
                    parent,
                    props: PropertyBag::default(),
                });
            }
            drop(rows);
            let mut rows = client
                .simple_query("SELECT object_id, [key], slot, value FROM props")
                .await
                .map_err(sql)?
                .into_row_stream();
            while let Some(r) = rows.try_next().await.map_err(sql)? {
                let id = id_from(r.get::<&[u8], _>(0).ok_or("a property without object")?)?;
                let key = r.get::<&str, _>(1).unwrap_or_default().to_string();
                let slot = u16::try_from(r.get::<i32, _>(2).unwrap_or_default())
                    .map_err(|_| format!("a bad slot of {key}"))?;
                let value: Value = serde_json::from_str(r.get::<&str, _>(3).unwrap_or_default())
                    .map_err(|e| format!("property {key} of {id}: {e}"))?;
                doc.get_mut(id)
                    .ok_or_else(|| format!("a property of the missing object {id}"))?
                    .props
                    .insert_raw(&key, slot, value);
            }
            Ok(doc)
        })
    }
}

impl ChangeSink for ServerDb {
    fn persist(&mut self, unit: &Unit<'_>) -> Result<(), SinkError> {
        let catalog = self.server.catalog.trim().to_string();
        let changes = unit.applied;
        run(async move {
            let mut client = self.server.connect(&catalog).await?;
            write_changes(&mut client, changes).await
        })
        .map_err(SinkError::Storage)
    }
}

/// The lists of project management on a server (PRJ-016).
pub(crate) struct ServerLists(pub(crate) Server);

impl ServerLists {
    /// The rows of `query`, once the database is known to be a project management one.
    async fn rows(&self, query: &str) -> Result<Vec<tiberius::Row>, String> {
        let mut client = self.open().await?;
        client
            .simple_query(query)
            .await
            .map_err(sql)?
            .into_first_result()
            .await
            .map_err(sql)
    }

    async fn open(&self) -> Result<Client<Compat<TcpStream>>, String> {
        let catalog = self.0.catalog.trim();
        let mut client = self.0.connect(catalog).await?;
        let kind = client
            .simple_query(
                "IF OBJECT_ID('meta') IS NULL SELECT '' ELSE SELECT value FROM meta WHERE [key] = 'kind'",
            )
            .await
            .map_err(sql)?
            .into_row()
            .await
            .map_err(sql)?;
        let kind = kind.as_ref().and_then(|r| r.get::<&str, _>(0));
        if kind != Some(Kind::Management.name()) {
            return Err(format!("{catalog} is not a project management database"));
        }
        Ok(client)
    }
}

impl crate::management::Lists for ServerLists {
    fn directories(&self) -> crate::Result<Vec<crate::management::Directory>> {
        run(async {
            let rows = self
                .rows("SELECT path, below FROM directories ORDER BY path")
                .await?;
            Ok(rows
                .iter()
                .filter_map(|r| {
                    Some(crate::management::Directory {
                        path: r.get::<&str, _>(0)?.into(),
                        below: r.get(1)?,
                    })
                })
                .collect())
        })
        .map_err(crate::StoreError::Failed)
    }

    fn projects(&self) -> crate::Result<Vec<[String; 3]>> {
        run(async {
            let rows = self
                .rows("SELECT path, directory, properties FROM projects ORDER BY path")
                .await?;
            let text = |r: &tiberius::Row, n: usize| r.get::<&str, _>(n).map(str::to_string);
            Ok(rows
                .iter()
                .filter_map(|r| Some([text(r, 0)?, text(r, 1)?, text(r, 2)?]))
                .collect())
        })
        .map_err(crate::StoreError::Failed)
    }

    fn apply(&mut self, edits: &[crate::management::Edit]) -> crate::Result<()> {
        run(async {
            let mut client = self.open().await?;
            transaction(&mut client, async |client| {
                for e in edits {
                    write_edit(client, e).await?;
                }
                Ok(())
            })
            .await
        })
        .map_err(crate::StoreError::Failed)
    }
}

/// One change of the project management lists.
async fn write_edit(
    client: &mut Client<Compat<TcpStream>>,
    e: &crate::management::Edit,
) -> Result<(), String> {
    use crate::management::Edit;
    // Two users may put the same entry at the same time: the lock is kept to the end of
    // the transaction, so that the second finds the first one's.
    let result = match e {
        Edit::PutDirectory { path, below } => {
            client
                .execute(
                    "UPDATE directories WITH (UPDLOCK, SERIALIZABLE) SET below = @P2 WHERE path = @P1;
                     IF @@ROWCOUNT = 0 INSERT INTO directories(path, below) VALUES (@P1, @P2)",
                    &[path, below],
                )
                .await
        }
        Edit::RemoveDirectory(path) => {
            client
                .execute(
                    "DELETE FROM projects WHERE directory = @P1; DELETE FROM directories WHERE path = @P1",
                    &[path],
                )
                .await
        }
        Edit::PutProject {
            path,
            directory,
            properties,
        } => {
            client
                .execute(
                    "UPDATE projects WITH (UPDLOCK, SERIALIZABLE) SET directory = @P2, properties = @P3 WHERE path = @P1;
                     IF @@ROWCOUNT = 0 INSERT INTO projects(path, directory, properties) VALUES (@P1, @P2, @P3)",
                    &[path, directory, properties],
                )
                .await
        }
        Edit::RemoveProject(path) => {
            client
                .execute("DELETE FROM projects WHERE path = @P1", &[path])
                .await
        }
        Edit::ClearProjects => client.execute("DELETE FROM projects", &[]).await,
    };
    result.map(drop).map_err(sql)
}

/// A parts database session over `server` (ADR-0105), as `PartsDb::open` gives one over a
/// file, and the database's format. One of another format opens for viewing only (NEWS-001).
pub fn open_parts(server: &Server) -> Result<(crate::parts_store::PartsDb, Format), String> {
    let db = ServerDb::new(server.clone());
    let format = Format::of(db.version()?);
    let doc = db.load()?;
    let root = doc
        .of_class(parts::DATABASE_CLASS)
        .find(|o| o.parent.is_none())
        .map(|o| o.id)
        .ok_or_else(|| format!("{} is not a parts database", server.catalog))?;
    let mut session = Session::new(doc, PropertyRegistry::standard())
        .with_sink(Box::new(db))
        .with_rules(Box::new(parts::Stamped::system()));
    session.read_only = format != Format::Current;
    Ok((crate::parts_store::PartsDb { session, root }, format))
}

/// Takes or keeps lease `name` on the database of `server` for `holder`, for `seconds` from now
/// by the server's clock (ADR-0286): whether `holder` has it. It is another's until theirs
/// runs out.
pub fn take_lease(server: &Server, name: &str, holder: &str, seconds: i32) -> Result<bool, String> {
    let catalog = server.catalog.trim().to_string();
    run(async move {
        let mut client = server.connect(&catalog).await?;
        // The value is the holder and when the lease ends, in seconds since 2000. One statement
        // decides, so two who ask at the same time cannot both get it.
        let taken = client
            .execute(
                "DECLARE @now BIGINT = DATEDIFF_BIG(SECOND, '2000-01-01', SYSUTCDATETIME());
                 MERGE meta WITH (HOLDLOCK) AS m USING (SELECT @P1 AS [key]) AS w ON m.[key] = w.[key]
                 WHEN MATCHED AND (LEFT(m.value, CHARINDEX('|', m.value)) = @P2 + '|'
                     OR CAST(SUBSTRING(m.value, CHARINDEX('|', m.value) + 1, 20) AS BIGINT) < @now)
                     THEN UPDATE SET value = CONCAT(@P2, '|', @now + @P3)
                 WHEN NOT MATCHED THEN INSERT ([key], value) VALUES (@P1, CONCAT(@P2, '|', @now + @P3));",
                &[&name, &holder, &seconds],
            )
            .await
            .map_err(sql)?;
        Ok(taken.total() > 0)
    })
}

/// Gives lease `name` of `holder` back before it runs out.
pub fn end_lease(server: &Server, name: &str, holder: &str) -> Result<(), String> {
    let catalog = server.catalog.trim().to_string();
    run(async move {
        let mut client = server.connect(&catalog).await?;
        client
            .execute(
                "DELETE FROM meta WHERE [key] = @P1 AND LEFT(value, CHARINDEX('|', value)) = @P2 + '|'",
                &[&name, &holder],
            )
            .await
            .map(drop)
            .map_err(sql)
    })
}

/// Copies the parts database on `server` as it is into a new file at `path`, the back-up an
/// upgrade keeps (NEWS-001).
fn back_up(server: &Server, path: &std::path::Path) -> Result<(), String> {
    let doc = ServerDb::new(server.clone()).load()?;
    let changes: Vec<Change> = doc.iter().cloned().map(Change::Insert).collect();
    crate::ProjectDb::create(path)
        .and_then(|mut db| db.write(&changes))
        .map_err(|e| e.to_string())
}

/// Upgrades the parts database on `server` to this program's format (NEWS-001), after copying
/// it into the file `backup`.
pub fn upgrade_parts(server: &Server, backup: &std::path::Path) -> Result<(), String> {
    let catalog = server.catalog.trim().to_string();
    let version = ServerDb::new(server.clone()).version()?;
    if Format::of(version) != Format::Older {
        return Err(format!("{catalog} needs no upgrade"));
    }
    back_up(server, backup)?;
    run(async move {
        let mut client = server.connect(&catalog).await?;
        // The tables a server database has are the same in every format so far: what later
        // formats added serves multi-user editing of files (ADR-0095). Only the version
        // changes, and only if nobody else upgraded it meanwhile.
        let done = client
            .execute(
                "UPDATE meta SET value = @P1 WHERE [key] = 'schema_version' AND value = @P2",
                &[&crate::SCHEMA_VERSION.to_string(), &version.to_string()],
            )
            .await
            .map_err(sql)?;
        if done.total() == 0 {
            return Err(format!("{catalog} was changed meanwhile: open it again"));
        }
        Ok(())
    })
}

/// Database `name` on the server `SEIZED_TEST_SQL_SERVER` names, an ADO connection string with
/// user and password. A test makes the database and leaves it there; without a server it does
/// nothing (ADR-0313).
#[cfg(test)]
pub(crate) fn test_server(name: &str) -> Option<Server> {
    let connection_string = std::env::var("SEIZED_TEST_SQL_SERVER").ok()?;
    Some(Server {
        catalog: format!("{name}_{}", std::process::id()),
        login: Login::Server,
        connection_string,
        ..Server::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// PART-001, PART-002, PART-003 and NEWS-001 against a real server.
    #[test]
    fn a_parts_database_on_a_server_keeps_its_parts() {
        let Some(server) = test_server("Parts") else {
            return;
        };
        assert!(server.test().is_err(), "no database yet");
        server.create(Kind::Parts, "Company").unwrap();
        assert!(server.create(Kind::Parts, "Again").is_err());
        assert!(server.test().unwrap().server.contains("Edition"));
        assert!(server.databases().unwrap().contains(&server.catalog));

        let (mut db, format) = open_parts(&server).unwrap();
        assert_eq!((format, db.name()), (Format::Current, "Company".into()));
        let (id, c) = parts::new_part(&db.session.doc, db.root, "SIE.3RT2015", "1").unwrap();
        db.session.commit("part", vec![c]).unwrap();
        let (_, c) = parts::new_part(&db.session.doc, db.root, "GONE", "").unwrap();
        db.session.commit("part", vec![c]).unwrap();
        let text = "Schütz 3-polig, Контактор, 接触器 '\"; {}".to_string();
        let set = |key: &str, v: &str| Change::set(id, key, Value::Text(v.into()));
        db.session
            .commit("texts", vec![set("part.type_number", &text)])
            .unwrap();
        db.session
            .commit("again", vec![set("part.order_number", "1")])
            .unwrap();
        db.session.undo().unwrap();
        let gone = parts::find(&db.session.doc, "GONE", "").unwrap().id;
        let remove = seized_core::command::remove_subtree(&db.session.doc, gone);
        db.session.commit("remove", remove).unwrap();
        let same = |doc: &Document| {
            assert_eq!(doc.iter().count(), db.session.doc.iter().count());
            for o in db.session.doc.iter() {
                assert_eq!(doc.get(o.id), Some(o));
            }
        };
        same(&open_parts(&server).unwrap().0.session.doc);
        let p = db.session.doc.get(id).unwrap();
        assert_eq!(p.text("part.type_number"), text);

        // An older format is viewed as it is, or upgraded with a back-up.
        OpenConnection::open(&server)
            .unwrap()
            .query("UPDATE meta SET value = '1' WHERE [key] = 'schema_version'")
            .unwrap();
        let (old, format) = open_parts(&server).unwrap();
        assert_eq!(format, Format::Older);
        assert!(old.session.read_only);
        let tmp = tempfile::tempdir().unwrap();
        let backup = tmp.path().join("Parts.db");
        upgrade_parts(&server, &backup).unwrap();
        assert_eq!(open_parts(&server).unwrap().1, Format::Current);
        same(
            &crate::ProjectDb::open(&backup, true)
                .unwrap()
                .load()
                .unwrap(),
        );
        assert!(upgrade_parts(&server, &backup).is_err());

        let stranger = Server {
            user: "nobody".into(),
            password: "wrong".into(),
            ..server
        };
        assert!(stranger.test().is_err(), "the login given counts");
    }

    #[test]
    fn server_names_split_into_host_and_port_or_instance() {
        let at = |server: &str| Address::parse(server).unwrap().at;
        assert_eq!(Address::parse("db01").unwrap().host, "db01");
        assert_eq!(at("db01"), At::Port(1433));
        assert_eq!(at("tcp:db01,1450"), At::Port(1450));
        assert_eq!(at(r"db01\PARTS,1450"), At::Port(1450), "a port given holds");
        assert_eq!(at(r"db01\PARTS"), At::Instance("PARTS".into()));
        assert_eq!(Address::parse(r"db01\PARTS").unwrap().host, "db01");
        assert!(Address::parse("db01,x").is_err());
        assert!(Address::parse(" ").is_err());
        assert!(Address::parse(r"\PARTS").is_err());
        assert!(valid_identifier("Parts 2026"));
        assert!(!valid_identifier("x]; DROP DATABASE y; --"));
    }

    #[test]
    fn a_named_instance_is_asked_of_the_browser_on_its_host() {
        let s = Server {
            server: r"db01\PARTS".into(),
            login: Login::Server,
            user: "sa".into(),
            ..Server::default()
        };
        assert_eq!(
            s.config("").unwrap().get_addr(),
            "db01:1434",
            "the browser's port"
        );
    }

    #[test]
    fn servers_older_than_the_oldest_supported_are_refused() {
        // PART-003: only versions declared as supported.
        assert!(check_supported("13.0.7000.253", "Standard Edition").is_err());
        assert!(check_supported("14.0.1000.169", "Express Edition").is_ok());
        assert!(check_supported("16.0.1000.6", "Developer Edition").is_ok());
        assert!(check_supported("12.0.2000.8", "SQL Azure").is_ok());
        assert!(check_supported("", "").is_err());
    }

    #[test]
    fn logins_are_checked_before_connecting_and_the_password_is_not_shown() {
        let s = Server {
            server: "db01".into(),
            login: Login::Server,
            password: "secret".into(),
            ..Server::default()
        };
        assert!(s.config("").unwrap_err().contains("user name"));
        let with_string = Server {
            connection_string: "server=tcp:db01,1433;user=sa;password=x".into(),
            login: Login::Integrated,
            ..Server::default()
        };
        assert!(
            with_string.config("").is_err(),
            "a connection string is server login only"
        );
        assert!(!format!("{s:?}").contains("secret"));
        #[cfg(not(windows))]
        assert!(
            Server {
                server: "db01".into(),
                ..Server::default()
            }
            .config("")
            .unwrap_err()
            .contains("Windows")
        );
    }

    #[test]
    fn an_unreachable_server_fails_the_connection_test() {
        // Port 1 on this machine: nothing answers, so the test fails with the address.
        let s = Server {
            server: "127.0.0.1,1".into(),
            catalog: "Parts".into(),
            login: Login::Server,
            user: "sa".into(),
            password: "wrong".into(),
            connection_string: String::new(),
        };
        let e = s.test().unwrap_err();
        assert!(e.contains("127.0.0.1"), "{e}");
    }
}
