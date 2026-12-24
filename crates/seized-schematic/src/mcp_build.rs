//! The tools an agent builds a project with (MCP-005, ADR-0299): macros, connections, parts,
//! cables, terminals and numbering, each doing what its dialog or drawing tool does, with
//! typed arguments and the new objects as its answer.

use std::path::PathBuf;

use seized_core::action::{ActionContext, Channel, Effect};
use seized_core::connection::{self, ConnectionRef, End};
use seized_core::identifier::Block;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::symbol::VariantName;
use seized_geom::Point;
use serde_json::{Value as J, json};

use crate::mcp_edit::page_id;
use crate::mcp_tools::{Tool, done_output, object_id};
use crate::state::AppState;

/// The document of the open project.
fn doc(s: &AppState) -> Result<&Document, String> {
    Ok(&s.session().ok_or("No project is open")?.doc)
}

fn text<'a>(a: &'a J, k: &str) -> &'a str {
    a[k].as_str().unwrap_or("")
}

/// The argument properties that say where something goes; `more` are the tool's own.
pub(crate) fn place_schema(more: J, required: &[&str]) -> J {
    let mut schema = json!({
        "type": "object",
        "properties": {
            "page": {"type": "string", "description": "The page's id; not needed with relative_to"},
            "x": {"type": "number", "description": "mm, to the right"},
            "y": {"type": "number", "description": "mm, up"},
            "relative_to": {"type": "string", "description": "An object's id: x and y count from its insertion point, on its page"}
        }
    });
    if let (Some(to), J::Object(from)) = (schema["properties"].as_object_mut(), more) {
        to.extend(from);
    }
    let mut all: Vec<&str> = required.to_vec();
    all.extend(["x", "y"]);
    schema["required"] = json!(all);
    schema
}

/// Where [`place_schema`]'s arguments point: the page and the point on it.
pub(crate) fn place_of(s: &AppState, a: &J) -> Result<(ObjectId, Point), String> {
    let d = Point::new(
        a["x"].as_f64().ok_or("Give x in mm")?,
        a["y"].as_f64().ok_or("Give y in mm")?,
    );
    if a["relative_to"].is_null() {
        if a["page"].is_null() {
            return Err("Name the page, or an object with relative_to".into());
        }
        return Ok((page_id(s, &a["page"])?, d));
    }
    let id = object_id(&a["relative_to"])?;
    let doc = doc(s)?;
    let o = doc
        .get(id)
        .ok_or_else(|| format!("There is no object {}", id.0))?;
    let page =
        seized_core::find::page_of(doc, o).ok_or("The object relative_to names is on no page")?;
    if !a["page"].is_null() && page_id(s, &a["page"])? != page {
        return Err("The object relative_to names is on another page".into());
    }
    let from = seized_core::component::insertion_point(o)
        .ok_or("The object relative_to names has no insertion point")?;
    Ok((page, Point::new(from.x + d.x, from.y + d.y)))
}

/// The connection points of placed object `o`, each where it lies: what an agent aligns the
/// next symbol with, as points opposite each other connect by themselves.
pub(crate) fn points(doc: &Document, o: &Object) -> J {
    connection::object_points(doc, o)
        .iter()
        .map(|p| {
            json!({
                "point": p.point,
                "designation": designation(o, p.point),
                "x": p.at.x,
                "y": p.at.y,
                "direction": format!("{:?}", p.direction).to_lowercase(),
            })
        })
        .collect()
}

/// The designation of connection point `point` (from 1) of function `o`.
fn designation(o: &Object, point: usize) -> &str {
    u16::try_from(point)
        .ok()
        .and_then(|k| o.props.get(seized_core::symbol::POINT_DESIGNATION, k))
        .and_then(seized_core::value::Value::as_text)
        .unwrap_or("")
}

/// An object as an answer names it: its id, its device tag and its connection points.
pub(crate) fn described(s: &AppState, id: ObjectId) -> J {
    let mut j = named(s, id);
    if let Ok(d) = doc(s)
        && let Some(o) = d.get(id)
    {
        let points = points(d, o);
        if points.as_array().is_some_and(|p| !p.is_empty()) {
            j["points"] = points;
        }
    }
    j
}

/// Object `id` by its id, class and, a device, its tag and a terminal's designation.
pub(crate) fn named(s: &AppState, id: ObjectId) -> J {
    let Some(o) = doc(s).ok().and_then(|d| d.get(id)) else {
        return J::Null;
    };
    let mut j = json!({"id": id.0.to_string(), "class": o.class});
    if o.class == seized_core::function::CLASS {
        j["device_tag"] =
            json!(seized_core::function::Function(o).device_tag(&s.completion().syntax));
        let designation = o.text(seized_core::terminal::DESIGNATION_KEY);
        if !designation.is_empty() {
            j["designation"] = json!(designation);
        }
    }
    j
}

/// What [`described`] answers.
pub(crate) fn described_output() -> J {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "string"},
            "class": {"type": "string"},
            "device_tag": {"type": "string"},
            "designation": {"type": "string", "description": "A terminal's designation in its strip"},
            "points": {"type": "array", "description": "The connection points with their place on the page"}
        },
        "required": ["id"]
    })
}

