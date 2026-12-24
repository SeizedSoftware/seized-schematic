//! The machine documentation store (T14.31, ADR-0305; spec CLD-051 to CLD-059): what belongs to
//! a machine or plant, in locations, documentations, folders and files, found by the QR code on
//! its enclosure. Here: who sees and changes a documentation, its details and its places.

pub(crate) mod codes;
pub(crate) mod copies;
pub(crate) mod files;
pub(crate) mod projects;
pub(crate) mod sending;

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use axum::extract::{Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud_access::Role;
use seized_core::cloud_accounts::Product;
use seized_core::documentation::{Documentation, Documentations, Location, Plate};
use serde::{Deserialize, Serialize};

use crate::storage::{bad, check_name, collect, not_found};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS doc_locations (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    parent TEXT REFERENCES doc_locations(id) ON DELETE CASCADE, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS documentations (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, location TEXT REFERENCES doc_locations(id),
    owner TEXT NOT NULL REFERENCES accounts(id), created INTEGER NOT NULL,
    modified INTEGER NOT NULL,
    -- What its QR code says; a copy sent with the sticker takes it along.
    code TEXT NOT NULL UNIQUE,
    information TEXT NOT NULL DEFAULT '{}', sticker TEXT NOT NULL DEFAULT '[]');
CREATE TABLE IF NOT EXISTS doc_shares (
    documentation TEXT NOT NULL REFERENCES documentations(id) ON DELETE CASCADE,
    account TEXT NOT NULL REFERENCES accounts(id), PRIMARY KEY (documentation, account));
CREATE TABLE IF NOT EXISTS doc_enclosures (
    id TEXT PRIMARY KEY,
    documentation TEXT NOT NULL REFERENCES documentations(id) ON DELETE CASCADE,
    series TEXT NOT NULL, part TEXT NOT NULL, serial TEXT NOT NULL,
    -- All the code on the type plate says, where one was read.
    code TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS doc_components (
    id TEXT PRIMARY KEY,
    enclosure TEXT NOT NULL REFERENCES doc_enclosures(id) ON DELETE CASCADE,
    series TEXT NOT NULL, part TEXT NOT NULL, serial TEXT NOT NULL,
    code TEXT NOT NULL DEFAULT '');
CREATE TABLE IF NOT EXISTS doc_folders (
    id TEXT PRIMARY KEY,
    documentation TEXT NOT NULL REFERENCES documentations(id) ON DELETE CASCADE,
    parent TEXT REFERENCES doc_folders(id) ON DELETE CASCADE, name TEXT NOT NULL);
-- What files hold: a file of its own each, but one for all files of the same project.
CREATE TABLE IF NOT EXISTS doc_contents (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    project TEXT,
    -- The project in data management; it can be deleted there, and is made again.
    item TEXT);
CREATE TABLE IF NOT EXISTS doc_versions (
    content TEXT NOT NULL REFERENCES doc_contents(id) ON DELETE CASCADE,
    number INTEGER NOT NULL, sha256 TEXT NOT NULL, size INTEGER NOT NULL,
    author TEXT NOT NULL REFERENCES accounts(id), created INTEGER NOT NULL,
    PRIMARY KEY (content, number));
CREATE TABLE IF NOT EXISTS doc_files (
    id TEXT PRIMARY KEY,
    documentation TEXT NOT NULL REFERENCES documentations(id) ON DELETE CASCADE,
    folder TEXT REFERENCES doc_folders(id) ON DELETE CASCADE, name TEXT NOT NULL,
    content TEXT NOT NULL REFERENCES doc_contents(id));
CREATE INDEX IF NOT EXISTS doc_files_content ON doc_files (content);
CREATE TABLE IF NOT EXISTS doc_comments (
    id INTEGER PRIMARY KEY, file TEXT NOT NULL REFERENCES doc_files(id) ON DELETE CASCADE,
    author TEXT NOT NULL REFERENCES accounts(id), at INTEGER NOT NULL, text TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS doc_activities (
    id INTEGER PRIMARY KEY,
    documentation TEXT NOT NULL REFERENCES documentations(id) ON DELETE CASCADE,
    author TEXT NOT NULL REFERENCES accounts(id), at INTEGER NOT NULL, kind TEXT NOT NULL,
    detail TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS doc_templates (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, description TEXT NOT NULL, folders TEXT NOT NULL,
    UNIQUE (organization, name));
CREATE TABLE IF NOT EXISTS doc_sendings (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    documentation TEXT NOT NULL, sender TEXT NOT NULL REFERENCES accounts(id),
    email TEXT NOT NULL, message TEXT NOT NULL, sent INTEGER NOT NULL,
    until INTEGER NOT NULL,
    -- The code, where the sticker goes along.
    code TEXT, copy TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS doc_sent_files (
    sending TEXT NOT NULL REFERENCES doc_sendings(id) ON DELETE CASCADE, sha256 TEXT NOT NULL);
";

/// The most of anything one documentation, location or organization lists.
const MOST: i64 = 10_000;

/// Activities kept for a documentation.
const ACTIVITIES: i64 = 100;

/// A documentation the caller sees.
pub(crate) struct Doc {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) location: Option<String>,
    pub(crate) owner: String,
    pub(crate) created: i64,
    pub(crate) modified: i64,
    pub(crate) code: String,
    pub(crate) information: Information,
    pub(crate) sticker: Vec<String>,
}

/// Which documentations `d` account `?2` with role `?3` of organization `?1` sees (CLD-051): an
/// administrator all, a designer their own and shared ones, everybody else the shared ones.
const SEEN: &str = "d.organization = ?1 AND (?3 = 'admin' OR (?3 = 'designer' AND d.owner = ?2)
    OR EXISTS (SELECT 1 FROM doc_shares s WHERE s.documentation = d.id AND s.account = ?2))";

fn role_text(role: Role) -> &'static str {
    match role {
        Role::Admin => "admin",
        Role::Designer => "designer",
        Role::User | Role::Guest => "other",
    }
}

fn from_json<T: serde::de::DeserializeOwned + Default>(text: &str) -> T {
    serde_json::from_str(text).unwrap_or_default()
}

pub(crate) fn to_json<T: Serialize>(value: &T) -> Result<String, ApiError> {
    serde_json::to_string(value).map_err(internal)
}

/// The documentations the caller sees for which `more` holds (on `d`, with the value `?4`).
pub(crate) fn seen_where(
    c: &Connection,
    who: &Caller,
    more: &str,
    value: &dyn rusqlite::ToSql,
) -> Result<Vec<Doc>, ApiError> {
    c.prepare(&format!(
        "SELECT d.id, d.name, d.location, d.owner, d.created, d.modified, d.code, d.information,
                d.sticker
         FROM documentations d WHERE {SEEN} AND {more} ORDER BY d.name COLLATE NOCASE, d.id"
    ))
    .and_then(|mut q| {
        q.query_map(
            params![who.organization, who.account.id, role_text(who.role), value],
            |r| {
                Ok(Doc {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    location: r.get(2)?,
                    owner: r.get(3)?,
                    created: r.get(4)?,
                    modified: r.get(5)?,
                    code: r.get(6)?,
                    information: from_json(&r.get::<_, String>(7)?),
                    sticker: from_json(&r.get::<_, String>(8)?),
                })
            },
        )?
        .collect()
    })
    .map_err(internal)
}

/// Documentation `id`; one the caller may not see answers as missing.
pub(crate) fn seen(c: &Connection, who: &Caller, id: &str) -> Result<Doc, ApiError> {
    seen_where(c, who, "d.id = ?4", &id)?
        .pop()
        .ok_or_else(|| not_found("No such documentation"))
}

/// Administrators and designers change what they see (CLD-051).
pub(crate) fn must_change(who: &Caller) -> Result<(), ApiError> {
    if who.role < Role::Designer {
        return Err(forbidden("change documentations"));
    }
    Ok(())
}

/// Documentation `id`, for somebody who may change it.
pub(crate) fn changed(c: &Connection, who: &Caller, id: &str) -> Result<Doc, ApiError> {
    must_change(who)?;
    seen(c, who, id)
}

/// What happened to a documentation (CLD-053), shown by the page in its reader's language.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(crate) enum What {
    Created,
    Renamed,
    Moved,
    Information,
    EnclosureAdded,
    EnclosureRemoved,
    ComponentAdded,
    ComponentRemoved,
    FolderAdded,
    FolderChanged,
    FolderDeleted,
    FileAdded,
    FileMoved,
    FileDeleted,
    VersionAdded,
    VersionDeleted,
    Commented,
    Shared,
    Unshared,
    Sent,
    Recalled,
    Received,
    /// Somebody took over a copy that had the sticker: this one has a new code.
    CodeReplaced,
}

/// Notes that the caller did `what` to documentation `id`.
pub(crate) fn note(
    c: &Connection,
    author: &str,
    id: &str,
    what: What,
    detail: &str,
) -> Result<(), ApiError> {
    let t = now();
    c.execute(
        "INSERT INTO doc_activities (documentation, author, at, kind, detail)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![id, author, t, format!("{what:?}"), detail],
    )
    .and_then(|_| {
        c.execute(
            "DELETE FROM doc_activities WHERE documentation = ?1 AND id NOT IN (
                 SELECT id FROM doc_activities WHERE documentation = ?1
                 ORDER BY id DESC LIMIT ?2)",
            params![id, ACTIVITIES],
        )
    })
    .and_then(|_| {
        c.execute(
            "UPDATE documentations SET modified = ?2 WHERE id = ?1",
            params![id, t],
        )
    })
    .map(drop)
    .map_err(internal)
}

/// Refuses more than `most` rows of what `sql` counts for `of`.
pub(crate) fn at_most(c: &Connection, sql: &str, of: &str, most: i64) -> Result<(), ApiError> {
    let n: i64 = c
        .query_row(sql, params![of], |r| r.get(0))
        .map_err(internal)?;
    if n >= most {
        return Err(bad(format!("There are {most} already, which is the most")));
    }
    Ok(())
}

pub(crate) fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// A text of one line and at most `most` characters.
fn line(text: &str, most: usize) -> Result<String, ApiError> {
    let t = text.trim();
    if t.chars().count() > most || t.chars().any(char::is_control) {
        return Err(bad(format!("{t:?} is too long or has line breaks")));
    }
    Ok(t.to_string())
}

/// What the kind of a custom field holds (CLD-053).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum FieldKind {
    #[default]
    Text,
    Number,
    Date,
    /// An address on the web.
    Address,
}

