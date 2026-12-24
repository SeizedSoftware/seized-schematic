//! Reading the model through MCP (T13.5; spec MCP-004): the project, its pages, its objects
//! with typed properties and the classes' property schemas as resources with stable URIs, and
//! the query tool that finds objects by class, page, property values and text, a page of
//! results at a time.

use serde_json::{Value as J, json};

use seized_core::object::{Object, ObjectId};
use seized_core::props::PropertyDef;
use seized_core::value::{Value, ValueType};

use crate::state::AppState;

/// The resource templates (MCP-004): stable for the life of an object.
pub const PAGE_URI: &str = "seized://page/";
pub const OBJECT_URI: &str = "seized://project/object/";
pub const CLASS_URI: &str = "seized://class/";
pub const PROJECT_URI: &str = "seized://project";
pub const PARTS_URI: &str = "seized://project/parts";
pub const CONFIGURATOR_URI: &str = "seized://project/configurator";

/// The most results a query returns at once.
pub const MAX_LIMIT: usize = 500;

/// The base unit's symbol of a quantity group: the unit of factor 1 without offset.
fn base_unit(group: seized_core::units::UnitGroup) -> &'static str {
    group
        .units()
        .iter()
        .find(|u| u.factor == 1.0 && u.offset == 0.0 && !u.reciprocal)
        .map_or("", |u| u.symbol)
}

/// The type of property values as agents read it.
fn type_name(t: ValueType) -> String {
    match t {
        ValueType::Text => "text".into(),
        ValueType::MlText => "multilingual text".into(),
        ValueType::Int => "integer".into(),
        ValueType::Dec => "decimal".into(),
        ValueType::Bool => "boolean".into(),
        ValueType::Quantity(g) => format!("quantity ({})", g.key()),
        ValueType::Coord => "length (mm)".into(),
        ValueType::DateTime => "date and time".into(),
        ValueType::Shape => "geometry".into(),
    }
}

/// Value `v` as typed JSON (MCP-004): numbers as numbers with their unit, references as
/// object ids where the text is one.
pub fn typed(v: &Value) -> J {
    match v {
        Value::Text(t) => match ObjectId::parse(t) {
            Some(id) => json!({"ref": id.0.to_string()}),
            None => json!(t),
        },
        Value::MlText(m) => {
            let langs: serde_json::Map<String, J> =
                m.0.iter().map(|(l, t)| (l.to_string(), json!(t))).collect();
            J::Object(langs)
        }
        Value::Int(i) => json!(i),
        Value::Dec(d) => json!(d),
        Value::Bool(b) => json!(b),
        Value::Quantity(q) => json!({"value": q.base, "unit": base_unit(q.group)}),
        Value::Coord(c) => json!({"value": c, "unit": "mm"}),
        Value::DateTime(s) => json!({"epoch_seconds": s}),
        Value::Shape(s) => {
            json!({"shape": serde_json::to_value(s).unwrap_or(J::Null), "unit": "mm"})
        }
    }
}

/// A class's property as agents read its schema.
pub(crate) fn schema_of(d: &PropertyDef) -> J {
    let mut j = json!({
        "key": d.key,
        "name": d.name,
        "type": type_name(d.value_type),
        "read_only": d.read_only,
        "category": d.category,
        "description": d.description,
        "slots": format!("{:?}", d.slots),
    });
    if let ValueType::Quantity(g) = d.value_type {
        j["unit"] = json!(base_unit(g));
    }
    j
}

/// One condition of the query tool: a property's display text, or its value as a number.
struct Condition {
    key: String,
    equals: Option<String>,
    contains: Option<String>,
    /// Comparisons with the operand as the agent wrote it.
    numbers: Vec<(Compare, String)>,
}

