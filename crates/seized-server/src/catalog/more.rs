//! The parts of the catalog portal the browser pages need (T14.31; spec CLD-042 to CLD-044,
//! CLD-048): what the filters offer, a part with its pictures, drawings of several parts, and
//! the manufacturers' selectors.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;

use axum::extract::{Path as UrlPath, Query, State};
use axum::http::{HeaderMap, HeaderValue, header};
use axum::response::Response;
use rusqlite::{Connection, OptionalExtension, params};
use seized_core::catalog::page_rows;
use seized_core::cloud::{
    Answers, CatalogFilters, CatalogPart, Narrowed, PartRequest, Question, Selector, SelectorWay,
};
use seized_core::object::Object;
use seized_core::parts;
use seized_core::props::PropertyRegistry;
use serde::{Deserialize, Serialize};

use super::{COLUMNS, PAGE_SIZE, all_parts, must_portal, part_row, row};
use crate::accounts::mail::escape;
use crate::parts::sheet::{Field, Shown};
use crate::storage::{bad, blob, not_found, send_blob};
use crate::{ApiError, AppState, Caller, internal, with};

/// The most parts one request names.
const MOST_NAMED: usize = 200;

/// `GET /catalog/filters` (CLD-042).
pub(crate) async fn filters(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<CatalogFilters>, ApiError> {
    with(s, h, |c, who| {
        must_portal(c, &who)?;
        let all = all_parts(c)?;
        let values = |of: &dyn Fn(&CatalogPart) -> Vec<String>| -> Vec<String> {
            let set: BTreeSet<String> = all.iter().flat_map(of).filter(|v| !v.is_empty()).collect();
            set.into_iter().collect()
        };
        Ok(axum::Json(CatalogFilters {
            manufacturers: values(&|p| vec![p.manufacturer.clone()]),
            product_groups: values(&|p| vec![p.product_group.clone()]),
            catalogs: values(&|p| vec![p.catalog.clone()]),
            classes: values(&|p| p.classes.clone()),
        }))
    })
    .await
}

/// A part with everything its page shows (CLD-044).
#[derive(Debug, Serialize)]
pub(crate) struct Detail {
    #[serde(flatten)]
    part: CatalogPart,
    fields: Vec<Field>,
    /// Whether it has pictures to open in the viewer.
    drawn: bool,
    /// The accessories the catalog has.
    matching: Vec<CatalogPart>,
}

#[derive(Debug, Deserialize)]
pub(crate) struct InLanguage {
    #[serde(default)]
    language: String,
}

/// `GET /catalog/parts/{id}?language=…` (CLD-044).
pub(crate) async fn detail(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    Query(l): Query<InLanguage>,
) -> Result<axum::Json<Detail>, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let part = part_row(c, &id)?;
        let (properties, drawn): (String, bool) = c
            .query_row(
                "SELECT properties, graphics IS NOT NULL FROM catalog_parts WHERE id = ?1",
                params![id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(internal)?;
        let matching = part
            .accessories
            .iter()
            .map(|n| numbered(c, n))
            .collect::<Result<Vec<_>, _>>()?
            .into_iter()
            .flatten()
            .collect();
        Ok(axum::Json(Detail {
            fields: fields(&properties, &part, &l.language)?,
            part,
            drawn,
            matching,
        }))
    })
    .await
}

/// The filled-in properties of `part`, named in `language`.
fn fields(properties: &str, part: &CatalogPart, language: &str) -> Result<Vec<Field>, ApiError> {
    let content = seized_core::cloud::ElementContent {
        properties: serde_json::from_str(properties).unwrap_or_default(),
        ..Default::default()
    };
    let mut s = seized_core::command::Session::new(
        seized_core::object::Document::new(),
        PropertyRegistry::standard(),
    );
    let root: Object = parts::new_database("Catalog");
    let id = root.id;
    s.doc.insert(root);
    let (made, _) =
        seized_core::cloud_library::write_part(&mut s, id, &part.number, &part.variant, &content)
            .map_err(internal)?;
    let o = s.doc.get(made).ok_or_else(|| internal("no part"))?;
    let mut list = Shown::new(language).fields(&s.registry, &s.doc, o);
    list.retain(|f| !f.value.is_empty());
    Ok(list)
}