/// A field somebody added to the machine information.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Field {
    name: String,
    kind: FieldKind,
    value: String,
}

/// The general machine information (CLD-053). Dates are `YYYY-MM-DD`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Information {
    contacts: String,
    delivered: String,
    installed: String,
    operated: String,
    fields: Vec<Field>,
}

fn date(text: &str) -> Result<String, ApiError> {
    let t = text.trim();
    if t.is_empty() || seized_core::documentation::is_date(t) {
        return Ok(t.to_string());
    }
    Err(bad(format!("{t:?} is no date")))
}

impl Information {
    pub(crate) fn checked(self) -> Result<Information, ApiError> {
        if self.fields.len() > 100 {
            return Err(bad("There are 100 already, which is the most"));
        }
        let mut names = BTreeSet::new();
        let fields = self
            .fields
            .into_iter()
            .map(|f| {
                let name = line(&f.name, 100)?;
                if name.is_empty() || !names.insert(name.clone()) {
                    return Err(bad("Every field needs a name of its own"));
                }
                let value = match f.kind {
                    FieldKind::Date => date(&f.value)?,
                    _ => line(&f.value, 1000)?,
                };
                let fits = value.is_empty()
                    || match f.kind {
                        FieldKind::Text | FieldKind::Date => true,
                        FieldKind::Number => value.parse::<f64>().is_ok_and(f64::is_finite),
                        FieldKind::Address => {
                            value.starts_with("https://") || value.starts_with("http://")
                        }
                    };
                if !fits {
                    return Err(bad(format!("{value:?} does not fit {name}")));
                }
                Ok(Field {
                    name,
                    kind: f.kind,
                    value,
                })
            })
            .collect::<Result<_, _>>()?;
        if self.contacts.chars().count() > 2000 {
            return Err(bad("The contacts are too long"));
        }
        Ok(Information {
            contacts: self.contacts.trim().to_string(),
            delivered: date(&self.delivered)?,
            installed: date(&self.installed)?,
            operated: date(&self.operated)?,
            fields,
        })
    }