/// How a condition compares numbers: its name in the arguments, and the test.
type Compare = (&'static str, fn(&f64, &f64) -> bool);

const COMPARE: [Compare; 4] = [
    ("greater_than", f64::gt),
    ("at_least", f64::ge),
    ("less_than", f64::lt),
    ("at_most", f64::le),
];

impl Condition {
    fn of(c: &J) -> Condition {
        let text = |k: &str| c[k].as_str().map(String::from);
        Condition {
            key: text("key").unwrap_or_default(),
            equals: text("equals"),
            contains: text("contains").map(|t| t.to_lowercase()),
            numbers: COMPARE
                .into_iter()
                .filter_map(|x| {
                    let v = &c[x.0];
                    (!v.is_null()).then(|| (x, text(x.0).unwrap_or_else(|| v.to_string())))
                })
                .collect(),
        }
    }
}

/// A value as the number a comparison takes, quantities in their base unit.
fn number(v: &Value) -> Option<f64> {
    match v {
        Value::Int(i) | Value::DateTime(i) => Some(*i as f64),
        Value::Dec(d) | Value::Coord(d) => Some(*d),
        Value::Quantity(q) => Some(q.base),
        _ => None,
    }
}

/// The values property `key` has on object `o`: its own, or for a `part.` property those of
/// the parts its function carries, as the project stores them (a function's rated current is
/// its part's).
fn values<'a>(
    doc: &'a seized_core::object::Document,
    o: &'a Object,
    key: &str,
) -> Vec<(&'a Object, &'a Value)> {
    if key.starts_with("part.") && o.class == seized_core::function::CLASS {
        return seized_core::part_reference::rows(doc, o.id)
            .iter()
            .filter_map(|r| seized_core::part_reference::stored(doc, &r.number, &r.variant))
            .filter_map(|p| Some((p, p.get(key)?)))
            .collect();
    }
    o.get(key).map(|v| (o, v)).into_iter().collect()
}

impl AppState {
    fn read_doc(&self) -> Result<&seized_core::object::Document, String> {
        Ok(&self.session().ok_or("No project is open")?.doc)
    }

    /// Property `key` slot `slot` of object `id` as typed JSON with its display text.
    fn property_entry(
        &self,
        o: &Object,
        def: Option<&PropertyDef>,
        key: &str,
        slot: u16,
        v: &Value,
    ) -> J {
        let text = def
            .map(|d| self.property_text(&[o.id], d, slot))
            .unwrap_or_else(|| seized_core::settings::value_text(v));
        json!({
            "key": key,
            "slot": slot,
            "value": typed(v),
            "text": text,
            "read_only": def.is_some_and(|d| d.read_only),
        })
    }

    /// Object `id` with every stored property (MCP-004).
    pub fn object_resource(&self, id: ObjectId) -> Result<J, String> {
        let doc = self.read_doc()?;
        let o = doc
            .get(id)
            .ok_or_else(|| format!("There is no object {}", id.0))?;
        let registry = &self.session().ok_or("No project is open")?.registry;
        let props: Vec<J> = o
            .props
            .iter()
            .filter(|(k, _, _)| !registry.get(&o.class, k).is_some_and(|d| d.internal))
            .map(|(k, slot, v)| self.property_entry(o, registry.get(&o.class, k), k, slot, v))
            .collect();
        Ok(json!({
            "id": id.0.to_string(),
            "class": o.class,
            "parent": o.parent.map(|p| p.0.to_string()),
            "page": seized_core::find::page_of(doc, o).map(|p| p.0.to_string()),
            "properties": props,
            "connection_points": crate::mcp_build::points(doc, o),
            "parts": part_rows(doc, id),
        }))
    }

    /// Page `id` with its placed objects (MCP-004).
    pub fn page_resource(&self, id: ObjectId) -> Result<J, String> {
        let doc = self.read_doc()?;
        let p = doc
            .get(id)
            .filter(|o| o.class == seized_core::props::class::PAGE)
            .ok_or_else(|| format!("There is no page {}", id.0))?;
        let objects: Vec<J> = doc
            .subtree(p.id)
            .into_iter()
            .skip(1)
            .filter_map(|c| doc.get(c))
            .map(|c| json!({"id": c.id.0.to_string(), "class": c.class, "uri": format!("{OBJECT_URI}{}", c.id.0)}))
            .collect();
        Ok(json!({
            "id": id.0.to_string(),
            "name": self.page_title(id).unwrap_or_default(),
            "objects": objects
        }))
    }

