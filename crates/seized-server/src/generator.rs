//! Generator libraries that members share, and generating projects from them in the browser
//! (ADR-0309; spec BLD-001, BLD-023, BLD-024). The page keeps the answers: each change comes
//! with them and goes back as the questionnaire it gives. The project is made by the command
//! line program (ADR-0304) and stored in data management, where the caller needs a role too.

use std::fs::File;
use std::path::PathBuf;

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use base64::Engine as _;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::bld::{Content, Library, Role, Settings};
use seized_core::bld_plan::Configuration;
use seized_core::bld_share::{self as share, Change, Offered, Questions, SharedLibrary};
use seized_core::cloud::{Item, ItemKind, Progress};
use seized_core::cloud_access::{self as access, Op};
use seized_core::cloud_accounts::Product;
use seized_store::backup::BACKUP_EXT;
use seized_store::basic_project::BASIC_EXT;
use seized_store::bld_package;
use serde::{Deserialize, Serialize};

use crate::program::{self, Begun, Folder};
use crate::storage::{
    self, Incoming, Received, bad, blob, check_name, collect, hash_file, not_found, receive,
    send_blob,
};
use crate::{ApiError, AppState, Caller, forbidden, internal, now, with};

pub(crate) const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS generator_libraries (
    id TEXT PRIMARY KEY, organization TEXT NOT NULL REFERENCES organizations(id),
    name TEXT NOT NULL, description TEXT NOT NULL, versions TEXT NOT NULL,
    size INTEGER NOT NULL, sha256 TEXT NOT NULL, modified INTEGER NOT NULL,
    author TEXT NOT NULL REFERENCES accounts(id),
    UNIQUE (organization, name));
CREATE TABLE IF NOT EXISTS generator_runs (
    account TEXT PRIMARY KEY REFERENCES accounts(id) ON DELETE CASCADE,
    item TEXT NOT NULL, project TEXT NOT NULL, messages TEXT NOT NULL, finished INTEGER NOT NULL);
";

/// The caller's role in the generator (BLD-002).
fn role(who: &Caller) -> Result<Role, ApiError> {
    match who.role {
        access::Role::Designer | access::Role::Admin => Ok(Role::Designer),
        access::Role::User => Ok(Role::User),
        access::Role::Guest => Err(forbidden("use the project generator")),
    }
}

fn designs(who: &Caller) -> Result<(), ApiError> {
    if role(who)? == Role::Designer {
        Ok(())
    } else {
        Err(forbidden("change shared libraries"))
    }
}

/// The libraries of the caller's organization with a version they may use, or only `id`.
fn libraries(
    c: &Connection,
    who: &Caller,
    id: Option<&str>,
) -> Result<Vec<SharedLibrary>, ApiError> {
    let role = role(who)?;
    let rows: Vec<(SharedLibrary, String)> = c
        .prepare(
            "SELECT id, name, description, modified, author, versions FROM generator_libraries
             WHERE organization = ?1 AND (?2 IS NULL OR id = ?2) ORDER BY name",
        )
        .and_then(|mut q| {
            q.query_map(params![who.organization, id], |r| {
                let shared = SharedLibrary {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    description: r.get(2)?,
                    modified: r.get(3)?,
                    author: r.get(4)?,
                    versions: Vec::new(),
                };
                Ok((shared, r.get(5)?))
            })?
            .collect()
        })
        .map_err(internal)?;
    let mut out = Vec::new();
    for (mut lib, versions) in rows {
        lib.versions = serde_json::from_str(&versions).map_err(internal)?;
        if role == Role::User {
            lib.versions.retain(|v| v.published);
        }
        if !lib.versions.is_empty() {
            out.push(lib);
        }
    }
    Ok(out)
}

/// Library `id` for the caller: a library none of whose versions they see is not there.
fn library(c: &Connection, who: &Caller, id: &str) -> Result<SharedLibrary, ApiError> {
    libraries(c, who, Some(id))?
        .pop()
        .ok_or_else(|| not_found("No such generator library"))
}

