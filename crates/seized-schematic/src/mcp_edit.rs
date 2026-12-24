//! Editing for agents (MCP-005, ADR-0202): arguments checked against the tools' schemas
//! before anything runs, dry runs that answer the object-level diff and change nothing, and
//! the curated editing tools for pages and symbols. Every other editing operation is an
//! action and so already a tool (ADR-0195).

use seized_core::object::{Document, Object, ObjectId};
use serde_json::{Value as J, json};

use crate::mcp_read::typed;
use crate::state::AppState;

/// The argument every editing tool and the batch take: run, report the diff, roll back.
pub const DRY_RUN: &str = "dry_run";

/// Checks `args` against input schema `schema`, the subset of JSON Schema the tools use:
/// required and unknown arguments, types, enumerations, bounds and list items. Text
/// arguments take numbers and booleans as their text (ADR-0195); enumerations compare
/// without case, as the actions read their values.
pub fn validate(schema: &J, args: &J) -> Result<(), String> {
    let Some(args) = args.as_object() else {
        return Err("The arguments are not an object".into());
    };
    for r in schema
        .get("required")
        .and_then(J::as_array)
        .into_iter()
        .flatten()
        .filter_map(J::as_str)
    {
        if args.get(r).is_none_or(J::is_null) {
            return Err(format!("{r} is missing"));
        }
    }
    let props = schema.get("properties").and_then(J::as_object);
    let closed = schema.get("additionalProperties") == Some(&J::Bool(false));
    for (k, v) in args {
        match props.and_then(|p| p.get(k)) {
            Some(p) => check(k, p, v)?,
            None if closed => return Err(format!("{k} is no argument of this tool")),
            None => {}
        }
    }
    Ok(())
}

/// Checks argument `k`'s value `v` against its schema `p`.
fn check(k: &str, p: &J, v: &J) -> Result<(), String> {
    if v.is_null() {
        return Ok(());
    }
    let types: Vec<&str> = match p.get("type") {
        Some(J::String(t)) => vec![t],
        Some(J::Array(a)) => a.iter().filter_map(J::as_str).collect(),
        _ => Vec::new(),
    };
    let fits = types.is_empty()
        || types.iter().any(|t| match *t {
            "string" => v.is_string() || v.is_number() || v.is_boolean(),
            "number" => v.is_number(),
            "integer" => v.is_i64() || v.is_u64(),
            "boolean" => v.is_boolean(),
            "array" => v.is_array(),
            "object" => v.is_object(),
            _ => true,
        });
    if !fits {
        return Err(format!(
            "{k} must be of type {}, not {v}",
            types.join(" or ")
        ));
    }
    if let Some(allowed) = p.get("enum").and_then(J::as_array) {
        let text = |v: &J| v.as_str().map_or_else(|| v.to_string(), String::from);
        let (names, given) = (allowed.iter().map(text).collect::<Vec<_>>(), text(v));
        if !names.iter().any(|a| a.eq_ignore_ascii_case(&given)) {
            return Err(format!("{k} must be one of {}", names.join(", ")));
        }
    }
    if let (Some(min), Some(n)) = (p.get("minimum").and_then(J::as_f64), v.as_f64())
        && n < min
    {
        return Err(format!("{k} must be at least {min}"));
    }
    if let (Some(max), Some(n)) = (p.get("maximum").and_then(J::as_f64), v.as_f64())
        && n > max
    {
        return Err(format!("{k} must be at most {max}"));
    }
    if v.is_object() && p.get("properties").is_some() {
        validate(p, v).map_err(|e| format!("{k}: {e}"))?;
    }
    if let Some(items) = v.as_array() {
        if let Some(min) = p.get("minItems").and_then(J::as_u64)
            && (items.len() as u64) < min
        {
            return Err(format!("{k} needs at least {min} entries"));
        }
        if let Some(schema) = p.get("items") {
            for (i, x) in items.iter().enumerate() {
                check(&format!("{k}[{i}]"), schema, x)?;
            }
        }
    }
    Ok(())
}

/// The objects `ids` as they are in `doc` (gone: none).
fn snapshot(doc: &Document, ids: &[ObjectId]) -> Vec<Option<Object>> {
    ids.iter().map(|id| doc.get(*id).cloned()).collect()
}

/// An object's properties as `{key, slot, value}` entries.
fn properties(o: &Object) -> Vec<J> {
    o.props
        .iter()
        .map(|(k, slot, v)| json!({"key": k, "slot": slot, "value": typed(v)}))
        .collect()
}