    /// The parts in use (MCP-004): the project's copies with their data, and the devices
    /// carrying each.
    pub fn parts_resource(&self) -> Result<J, String> {
        use seized_core::part_reference as pr;
        let doc = self.read_doc()?;
        let syntax = self.completion().syntax;
        let registry = &self.session().ok_or("No project is open")?.registry;
        let mut devices: std::collections::BTreeMap<(String, String), Vec<J>> = Default::default();
        for f in doc.of_class(seized_core::function::CLASS) {
            for r in pr::rows(doc, f.id) {
                devices
                    .entry((r.number, r.variant))
                    .or_default()
                    .push(json!({
                        "id": f.id.0.to_string(),
                        "device_tag": seized_core::function::Function(f).device_tag(&syntax),
                        "count": r.count,
                    }));
            }
        }
        let mut all: Vec<_> = pr::store(doc)
            .into_iter()
            .flat_map(|s| seized_core::parts::parts(doc).filter(move |p| p.parent == Some(s.id)))
            .collect();
        all.sort_by_key(|p| {
            let p = seized_core::parts::Part(p);
            (p.number().to_string(), p.variant().to_string())
        });
        let parts: Vec<J> = all
            .into_iter()
            .map(|o| {
                let p = seized_core::parts::Part(o);
                let key = (p.number().to_string(), p.variant().to_string());
                let properties: Vec<J> = o
                    .props
                    .iter()
                    .filter(|(k, _, _)| !registry.get(&o.class, k).is_some_and(|d| d.internal))
                    .map(|(k, n, v)| self.property_entry(o, registry.get(&o.class, k), k, n, v))
                    .collect();
                json!({
                    "id": o.id.0.to_string(),
                    "number": key.0,
                    "variant": key.1,
                    "properties": properties,
                    "devices": devices.remove(&key).unwrap_or_default(),
                })
            })
            .collect();
        Ok(json!({"parts": parts}))
    }

    /// The property schema of class `class` (MCP-004).
    pub fn class_resource(&self, class: &str) -> Result<J, String> {
        let registry = &self.session().ok_or("No project is open")?.registry;
        let props: Vec<J> = registry.listed(class).map(schema_of).collect();
        if props.is_empty() {
            return Err(format!("There is no class {class}"));
        }
        Ok(json!({"class": class, "properties": props}))
    }

    /// The project summary (MCP-004): its name, its pages, how many objects of each class.
    pub fn project_resource(&self) -> Result<J, String> {
        let doc = self.read_doc()?;
        let mut counts: std::collections::BTreeMap<&str, usize> = std::collections::BTreeMap::new();
        for o in doc.iter() {
            *counts.entry(o.class.as_str()).or_default() += 1;
        }
        let mut j = self.project_tree();
        j["objects"] = json!(counts);
        // The libraries in use: the symbol libraries copied into the project, and the
        // harness library files it is connected to.
        j["libraries"] = json!({
            "symbols": seized_core::project_symbols::libraries(doc)
                .iter()
                .map(|l| json!({"name": l.name, "prefix": l.prefix, "id": l.id.to_string()}))
                .collect::<Vec<_>>(),
            "harness": seized_core::harness_project::libraries(doc),
        });
        Ok(j)
    }

    /// Reads resource `uri` (MCP-004); none for a URI this module does not serve.
    pub fn read_model_resource(&self, uri: &str) -> Option<Result<J, String>> {
        let id =
            |rest: &str| ObjectId::parse(rest).ok_or_else(|| format!("{rest} is no object id"));
        if uri == PROJECT_URI {
            return Some(self.project_resource());
        }
        if uri == PARTS_URI {
            return Some(self.parts_resource());
        }
        if uri == CONFIGURATOR_URI {
            return Some(Ok(self.configurator_resource()));
        }
        if let Some(rest) = uri.strip_prefix(PAGE_URI) {
            return Some(id(rest).and_then(|i| self.page_resource(i)));
        }
        if let Some(rest) = uri.strip_prefix(OBJECT_URI) {
            return Some(id(rest).and_then(|i| self.object_resource(i)));
        }
        if let Some(rest) = uri.strip_prefix(CLASS_URI) {
            return Some(self.class_resource(rest));
        }
        None
    }