/// The variants of part `number`.
fn numbered(c: &Connection, number: &str) -> Result<Vec<CatalogPart>, ApiError> {
    c.prepare(&format!(
        "SELECT {COLUMNS} FROM catalog_parts WHERE number = ?1 ORDER BY variant"
    ))
    .and_then(|mut q| q.query_map(params![number], row)?.collect())
    .map_err(internal)
}

/// Parts by number, or by id, separated by semicolons.
#[derive(Debug, Deserialize)]
pub(crate) struct Named {
    parts: String,
}

impl Named {
    fn list(&self) -> Result<Vec<&str>, ApiError> {
        let list: Vec<&str> = self
            .parts
            .split(';')
            .map(str::trim)
            .filter(|p| !p.is_empty())
            .collect();
        if list.len() > MOST_NAMED {
            return Err(bad("Too many parts at once"));
        }
        Ok(list)
    }
}

/// `GET /catalog/named?parts=…`: the parts with these numbers, for what a configurator sends
/// back (CLD-043).
pub(crate) async fn by_number(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(n): Query<Named>,
) -> Result<axum::Json<Vec<CatalogPart>>, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let mut out = Vec::new();
        for number in n.list()? {
            out.extend(numbered(c, number)?);
        }
        Ok(axum::Json(out))
    })
    .await
}

/// `GET /catalog/parts/{id}/graphics`: the part's pictures as the viewer shows them (CLD-044).
pub(crate) async fn graphics(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let f = with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let sha: Option<String> = c
            .query_row(
                "SELECT graphics FROM catalog_parts WHERE id = ?1",
                params![id],
                |r| r.get(0),
            )
            .optional()
            .map_err(internal)?
            .ok_or_else(|| not_found("No such catalog part"))?;
        let sha = sha.ok_or_else(|| not_found("The part has no such data"))?;
        std::fs::File::open(blob(&dir, &sha)).map_err(internal)
    })
    .await?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut r = send_blob(f, size, "graphics.json", false);
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("application/json"),
    );
    Ok(r)
}

/// `GET /catalog/commercial?parts=…`: the commercial data of parts, by id, as CSV (CLD-048).
pub(crate) async fn commercial(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(n): Query<Named>,
) -> Result<Response, ApiError> {
    let parts = with(s, h, move |c, who| {
        must_portal(c, &who)?;
        n.list()?
            .into_iter()
            .map(|id| part_row(c, id))
            .collect::<Result<Vec<_>, _>>()
    })
    .await?;
    // The mark makes spreadsheets read the text as what it is.
    let text = format!("\u{feff}{}", seized_core::catalog::commercial_csv(&parts));
    let mut r = Response::new(axum::body::Body::from(text));
    r.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static("text/csv; charset=utf-8"),
    );
    r.headers_mut().insert(
        header::CONTENT_DISPOSITION,
        HeaderValue::from_static("attachment; filename=\"commercial-data.csv\""),
    );
    Ok(r)
}

/// What goes with the drawings, in the two languages of the pages.
const README: &str = "DXF drawings of catalog parts\r\n\r\n\
Each file shows the outline of one part, to scale in millimetres, without any logic: no\r\n\
connection points, no function data. The file has the part number for a name; characters a\r\n\
file name cannot have are replaced by _, and a variant other than 1 stands behind the number.\r\n\r\n\
DXF-Zeichnungen von Katalogteilen\r\n\r\n\
Jede Datei zeigt den Umriss eines Teils, massstabsgetreu in Millimetern, ohne Logik: keine\r\n\
Anschluesse, keine Funktionsdaten. Die Datei heisst wie die Artikelnummer; Zeichen, die ein\r\n\
Dateiname nicht haben kann, sind durch _ ersetzt, und eine andere Variante als 1 steht\r\n\
hinter der Nummer.\r\n\r\n";