/// The object-level diff of `ids` from `before` to `after` (MCP-005): created objects with
/// their properties, deleted ones with what they held, changed ones property by property.
pub(crate) fn diff(ids: &[ObjectId], before: &[Option<Object>], after: &[Option<Object>]) -> J {
    let (mut created, mut deleted, mut changed) = (Vec::new(), Vec::new(), Vec::new());
    for ((id, b), a) in ids.iter().zip(before).zip(after) {
        let id = id.0.to_string();
        match (b, a) {
            (None, Some(a)) => created.push(json!({
                "id": id,
                "class": a.class,
                "parent": a.parent.map(|p| p.0.to_string()),
                "properties": properties(a),
            })),
            (Some(b), None) => deleted.push(json!({
                "id": id,
                "class": b.class,
                "properties": properties(b),
            })),
            (Some(b), Some(a)) => {
                let mut props = Vec::new();
                let mut keys: Vec<(&str, u16)> = b
                    .props
                    .iter()
                    .chain(a.props.iter())
                    .map(|(k, s, _)| (k, s))
                    .collect();
                keys.sort_unstable();
                keys.dedup();
                for (k, s) in keys {
                    let (old, new) = (b.props.get(k, s), a.props.get(k, s));
                    if old != new {
                        props.push(json!({
                            "key": k,
                            "slot": s,
                            "before": old.map_or(J::Null, typed),
                            "after": new.map_or(J::Null, typed),
                        }));
                    }
                }
                let mut entry = json!({"id": id, "class": a.class, "properties": props});
                if b.parent != a.parent {
                    entry["parent"] = json!({
                        "before": b.parent.map(|p| p.0.to_string()),
                        "after": a.parent.map(|p| p.0.to_string()),
                    });
                }
                if !props.is_empty() || b.parent != a.parent {
                    changed.push(entry);
                }
            }
            (None, None) => {}
        }
    }
    json!({"created": created, "deleted": deleted, "changed": changed})
}

/// What the user has selected and open, put back after a tool that borrowed the selection.
pub(crate) struct UserView {
    selected_page: Option<ObjectId>,
    element_selection: crate::selection::ElementSelection,
    extra_selection: indexmap::IndexSet<ObjectId>,
    cables: Vec<ObjectId>,
    dock: crate::dock::Layout,
    flyouts: crate::dock::Flyouts,
    focused_tab: Option<crate::dock::Tab>,
}

impl AppState {
    pub(crate) fn user_view(&self) -> UserView {
        UserView {
            selected_page: self.selected_page,
            element_selection: self.element_selection.clone(),
            extra_selection: self.extra_selection.clone(),
            cables: self.cable_nav.selected.clone(),
            dock: self.dock.clone(),
            flyouts: self.flyouts.clone(),
            focused_tab: self.focused_tab,
        }
    }

    pub(crate) fn restore_user_view(&mut self, v: UserView) {
        self.selected_page = v.selected_page;
        self.element_selection = v.element_selection;
        self.extra_selection = v.extra_selection;
        self.cable_nav.selected = v.cables;
        self.dock = v.dock;
        self.flyouts = v.flyouts;
        self.focused_tab = v.focused_tab;
    }
}

/// What a call may change for the user besides the project (MCP-005): put back after a dry
/// run, which must leave nothing behind.
pub(crate) struct Kept {
    /// The project history's mark.
    pub(crate) mark: u64,
    view: UserView,
    last_macro: Option<std::path::PathBuf>,
    last_strip: Option<Vec<(seized_core::identifier::Block, String)>>,
    junction_choices: std::collections::HashMap<u32, seized_core::connection_symbol::Placement>,
    retained_variants: std::collections::HashMap<String, seized_core::symbol::VariantName>,
    recent: String,
    status: String,
}

impl AppState {
    /// Notes what a dry run starting now has to put back.
    pub(crate) fn keep(&self) -> Result<Kept, String> {
        Ok(Kept {
            mark: self.session().ok_or("No project is open")?.history.mark(),
            view: self.user_view(),
            last_macro: self.last_macro.clone(),
            last_strip: self.last_strip.clone(),
            junction_choices: self.junction_choices.clone(),
            retained_variants: self.retained_variants.clone(),
            recent: self.settings.text(crate::insert_center::RECENT_SETTING),
            status: self.status.clone(),
        })
    }

    /// Ends the dry run that began with `kept`: rolls its steps back and answers the
    /// object-level diff they made.
    pub(crate) fn end_dry_run(&mut self, kept: Kept) -> Result<J, String> {
        let p = self.project.as_mut().ok_or("No project is open")?;
        let ids = p.session.history.changed_since(kept.mark);
        let after = snapshot(&p.session.doc, &ids);
        p.session
            .roll_back_since(kept.mark)
            .map_err(|e| e.to_string())?;
        let before = snapshot(&p.session.doc, &ids);
        self.restore_user_view(kept.view);
        self.last_macro = kept.last_macro;
        self.last_strip = kept.last_strip;
        self.junction_choices = kept.junction_choices;
        self.retained_variants = kept.retained_variants;
        self.status = kept.status;
        let recent = crate::insert_center::RECENT_SETTING;
        if self.settings.text(recent) != kept.recent {
            self.set_setting(recent, seized_core::value::Value::Text(kept.recent))?;
        }
        Ok(diff(&ids, &before, &after))
    }