    /// The value of the item called `key` on a sticker: a general one by its key, one somebody
    /// added as `field:` and its name.
    fn item(&self, key: &str) -> Option<&str> {
        let value = match key {
            "contacts" => &self.contacts,
            "delivered" => &self.delivered,
            "installed" => &self.installed,
            "operated" => &self.operated,
            _ => {
                let name = key.strip_prefix("field:")?;
                &self.fields.iter().find(|f| f.name == name)?.value
            }
        };
        (!value.is_empty()).then_some(value.as_str())
    }
}

/// A checked type plate; something must be on it.
pub(crate) fn plate(p: Plate) -> Result<Plate, ApiError> {
    let p = Plate {
        series: line(&p.series, 200)?,
        part: line(&p.part, 200)?,
        serial: line(&p.serial, 200)?,
        code: line(&p.code, 2000)?,
    };
    if p.part.is_empty() && p.serial.is_empty() {
        return Err(bad("A part number or a serial number is needed"));
    }
    Ok(p)
}

/// The names of the locations above and at each location of `org`, by its id.
fn places(c: &Connection, org: &str) -> Result<BTreeMap<String, Location>, ApiError> {
    let rows: Vec<Location> = c
        .prepare("SELECT id, parent, name FROM doc_locations WHERE organization = ?1")
        .and_then(|mut q| {
            q.query_map(params![org], |r| {
                Ok(Location {
                    id: r.get(0)?,
                    parent: r.get(1)?,
                    name: r.get(2)?,
                })
            })?
            .collect()
        })
        .map_err(internal)?;
    Ok(rows.into_iter().map(|l| (l.id.clone(), l)).collect())
}

/// Location `id` and those above it, the outermost last.
fn chain<'a>(all: &'a BTreeMap<String, Location>, id: Option<&str>) -> Vec<&'a Location> {
    let mut out = Vec::new();
    let mut at = id.and_then(|i| all.get(i));
    while let Some(l) = at.filter(|_| out.len() < 100) {
        out.push(l);
        at = l.parent.as_deref().and_then(|p| all.get(p));
    }
    out
}

fn names_of(c: &Connection, org: &str) -> Result<BTreeMap<String, String>, ApiError> {
    c.prepare("SELECT id, name FROM accounts WHERE organization = ?1")
        .and_then(|mut q| {
            q.query_map(params![org], |r| Ok((r.get(0)?, r.get(1)?)))?
                .collect()
        })
        .map_err(internal)
}

fn rows_of(
    c: &Connection,
    who: &Caller,
    docs: Vec<Doc>,
    all: &BTreeMap<String, Location>,
) -> Result<Vec<Documentation>, ApiError> {
    let names = names_of(c, &who.organization)?;
    Ok(docs
        .into_iter()
        .map(|d| {
            let mut place: Vec<String> = chain(all, d.location.as_deref())
                .iter()
                .map(|l| l.name.clone())
                .collect();
            place.reverse();
            Documentation {
                place,
                mine: d.owner == who.account.id,
                owner: names.get(&d.owner).cloned().unwrap_or_default(),
                id: d.id,
                name: d.name,
                location: d.location,
                created: d.created,
                modified: d.modified,
            }
        })
        .collect())
}