/// `GET /catalog/dxf?parts=…`: the DXF drawings of parts, by id, as a ZIP with a readme
/// (CLD-048). Parts without a drawing are named in the readme.
pub(crate) async fn drawings(
    State(s): State<AppState>,
    h: HeaderMap,
    Query(n): Query<Named>,
) -> Result<Response, ApiError> {
    let dir = s.dir.clone();
    let (f, _folder) = with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let folder = crate::program::Folder::new(&dir)?;
        let path = folder.path().join("dxf.zip");
        let file = std::fs::File::create(&path).map_err(internal)?;
        let mut zip = zip::ZipWriter::new(file);
        let options = zip::write::SimpleFileOptions::default();
        let (mut readme, mut names, mut lacking) =
            (README.to_string(), BTreeSet::new(), Vec::new());
        for id in n.list()? {
            let p = part_row(c, id)?;
            let sha: Option<String> = c
                .query_row(
                    "SELECT dxf FROM catalog_parts WHERE id = ?1",
                    params![id],
                    |r| r.get(0),
                )
                .map_err(internal)?;
            let Some(sha) = sha else {
                lacking.push(p.number);
                continue;
            };
            let mut name = super::file_name(&p.number);
            if p.variant != "1" {
                name = format!("{name}_{}", p.variant);
            }
            // Two numbers can come to the same name.
            let base = name.clone();
            let mut k = 1;
            while !names.insert(name.to_lowercase()) {
                k += 1;
                name = format!("{base}_{k}");
            }
            zip.start_file(format!("{name}.dxf"), options)
                .map_err(internal)?;
            let mut from = std::fs::File::open(blob(&dir, &sha)).map_err(internal)?;
            std::io::copy(&mut from, &mut zip).map_err(internal)?;
            readme.push_str(&format!("{name}.dxf  {} {}\r\n", p.manufacturer, p.number));
        }
        if names.is_empty() {
            return Err(not_found("The part has no such data"));
        }
        if !lacking.is_empty() {
            readme.push_str(&format!(
                "\r\nWithout a drawing / ohne Zeichnung: {}\r\n",
                lacking.join(", ")
            ));
        }
        zip.start_file("readme.txt", options).map_err(internal)?;
        zip.write_all(readme.as_bytes()).map_err(internal)?;
        zip.finish().map_err(internal)?;
        Ok((std::fs::File::open(&path).map_err(internal)?, folder))
    })
    .await?;
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    Ok(send_blob(f, size, "dxf.zip", false))
}

fn all_selectors(c: &Connection) -> Result<Vec<Selector>, ApiError> {
    let texts: Vec<String> = c
        .prepare("SELECT selector FROM catalog_selectors")
        .and_then(|mut q| q.query_map([], |r| r.get(0))?.collect())
        .map_err(internal)?;
    let mut out: Vec<Selector> = texts
        .iter()
        .filter_map(|t| serde_json::from_str(t).ok())
        .collect();
    out.sort_by(|a, b| (&a.manufacturer, &a.name).cmp(&(&b.manufacturer, &b.name)));
    Ok(out)
}

/// `GET /catalog/selectors` (CLD-043).
pub(crate) async fn selectors(
    State(s): State<AppState>,
    h: HeaderMap,
) -> Result<axum::Json<Vec<Selector>>, ApiError> {
    with(s, h, |c, who| {
        must_portal(c, &who)?;
        all_selectors(c).map(axum::Json)
    })
    .await
}