fn objects_output() -> J {
    json!({
        "type": "object",
        "properties": {"objects": {"type": "array", "items": described_output()}},
        "required": ["objects"]
    })
}

fn objects(s: &AppState, ids: &[ObjectId]) -> J {
    json!({"objects": ids.iter().map(|id| described(s, *id)).collect::<Vec<_>>()})
}

/// The macro file an agent names: a path, or a file of the macros folder.
fn macro_path(s: &AppState, a: &J) -> Result<PathBuf, String> {
    let file = text(a, "file");
    if file.is_empty() {
        return Err("Name the macro file".into());
    }
    Ok(s.macros_dir.join(file))
}

fn macro_letter(a: &J) -> Result<Option<char>, String> {
    match text(a, "variant") {
        "" => Ok(None),
        v => VariantName::parse(v)
            .and_then(|v| v.label().chars().next())
            .map(Some)
            .ok_or_else(|| format!("There is no variant {v}")),
    }
}

fn macro_place(s: &mut AppState, a: &J) -> Result<J, String> {
    let (page, at) = place_of(s, a)?;
    let path = macro_path(s, a)?;
    let variants = seized_store::macro_file::variants(&path)?;
    let letter = match macro_letter(a)? {
        Some(l) => l,
        None => {
            let ty = doc(s)?
                .get(page)
                .map(|p| seized_core::page::PageRef(p).page_type())
                .ok_or("The page is gone")?;
            seized_core::macros::variant_for_page(&variants, ty)
                .or_else(|| variants.first().map(|v| v.letter))
                .ok_or_else(|| format!("{} holds no variant", path.display()))?
        }
    };
    let ids = s.unattended(|s| s.place_macro(&path, letter, page, at))?;
    let set = text(a, "value_set");
    if !set.is_empty() {
        let placeholders: Vec<ObjectId> = ids
            .iter()
            .copied()
            .filter(|id| doc(s).is_ok_and(|d| d.get(*id).is_some_and(seized_core::placeholder::is)))
            .collect();
        if s.assign_value_set(&placeholders, set, None, &[])? == 0 {
            return Err(format!("The macro has no value set {set}"));
        }
    }
    Ok(objects(s, &ids))
}

fn macro_insert_pages(s: &mut AppState, a: &J) -> Result<J, String> {
    let path = macro_path(s, a)?;
    let letter = macro_letter(a)?;
    let before: std::collections::HashSet<ObjectId> = page_ids(s).into_iter().collect();
    let mut d = s.page_macro_paste(&path, letter)?;
    d.overwrite = false;
    for (b, v) in structure_of(a) {
        for r in &mut d.rows {
            match r.structure.iter_mut().find(|(x, _)| *x == b) {
                Some((_, old)) => old.clone_from(&v),
                None => r.structure.push((b, v.clone())),
            }
        }
    }
    let name = text(a, "name");
    if !name.is_empty() {
        seized_core::page_copy::number_rows(&mut d.rows, name, 1);
    }
    s.unattended(|s| s.paste_pages(&d))?;
    let new: Vec<J> = page_ids(s)
        .into_iter()
        .filter(|p| !before.contains(p))
        .map(|p| json!({"id": p.0.to_string(), "name": s.page_title(p).unwrap_or_default()}))
        .collect();
    Ok(json!({"pages": new}))
}

/// The function and location arguments `a` gives, as the structure they set.
fn structure_of(a: &J) -> Vec<(Block, String)> {
    [
        ("function", Block::FunctionDesignation),
        ("location", Block::LocationDesignation),
    ]
    .into_iter()
    .filter_map(|(k, b)| Some((b, a[k].as_str()?.to_string())))
    .collect()
}

fn page_ids(s: &AppState) -> Vec<ObjectId> {
    s.page_index()
        .map(|x| x.order().to_vec())
        .unwrap_or_default()
}

/// The end `v` names: a function's id and the designation or the number (from 1) of one of
/// its connection points; one with a single point needs none.
fn end(s: &AppState, v: &J) -> Result<Option<End>, String> {
    if v.is_null() {
        return Ok(None);
    }
    let function = object_id(&v["id"])?;
    let o = doc(s)?
        .get(function)
        .filter(|o| o.class == seized_core::function::CLASS)
        .ok_or_else(|| format!("{} is no function", function.0))?;
    let count = seized_core::function::Function(o).point_count().max(1);
    let named = |t: &str| (1..=count).find(|k| designation(o, *k) == t);
    let point = match &v["point"] {
        J::Null if count == 1 => 1,
        J::Null => {
            return Err(format!(
                "{} has {count} connection points: name one",
                function.0
            ));
        }
        J::String(t) => named(t)
            .or_else(|| t.parse().ok())
            .filter(|k| (1..=count).contains(k))
            .ok_or_else(|| format!("{} has no connection point {t}", function.0))?,
        n => n
            .as_u64()
            .and_then(|n| usize::try_from(n).ok())
            .filter(|k| (1..=count).contains(k))
            .ok_or_else(|| format!("{} has no connection point {n}", function.0))?,
    };
    Ok(Some(End { function, point }))
}