    /// The query tool (MCP-004): objects of `class` (any), on `page` (any), whose properties
    /// match every `where` entry (`{key, equals}` or `{key, contains}`, on the display text)
    /// and whose text holds `text`; `fields` chosen, `offset` and `limit` paging.
    pub fn query_objects(&self, args: &J) -> Result<J, String> {
        let doc = self.read_doc()?;
        let registry = &self.session().ok_or("No project is open")?.registry;
        let class = args.get("class").and_then(J::as_str);
        let page = args
            .get("page")
            .and_then(J::as_str)
            .map(|p| ObjectId::parse(p).ok_or_else(|| format!("{p} is no page id")))
            .transpose()?;
        let text = args.get("text").and_then(J::as_str).map(str::to_lowercase);
        // Device tags are composed from their blocks, not stored whole: `-Q2` finds the
        // function whose tag is `-Q2` or ends in it (`=M1+CAB-Q2`).
        let syntax = self.completion().syntax;
        let tag_of = |o: &Object| {
            (o.class == seized_core::function::CLASS)
                .then(|| seized_core::function::Function(o).device_tag(&syntax))
        };
        let device_tag = args.get("device_tag").and_then(J::as_str);
        let wheres: Vec<Condition> = args["where"]
            .as_array()
            .into_iter()
            .flatten()
            .map(Condition::of)
            .collect();
        let fields: Vec<String> = args
            .get("fields")
            .and_then(J::as_array)
            .map(|f| f.iter().filter_map(J::as_str).map(String::from).collect())
            .unwrap_or_default();
        let offset = args.get("offset").and_then(J::as_u64).unwrap_or(0) as usize;
        let limit =
            (args.get("limit").and_then(J::as_u64).unwrap_or(100) as usize).clamp(1, MAX_LIMIT);
        let display = |o: &Object, key: &str| -> String {
            let v = values(doc, o, key);
            // Derived properties have a text without a stored value; a part's are stored.
            let of = v.first().map_or(o, |(of, _)| *of);
            match registry.get(&of.class, key) {
                Some(d) if of.id == o.id => self.property_text(&[o.id], d, 0),
                d => v
                    .iter()
                    .map(|(of, v)| match d {
                        Some(d) => self.property_text(&[of.id], d, 0),
                        None => seized_core::settings::value_text(v),
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
            }
        };
        // A property's number compared with the operand, read as the property grid reads it:
        // `16 A`, or a plain number in the property's own unit.
        let failed = std::cell::RefCell::new(None);
        let compares = |o: &Object, c: &Condition| {
            c.numbers.iter().all(|((_, test), operand)| {
                values(doc, o, &c.key).iter().any(|(of, v)| {
                    let parsed = match registry.get(&of.class, &c.key) {
                        Some(d) => seized_core::props::parse_value(d, operand, None, &self.lang),
                        None => operand
                            .trim()
                            .parse()
                            .map(|n| Some(Value::Dec(n)))
                            .map_err(|_| format!("{operand} is no number")),
                    };
                    match parsed.map(|w| w.as_ref().and_then(number)) {
                        Ok(Some(w)) => number(v).is_some_and(|v| test(&v, &w)),
                        Ok(None) => {
                            *failed.borrow_mut() = Some(format!("{} holds no number", c.key));
                            false
                        }
                        Err(e) => {
                            *failed.borrow_mut() = Some(format!("{}: {e}", c.key));
                            false
                        }
                    }
                })
            })
        };
        let mut matched: Vec<&Object> = doc
            .iter()
            .filter(|o| class.is_none_or(|c| o.class == c))
            .filter(|o| page.is_none_or(|p| seized_core::find::page_of(doc, o) == Some(p)))
            .filter(|o| {
                wheres.iter().all(|c| {
                    let v = display(o, &c.key);
                    c.equals.as_ref().is_none_or(|e| v == *e)
                        && c.contains
                            .as_ref()
                            .is_none_or(|t| v.to_lowercase().contains(t))
                        && compares(o, c)
                })
            })
            .filter(|o| {
                device_tag.is_none_or(|want| {
                    tag_of(o).is_some_and(|dt| !want.is_empty() && dt.ends_with(want))
                })
            })
            .filter(|o| {
                text.as_ref().is_none_or(|t| {
                    o.props.iter().any(|(_, _, v)| match v {
                        // Every language of a multilingual text.
                        Value::MlText(m) => m.0.iter().any(|(_, x)| x.to_lowercase().contains(t)),
                        v => seized_core::settings::value_text(v)
                            .to_lowercase()
                            .contains(t),
                    })
                })
            })
            .collect();
        // A comparison that cannot be made is a mistake to report, not an empty result.
        if let Some(e) = failed.take() {
            return Err(e);
        }
        matched.sort_by_key(|o| o.id);
        let total = matched.len();
        let items: Vec<J> = matched
            .iter()
            .skip(offset)
            .take(limit)
            .map(|o| {
                let mut item = json!({"id": o.id.0.to_string(), "class": o.class});
                if let Some(dt) = tag_of(o) {
                    item["device_tag"] = json!(dt);
                }
                if !fields.is_empty() {
                    let f: serde_json::Map<String, J> = fields
                        .iter()
                        .map(|k| {
                            let v = values(doc, o, k).first().map_or(J::Null, |(_, v)| typed(v));
                            (k.clone(), json!({"value": v, "text": display(o, k)}))
                        })
                        .collect();
                    item["fields"] = J::Object(f);
                }
                item
            })
            .collect();
        let next = (offset + items.len() < total).then_some(offset + items.len());
        Ok(json!({"total": total, "offset": offset, "items": items, "next_offset": next}))
    }
}

/// The parts function `id` carries, as an answer names them.
pub(crate) fn part_rows(doc: &seized_core::object::Document, id: ObjectId) -> Vec<J> {
    seized_core::part_reference::rows(doc, id)
        .into_iter()
        .map(|r| json!({"number": r.number, "variant": r.variant, "count": r.count}))
        .collect()
}

/// The resource templates (MCP-004).
pub fn templates() -> J {
    json!([
        {"uriTemplate": format!("{PAGE_URI}{{id}}"), "name": "page", "title": "A page with its placed objects", "mimeType": "application/json"},
        {"uriTemplate": format!("{OBJECT_URI}{{id}}"), "name": "object", "title": "An object with all its properties", "mimeType": "application/json"},
        {"uriTemplate": format!("{CLASS_URI}{{class}}"), "name": "class", "title": "The property schema of a class", "mimeType": "application/json"},
        {"uriTemplate": format!("{}{{library}}", crate::mcp_prompts::SYMBOLS_URI), "name": "symbols", "title": "The symbols of a library with what each is for", "mimeType": "application/json"}
    ])
}

/// The query tool's input schema.
pub fn query_input() -> J {
    json!({
        "type": "object",
        "properties": {
            "class": {"type": "string", "description": "Only objects of this class"},
            "page": {"type": "string", "description": "Only objects on this page (id)"},
            "where": {"type": "array", "description": "Every condition must hold: a property key and `equals` or `contains` (display text), or a comparison of its number, with a unit where it has one (`16 A`). A function's `part.` keys, such as part.current, are those of its parts", "items": {
                "type": "object",
                "properties": {"key": {"type": "string"}, "equals": {"type": "string"}, "contains": {"type": "string"},
                    "greater_than": {"type": ["string", "number"]}, "at_least": {"type": ["string", "number"]},
                    "less_than": {"type": ["string", "number"]}, "at_most": {"type": ["string", "number"]}},
                "required": ["key"]
            }},
            "text": {"type": "string", "description": "Some property's text holds this"},
            "device_tag": {"type": "string", "description": "Only functions whose device tag is or ends in this, e.g. -Q2"},
            "fields": {"type": "array", "items": {"type": "string"}, "description": "The property keys to return per object"},
            "offset": {"type": "integer", "minimum": 0},
            "limit": {"type": "integer", "minimum": 1, "maximum": MAX_LIMIT}
        }
    })
}

/// The query tool's output schema.
pub fn query_output() -> J {
    json!({
        "type": "object",
        "properties": {
            "total": {"type": "integer"},
            "offset": {"type": "integer"},
            "items": {"type": "array"},
            "next_offset": {"type": ["integer", "null"]}
        },
        "required": ["total", "offset", "items"]
    })
}
