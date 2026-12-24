//! What a browser needs to work on library elements (T14.31; spec CLD-060, CLD-062, CLD-063):
//! a part's properties as fields, its releases, and the user-defined properties the
//! organization's library knows.

use std::collections::HashMap;

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, StatusCode};
use rusqlite::{Connection, params};
use seized_core::cloud::{ElementContent, ElementKind, LibraryElement, LibraryEntry};
use seized_core::cloud_library as rules;
use seized_core::command::Session;
use seized_core::object::{Document, ObjectId};
use seized_core::props::PropertyRegistry;
use seized_core::settings::split_index;
use seized_core::value::Lang;
use seized_core::{parts, parts_exchange};
use serde::{Deserialize, Serialize};

use super::{Stored, all, current, element, must_design, seen, view, write_draft};
use crate::parts::sheet::{self, Field, RowTable, SheetTab, Shown, Step};
use crate::storage::{bad, not_found};
use crate::{ApiError, AppState, Caller, internal, with};

/// The largest package of property definitions, and of parts, in bytes.
pub(super) const MOST_PACKAGE: usize = 64 << 20;

pub(super) fn package(text: &str) -> Result<seized_core::parts_exchange::Element, ApiError> {
    seized_store::parts_xml::from_xml(text).map_err(bad)
}

/// An empty parts database in memory that knows the organization's properties; its root.
pub(super) fn session(c: &Connection, org: &str) -> Result<(Session, ObjectId), ApiError> {
    let mut doc = Document::new();
    let root = parts::new_database("Library");
    let id = root.id;
    doc.insert(root);
    let mut s = Session::new(doc, PropertyRegistry::standard());
    for text in definitions(c, org)? {
        rules::add_definitions(&mut s, id, &package(&text)?).map_err(internal)?;
    }
    Ok((s, id))
}

fn definitions(c: &Connection, org: &str) -> Result<Vec<String>, ApiError> {
    c.prepare("SELECT definition FROM library_properties WHERE organization = ?1 ORDER BY name")
        .and_then(|mut q| q.query_map(params![org], |r| r.get(0))?.collect())
        .map_err(internal)
}

/// What contents are checked against: the organization's properties, and which of its parts
/// are accessories.
pub(super) struct Known {
    pub(super) registry: PropertyRegistry,
    accessories: HashMap<LibraryEntry, bool>,
}

impl Known {
    pub(super) fn load(c: &Connection, org: &str) -> Result<Known, ApiError> {
        Ok(Known {
            registry: session(c, org)?.0.registry.clone(),
            accessories: all(c, org)?
                .iter()
                .filter(|s| s.kind == ElementKind::Part)
                .filter_map(|s| Some((entry(&s.key, &s.variant), rules::is_accessory(current(s)?))))
                .collect(),
        })
    }

    /// The problems of `content` (ADR-0150); refused outright when it breaks an accessory
    /// rule. What is written with it is known from then on.
    pub(super) fn check(
        &mut self,
        kind: ElementKind,
        key: &str,
        variant: &str,
        content: &ElementContent,
    ) -> Result<Vec<String>, ApiError> {
        if let Some(why) = rules::refusal(kind, content, |e| self.accessories.get(e).copied()) {
            return Err(bad(why));
        }
        if kind == ElementKind::Part {
            self.accessories
                .insert(entry(key, variant), rules::is_accessory(content));
        }
        Ok(rules::problems(kind, key, content, &self.registry))
    }
}

fn entry(part: &str, variant: &str) -> LibraryEntry {
    LibraryEntry {
        part: part.into(),
        variant: variant.into(),
    }
}