fn end_schema(what: &str) -> J {
    json!({
        "type": "object",
        "description": what,
        "properties": {
            "id": {"type": "string", "description": "The function's id"},
            "point": {"type": ["string", "integer"], "description": "Its connection point: the designation, or the number from 1"}
        },
        "required": ["id"]
    })
}

/// A connection as an answer names it.
pub(crate) fn connection_json(s: &AppState, id: ObjectId) -> J {
    let Some(c) = doc(s)
        .ok()
        .and_then(|d| d.get(id))
        .and_then(ConnectionRef::of)
    else {
        return J::Null;
    };
    let side = |e: Option<End>| {
        e.map(|e| {
            json!({
                "id": e.function.0.to_string(),
                "point": e.point,
                "label": crate::definition_point_ui::end_label(s, Some(e)),
            })
        })
    };
    json!({
        "id": id.0.to_string(),
        "source": side(c.source()),
        "target": side(c.target()),
        "placed": !seized_core::unplaced::is_unplaced(c.0),
        "color": c.0.text(seized_core::connection_data::COLOR_KEY),
        "cross_section": seized_core::connection_data::cross_section_text(c.0),
    })
}

fn connection_output() -> J {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "string"},
            "source": {"type": ["object", "null"]},
            "target": {"type": ["object", "null"]},
            "placed": {"type": "boolean"},
            "color": {"type": "string"},
            "cross_section": {"type": "string"}
        },
        "required": ["id"]
    })
}

fn connection_create(s: &mut AppState, a: &J) -> Result<J, String> {
    let d = crate::connection_nav::NewDialog {
        definition: text(a, "definition").into(),
        source: end(s, &a["source"])?,
        target: end(s, &a["target"])?,
    };
    if d.source.is_none() || d.target.is_none() {
        return Err("Name the source and the target".into());
    }
    if d.source == d.target {
        return Err("Source and target are the same connection point".into());
    }
    let id = s.new_connection(&d)?;
    set_connection_data(s, &[id], a)?;
    Ok(connection_json(s, id))
}

/// The data of a connection a tool sets: argument, property.
const CONNECTION_DATA: [(&str, &str); 4] = [
    ("color", seized_core::connection_data::COLOR_KEY),
    (
        "cross_section",
        seized_core::connection_data::CROSS_SECTION_KEY,
    ),
    ("designation", seized_core::connection_data::DESIGNATION_KEY),
    ("remark", seized_core::connection_data::REMARK_KEY),
];

fn connection_data_schema() -> serde_json::Map<String, J> {
    let mut m = serde_json::Map::new();
    for (k, what) in [
        (
            "color",
            "The colour as the project writes it, e.g. BK or GNYE",
        ),
        ("cross_section", "The cross-section or gauge, e.g. 1.5"),
        ("designation", "The connection's designation (wire number)"),
        ("remark", "A remark"),
    ] {
        m.insert(k.into(), json!({"type": "string", "description": what}));
    }
    m
}

/// Sets what `a` gives of [`CONNECTION_DATA`] on connections `ids`, as the connections
/// navigator does: a placed one keeps it at its definition point.
fn set_connection_data(s: &mut AppState, ids: &[ObjectId], a: &J) -> Result<usize, String> {
    let given: Vec<(&str, &str)> = CONNECTION_DATA
        .iter()
        .filter_map(|(k, key)| Some((*key, a[*k].as_str()?)))
        .collect();
    if given.is_empty() {
        return Ok(0);
    }
    let lang = s.lang.clone();
    let mut n = 0;
    for id in ids {
        let values = given
            .iter()
            .map(|(key, t)| {
                let def = s.property_def(&[*id], key)?;
                Ok((*key, seized_core::props::parse_value(&def, t, None, &lang)?))
            })
            .collect::<Result<Vec<_>, String>>()?;
        let x = s.session().ok_or("No project is open")?;
        let changes = seized_core::unplaced::set_data(&x.doc, *id, &values, &x.connections)?;
        if !changes.is_empty() {
            n += 1;
            s.commit_connections("Connection data", changes)?;
        }
    }
    if n > 0 {
        s.update_connections(true)?;
    }
    Ok(n)
}

/// The connections `v` lists.
fn connection_ids(s: &AppState, v: &J) -> Result<Vec<ObjectId>, String> {
    let d = doc(s)?;
    v.as_array()
        .into_iter()
        .flatten()
        .map(|v| {
            let id = object_id(v)?;
            d.get(id)
                .and_then(ConnectionRef::of)
                .map(|_| id)
                .ok_or_else(|| format!("{} is no connection", id.0))
        })
        .collect()
}

