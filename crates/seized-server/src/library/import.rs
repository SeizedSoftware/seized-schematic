//! Parts into the library from a parts package and from the catalog portal (T14.31; spec
//! CLD-061, CLD-064).

use axum::body::Body;
use axum::extract::{Path as UrlPath, Query, State};
use axum::http::HeaderMap;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::cloud::{
    CatalogPage, CatalogPart, CatalogSearch, Collection, CollectionEdit, ElementContent,
    ElementKind, LibraryEntry,
};
use seized_core::cloud_library as rules;
use seized_core::part_structure::{self as ps, ENTRIES};
use seized_core::parts::{self, Part};
use seized_core::parts_exchange::{self, Assignment, Behaviour, Element};
use seized_core::settings::split_index;
use serde::{Deserialize, Serialize};

use super::editing::{Known, MOST_PACKAGE, keep_definitions, package, session};
use super::{
    COLUMNS, Stored, all, collection_named, current, insert, make_collection, must_design,
    release_one, stored, unreleased_references, write_collection, write_draft,
};
use crate::storage::bad;
use crate::{ApiError, AppState, Caller, internal, with};

/// The characters a search needs before the catalog portal is asked too (CLD-061).
const PORTAL_FROM: usize = 5;

/// An element of a package, as the library is to keep it.
struct Brought {
    kind: ElementKind,
    key: String,
    variant: String,
    content: ElementContent,
}

/// The parts, accessory lists and placements of `pkg`. A value that cannot be read, such as one
/// with an unknown unit, stays as it was written: the part then is Invalid (CLD-064).
fn brought(c: &Connection, who: &Caller, pkg: &Element) -> Result<Vec<Brought>, ApiError> {
    let (mut s, root) = session(c, &who.organization)?;
    let import = parts_exchange::import(
        &s.doc,
        &s.registry,
        root,
        pkg,
        Behaviour::AddNew,
        &Assignment::default(),
    )
    .map_err(bad)?;
    s.commit("Package", import.changes)
        .map_err(|e| bad(e.to_string()))?;
    let unread = parts_exchange::unreadable(&s.registry, pkg);
    let mut out: Vec<Brought> = parts::parts(&s.doc)
        .map(|o| {
            let p = Part(o);
            let (key, variant) = (p.number().to_string(), p.variant().to_string());
            let mut content = rules::content_of(&s.doc, &s.registry, o);
            for u in unread
                .iter()
                .filter(|u| u.number == key && u.variant == variant)
            {
                content.properties.insert(u.key.clone(), u.text.clone());
            }
            Brought {
                kind: ElementKind::Part,
                key,
                variant,
                content,
            }
        })
        .collect();
    // Lists name accessories, which are checked against the parts written before them.
    let record = |kind, key: &str, content| Brought {
        kind,
        key: key.to_string(),
        variant: String::new(),
        content,
    };
    out.extend(s.doc.of_class(ps::LIST_CLASS).map(|o| {
        let entries = ENTRIES
            .of(&s.doc, o.id)
            .iter()
            .filter(|r| !r.text(ps::ENTRY_PART_KEY).is_empty())
            .map(|r| LibraryEntry {
                part: r.text(ps::ENTRY_PART_KEY).to_string(),
                variant: r.text(ps::ENTRY_VARIANT_KEY).to_string(),
            })
            .collect();
        let description = o.text(ps::LIST_DESCRIPTION_KEY).to_string();
        record(
            ElementKind::AccessoryList,
            o.text(ps::LIST_NAME_KEY),
            ElementContent {
                entries,
                properties: [(rules::DESCRIPTION_KEY.to_string(), description)].into(),
                document: None,
            },
        )
    }));
    out.extend(s.doc.of_class(ps::PLACEMENT_CLASS).map(|o| {
        record(
            ElementKind::Placement,
            o.text(ps::PLACEMENT_NAME_KEY),
            rules::placement_content(&s.doc, &s.registry, o),
        )
    }));
    Ok(out)
}

fn existing(
    c: &Connection,
    who: &Caller,
    kind: ElementKind,
    key: &str,
    variant: &str,
) -> Result<Option<Stored>, ApiError> {
    c.query_row(
        &format!(
            "SELECT {COLUMNS} FROM library_elements WHERE organization = ?1 AND kind = ?2
             AND key = ?3 AND variant = ?4"
        ),
        params![who.organization, super::kind_text(kind), key, variant],
        stored,
    )
    .optional()
    .map_err(internal)
}

/// Writes `b` as a draft: new, or over what the library has. Returns its id.
fn write(c: &Connection, who: &Caller, b: &Brought, known: &mut Known) -> Result<String, ApiError> {
    match existing(c, who, b.kind, &b.key, &b.variant)? {
        Some(e) => {
            write_draft(c, who, &e, &b.content, known)?;
            Ok(e.id)
        }
        None => insert(c, who, b.kind, &b.key, &b.variant, &b.content, known),
    }
}

/// Where a package's parts go.
#[derive(Debug, Deserialize)]
pub(crate) struct Into {
    /// An existing collection, by id; a new one named `name` without it.
    #[serde(default)]
    collection: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    release: bool,
}