/// `GET /documentations`: what the caller sees, with the locations: all for those who change
/// them, else those that lead to what they see.
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Documentations>, ApiError> {
    with(s, h, |c, who| {
        let all = places(c, &who.organization)?;
        let docs = seen_where(c, &who, "?4", &true)?;
        let change = who.role >= Role::Designer;
        let mut shown: BTreeSet<&str> = BTreeSet::new();
        for d in &docs {
            shown.extend(chain(&all, d.location.as_deref()).iter().map(|l| &*l.id));
        }
        let mut locations: Vec<Location> = all
            .values()
            .filter(|l| change || shown.contains(&*l.id))
            .cloned()
            .collect();
        locations.sort_by_key(|l| l.name.to_lowercase());
        Ok(axum::Json(Documentations {
            documentations: rows_of(c, &who, docs, &all)?,
            locations,
            may_change: change,
            may_read: who.role >= Role::User,
        }))
    })
    .await
}

/// Location `id` of the caller's organization, when there is one to name.
pub(crate) fn check_location(
    c: &Connection,
    who: &Caller,
    id: Option<&str>,
) -> Result<(), ApiError> {
    let Some(id) = id else {
        return Ok(());
    };
    let there: bool = c
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM doc_locations WHERE id = ?1 AND organization = ?2)",
            params![id, who.organization],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if there {
        Ok(())
    } else {
        Err(not_found("No such location"))
    }
}

/// What a new documentation is made of (CLD-054).
#[derive(Deserialize)]
pub(crate) struct NewDocumentation {
    name: String,
    enclosure: Plate,
    #[serde(default)]
    location: Option<String>,
    #[serde(default)]
    template: Option<String>,
}

/// Adds a documentation of the caller's: its id.
pub(crate) fn add(
    c: &Connection,
    who: &Caller,
    name: &str,
    location: Option<&str>,
    code: Option<&str>,
) -> Result<String, ApiError> {
    must_change(who)?;
    check_location(c, who, location)?;
    at_most(
        c,
        "SELECT COUNT(*) FROM documentations WHERE organization = ?1",
        &who.organization,
        MOST,
    )?;
    let id = new_id();
    let t = now();
    c.execute(
        "INSERT INTO documentations (id, organization, name, location, owner, created, modified,
         code) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?6, ?7)",
        params![
            id,
            who.organization,
            check_name(name)?,
            location,
            who.account.id,
            t,
            code.map_or_else(new_id, str::to_string)
        ],
    )
    .map_err(internal)?;
    Ok(id)
}

/// Links enclosure `p` to documentation `id`: the enclosure's id.
pub(crate) fn add_enclosure(c: &Connection, id: &str, p: Plate) -> Result<String, ApiError> {
    at_most(
        c,
        "SELECT COUNT(*) FROM doc_enclosures WHERE documentation = ?1",
        id,
        1000,
    )?;
    let p = plate(p)?;
    let new = new_id();
    c.execute(
        "INSERT INTO doc_enclosures (id, documentation, series, part, serial, code)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![new, id, p.series, p.part, p.serial, p.code],
    )
    .map_err(internal)?;
    Ok(new)
}

/// Lists component `p` under enclosure `enclosure`: its id.
pub(crate) fn add_component(c: &Connection, enclosure: &str, p: Plate) -> Result<String, ApiError> {
    at_most(
        c,
        "SELECT COUNT(*) FROM doc_components WHERE enclosure = ?1",
        enclosure,
        MOST,
    )?;
    let p = plate(p)?;
    let new = new_id();
    c.execute(
        "INSERT INTO doc_components (id, enclosure, series, part, serial, code)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![new, enclosure, p.series, p.part, p.serial, p.code],
    )
    .map_err(internal)?;
    Ok(new)
}

/// `POST /documentations`: registers an enclosure with a new documentation (CLD-054).
pub(crate) async fn create(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewDocumentation>,
) -> Result<(StatusCode, axum::Json<Details>), ApiError> {
    let url = s.url.clone();
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let id = add(&tx, &who, &n.name, n.location.as_deref(), None)?;
        add_enclosure(&tx, &id, n.enclosure)?;
        if let Some(t) = &n.template {
            files::add_tree(&tx, &id, None, &template(&tx, &who, t)?.folders)?;
        }
        note(&tx, &who.account.id, &id, What::Created, "")?;
        let shown = details_of(&tx, &who, &id, &url)?;
        tx.commit().map_err(internal)?;
        Ok((StatusCode::CREATED, axum::Json(shown)))
    })
    .await
}

#[derive(Serialize)]
struct Enclosure {
    id: String,
    #[serde(flatten)]
    plate: Plate,
    components: Vec<Component>,
}

#[derive(Serialize)]
struct Component {
    id: String,
    #[serde(flatten)]
    plate: Plate,
}

#[derive(Serialize)]
struct Activity {
    author: String,
    at: i64,
    kind: String,
    detail: String,
}