/// Disconnects: an unplaced connection is deleted, the line of a placed one interrupted in
/// its middle, which is what the editor's Interrupt connection does.
fn connection_delete(s: &mut AppState, a: &J) -> Result<J, String> {
    let ids = connection_ids(s, &a["ids"])?;
    let (unplaced, placed): (Vec<_>, Vec<_>) = {
        let d = doc(s)?;
        ids.iter()
            .partition(|id| d.get(**id).is_some_and(seized_core::unplaced::is_unplaced))
    };
    if !unplaced.is_empty() {
        s.delete_connections(&unplaced)?;
    }
    for id in &placed {
        let x = s.session().ok_or("No project is open")?;
        let Some(c) = x.doc.get(*id).and_then(ConnectionRef::of) else {
            // An interruption before took it along.
            continue;
        };
        let page = *c
            .pages()
            .first()
            .ok_or("A connection is on no page; delete what makes it")?;
        let (p, q) = longest_line(&x.doc, c, &x.connections)
            .ok_or("A connection has no line on its page to interrupt")?;
        let at = Point::new((p.x + q.x) / 2.0, (p.y + q.y) / 2.0);
        let (_, changes) = seized_core::connection_symbol::interrupt(&x.doc, page, at, 0.1)?
            .ok_or("A connection has no line on its page to interrupt")?;
        s.commit_on_page(page, "Interrupt connection".into(), changes)?;
    }
    if !placed.is_empty() {
        s.update_connections(true)?;
    }
    Ok(json!({"changed": ids.len()}))
}

/// The connections drawn on page `page`, each with the longest line of its course.
pub(crate) fn connection_lines(
    x: &seized_core::command::Session,
    page: ObjectId,
) -> Vec<(ObjectId, Point, Point)> {
    // Derived once for the page, not once for each connection.
    let courses = connection::derive(&x.doc, &[page].into(), &x.connections);
    connection::connections(&x.doc)
        .filter(|c| c.pages().first() == Some(&page))
        .filter_map(|c| {
            let (a, b) = (c.source()?, c.target()?);
            let w = courses
                .iter()
                .find(|w| (w.source, w.target) == (a, b) || (w.source, w.target) == (b, a))?;
            let (p, q) = longest(&w.lines)?;
            Some((c.0.id, p, q))
        })
        .collect()
}

fn longest(lines: &[(Point, Point)]) -> Option<(Point, Point)> {
    lines
        .iter()
        .copied()
        .max_by(|(a, b), (c, d)| a.distance(*b).total_cmp(&c.distance(*d)))
}

/// The longest line of connection `c`'s course on its page.
fn longest_line(
    d: &Document,
    c: ConnectionRef<'_>,
    options: &connection::Options,
) -> Option<(Point, Point)> {
    longest(&connection::course_of(d, c, options)?.lines)
}

/// The connection symbols a tool places, by the name it gives them.
const SYMBOLS: [(&str, u32); 5] = [
    ("angle", seized_core::connection_symbol::ANGLE),
    ("t_node", seized_core::connection_symbol::T_NODE),
    (
        "double_junction",
        seized_core::connection_symbol::DOUBLE_JUNCTION,
    ),
    ("jumper", seized_core::connection_symbol::JUMPER),
    ("break_point", seized_core::connection_symbol::BREAK_POINT),
];

fn connection_symbol(s: &mut AppState, a: &J) -> Result<J, String> {
    let (page, at) = place_of(s, a)?;
    let kind = text(a, "kind");
    let number = SYMBOLS
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, n)| *n)
        .ok_or_else(|| format!("There is no connection symbol {kind}"))?;
    let variant = match text(a, "variant") {
        "" => VariantName::A,
        v => VariantName::parse(v).ok_or_else(|| format!("There is no variant {v}"))?,
    };
    let choice = seized_core::connection_symbol::Placement {
        number,
        variant,
        target_variant: a["target_variant"]
            .as_u64()
            .and_then(|n| u16::try_from(n).ok())
            .unwrap_or(1),
        specify_targets: true,
        draw_as_point: false,
    };
    let id = s.place_connection_symbol(page, at, choice)?;
    Ok(described(s, id))
}

fn connections_update(s: &mut AppState, _: &J) -> Result<J, String> {
    let n = s.update_connections(true)?;
    Ok(json!({"changed": n, "connections": connection::connections(doc(s)?).count()}))
}

fn connections_list(s: &mut AppState, a: &J) -> Result<J, String> {
    let page = (!a["page"].is_null())
        .then(|| page_id(s, &a["page"]))
        .transpose()?;
    let device = (!a["device"].is_null())
        .then(|| object_id(&a["device"]))
        .transpose()?;
    let d = doc(s)?;
    let functions = device.map(|f| {
        let mut all = seized_core::function::device_of(d, f, &s.completion());
        all.push(f);
        all
    });
    let ids: Vec<ObjectId> = connection::connections(d)
        .filter(|c| page.is_none_or(|p| c.pages().contains(&p)))
        .filter(|c| {
            functions.as_ref().is_none_or(|f| {
                [c.source(), c.target()]
                    .into_iter()
                    .flatten()
                    .any(|e| f.contains(&e.function))
            })
        })
        .map(|c| c.0.id)
        .collect();
    let offset = a["offset"].as_u64().unwrap_or(0) as usize;
    let limit = a["limit"].as_u64().unwrap_or(200) as usize;
    let items: Vec<J> = ids
        .iter()
        .skip(offset)
        .take(limit)
        .map(|id| connection_json(s, *id))
        .collect();
    let next = (offset + items.len() < ids.len()).then_some(offset + items.len());
    Ok(json!({"total": ids.len(), "items": items, "next_offset": next}))
}