/// What an import did.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Imported {
    parts: usize,
    /// The parts that are Invalid, by number, with why.
    invalid: Vec<String>,
    /// The collection they are in.
    collection: Option<Collection>,
}

/// `POST /library/packages?collection=…&name=…&release=…`: the parts of a parts package into
/// a new collection or one that is there; with `release`, every valid one is released.
pub(crate) async fn import_package(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(into): Query<Into>,
    body: Body,
) -> Result<axum::Json<Imported>, ApiError> {
    with(s.clone(), h.clone(), |_, who| {
        must_design(&who, "import parts")
    })
    .await?;
    let bytes = axum::body::to_bytes(body, MOST_PACKAGE)
        .await
        .map_err(|_| bad("The package is too large or its upload was cut off"))?;
    with(s, h, move |c, who| {
        // The right may have gone while the file came.
        must_design(&who, "import parts")?;
        let pkg = package(std::str::from_utf8(&bytes).map_err(|_| bad("not a parts package"))?)?;
        let tx = c.unchecked_transaction().map_err(internal)?;
        keep_definitions(&tx, &who, &pkg)?;
        let list = brought(&tx, &who, &pkg)?;
        if list.is_empty() {
            return Err(bad("The package has no parts"));
        }
        let mut known = Known::load(&tx, &who.organization)?;
        let mut ids = Vec::new();
        for b in &list {
            ids.push(write(&tx, &who, b, &mut known)?);
        }
        let mut out = Imported::default();
        for id in &ids {
            let e = super::element(&tx, &who, id)?;
            if !e.problems.is_empty() {
                out.invalid
                    .push(format!("{}: {}", e.key, e.problems.join("; ")));
            } else if into.release {
                release_one(&tx, &who, &e)?;
            }
        }
        let mut numbers: Vec<String> = list
            .iter()
            .filter(|b| b.kind == ElementKind::Part)
            .map(|b| b.key.clone())
            .collect();
        numbers.sort();
        numbers.dedup();
        out.parts = numbers.len();
        out.collection = Some(if into.collection.is_empty() {
            make_collection(
                &tx,
                &who,
                &CollectionEdit {
                    name: into.name.clone(),
                    parts: numbers,
                    ..Default::default()
                },
            )?
        } else {
            add_to_collection(&tx, &who, &into.collection, numbers)?
        });
        tx.commit().map_err(internal)?;
        Ok(axum::Json(out))
    })
    .await
}

fn add_to_collection(
    c: &Connection,
    who: &Caller,
    id: &str,
    numbers: Vec<String>,
) -> Result<Collection, ApiError> {
    let k = collection_named(c, who, id)?;
    let mut parts = k.parts;
    parts.extend(numbers);
    write_collection(c, id, &parts)?;
    collection_named(c, who, id)
}

/// A search of the library, for the catalog portal.
#[derive(Debug, Deserialize)]
pub(crate) struct PortalSearch {
    #[serde(default)]
    text: String,
}

/// `GET /library/portal?text=…`: what the catalog portal has for a library search, from five
/// characters on and for those who may use it; the library's filters do not count (CLD-061).
pub(crate) async fn portal(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(q): Query<PortalSearch>,
) -> Result<axum::Json<CatalogPage>, ApiError> {
    with(s, h, move |c, who| {
        let text = q.text.trim();
        if text.chars().count() < PORTAL_FROM || !crate::catalog::access(c, &who)?.portal {
            return Ok(axum::Json(CatalogPage::default()));
        }
        crate::catalog::find(
            c,
            &CatalogSearch {
                query: text.into(),
                ..Default::default()
            },
        )
        .map(axum::Json)
    })
    .await
}

/// One part a catalog part comes with.
#[derive(Debug, Serialize)]
pub(crate) struct Offered {
    number: String,
    variant: String,
    designation: String,
    /// The part itself, which always comes.
    required: bool,
    accessory: bool,
    /// The library's values the catalog's would replace, each as `name: old → new`.
    overwrites: Vec<String>,
}

/// What importing a catalog part offers to choose from (CLD-064).
#[derive(Debug, Serialize)]
pub(crate) struct Offer {
    part: CatalogPart,
    parts: Vec<Offered>,
    has_macro: bool,
}

/// What of a catalog part is imported.
#[derive(Debug, Deserialize)]
pub(crate) struct CatalogImport {
    /// The accessories and sub-parts, by number; all without it.
    #[serde(default)]
    parts: Option<Vec<String>>,
    /// With the macro.
    macros: bool,
    /// With manufacturer and supplier.
    manufacturer: bool,
    /// Into this collection, by id.
    #[serde(default)]
    collection: String,
}

fn from_catalog(
    c: &Connection,
    who: &Caller,
    id: &str,
) -> Result<(CatalogPart, Vec<Brought>, Element), ApiError> {
    crate::catalog::must_portal(c, who)?;
    let main = crate::catalog::part_row(c, id)?;
    let pkg = package(&crate::catalog::package_of(c, id)?)?;
    let list = brought(c, who, &pkg)?;
    Ok((main, list, pkg))
}