/// Keeps the property definitions of `pkg` the library does not know yet: one of the same
/// name stays as it is (CLD-067).
pub(super) fn keep_definitions(
    c: &Connection,
    who: &Caller,
    pkg: &seized_core::parts_exchange::Element,
) -> Result<(), ApiError> {
    let (mut s, root) = session(c, &who.organization)?;
    let known = seized_core::user_properties::all(&s.doc).len();
    rules::add_definitions(&mut s, root, pkg).map_err(bad)?;
    let all = seized_core::user_properties::all(&s.doc);
    if all.len() == known {
        return Ok(());
    }
    for p in all {
        let single =
            seized_store::parts_xml::to_xml(&parts_exchange::definitions(&s.doc, |d| d.id == p.id));
        c.execute(
            "INSERT OR IGNORE INTO library_properties (organization, name, definition)
             VALUES (?1, ?2, ?3)",
            params![who.organization, p.name, single],
        )
        .map_err(internal)?;
    }
    Ok(())
}

/// `GET /library/properties`: the user-defined properties of the library's parts, as a parts
/// package (CLD-067).
pub(crate) async fn properties(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<String, ApiError> {
    with(s, h, |c, who| {
        let (s, _) = session(c, &who.organization)?;
        Ok(seized_store::parts_xml::to_xml(
            &parts_exchange::definitions(&s.doc, |_| true),
        ))
    })
    .await
}

/// `POST /library/properties`: adds the definitions of a parts package.
pub(crate) async fn add_properties(
    State(s): State<AppState>,
    h: HeaderMap,
    body: String,
) -> Result<StatusCode, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "define library properties")?;
        keep_definitions(c, &who, &package(&body)?)?;
        Ok(StatusCode::NO_CONTENT)
    })
    .await
}

/// A part of the library as its page edits it.
#[derive(Debug, Serialize)]
pub(crate) struct ElementSheet {
    element: LibraryElement,
    /// What the element holds now, for a change to say what it was made on.
    stamp: String,
    fields: Vec<Field>,
    /// The rows of an accessory placement (CLD-069).
    table: Option<RowTable>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct InLanguage {
    #[serde(default)]
    language: String,
}

/// The part or accessory placement `content` describes, in a parts database of its own.
fn record_of(
    c: &Connection,
    who: &Caller,
    e: &Stored,
    content: &ElementContent,
) -> Result<(Session, ObjectId), ApiError> {
    let (mut s, root) = session(c, &who.organization)?;
    let plain = ElementContent {
        properties: content.properties.clone(),
        ..Default::default()
    };
    let (id, _) = match e.kind {
        ElementKind::Part => rules::write_part(&mut s, root, &e.key, &e.variant, &plain),
        ElementKind::Placement => rules::write_placement(&mut s, root, &e.key, &plain),
        _ => return Err(bad("The element has no properties")),
    }
    .map_err(internal)?;
    Ok((s, id))
}

/// `GET /library/elements/{id}/sheet?language=…`: a part, or an accessory placement, as the
/// caller sees it, its properties in the fixed order (CLD-063, CLD-069). A value nothing can read is shown as it is.
pub(crate) async fn sheet(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(l): Query<InLanguage>,
) -> Result<axum::Json<ElementSheet>, ApiError> {
    with(s, h, move |c, who| {
        let e = element(c, &who, &id)?;
        let shown = seen(&who, &e).ok_or_else(|| not_found("No such library element"))?;
        let (s, part) = record_of(c, &who, &e, &shown.content)?;
        let o = s
            .doc
            .get(part)
            .ok_or_else(|| internal("the part is gone"))?;
        let words = Shown::new(&l.language);
        let mut fields = words.fields(&s.registry, &s.doc, o);
        let table =
            (e.kind == ElementKind::Placement).then(|| words.table(&s, part, SheetTab::Placement));
        for f in &mut fields {
            let key = seized_core::settings::index_key(&f.key, f.slot.into());
            if f.value.is_empty()
                && let Some(text) = shown.content.properties.get(&key)
                && !f.yes_no
            {
                f.value.clone_from(text);
            }
        }
        Ok(axum::Json(ElementSheet {
            stamp: stamp(&e)?,
            element: shown,
            fields,
            table,
        }))
    })
    .await
}

/// `GET /library/fields?language=…`: the properties a part can have, without values: for a new
/// part, and for choosing what the lists show.
pub(crate) async fn fields(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(l): Query<InLanguage>,
) -> Result<axum::Json<Vec<Field>>, ApiError> {
    with(s, h, move |c, who| {
        let (s, _) = session(c, &who.organization)?;
        let blank = seized_core::object::Object::new(parts::CLASS);
        Ok(axum::Json(Shown::new(&l.language).fields(
            &s.registry,
            &s.doc,
            &blank,
        )))
    })
    .await
}

fn stamp(e: &Stored) -> Result<String, ApiError> {
    Ok(crate::hash(&super::text(&current(e))?))
}

/// A Save of the part's page, made on the element of `stamp`.
#[derive(Debug, Deserialize)]
pub(crate) struct SheetEdit {
    #[serde(default)]
    language: String,
    stamp: String,
    steps: Vec<Step>,
}

/// `PUT /library/elements/{id}/sheet`: changes properties; the part turns Draft (CLD-063).
pub(crate) async fn change_sheet(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(edit): axum::Json<SheetEdit>,
) -> Result<axum::Json<LibraryElement>, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "edit library elements")?;
        let e = element(c, &who, &id)?;
        if stamp(&e)? != edit.stamp {
            return Err(ApiError(
                StatusCode::CONFLICT,
                "Somebody changed it meanwhile: open it again".into(),
            ));
        }
        let old = current(&e).cloned().unwrap_or_default();
        let (mut s, part) = record_of(c, &who, &e, &old)?;
        let lang = Lang(if edit.language.is_empty() {
            "en".into()
        } else {
            edit.language
        });
        sheet::run(&mut s, part, &edit.steps, &lang).map_err(bad)?;
        let o = s
            .doc
            .get(part)
            .ok_or_else(|| internal("the part is gone"))?;
        let read = match e.kind {
            ElementKind::Part => rules::content_of(&s.doc, &s.registry, o),
            _ => rules::placement_content(&s.doc, &s.registry, o),
        };
        let mut properties = read.properties;
        // What nobody could read stays until somebody types something else for it.
        let touched = |key: &str| {
            edit.steps.iter().any(|s| match s {
                Step::Set { values, .. } => values.contains_key(key),
                Step::Order { key: moved, .. } => split_index(key).0 == moved,
                _ => false,
            })
        };
        for (key, text) in &old.properties {
            if e.kind == ElementKind::Part && !rules::reads(&s.registry, key, text) && !touched(key)
            {
                properties.insert(key.clone(), text.clone());
            }
        }
        write_draft(
            c,
            &who,
            &e,
            &ElementContent { properties, ..old },
            &mut Known::load(c, &who.organization)?,
        )?;
        view(c, &who, &id)
    })
    .await
}