/// One thing beside the code on a sticker.
#[derive(Serialize)]
struct StickerItem {
    key: String,
    value: String,
}

/// Everything about a documentation (CLD-053).
#[derive(Serialize)]
pub(crate) struct Details {
    #[serde(flatten)]
    row: Documentation,
    information: Information,
    enclosures: Vec<Enclosure>,
    activities: Vec<Activity>,
    folders: Vec<files::Folder>,
    files: Vec<files::File>,
    /// What its QR code opens, and the code itself.
    link: String,
    qr: String,
    sticker: Vec<StickerItem>,
}

pub(crate) fn plates(
    c: &Connection,
    table: &str,
    of: &str,
    id: &str,
) -> Result<Vec<(String, Plate)>, ApiError> {
    c.prepare(&format!(
        "SELECT id, series, part, serial, code FROM {table} WHERE {of} = ?1 ORDER BY rowid"
    ))
    .and_then(|mut q| {
        q.query_map(params![id], |r| {
            let plate = Plate {
                series: r.get(1)?,
                part: r.get(2)?,
                serial: r.get(3)?,
                code: r.get(4)?,
            };
            Ok((r.get(0)?, plate))
        })?
        .collect()
    })
    .map_err(internal)
}

/// What code `code` of a documentation leads to.
pub(crate) fn link(url: &str, code: &str) -> String {
    format!("{url}/documentation/#code={code}")
}

pub(crate) fn details_of(
    c: &Connection,
    who: &Caller,
    id: &str,
    url: &str,
) -> Result<Details, ApiError> {
    let d = seen(c, who, id)?;
    let enclosures = plates(c, "doc_enclosures", "documentation", id)?
        .into_iter()
        .map(|(id, plate)| {
            let components = plates(c, "doc_components", "enclosure", &id)?
                .into_iter()
                .map(|(id, plate)| Component { id, plate })
                .collect();
            Ok(Enclosure {
                id,
                plate,
                components,
            })
        })
        .collect::<Result<_, ApiError>>()?;
    let activities = c
        .prepare(
            "SELECT a.name, v.at, v.kind, v.detail FROM doc_activities v
             JOIN accounts a ON a.id = v.author WHERE v.documentation = ?1 ORDER BY v.id DESC",
        )
        .and_then(|mut q| {
            q.query_map(params![id], |r| {
                Ok(Activity {
                    author: r.get(0)?,
                    at: r.get(1)?,
                    kind: r.get(2)?,
                    detail: r.get(3)?,
                })
            })?
            .collect()
        })
        .map_err(internal)?;
    let link = link(url, &d.code);
    let sticker = d
        .sticker
        .iter()
        .filter_map(|key| {
            Some(StickerItem {
                key: key.clone(),
                value: d.information.item(key)?.to_string(),
            })
        })
        .collect();
    Ok(Details {
        information: d.information.clone(),
        enclosures,
        activities,
        folders: files::folders(c, id)?,
        files: files::list(c, id)?,
        qr: codes::svg(&link)?,
        link,
        sticker,
        row: rows_of(c, who, vec![d], &places(c, &who.organization)?)?
            .pop()
            .ok_or_else(|| not_found("No such documentation"))?,
    })
}

/// `GET /documentations/{id}`: its details (CLD-053).
pub(crate) async fn details(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Details>, ApiError> {
    let url = s.url.clone();
    with(s, h, move |c, who| {
        details_of(c, &who, &id, &url).map(axum::Json)
    })
    .await
}

/// Runs `f` for documentation `id` in a transaction, for somebody who may change it, and
/// answers with its new details. What `f` gives are hashes of files that may have gone.
pub(crate) async fn change(
    s: AppState,
    h: HeaderMap,
    id: String,
    f: impl FnOnce(&Connection, &Caller, &Doc) -> Result<Vec<String>, ApiError> + Send + 'static,
) -> Result<axum::Json<Details>, ApiError> {
    let (dir, url) = (s.dir.clone(), s.url.clone());
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let d = changed(&tx, &who, &id)?;
        let gone = f(&tx, &who, &d)?;
        let shown = details_of(&tx, &who, &id, &url)?;
        tx.commit().map_err(internal)?;
        for sha in gone {
            collect(c, &dir, &sha)?;
        }
        Ok(axum::Json(shown))
    })
    .await
}

/// A new name and place.
#[derive(Deserialize)]
pub(crate) struct Place {
    name: String,
    location: Option<String>,
}

/// `PUT /documentations/{id}`: renames it and moves it to another location (CLD-055).
pub(crate) async fn update(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(p): axum::Json<Place>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let name = check_name(&p.name)?;
        check_location(c, who, p.location.as_deref())?;
        c.execute(
            "UPDATE documentations SET name = ?2, location = ?3 WHERE id = ?1",
            params![d.id, name, p.location],
        )
        .map_err(internal)?;
        if name != d.name {
            note(c, &who.account.id, &d.id, What::Renamed, name)?;
        }
        if p.location != d.location {
            note(c, &who.account.id, &d.id, What::Moved, "")?;
        }
        Ok(Vec::new())
    })
    .await
}