/// `content` over what the library has of the part: the catalog's values win, and what only
/// the library has stays (CLD-064).
fn merged(old: Option<&ElementContent>, new: &ElementContent) -> ElementContent {
    let mut out = old.cloned().unwrap_or_default();
    out.properties.extend(new.properties.clone());
    for e in &new.entries {
        if !out.entries.contains(e) {
            out.entries.push(e.clone());
        }
    }
    out
}

/// `GET /library/catalog/{id}`: what importing catalog part `id` brings and what it would
/// overwrite.
pub(crate) async fn offer(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Offer>, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "import parts")?;
        let (main, list, _) = from_catalog(c, &who, &id)?;
        let has_macro = list
            .iter()
            .map(|b| crate::catalog::part_macro(c, &b.key, &b.variant))
            .collect::<Result<Vec<_>, _>>()?
            .iter()
            .any(Option::is_some);
        let registry = seized_core::props::PropertyRegistry::standard();
        let parts = list
            .iter()
            .filter(|b| b.kind == ElementKind::Part)
            .map(|b| {
                let old = existing(c, &who, b.kind, &b.key, &b.variant)?;
                let have = old.as_ref().and_then(current);
                let overwrites = b
                    .content
                    .properties
                    .iter()
                    .filter_map(|(k, new)| {
                        let old = have?.properties.get(k).filter(|o| *o != new)?;
                        let name = registry
                            .get(parts::CLASS, split_index(k).0)
                            .map_or(k.as_str(), |d| d.name.as_str());
                        Some(format!("{name}: {old} → {new}"))
                    })
                    .collect();
                Ok(Offered {
                    required: b.key == main.number,
                    accessory: rules::is_accessory(&b.content),
                    designation: b
                        .content
                        .properties
                        .get("part.description")
                        .cloned()
                        .unwrap_or_default(),
                    number: b.key.clone(),
                    variant: b.variant.clone(),
                    overwrites,
                })
            })
            .collect::<Result<_, ApiError>>()?;
        Ok(axum::Json(Offer {
            part: main,
            parts,
            has_macro,
        }))
    })
    .await
}

/// `POST /library/catalog/{id}`: imports catalog part `id` as drafts.
pub(crate) async fn import_catalog(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(i): axum::Json<CatalogImport>,
) -> Result<axum::Json<Imported>, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "import parts")?;
        let (main, mut list, pkg) = from_catalog(c, &who, &id)?;
        let wanted = |number: &str| {
            number == main.number
                || i.parts
                    .as_ref()
                    .is_none_or(|p| p.iter().any(|n| n == number))
        };
        list.retain(|b| b.kind == ElementKind::Part && wanted(&b.key));
        let tx = c.unchecked_transaction().map_err(internal)?;
        keep_definitions(&tx, &who, &pkg)?;
        let mut known = Known::load(&tx, &who.organization)?;
        let mut out = Imported::default();
        for b in &mut list {
            b.content.entries.retain(|e| wanted(&e.part));
            if !i.manufacturer {
                b.content.properties.retain(|k, _| {
                    ![parts::MANUFACTURER_KEY, parts::SUPPLIER_KEY].contains(&k.as_str())
                });
            }
            let file = if i.macros {
                crate::catalog::part_macro(&tx, &b.key, &b.variant)?
            } else {
                None
            };
            if let Some((_, name)) = &file {
                b.content
                    .properties
                    .insert(seized_core::part_macro::SCHEMATIC_KEY.into(), name.clone());
            }
            let old = existing(&tx, &who, b.kind, &b.key, &b.variant)?;
            b.content = merged(old.as_ref().and_then(current), &b.content);
            if let Some((sha, name)) = file {
                let document = Brought {
                    kind: ElementKind::Document,
                    key: rules::document_name(&name).map_err(bad)?,
                    variant: String::new(),
                    content: ElementContent {
                        properties: [(rules::ORIGIN_KEY.to_string(), "catalog".to_string())].into(),
                        document: Some(sha),
                        ..Default::default()
                    },
                };
                write(&tx, &who, &document, &mut known)?;
            }
            let id = write(&tx, &who, b, &mut known)?;
            let e = super::element(&tx, &who, &id)?;
            if !e.problems.is_empty() {
                out.invalid
                    .push(format!("{}: {}", e.key, e.problems.join("; ")));
            }
        }
        out.parts = list.len();
        if !i.collection.is_empty() {
            out.collection = Some(add_to_collection(
                &tx,
                &who,
                &i.collection,
                vec![main.number.clone()],
            )?);
        }
        tx.commit().map_err(internal)?;
        Ok(axum::Json(out))
    })
    .await
}

/// `GET /library/elements/{id}/unreleased`: what must be released with it (CLD-062), for the
/// links of the page's message.
pub(crate) async fn unreleased(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<axum::Json<Vec<String>>, ApiError> {
    with(s, h, move |c, who| {
        must_design(&who, "release library elements")?;
        let e = super::element(c, &who, &id)?;
        let elements = all(c, &who.organization)?;
        Ok(axum::Json(
            current(&e)
                .map(|content| unreleased_references(&elements, content))
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.id.clone())
                .collect(),
        ))
    })
    .await
}