/// One version of an element: a release, or the draft on the way to the next.
#[derive(Debug, Serialize)]
pub(crate) struct Version {
    version: String,
    draft: bool,
    at: i64,
    /// Who made it, by name.
    by: String,
}

/// `GET /library/elements/{id}/history`: the releases, newest first, with who released them
/// and when; before them the draft, for those who see drafts (CLD-062).
pub(crate) async fn history(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<Version>>, ApiError> {
    with(s, h, move |c, who| {
        let e = element(c, &who, &id)?;
        let mut out: Vec<Version> = c
            .prepare(
                "SELECT v.number, v.released, COALESCE(a.name, '') FROM library_versions v
                 LEFT JOIN accounts a ON a.id = v.author
                 WHERE v.element = ?1 ORDER BY v.number DESC",
            )
            .and_then(|mut q| {
                q.query_map(params![id], |r| {
                    Ok(Version {
                        version: rules::version(r.get(0)?, false),
                        draft: false,
                        at: r.get(1)?,
                        by: r.get(2)?,
                    })
                })?
                .collect()
            })
            .map_err(internal)?;
        if e.draft.is_some() && super::designer(&who) {
            let by: String = c
                .query_row(
                    "SELECT COALESCE((SELECT name FROM accounts WHERE id = ?1), '')",
                    params![e.author],
                    |r| r.get(0),
                )
                .map_err(internal)?;
            let draft = Version {
                version: rules::version(e.releases, true),
                draft: true,
                at: e.modified,
                by,
            };
            out.insert(0, draft);
        }
        Ok(axum::Json(out))
    })
    .await
}