/// Deletes documentation `id`: the hashes of the files that may have gone.
fn remove(c: &Connection, id: &str) -> Result<Vec<String>, ApiError> {
    let contents = files::contents(c, "documentation = ?1", id)?;
    c.execute("DELETE FROM documentations WHERE id = ?1", params![id])
        .map_err(internal)?;
    projects::release(c, contents)
}

/// `DELETE /documentations/{id}`: for good (CLD-055).
pub(crate) async fn delete(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    delete_all(s, h, move |c, who| changed(c, who, &id).map(|d| vec![d.id])).await
}

/// Deletes the documentations `which` finds, in one transaction.
async fn delete_all(
    s: AppState,
    h: HeaderMap,
    which: impl FnOnce(&Connection, &Caller) -> Result<Vec<String>, ApiError> + Send + 'static,
) -> Result<StatusCode, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        let mut gone = Vec::new();
        for id in which(&tx, &who)? {
            gone.append(&mut remove(&tx, &id)?);
        }
        tx.commit().map_err(internal)?;
        collect_all(c, &dir, gone)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

pub(crate) fn collect_all(c: &Connection, dir: &Path, gone: Vec<String>) -> Result<(), ApiError> {
    gone.iter().try_for_each(|sha| collect(c, dir, sha))
}

/// `PUT /documentations/{id}/information` (CLD-053).
pub(crate) async fn inform(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(i): axum::Json<Information>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        c.execute(
            "UPDATE documentations SET information = ?2 WHERE id = ?1",
            params![d.id, to_json(&i.checked()?)?],
        )
        .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::Information, "")?;
        Ok(Vec::new())
    })
    .await
}

/// `PUT /documentations/{id}/sticker`: up to two items of the machine information beside the
/// code (CLD-052).
pub(crate) async fn sticker(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(keys): axum::Json<Vec<String>>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, _, d| {
        if keys.len() > 2 {
            return Err(bad("A sticker has room for two items"));
        }
        if let Some(k) = keys.iter().find(|k| d.information.item(k).is_none()) {
            return Err(bad(format!("There is nothing in {k:?}")));
        }
        c.execute(
            "UPDATE documentations SET sticker = ?2 WHERE id = ?1",
            params![d.id, to_json(&keys)?],
        )
        .map_err(internal)?;
        Ok(Vec::new())
    })
    .await
}

/// `POST /documentations/{id}/enclosures`: links one more enclosure (CLD-052).
pub(crate) async fn link_enclosure(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(p): axum::Json<Plate>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let named = p.name();
        add_enclosure(c, &d.id, p)?;
        note(c, &who.account.id, &d.id, What::EnclosureAdded, &named)?;
        Ok(Vec::new())
    })
    .await
}

/// The enclosure `enclosure` of documentation `id`.
fn enclosure(c: &Connection, id: &str, enclosure: &str) -> Result<Plate, ApiError> {
    plates(c, "doc_enclosures", "documentation", id)?
        .into_iter()
        .find(|(e, _)| e == enclosure)
        .map(|(_, p)| p)
        .ok_or_else(|| not_found("No such enclosure"))
}

/// `DELETE /documentations/{id}/enclosures/{enclosure}`: all but the last, which a
/// documentation is about.
pub(crate) async fn unlink_enclosure(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, e)): UrlPath<(String, String)>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        let p = enclosure(c, &d.id, &e)?;
        if plates(c, "doc_enclosures", "documentation", &d.id)?.len() < 2 {
            return Err(bad("A documentation keeps at least one enclosure"));
        }
        c.execute("DELETE FROM doc_enclosures WHERE id = ?1", params![e])
            .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::EnclosureRemoved, &p.name())?;
        Ok(Vec::new())
    })
    .await
}

/// `POST /documentations/{id}/enclosures/{enclosure}/components`: a component that was scanned
/// (CLD-052).
pub(crate) async fn list_component(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, e)): UrlPath<(String, String)>,
    axum::Json(p): axum::Json<Plate>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        enclosure(c, &d.id, &e)?;
        let named = p.name();
        add_component(c, &e, p)?;
        note(c, &who.account.id, &d.id, What::ComponentAdded, &named)?;
        Ok(Vec::new())
    })
    .await
}

/// `DELETE /documentations/{id}/enclosures/{enclosure}/components/{component}`.
pub(crate) async fn unlist_component(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath((id, e, component)): UrlPath<(String, String, String)>,
) -> Result<axum::Json<Details>, ApiError> {
    change(s, h, id, move |c, who, d| {
        enclosure(c, &d.id, &e)?;
        let (_, p) = plates(c, "doc_components", "enclosure", &e)?
            .into_iter()
            .find(|(i, _)| *i == component)
            .ok_or_else(|| not_found("No such component"))?;
        c.execute(
            "DELETE FROM doc_components WHERE id = ?1",
            params![component],
        )
        .map_err(internal)?;
        note(c, &who.account.id, &d.id, What::ComponentRemoved, &p.name())?;
        Ok(Vec::new())
    })
    .await
}

// ---- Locations (CLD-053) ----

/// A location as it is made or changed.
#[derive(Deserialize)]
pub(crate) struct NewLocation {
    name: String,
    #[serde(default)]
    parent: Option<String>,
}