/// The package of library `id`, open, so that a concurrent change cannot remove it first.
fn package(c: &Connection, s: &AppState, id: &str) -> Result<(File, u64), ApiError> {
    let (sha, size): (String, i64) = c
        .query_row(
            "SELECT sha256, size FROM generator_libraries WHERE id = ?1",
            params![id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .map_err(internal)?;
    let file = File::open(blob(&s.dir, &sha)).map_err(internal)?;
    Ok((file, size.unsigned_abs()))
}

/// `GET /generator/libraries`.
pub(crate) async fn list(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<SharedLibrary>>, ApiError> {
    with(s, h, |c, who| libraries(c, &who, None).map(axum::Json)).await
}

/// `PUT /generator/libraries`: a library with its files, as the program packs it; one of the
/// same name is replaced.
pub(crate) async fn put(
    State(s): State<AppState>,
    h: HeaderMap,
    body: Body,
) -> Result<axum::Json<SharedLibrary>, ApiError> {
    with(s.clone(), h.clone(), |_, who| designs(&who)).await?;
    let (incoming, sha, size) = receive(&s, &h, body).await?;
    let path = incoming.path.clone();
    let lib = tokio::task::spawn_blocking(move || {
        bld_package::read_checked(File::open(path).map_err(internal)?).map_err(bad)
    })
    .await
    .map_err(internal)??;
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        designs(&who)?;
        let name = check_name(&lib.name)?;
        let versions = share::SharedVersion::of(&lib, Role::Designer);
        let versions = serde_json::to_string(&versions).map_err(internal)?;
        let old: Option<(String, String)> = c
            .query_row(
                "SELECT id, sha256 FROM generator_libraries WHERE organization = ?1 AND name = ?2",
                params![who.organization, name],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(internal)?;
        incoming.store(&dir, &sha)?;
        let id = old
            .as_ref()
            .map_or_else(|| uuid::Uuid::new_v4().to_string(), |(id, _)| id.clone());
        c.execute(
            "INSERT INTO generator_libraries
                 (id, organization, name, description, versions, size, sha256, modified, author)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
             ON CONFLICT (id) DO UPDATE SET description = ?4, versions = ?5, size = ?6,
                 sha256 = ?7, modified = ?8, author = ?9",
            params![
                id,
                who.organization,
                name,
                lib.description,
                versions,
                size as i64,
                sha,
                now(),
                who.account.id
            ],
        )
        .map_err(internal)?;
        if let Some((_, before)) = old {
            collect(c, &dir, &before)?;
        }
        library(c, &who, &id).map(axum::Json)
    })
    .await
}

/// `GET /generator/libraries/{id}/package`: the library with its files, for Designers.
pub(crate) async fn download(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let ((file, size), name) = with(s.clone(), h, move |c, who| {
        designs(&who)?;
        let lib = library(c, &who, &id)?;
        Ok((package(c, &s, &id)?, lib.name))
    })
    .await?;
    Ok(send_blob(file, size, &format!("{name}.zip"), false))
}

/// `DELETE /generator/libraries/{id}`.
pub(crate) async fn delete(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<StatusCode, ApiError> {
    let dir = s.dir.clone();
    with(s, h, move |c, who| {
        designs(&who)?;
        library(c, &who, &id)?;
        let sha: String = c
            .query_row(
                "DELETE FROM generator_libraries WHERE id = ?1 RETURNING sha256",
                params![id],
                |r| r.get(0),
            )
            .map_err(internal)?;
        collect(c, &dir, &sha)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// What `f` makes of version `version` of library `id`, worked out beside the other requests.
async fn opened<T: Send + 'static>(
    s: AppState,
    h: HeaderMap,
    id: String,
    version: Option<u32>,
    f: impl FnOnce(&Settings, &Content) -> Result<T, String> + Send + 'static,
) -> Result<T, ApiError> {
    let state = s.clone();
    let ((file, _), role) = with(s, h, move |c, who| {
        library(c, &who, &id)?;
        Ok((package(c, &state, &id)?, role(&who)?))
    })
    .await?;
    tokio::task::spawn_blocking(move || {
        let lib: Library = bld_package::read(file)?;
        let (settings, content) = lib.open(share::pick(version), role)?;
        f(settings, content)
    })
    .await
    .map_err(internal)?
    .map_err(bad)
}

#[derive(Deserialize)]
pub(crate) struct Version {
    version: Option<u32>,
    #[serde(default)]
    language: String,
}

/// `GET /generator/libraries/{id}/configurators?version=N&language=L`.
pub(crate) async fn configurators(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(q): Query<Version>,
) -> Result<axum::Json<Vec<Offered>>, ApiError> {
    let language = q.language;
    opened(s, h, id, q.version, move |_, c| {
        Ok(axum::Json(share::configurators(c, &language)))
    })
    .await
}

/// A file with answers (BLD-026, BLD-027).
#[derive(Deserialize)]
struct AnswerFile {
    name: String,
    /// In base64.
    data: String,
}

/// What the page asks for: the first questionnaire of a configurator, or the one that answers
/// give after a change or with those of a file.
#[derive(Deserialize)]
pub(crate) struct Asked {
    version: Option<u32>,
    configurator: String,
    /// As [`Questions`] gave them.
    answers: Option<String>,
    change: Option<Change>,
    file: Option<AnswerFile>,
    #[serde(default)]
    language: String,
    #[serde(default)]
    mandatory_only: bool,
}

fn read(answers: &str) -> Result<Configuration, String> {
    serde_json::from_str(answers).map_err(|e| e.to_string())
}

/// `POST /generator/libraries/{id}/questions`.
pub(crate) async fn questions(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(a): axum::Json<Asked>,
) -> Result<axum::Json<Questions>, ApiError> {
    opened(s, h, id, a.version, move |settings, c| {
        let mut answers = match a.answers {
            Some(answers) => read(&answers)?,
            None => Configuration::new(c, &a.configurator)?,
        };
        share::check_answers(c, &answers)?;
        if let Some(change) = a.change {
            change.apply(c, &mut answers)?;
        }
        let mut messages = Vec::new();
        if let Some(file) = a.file {
            let data = base64::engine::general_purpose::STANDARD
                .decode(file.data)
                .map_err(|e| e.to_string())?;
            let own = Some(answers.configurator.as_str());
            let given = seized_io::bld_files::read(c, own, &file.name, &data)?;
            messages = seized_core::bld_exchange::import(c, &mut answers, &given)?;
        }
        share::check_answers(c, &answers)?;
        let form = Questions::of(settings, c, &answers, &a.language, a.mandatory_only)?;
        Ok(axum::Json(Questions { messages, ..form }))
    })
    .await
}

/// Answers for version `version`.
#[derive(Deserialize)]
pub(crate) struct Given {
    version: Option<u32>,
    answers: String,
    #[serde(default)]
    language: String,
    /// In XML, else as a workbook.
    #[serde(default)]
    xml: bool,
}

/// `POST /generator/libraries/{id}/export`: the answers as a file (BLD-026, BLD-027).
pub(crate) async fn export(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(g): axum::Json<Given>,
) -> Result<Vec<u8>, ApiError> {
    opened(s, h, id, g.version, move |_, c| {
        let answers = read(&g.answers)?;
        share::check_answers(c, &answers)?;
        let x = seized_core::bld_exchange::export(c, &answers, &g.language)?;
        Ok(seized_io::bld_files::write(&x, g.xml))
    })
    .await
}

/// The project to generate into.
#[derive(Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Target {
    /// A stored one.
    Item(String),
    /// A new one, from a basic project in data management or empty.
    New {
        folder: String,
        name: String,
        template: Option<String>,
    },
}

#[derive(Deserialize)]
pub(crate) struct Generate {
    version: Option<u32>,
    answers: String,
    project: Target,
}

/// Where a project goes, and what it is made from.
struct Place {
    folder: String,
    /// Its name with the ending of an archive.
    name: String,
    project: Option<Item>,
    template: Option<Item>,
}

impl Place {
    /// Checks that the caller may generate into `target`, by their role in data management.
    fn of(c: &Connection, who: &mut Caller, target: &Target) -> Result<Place, ApiError> {
        role(who)?;
        who.within(c, Product::DataManagement, |who| match target {
            Target::Item(id) => {
                storage::checked(c, who, id, Op::Download)?;
                let (item, _) = storage::checked(c, who, id, Op::Upload)?;
                if item.kind != ItemKind::Project || item.format.is_some() {
                    return Err(bad("Only current projects are generated into"));
                }
                Ok(Place {
                    folder: item.folder.clone(),
                    name: item.name.clone(),
                    project: Some(item),
                    template: None,
                })
            }
            Target::New {
                folder,
                name,
                template,
            } => {
                let name = format!("{}.{BACKUP_EXT}", check_name(name)?);
                check_name(&name)?;
                if storage::may_upload(c, who, folder, ItemKind::Project, &name)?.is_some() {
                    return Err(ApiError(
                        StatusCode::CONFLICT,
                        format!("The folder already holds {name}"),
                    ));
                }
                let template = match template {
                    None => None,
                    Some(id) => {
                        let (item, _) = storage::checked(c, who, id, Op::Download)?;
                        if !is_template(&item) {
                            return Err(bad("The template is no basic project"));
                        }
                        Some(item)
                    }
                };
                Ok(Place {
                    folder: folder.clone(),
                    name,
                    project: None,
                    template,
                })
            }
        })
    }

    fn project_name(&self) -> &str {
        match self.name.rsplit_once('.') {
            Some((name, end)) if end.eq_ignore_ascii_case(BACKUP_EXT) => name,
            _ => &self.name,
        }
    }
}

fn is_template(i: &Item) -> bool {
    let ending = i.name.rsplit_once('.').map_or("", |(_, e)| e);
    i.kind == ItemKind::File && ending.eq_ignore_ascii_case(BASIC_EXT)
}

fn key(account: &str) -> String {
    format!("generate:{account}")
}

/// What the program works with, open since the rights were checked.
struct Work {
    package: File,
    project: Option<File>,
    template: Option<File>,
    answers: Vec<u8>,
    version: Option<u32>,
    name: String,
    /// The content of the project that is generated into.
    before: Option<String>,
}

/// `POST /generator/libraries/{id}/generate`: begins the project (BLD-023); `GET
/// /generator/run` says how far it is.
pub(crate) async fn generate(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(g): axum::Json<Generate>,
) -> Result<(StatusCode, axum::Json<Progress>), ApiError> {
    let answers = g.answers;
    // What is missing is said now, not after the wait.
    let answers = opened(
        s.clone(),
        h.clone(),
        id.clone(),
        g.version,
        move |set, c| {
            let answers = read(&answers)?;
            share::check_answers(c, &answers)?;
            if share::desktop_only(c, &answers.configurator) {
                return Err(
                "This configurator makes layout spaces or runs scripts: use the desktop program"
                    .into(),
            );
            }
            seized_core::bld_plan::plan(c, &answers, set.ladder_logic)?;
            serde_json::to_vec(&answers).map_err(|e| e.to_string())
        },
    )
    .await?;
    let (state, target) = (s.clone(), g.project.clone());
    let (work, account) = with(s.clone(), h.clone(), move |c, mut who| {
        library(c, &who, &id)?;
        let place = Place::of(c, &mut who, &target)?;
        let open = |i: &Option<Item>| {
            i.as_ref()
                .map(|i| File::open(blob(&state.dir, &i.sha256)).map_err(internal))
                .transpose()
        };
        let work = Work {
            package: package(c, &state, &id)?.0,
            project: open(&place.project)?,
            template: open(&place.template)?,
            answers,
            version: g.version,
            name: place.project_name().to_string(),
            before: place.project.map(|i| i.sha256),
        };
        Ok((work, who.account.id))
    })
    .await?;
    let begun: Begun = program::begin(&s, key(&account))?;
    let target = g.project;
    tokio::spawn(async move {
        match run(&s, &h, work, target).await {
            Ok(()) => begun.done(),
            Err(e) => begun.failed(e.1),
        }
    });
    Ok((StatusCode::ACCEPTED, axum::Json(Progress::Running)))
}

/// Generates the project and stores it.
async fn run(s: &AppState, h: &HeaderMap, work: Work, target: Target) -> Result<(), ApiError> {
    let folder = Folder::new(&s.dir)?;
    let at = |name: &str| folder.path().join(name);
    let out = Incoming::new(&s.dir)?;
    let made = std::path::absolute(&out.path).map_err(internal)?;
    let said = at("messages.json");
    let mut args = vec![
        "generate-shared".into(),
        at("library.zip").into(),
        made.into(),
        "--answers".into(),
        at("answers.json").into(),
        "--name".into(),
        work.name.clone().into(),
        "--messages".into(),
        said.clone().into(),
    ];
    if let Some(n) = work.version {
        args.extend(["--version".into(), n.to_string().into()]);
    }
    let mut copies: Vec<(File, PathBuf)> = vec![(work.package, at("library.zip"))];
    for (option, file, name) in [
        ("--project", work.project, format!("project.{BACKUP_EXT}")),
        ("--template", work.template, format!("template.{BASIC_EXT}")),
    ] {
        if let Some(f) = file {
            args.extend([option.into(), at(&name).into()]);
            copies.push((f, at(&name)));
        }
    }
    let (answers, given) = (at("answers.json"), work.answers);
    tokio::task::spawn_blocking(move || {
        std::fs::write(answers, given)?;
        for (mut from, to) in copies {
            std::io::copy(&mut from, &mut File::create(to)?)?;
        }
        Ok(())
    })
    .await
    .map_err(internal)?
    .map_err(|e: std::io::Error| internal(e))?;
    s.program
        .run(args, folder.path().to_path_buf())
        .await?
        .map_err(|e| bad(format!("The project cannot be generated: {e}")))?;
    let path = out.path.clone();
    let (messages, (sha, size)) = tokio::task::spawn_blocking(move || {
        let messages = std::fs::read_to_string(said).map_err(internal)?;
        Ok::<_, ApiError>((messages, hash_file(&path)?))
    })
    .await
    .map_err(internal)??;
    let file = Received {
        incoming: out,
        sha,
        size,
    };
    let state = s.clone();
    with(s.clone(), h.clone(), move |c, mut who| {
        let tx = c.unchecked_transaction().map_err(internal)?;
        // Hours may have gone by: whoever lost the right meanwhile stores nothing.
        let place = Place::of(&tx, &mut who, &target)?;
        if place.project.map(|i| i.sha256) != work.before {
            return Err(ApiError(
                StatusCode::CONFLICT,
                format!("{} changed meanwhile: generate it again", work.name),
            ));
        }
        storage::room(&tx, &state, &who.organization, size)?;
        let mut replaced = Vec::new();
        let (_, item) = who.within(&tx, Product::DataManagement, |who| {
            let named = (&*place.folder, ItemKind::Project, &*place.name);
            storage::put_item(&tx, &state.dir, who, named, file, &mut replaced)
        })?;
        tx.execute(
            "INSERT OR REPLACE INTO generator_runs (account, item, project, messages, finished)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![who.account.id, item, work.name, messages, now()],
        )
        .map_err(internal)?;
        tx.commit().map_err(internal)?;
        replaced
            .iter()
            .try_for_each(|sha| collect(c, &state.dir, sha))
    })
    .await
}

/// The project the caller generated last.
#[derive(Serialize)]
struct Made {
    item: String,
    project: String,
    messages: Vec<String>,
    finished: i64,
}

#[derive(Serialize)]
pub(crate) struct Run {
    progress: Progress,
    last: Option<Made>,
}

/// `GET /generator/run`: how far the caller's project is.
pub(crate) async fn last_run(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Run>, ApiError> {
    let state = s.clone();
    with(s, h, move |c, who| {
        role(&who)?;
        let last = c
            .query_row(
                "SELECT item, project, messages, finished FROM generator_runs WHERE account = ?1",
                params![who.account.id],
                |r| {
                    let messages: String = r.get(2)?;
                    Ok(Made {
                        item: r.get(0)?,
                        project: r.get(1)?,
                        messages: serde_json::from_str(&messages).unwrap_or_default(),
                        finished: r.get(3)?,
                    })
                },
            )
            .optional()
            .map_err(internal)?;
        Ok(axum::Json(Run {
            progress: state.program.progress(&key(&who.account.id)),
            last,
        }))
    })
    .await
}