fn parts_find(s: &mut AppState, a: &J) -> Result<J, String> {
    let words: Vec<String> = text(a, "text")
        .to_lowercase()
        .split_whitespace()
        .map(String::from)
        .collect();
    let limit = a["limit"].as_u64().unwrap_or(50) as usize;
    let lang = s.lang.clone();
    let db = &s.parts_database()?.session.doc;
    let mut total = 0;
    let mut items = Vec::new();
    for o in seized_core::parts::parts(db) {
        let p = seized_core::parts::Part(o);
        let shown = |k: &str| {
            o.get(k)
                .map(|v| match v {
                    seized_core::value::Value::MlText(m) => {
                        m.get(&lang, &lang).unwrap_or("").to_string()
                    }
                    v => seized_core::settings::value_text(v),
                })
                .unwrap_or_default()
        };
        let facts = [
            ("number", p.number().to_string()),
            ("variant", p.variant().to_string()),
            ("type", shown("part.type_number")),
            ("description", shown("part.description")),
            ("manufacturer", shown(seized_core::parts::MANUFACTURER_KEY)),
        ];
        let all = facts
            .iter()
            .map(|(_, v)| v.to_lowercase())
            .collect::<Vec<_>>()
            .join(" ");
        if words.iter().all(|w| all.contains(w)) {
            total += 1;
            if items.len() < limit {
                items.push(J::Object(
                    facts
                        .into_iter()
                        .filter(|(k, v)| *k == "number" || !v.is_empty())
                        .map(|(k, v)| (k.to_string(), J::String(v)))
                        .collect(),
                ));
            }
        }
    }
    Ok(json!({"total": total, "items": items}))
}

fn device_assign_part(s: &mut AppState, a: &J) -> Result<J, String> {
    let id = object_id(&a["id"])?;
    doc(s)?
        .get(id)
        .filter(|o| o.class == seized_core::function::CLASS)
        .ok_or_else(|| format!("{} is no function", id.0))?;
    let main = s.device_main(id);
    s.unattended(|s| {
        s.add_part_to_device(
            main,
            text(a, "number"),
            text(a, "variant"),
            a["replace"] == J::Bool(true),
        )
    })?;
    Ok(json!({"id": main.0.to_string(), "parts": crate::mcp_read::part_rows(doc(s)?, main)}))
}

/// The cable's device tag as the project shows it.
fn cable_dt(s: &AppState, id: ObjectId) -> Result<String, String> {
    seized_core::cable::cable_of(doc(s)?, id, &s.completion())
        .map(|c| c.dt)
        .ok_or_else(|| "The cable is gone".into())
}

/// Gives cable `dt` its part and the part's conductors to its connections; a part that names
/// no conductors has none to give.
fn set_cable_part(s: &mut AppState, dt: &str, number: &str, variant: &str) -> Result<(), String> {
    s.set_cable_part(dt, number, variant)?;
    let d = doc(s)?;
    let conductors = seized_core::part_reference::stored(d, number, variant)
        .is_some_and(|p| !seized_core::cable_parts::conductors(d, p.id).is_empty());
    if conductors {
        s.assign_cable_connections(dt, seized_core::cable_parts::Assign::ReassignAll)?;
    }
    Ok(())
}

fn cable_create(s: &mut AppState, a: &J) -> Result<J, String> {
    let connections = connection_ids(s, &a["connections"])?;
    let id = if a["from"].is_null() {
        let d = crate::device_nav::GenerateDialog {
            full_dt: text(a, "device_tag").into(),
            definition: seized_core::cable::definition_key(false).ok_or("no cable definition")?,
            points: 0,
            pattern: String::new(),
            several: false,
            choosing: None,
            structure: None,
            topology: false,
            error: None,
        };
        if d.full_dt.is_empty() {
            return Err("Give the cable's device tag, or the line it is drawn along".into());
        }
        *s.create_functions(&d)?.first().ok_or("no cable was made")?
    } else {
        let page = page_id(s, &a["page"])?;
        let at = |k: &str| {
            Ok::<_, String>(Point::new(
                a[k]["x"].as_f64().ok_or("Give x in mm")?,
                a[k]["y"].as_f64().ok_or("Give y in mm")?,
            ))
        };
        let (from, to) = (at("from")?, at("to")?);
        let c = s.completion();
        let (id, changes) = seized_core::cable::new_line(doc(s)?, page, from, to, false, &c)?;
        s.commit_on_page(page, "Insert cable definition line".into(), changes)?;
        s.update_connections(true)?;
        if !text(a, "device_tag").is_empty() {
            s.rename_device(&crate::device_nav::RenameDialog {
                functions: vec![id],
                full_dt: text(a, "device_tag").into(),
                error: None,
            })?;
            s.update_connections(true)?;
        }
        id
    };
    if !connections.is_empty() {
        let mut d = s.edit_cable_dialog(id)?;
        d.add = connections.into_iter().collect();
        s.apply_edit_cable(&d)?;
    }
    if !text(a, "part").is_empty() {
        let dt = cable_dt(s, id)?;
        set_cable_part(s, &dt, text(a, "part"), text(a, "part_variant"))?;
    }
    cable_json(s, id)
}