/// Refuses a second location called `name` in `parent`.
fn free_place(
    c: &Connection,
    who: &Caller,
    n: &NewLocation,
    but: Option<&str>,
) -> Result<String, ApiError> {
    let name = check_name(&n.name)?;
    check_location(c, who, n.parent.as_deref())?;
    let taken: bool = c
        .query_row(
            "SELECT EXISTS (SELECT 1 FROM doc_locations WHERE organization = ?1
                 AND parent IS ?2 AND name = ?3 COLLATE NOCASE AND id IS NOT ?4)",
            params![who.organization, n.parent, name, but],
            |r| r.get(0),
        )
        .map_err(internal)?;
    if taken {
        return Err(ApiError(
            StatusCode::CONFLICT,
            format!("There is a location {name} already"),
        ));
    }
    Ok(name.to_string())
}

/// `POST /documentations/locations`.
pub(crate) async fn add_location(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<NewLocation>,
) -> Result<(StatusCode, axum::Json<Location>), ApiError> {
    with(s, h, move |c, who| {
        must_change(&who)?;
        let name = free_place(c, &who, &n, None)?;
        at_most(
            c,
            "SELECT COUNT(*) FROM doc_locations WHERE organization = ?1",
            &who.organization,
            MOST,
        )?;
        let l = Location {
            id: new_id(),
            parent: n.parent,
            name,
        };
        c.execute(
            "INSERT INTO doc_locations (id, organization, parent, name) VALUES (?1, ?2, ?3, ?4)",
            params![l.id, who.organization, l.parent, l.name],
        )
        .map_err(internal)?;
        Ok((StatusCode::CREATED, axum::Json(l)))
    })
    .await
}

/// `PUT /documentations/locations/{id}`: another name.
pub(crate) async fn rename_location(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(name): axum::Json<String>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        must_change(&who)?;
        check_location(c, &who, Some(&id))?;
        let parent = places(c, &who.organization)?
            .remove(&id)
            .and_then(|l| l.parent);
        let name = free_place(c, &who, &NewLocation { name, parent }, Some(&id))?;
        c.execute(
            "UPDATE doc_locations SET name = ?2 WHERE id = ?1",
            params![id, name],
        )
        .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// `DELETE /documentations/locations/{id}`: with all it holds; refused when that is something
/// the caller does not see.
pub(crate) async fn delete_location(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    delete_all(s, h, move |c, who| {
        must_change(who)?;
        check_location(c, who, Some(&id))?;
        let held: Vec<String> = c
            .prepare(
                "WITH RECURSIVE t(id) AS (SELECT ?1
                     UNION SELECT l.id FROM doc_locations l JOIN t ON l.parent = t.id)
                 SELECT d.id FROM documentations d JOIN t ON d.location = t.id",
            )
            .and_then(|mut q| q.query_map(params![id], |r| r.get(0))?.collect())
            .map_err(internal)?;
        for d in &held {
            if seen_where(c, who, "d.id = ?4", d)?.is_empty() {
                return Err(forbidden(
                    "delete this location: it holds documentations you do not see",
                ));
            }
        }
        // Its documentations go first, for the location is not theirs to take along.
        c.execute_batch("PRAGMA defer_foreign_keys = ON;")
            .and_then(|()| c.execute("DELETE FROM doc_locations WHERE id = ?1", params![id]))
            .map_err(internal)?;
        Ok(held)
    })
    .await
}

// ---- Sharing with members (CLD-057) ----

/// Documentations and members, each of which gets every one, or loses it.
#[derive(Deserialize)]
pub(crate) struct Sharing {
    documentations: Vec<String>,
    members: Vec<String>,
    share: bool,
}

/// How many shares were made or taken back.
#[derive(Serialize)]
pub(crate) struct Shared {
    changed: usize,
}

/// `POST /documentations/shares`: shares documentations with members, or stops it, all at once.
pub(crate) async fn share(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(n): axum::Json<Sharing>,
) -> Result<axum::Json<Shared>, ApiError> {
    with(s, h, move |c, who| {
        must_change(&who)?;
        if n.documentations.len().saturating_mul(n.members.len()) > 100_000 {
            return Err(bad("That is too much at once"));
        }
        let tx = c.unchecked_transaction().map_err(internal)?;
        let mut names = Vec::new();
        for m in &n.members {
            let name: Option<String> = tx
                .query_row(
                    "SELECT name FROM accounts WHERE id = ?1 AND organization = ?2
                     AND state = 'joined'",
                    params![m, who.organization],
                    |r| r.get(0),
                )
                .optional()
                .map_err(internal)?;
            names.push((m, name.ok_or_else(|| not_found("No such member"))?));
        }
        let mut done = 0;
        for id in &n.documentations {
            let d = changed(&tx, &who, id)?;
            for (m, name) in &names {
                let sql = if n.share {
                    "INSERT OR IGNORE INTO doc_shares (documentation, account) VALUES (?1, ?2)"
                } else {
                    "DELETE FROM doc_shares WHERE documentation = ?1 AND account = ?2"
                };
                let one = tx.execute(sql, params![d.id, m]).map_err(internal)?;
                if one > 0 {
                    let what = if n.share {
                        What::Shared
                    } else {
                        What::Unshared
                    };
                    note(&tx, &who.account.id, &d.id, what, name)?;
                }
                done += one;
            }
        }
        tx.commit().map_err(internal)?;
        Ok(axum::Json(Shared { changed: done }))
    })
    .await
}