/// `POST /catalog/selectors/{id}`: the parts the answers lead to, and what can still be
/// answered (CLD-043). Each question offers the values that go with the other answers, so
/// that an answer can be changed.
pub(crate) async fn narrow(
    State(s): State<AppState>,
    h: HeaderMap,
    UrlPath(id): UrlPath<String>,
    axum::Json(a): axum::Json<Answers>,
) -> Result<axum::Json<Narrowed>, ApiError> {
    with(s, h, move |c, who| {
        must_portal(c, &who)?;
        let selector = all_selectors(c)?
            .into_iter()
            .find(|s| s.id == id)
            .ok_or_else(|| not_found("No such selector"))?;
        let SelectorWay::Guide(criteria) = selector.way else {
            return Err(bad("This one is on the manufacturer's page"));
        };
        let list: Vec<(CatalogPart, BTreeMap<String, String>)> = c
            .prepare(&format!(
                "SELECT {COLUMNS}, properties FROM catalog_parts
                 WHERE manufacturer = ?1 COLLATE NOCASE ORDER BY number, variant"
            ))
            .and_then(|mut q| {
                q.query_map(params![selector.manufacturer], |r| {
                    let properties: String = r.get("properties")?;
                    let mut properties: BTreeMap<String, String> =
                        serde_json::from_str(&properties).unwrap_or_default();
                    // An empty value says nothing.
                    properties.retain(|_, v| !v.trim().is_empty());
                    Ok((row(r)?, properties))
                })?
                .collect()
            })
            .map_err(internal)?;
        let given: Vec<(&str, &str)> = criteria
            .iter()
            .filter_map(|k| Some((k.property.as_str(), a.values.get(&k.property)?.as_str())))
            .filter(|(_, v)| !v.is_empty())
            .collect();
        // A part that says nothing about a criterion is no answer to its question.
        let fits = |p: &BTreeMap<String, String>, but: &str| {
            criteria.iter().any(|k| p.contains_key(&k.property))
                && given
                    .iter()
                    .filter(|(k, _)| *k != but)
                    .all(|(k, v)| p.get(*k).is_some_and(|have| have == v))
        };
        let questions = criteria
            .iter()
            .map(|k| {
                let mut values: Vec<String> = list
                    .iter()
                    .filter(|(_, p)| fits(p, &k.property))
                    .filter_map(|(_, p)| p.get(&k.property).cloned())
                    .collect();
                values.sort_by(|a, b| by_size(a, b));
                values.dedup();
                Question {
                    name: k.name.clone(),
                    property: k.property.clone(),
                    values,
                }
            })
            .collect();
        let hits: Vec<CatalogPart> = list
            .into_iter()
            .filter(|(_, p)| fits(p, ""))
            .map(|(part, _)| part)
            .collect();
        let range = page_rows(hits.len(), PAGE_SIZE, a.page);
        Ok(axum::Json(Narrowed {
            questions,
            total: hits.len(),
            rows: hits[range].to_vec(),
        }))
    })
    .await
}

/// Values in the order of their numbers, "9 A" before "10 A", then as texts.
fn by_size(a: &str, b: &str) -> std::cmp::Ordering {
    let number = |t: &str| {
        let end = t
            .find(|c: char| !(c.is_ascii_digit() || ".-".contains(c)))
            .unwrap_or(t.len());
        t[..end].parse::<f64>().unwrap_or(f64::INFINITY)
    };
    number(a).total_cmp(&number(b)).then_with(|| a.cmp(b))
}

/// What a part request is for, by the first number it has.
pub(super) fn named(r: &PartRequest) -> &str {
    [&r.part_number, &r.type_number, &r.order_number]
        .into_iter()
        .map(|t| t.trim())
        .find(|t| !t.is_empty())
        .unwrap_or_default()
}

/// Mails `rows` to `manufacturer` with who sent them, when the operator named a contact
/// (CLD-049, CLD-050). Returns whether there is one.
pub(super) fn forward(
    c: &Connection,
    who: &Caller,
    manufacturer: &str,
    subject: &str,
    rows: &[(&str, &str)],
) -> Result<bool, ApiError> {
    let contact: Option<String> = c
        .query_row(
            "SELECT contact FROM catalog_manufacturers WHERE name = ?1",
            params![manufacturer.trim()],
            |r| r.get(0),
        )
        .optional()
        .map_err(internal)?;
    let Some(contact) = contact else {
        return Ok(false);
    };
    let organization: String = c
        .query_row(
            "SELECT name FROM organizations WHERE id = ?1",
            params![who.organization],
            |r| r.get(0),
        )
        .map_err(internal)?;
    let mut body = String::from("<table>");
    let from = [
        ("From", who.account.name.as_str()),
        ("E-mail", who.account.email.as_str()),
        ("Organization", organization.as_str()),
    ];
    for (name, value) in rows
        .iter()
        .chain(&from)
        .filter(|(_, v)| !v.trim().is_empty())
    {
        body.push_str(&format!(
            "<tr><td>{name}</td><td>{}</td></tr>",
            escape(value).replace('\n', "<br>")
        ));
    }
    body.push_str("</table>");
    // What somebody typed must not add a header to the mail.
    let subject: String = subject
        .chars()
        .filter(|c| !c.is_control())
        .take(200)
        .collect();
    crate::markups::queue_mail(c, &who.organization, "", &contact, &subject, &body)
        .map_err(internal)?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_stand_in_the_order_of_their_numbers() {
        let mut v = ["10 A", "9 A", "IP 54", "2.5 A", "IP 20"];
        v.sort_by(|a, b| by_size(a, b));
        assert_eq!(v, ["2.5 A", "9 A", "10 A", "IP 20", "IP 54"]);
    }
}