    /// Runs `run` as a dry run (MCP-005): its steps are rolled back and the answer is its
    /// result with the object-level diff it would have made. The project is as before, with
    /// nothing to redo; a failure is rolled back the same way and returned.
    pub fn dry_run(
        &mut self,
        run: impl FnOnce(&mut AppState) -> Result<J, String>,
    ) -> Result<J, String> {
        let kept = self.keep()?;
        let r = run(self);
        let diff = self.end_dry_run(kept)?;
        Ok(json!({"dry_run": true, "result": r?, "diff": diff}))
    }
}

fn object_id(v: &J) -> Result<ObjectId, String> {
    v.as_str()
        .and_then(ObjectId::parse)
        .ok_or_else(|| format!("{v} is no object id"))
}

/// A page of the open project, or why not.
pub(crate) fn page_id(s: &AppState, v: &J) -> Result<ObjectId, String> {
    let id = object_id(v)?;
    s.session()
        .ok_or("No project is open")?
        .doc
        .get(id)
        .filter(|o| o.class == seized_core::props::class::PAGE)
        .map(|_| id)
        .ok_or_else(|| format!("{} is no page", id.0))
}

/// The page types an agent names, by key.
fn page_types() -> Vec<&'static str> {
    seized_core::page::PageType::ALL
        .iter()
        .map(|t| t.key())
        .collect()
}

pub fn page_create_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "name": {"type": "string", "description": "The page name, e.g. 3"},
            "type": {"type": "string", "enum": page_types(), "description": "The page type; schematic when not given"},
            "description": {"type": "string"},
            "function": {"type": "string", "description": "The function designation (=) of its structure"},
            "location": {"type": "string", "description": "The location designation (+) of its structure"}
        },
        "required": ["name"]
    })
}

pub fn page_create(s: &mut AppState, a: &J) -> Result<J, String> {
    let text = |k: &str| a.get(k).and_then(J::as_str).unwrap_or("");
    let ty = match a.get("type").and_then(J::as_str) {
        None => seized_core::page::PageType::SchematicMultiLine,
        Some(t) => seized_core::page::PageType::from_key(&t.to_ascii_lowercase())
            .ok_or_else(|| format!("There is no page type {t}"))?,
    };
    let id = s.create_page(
        text("name"),
        ty,
        text("description"),
        text("function"),
        text("location"),
    )?;
    Ok(json!({"id": id.0.to_string()}))
}

pub fn page_rename_input() -> J {
    json!({
        "type": "object",
        "properties": {"page": {"type": "string"}, "name": {"type": "string"}},
        "required": ["page", "name"]
    })
}

pub fn page_rename(s: &mut AppState, a: &J) -> Result<J, String> {
    let page = page_id(s, &a["page"])?;
    s.rename_page(page, a["name"].as_str().unwrap_or(""))?;
    Ok(json!({"changed": 1}))
}

pub fn page_delete_input() -> J {
    json!({
        "type": "object",
        "properties": {"pages": {"type": "array", "items": {"type": "string"}, "minItems": 1}},
        "required": ["pages"]
    })
}

pub fn page_delete(s: &mut AppState, a: &J) -> Result<J, String> {
    let pages = a["pages"]
        .as_array()
        .ok_or("Give the pages as a list")?
        .iter()
        .map(|p| page_id(s, p))
        .collect::<Result<Vec<_>, _>>()?;
    s.delete_pages(&pages)?;
    Ok(json!({"changed": pages.len()}))
}

pub fn symbol_place_input() -> J {
    crate::mcp_build::place_schema(
        json!({
            "library": {"type": "string", "description": "A symbol library of the project (seized://project lists them)"},
            "number": {"type": "integer", "minimum": 0},
            "variant": {"type": "string", "description": "The variant letter, A by default"},
            "device_identifier": {"type": "string", "description": "The device identifier (Q2 in -Q2); numbered as the editor numbers when not given"}
        }),
        &["library", "number"],
    )
}

pub fn symbol_place(s: &mut AppState, a: &J) -> Result<J, String> {
    let (page, at) = crate::mcp_build::place_of(s, a)?;
    let library = a["library"].as_str().ok_or("Name the library")?;
    let number = u32::try_from(a["number"].as_u64().ok_or("Give the symbol's number")?)
        .map_err(|e| e.to_string())?;
    let variant = match a.get("variant").and_then(J::as_str) {
        None => seized_core::symbol::VariantName::A,
        Some(v) => seized_core::symbol::VariantName::parse(v)
            .ok_or_else(|| format!("There is no variant {v}"))?,
    };
    let id = s.place_symbol(page, at, library, number, variant)?;
    if let Some(dt) = a.get("device_identifier").and_then(J::as_str) {
        let def = s.property_def(&[id], seized_core::identifier::Block::Device.key())?;
        s.set_property_text(&[id], &def, 0, dt)?;
    }
    Ok(crate::mcp_build::described(s, id))
}