/// A member, as the share dialog lists them.
#[derive(Serialize)]
pub(crate) struct Member {
    id: String,
    name: String,
    email: String,
    /// They have a role in the machine documentation, without which they see nothing.
    role: Option<String>,
    shared: bool,
}

/// `GET /documentations/{id}/shares`: the members, and whether each sees it by a share.
pub(crate) async fn shares(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<Member>>, ApiError> {
    with(s, h, move |c, who| {
        let d = changed(c, &who, &id)?;
        c.prepare(
            "SELECT a.id, a.name, a.email, r.role, EXISTS (SELECT 1 FROM doc_shares s
                 WHERE s.documentation = ?1 AND s.account = a.id)
             FROM accounts a LEFT JOIN account_roles r ON r.account = a.id AND r.product = ?3
             WHERE a.organization = ?2 AND a.state = 'joined' ORDER BY a.name COLLATE NOCASE",
        )
        .and_then(|mut q| {
            q.query_map(
                params![d.id, who.organization, Product::Documentation.key()],
                |r| {
                    Ok(Member {
                        id: r.get(0)?,
                        name: r.get(1)?,
                        email: r.get(2)?,
                        role: r.get(3)?,
                        shared: r.get(4)?,
                    })
                },
            )?
            .collect::<Result<_, _>>()
        })
        .map(axum::Json)
        .map_err(internal)
    })
    .await
}

// ---- Templates (CLD-055) ----

/// A folder and those in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Tree {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) folders: Vec<Tree>,
}

/// A structure of folders to start a documentation with.
#[derive(Serialize, Deserialize)]
pub(crate) struct Template {
    #[serde(default)]
    id: String,
    name: String,
    #[serde(default)]
    description: String,
    folders: Vec<Tree>,
}

/// Checks the names and the size of folders; how many there are.
fn check_tree(folders: &[Tree], depth: usize) -> Result<usize, ApiError> {
    let mut names = BTreeSet::new();
    let mut n = folders.len();
    for f in folders {
        if !names.insert(check_name(&f.name)?.to_lowercase()) {
            return Err(bad(format!("There is a folder {} already", f.name)));
        }
        if depth >= 20 {
            return Err(bad("The folders are nested too deep"));
        }
        n += check_tree(&f.folders, depth + 1)?;
    }
    if n > 1000 {
        return Err(bad("That is too much at once"));
    }
    Ok(n)
}

fn templates_of(c: &Connection, org: &str) -> Result<Vec<Template>, ApiError> {
    c.prepare(
        "SELECT id, name, description, folders FROM doc_templates WHERE organization = ?1
         ORDER BY name COLLATE NOCASE",
    )
    .and_then(|mut q| {
        q.query_map(params![org], |r| {
            Ok(Template {
                id: r.get(0)?,
                name: r.get(1)?,
                description: r.get(2)?,
                folders: from_json(&r.get::<_, String>(3)?),
            })
        })?
        .collect()
    })
    .map_err(internal)
}

fn template(c: &Connection, who: &Caller, id: &str) -> Result<Template, ApiError> {
    templates_of(c, &who.organization)?
        .into_iter()
        .find(|t| t.id == id)
        .ok_or_else(|| not_found("No such template"))
}

/// `GET /documentations/templates`.
pub(crate) async fn templates(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Template>>, ApiError> {
    with(s, h, |c, who| {
        must_change(&who)?;
        templates_of(c, &who.organization).map(axum::Json)
    })
    .await
}

/// `PUT /documentations/templates`: a new template, or template `id` changed.
pub(crate) async fn put_template(
    State(s): State<AppState>,
    h: HeaderMap,
    axum::Json(t): axum::Json<Template>,
) -> Result<axum::Json<Vec<Template>>, ApiError> {
    with(s, h, move |c, who| {
        must_change(&who)?;
        let name = check_name(&t.name)?;
        check_tree(&t.folders, 0)?;
        if t.description.chars().count() > 2000 {
            return Err(bad("The description is too long"));
        }
        if !t.id.is_empty() {
            template(c, &who, &t.id)?;
        }
        let taken = templates_of(c, &who.organization)?;
        if taken.iter().any(|o| o.name == name && o.id != t.id) {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("There is a template {name} already"),
            ));
        }
        if taken.len() >= 1000 {
            return Err(bad("There are 1000 already, which is the most"));
        }
        let id = if t.id.is_empty() { new_id() } else { t.id };
        c.execute(
            "INSERT INTO doc_templates (id, organization, name, description, folders)
             VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (id) DO UPDATE
             SET name = ?3, description = ?4, folders = ?5",
            params![
                id,
                who.organization,
                name,
                t.description.trim(),
                to_json(&t.folders)?
            ],
        )
        .map_err(internal)?;
        templates_of(c, &who.organization).map(axum::Json)
    })
    .await
}

/// `DELETE /documentations/templates/{id}`: what was made with it stays.
pub(crate) async fn delete_template(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        must_change(&who)?;
        template(c, &who, &id)?;
        c.execute("DELETE FROM doc_templates WHERE id = ?1", params![id])
            .map_err(internal)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}