fn cable_json(s: &AppState, id: ObjectId) -> Result<J, String> {
    let c =
        seized_core::cable::cable_of(doc(s)?, id, &s.completion()).ok_or("The cable is gone")?;
    let connections: Vec<J> = c
        .connections
        .iter()
        .map(|id| connection_json(s, *id))
        .collect();
    Ok(json!({"id": id.0.to_string(), "device_tag": c.dt, "connections": connections}))
}

fn terminal_create(s: &mut AppState, a: &J) -> Result<J, String> {
    let definition = match text(a, "definition") {
        "" => seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::Terminal
                    && !d.deprecated
                    && d.point_count() == Some(2)
            })
            .map(|d| d.key.clone())
            .ok_or("no terminal definition")?,
        d => d.to_string(),
    };
    let ids = if text(a, "part").is_empty() {
        s.create_functions(&crate::device_nav::GenerateDialog {
            full_dt: text(a, "strip").into(),
            definition,
            points: 2,
            pattern: text(a, "designations").into(),
            several: true,
            choosing: None,
            structure: None,
            topology: false,
            error: None,
        })?
    } else {
        s.generate_terminal_devices(&crate::terminal_devices_ui::NewTerminals {
            pattern: text(a, "designations").into(),
            number: text(a, "part").into(),
            variant: text(a, "part_variant").into(),
            ..crate::terminal_devices_ui::NewTerminals::for_strip(text(a, "strip").into(), true)
        })?
        .into_iter()
        .flatten()
        .collect()
    };
    Ok(objects(s, &ids))
}

/// Numbers one kind of object through the Renumber action, whose options these are.
fn numbering_run(s: &mut AppState, a: &J) -> Result<J, String> {
    let mut c = ActionContext::new();
    let kind = text(a, "kind");
    c.set("TYPE", kind.to_uppercase());
    if kind == "terminals" {
        // The action's own choice is the terminals still marked `?`, of whole strips.
        c.set("POSTNUMERATE", "0");
        c.set("EXTENT", "0");
    }
    for (k, p) in [("start", "STARTVALUE"), ("step", "STEPVALUE")] {
        if let Some(n) = a[k].as_u64() {
            c.set(p, n.to_string());
        }
    }
    if !text(a, "scheme").is_empty() {
        c.set("CONFIGSCHEME", text(a, "scheme"));
    }
    let mark = s.session().ok_or("No project is open")?.history.mark();
    let ids = a["ids"]
        .as_array()
        .into_iter()
        .flatten()
        .map(object_id)
        .collect::<Result<Vec<_>, _>>()?;
    // The action numbers what is selected: the user's own selection and view come back.
    let view = s.user_view();
    let chosen = if ids.is_empty() {
        Ok(())
    } else {
        c.set("USESELECTION", "1");
        match kind {
            // These may be unplaced, which no selection on a page can hold.
            "terminals" => {
                s.extra_selection = ids.iter().copied().collect();
                Ok(())
            }
            "cables" => {
                s.cable_nav.selected.clone_from(&ids);
                Ok(())
            }
            _ => s.select_objects(&ids, false),
        }
    };
    let ran = chosen.and_then(|()| {
        s.run_action(Some(Channel::Script), "Renumber", &mut c)
            .map_err(|e| e.to_string())
    });
    s.restore_user_view(view);
    ran?;
    let changed = s
        .session()
        .map_or(0, |x| x.history.changed_since(mark).len());
    Ok(json!({"changed": changed}))
}

fn page_move(s: &mut AppState, a: &J) -> Result<J, String> {
    let pages = a["pages"]
        .as_array()
        .ok_or("Give the pages as a list")?
        .iter()
        .map(|p| page_id(s, p))
        .collect::<Result<Vec<_>, _>>()?;
    let assign = structure_of(a);
    if assign.is_empty() {
        return Err("Name the function or the location the pages go to".into());
    }
    s.move_pages_to(&pages, &assign)?;
    Ok(json!({"pages": pages
        .iter()
        .map(|p| json!({"id": p.0.to_string(), "name": s.page_title(*p).unwrap_or_default()}))
        .collect::<Vec<_>>()}))
}

fn pages_output() -> J {
    json!({
        "type": "object",
        "properties": {"pages": {"type": "array", "items": {
            "type": "object",
            "properties": {"id": {"type": "string"}, "name": {"type": "string"}},
            "required": ["id", "name"]
        }}},
        "required": ["pages"]
    })
}

fn cable_output() -> J {
    json!({
        "type": "object",
        "properties": {
            "id": {"type": "string"},
            "device_tag": {"type": "string"},
            "connections": {"type": "array", "items": connection_output()}
        },
        "required": ["id", "device_tag", "connections"]
    })
}

fn point_schema(what: &str) -> J {
    json!({
        "type": "object",
        "description": what,
        "properties": {"x": {"type": "number"}, "y": {"type": "number"}},
        "required": ["x", "y"]
    })
}

/// The building tools.
pub(crate) const BUILD: [Tool; 15] = [
    Tool {
        name: "macro.place",
        title: "Place a macro",
        description: "Places a window or symbol macro on a page with its handle at a point, its devices numbered as the editor numbers copies; answers the objects placed (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            place_schema(
                json!({
                    "file": {"type": "string", "description": "The macro file: a name in the macros folder (seized://guidance/libraries lists them) or a full path"},
                    "variant": {"type": "string", "description": "The variant letter; the one for the page's type when not given"},
                    "value_set": {"type": "string", "description": "The value set its placeholder objects take"}
                }),
                &["file"],
            )
        },
        output: objects_output,
        run: |s, _, a| macro_place(s, a),
    },
    Tool {
        name: "macro.insert_pages",
        title: "Insert a page macro",
        description: "Inserts the pages of a page macro with the names and structure they were saved with, or those given; answers the new pages (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "file": {"type": "string", "description": "The macro file: a name in the macros folder or a full path"},
                    "variant": {"type": "string", "description": "The variant letter; the first when not given"},
                    "name": {"type": "string", "description": "The first page's name, counted up for the others"},
                    "function": {"type": "string", "description": "The function designation (=)"},
                    "location": {"type": "string", "description": "The location designation (+)"}
                },
                "required": ["file"]
            })
        },
        output: pages_output,
        run: |s, _, a| macro_insert_pages(s, a),
    },
    Tool {
        name: "page.move",
        title: "Move pages",
        description: "Moves pages into another structure (function and location); answers them with their new names (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "pages": {"type": "array", "items": {"type": "string"}, "minItems": 1},
                    "function": {"type": "string", "description": "The function designation (=)"},
                    "location": {"type": "string", "description": "The location designation (+)"}
                },
                "required": ["pages"]
            })
        },
        output: pages_output,
        run: |s, _, a| page_move(s, a),
    },
    Tool {
        name: "connections.list",
        title: "Connections",
        description: "The project's connections with both ends, colour and cross-section, of a page or of a device when named, a page of results at a time (MCP-004)",
        effect: Effect::Read,
        dry_run: false,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "page": {"type": "string"},
                    "device": {"type": "string", "description": "A function's id: the connections of its device"},
                    "offset": {"type": "integer", "minimum": 0},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 500}
                }
            })
        },
        output: || {
            json!({
                "type": "object",
                "properties": {
                    "total": {"type": "integer"},
                    "items": {"type": "array", "items": connection_output()},
                    "next_offset": {"type": ["integer", "null"]}
                },
                "required": ["total", "items"]
            })
        },
        run: |s, _, a| connections_list(s, a),
    },
    Tool {
        name: "connections.update",
        title: "Generate connections",
        description: "Generates the connections of the whole project again from its pages: connection points opposite each other connect by themselves. Cross-references follow the drawing and need no step (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: crate::mcp_tools::no_input,
        output: || json!({"type": "object", "properties": {"changed": {"type": "integer"}, "connections": {"type": "integer"}}, "required": ["changed", "connections"]}),
        run: |s, _, a| connections_update(s, a),
    },
    Tool {
        name: "connection.create",
        title: "Connect two points",
        description: "Connects two connection points without drawing a line (an unplaced connection). To draw one, place the symbols with their points opposite each other, or lead the line with connection.place_symbol (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            let mut p = connection_data_schema();
            p.insert("source".into(), end_schema("Where it starts"));
            p.insert("target".into(), end_schema("Where it ends"));
            p.insert("definition".into(), json!({"type": "string", "description": "Its function definition; the one of the point's type when not given"}));
            json!({"type": "object", "properties": p, "required": ["source", "target"]})
        },
        output: connection_output,
        run: |s, _, a| connection_create(s, a),
    },
    Tool {
        name: "connection.set",
        title: "Set connection data",
        description: "Sets colour, cross-section, designation or remark of connections; a placed one keeps them at a definition point on its line, as the navigator does (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            let mut p = connection_data_schema();
            p.insert(
                "ids".into(),
                json!({"type": "array", "items": {"type": "string"}, "minItems": 1}),
            );
            json!({"type": "object", "properties": p, "required": ["ids"]})
        },
        output: done_output,
        run: |s, _, a| {
            let ids = connection_ids(s, &a["ids"])?;
            Ok(json!({"changed": set_connection_data(s, &ids, a)?}))
        },
    },
    Tool {
        name: "connection.delete",
        title: "Disconnect",
        description: "Takes connections away: an unplaced one is deleted, the line of a placed one interrupted (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {"ids": {"type": "array", "items": {"type": "string"}, "minItems": 1}},
                "required": ["ids"]
            })
        },
        output: done_output,
        run: |s, _, a| connection_delete(s, a),
    },
    Tool {
        name: "connection.place_symbol",
        title: "Place a connection symbol",
        description: "Leads or branches lines: an angle, T-node, double junction, jumper or break point on a page. Its variants are its turned and mirrored forms; the answer's points say which way each one faces (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            place_schema(
                json!({
                    "kind": {"type": "string", "enum": SYMBOLS.map(|(k, _)| k)},
                    "variant": {"type": "string", "description": "The variant letter, A by default"},
                    "target_variant": {"type": "integer", "minimum": 1, "description": "For T-nodes, junctions and jumpers: which target is reached first, 1 by default"}
                }),
                &["kind"],
            )
        },
        output: described_output,
        run: |s, _, a| connection_symbol(s, a),
    },
    Tool {
        name: "parts.find",
        title: "Find parts",
        description: "Parts of the parts database whose number, type, description or manufacturer hold every word of `text` (MCP-004)",
        effect: Effect::Read,
        dry_run: false,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "text": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 500}
                }
            })
        },
        output: || json!({"type": "object", "properties": {"total": {"type": "integer"}, "items": {"type": "array"}}, "required": ["total", "items"]}),
        run: |s, _, a| parts_find(s, a),
    },
    Tool {
        name: "device.assign_part",
        title: "Assign a part",
        description: "Gives the device of function `id` part `number` of the parts database, after its parts or in their place (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string", "description": "A function of the device"},
                    "number": {"type": "string"},
                    "variant": {"type": "string"},
                    "replace": {"type": "boolean", "description": "true: in place of its parts"}
                },
                "required": ["id", "number"]
            })
        },
        output: || json!({"type": "object", "properties": {"id": {"type": "string"}, "parts": {"type": "array"}}, "required": ["id", "parts"]}),
        run: |s, _, a| device_assign_part(s, a),
    },
    Tool {
        name: "cable.create",
        title: "Create a cable",
        description: "Creates a cable: drawn from `from` to `to` across the lines of the connections it takes, or unplaced with a `device_tag`; `connections` adds more. A `part` gives its conductors to the connections (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "page": {"type": "string"},
                    "from": point_schema("Where the cable's line starts, mm"),
                    "to": point_schema("Where the cable's line ends, mm"),
                    "device_tag": {"type": "string", "description": "Its device tag, e.g. -W1; numbered as the editor numbers when not given"},
                    "connections": {"type": "array", "items": {"type": "string"}, "description": "Connections it takes besides those its line crosses"},
                    "part": {"type": "string", "description": "The number of its cable part"},
                    "part_variant": {"type": "string"}
                }
            })
        },
        output: cable_output,
        run: |s, _, a| cable_create(s, a),
    },
    Tool {
        name: "terminal.create",
        title: "Create terminals",
        description: "Creates the terminals `designations` (a numbering pattern: 1-5, or 1,2,PE) of strip `strip`, unplaced; symbol.place draws a terminal instead (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "strip": {"type": "string", "description": "The strip's device tag, e.g. -X1"},
                    "designations": {"type": "string"},
                    "definition": {"type": "string", "description": "Their function definition; a terminal with two points when not given"},
                    "part": {"type": "string", "description": "A terminal part: its levels and data"},
                    "part_variant": {"type": "string"}
                },
                "required": ["strip", "designations"]
            })
        },
        output: objects_output,
        run: |s, _, a| terminal_create(s, a),
    },
    Tool {
        name: "numbering.run",
        title: "Renumber",
        description: "Numbers the project's devices, pages, terminals, cables or connections, or those named by `ids`; dry_run shows the new names (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "kind": {"type": "string", "enum": ["devices", "pages", "terminals", "cables", "connections"]},
                    "ids": {"type": "array", "items": {"type": "string"}, "description": "Only these: pages, or devices of one page, terminals, cables, or definition points of connections"},
                    "start": {"type": "integer", "minimum": 0},
                    "step": {"type": "integer", "minimum": 1},
                    "scheme": {"type": "string", "description": "The numbering scheme; the one in use when not given"}
                },
                "required": ["kind"]
            })
        },
        output: done_output,
        run: |s, _, a| numbering_run(s, a),
    },
    Tool {
        name: "cable.set_part",
        title: "Set a cable's part",
        description: "Gives cable `id` part `number` in place of its cable part, and its conductors to the connections (MCP-005)",
        effect: Effect::Edit,
        dry_run: true,
        input: || {
            json!({
                "type": "object",
                "properties": {
                    "id": {"type": "string", "description": "The cable's id"},
                    "number": {"type": "string"},
                    "variant": {"type": "string"}
                },
                "required": ["id", "number"]
            })
        },
        output: cable_output,
        run: |s, _, a| {
            let id = object_id(&a["id"])?;
            let dt = cable_dt(s, id)?;
            set_cable_part(s, &dt, text(a, "number"), text(a, "variant"))?;
            cable_json(s, id)
        },
    },
];
