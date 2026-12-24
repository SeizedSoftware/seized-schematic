//! What the integration hub shows beside an item and takes from its source by the project's
//! settings (spec HDOC-071, HWS-043): the property tags of the chosen scheme, the pins with
//! their accessories, and the source's pins without a connection.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::harness_attached as at;
use crate::harness_doc as hd;
use crate::harness_hub::{Item, Kind, Source};
use crate::harness_hub_placed::Placed;
use crate::harness_hub_views::HubFilter;
use crate::harness_pins as pn;
use crate::harness_tags::{Group, Scheme, Shown};
use crate::object::{Document, Object, ObjectId};
use crate::value::{DisplayFormat, Value};

/// `source` without the connection points no connection of it ends on and nothing is on
/// (HDOC-071: export unconnected pins, off).
pub fn connected_only(source: &mut Source) {
    // A terminal's point counts whichever side of it a connection leaves on.
    let used: BTreeSet<(String, String)> = source
        .connections
        .iter()
        .filter(|k| !k.delete)
        .flat_map(|k| [&k.source, &k.target])
        .map(|e| (e.dt.clone(), e.point.clone()))
        .collect();
    for f in source.functions.iter_mut().filter(|f| f.strip.is_none()) {
        let (dt, pins) = (&f.file.dt, &f.pins);
        f.file.points.retain(|p| {
            used.contains(&(dt.clone(), p.clone())) || pins.get(p).is_some_and(|v| !v.is_empty())
        });
    }
}

/// Item `it` as the object its tags are read from: the placed one with what the source says
/// of it, else what placing it would make.
fn object(doc: &Document, it: &Item) -> Object {
    let placed = it.object.and_then(|id| doc.get(id)).cloned();
    let class = match it.kind {
        Kind::Connection(_) | Kind::Cable(_) => hd::PATH_CLASS,
        _ => hd::PLACEMENT_CLASS,
    };
    let mut o = placed.unwrap_or_else(|| Object::new(class));
    let class = o.class.clone();
    let mut set = |key: &str, text: &str| {
        if !text.is_empty() {
            o.props.insert_raw(key, 0, Value::Text(text.into()));
        }
    };
    if let Some((number, variant)) = it.part() {
        let (n, v) = hd::part_keys(&class);
        set(n, number);
        set(v, variant);
    }
    match &it.kind {
        Kind::Function(f) => {
            set(hd::NAME_KEY, &it.key);
            set(crate::harness_report_cells::FUNCTION_TEXT_KEY, &f.file.text);
        }
        Kind::Connection(_) | Kind::Cable(_) | Kind::Strip(_) if it.object.is_none() => {
            set(hd::NAME_KEY, &it.label)
        }
        _ => {}
    }
    o
}

/// The tags scheme `s` gives item `it` of 3D document `document`.
pub fn tags(
    doc: &Document,
    document: ObjectId,
    s: &Scheme,
    it: &Item,
    format: &DisplayFormat,
) -> Vec<Shown> {
    let o = object(doc, it);
    let path = o.class == hd::PATH_CLASS;
    let (number, variant) = hd::part_of(&o);
    let part = crate::part_reference::stored(doc, number, variant);
    let t = it
        .item_type(doc)
        .or_else(|| part.and_then(crate::harness_library::item_type));
    let Some(d) = doc.get(document) else {
        return Vec::new();
    };
    let env = crate::harness_drawing::formula_env(doc, d, Some(&o), part, format);
    s.tags(&Group::of(t, path), &env)
}

/// A pin listed under a function: its name, and the part numbers of what is on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PinRow {
    pub name: String,
    pub accessories: Vec<String>,
}

/// The pins of function item `it`, those with an accessory only where `accessories_only`.
pub fn pins(doc: &Document, document: ObjectId, it: &Item, accessories_only: bool) -> Vec<PinRow> {
    let Kind::Function(f) = &it.kind else {
        return Vec::new();
    };
    let now = Placed::of(doc, document);
    let placed = it.object.and_then(|id| doc.get(id));
    let on_pin = |pin: &Object| -> Vec<String> {
        doc.children(document)
            .filter(|a| a.class == at::CLASS)
            .filter(|a| {
                Some(a.text(at::PLACEMENT_KEY)) == placed.map(|p| p.id.to_string()).as_deref()
            })
            .filter(|a| a.text(at::PIN_KEY) == pin.id.to_string())
            .map(|a| a.text(at::PART_KEY).to_string())
            .collect()
    };
    f.file
        .points
        .iter()
        .map(|p| PinRow {
            name: p.clone(),
            accessories: placed
                .and_then(|o| now.pin(o, p))
                .map(on_pin)
                .unwrap_or_default(),
        })
        .filter(|r| !accessories_only || !r.accessories.is_empty())
        .collect()
}

/// The pin a cable's end takes on placement `p` where grouped pins come first: the grouped
/// pin's first member no wire is on.
pub fn grouped_pin(doc: &Document, document: ObjectId, p: &Object) -> Option<ObjectId> {
    let part = crate::part_reference::stored(doc, p.text(hd::PART_KEY), p.text(hd::VARIANT_KEY))?;
    let group = pn::container(doc, part.id)?;
    doc.children(group.id)
        .filter(|o| o.class == pn::PIN_CLASS)
        .find(|o| at::wires_on(doc, document, p.id, o.id).is_empty())
        .map(|o| o.id)
}

/// What the hub's schemes and filters are carried to another project in.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Exported {
    #[serde(default)]
    pub schemes: Vec<Scheme>,
    #[serde(default)]
    pub filters: Vec<HubFilter>,
}

/// `new` into `have` by name: one of the same name is replaced.
pub fn merge<T>(have: &mut Vec<T>, new: Vec<T>, name: impl Fn(&T) -> &str) {
    for n in new {
        match have.iter_mut().find(|h| name(h) == name(&n)) {
            Some(h) => *h = n,
            None => have.push(n),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness_exchange::{File, FileConnection, FileEnd, FileFunction};
    use crate::harness_tags::{Piece, Template};

    #[test]
    fn pins_without_a_connection_stay_out_and_an_unplaced_function_has_tags() {
        // HDOC-071.
        let file = File {
            functions: vec![FileFunction {
                dt: "=A+B-X1".into(),
                part: "PLUG".into(),
                points: vec!["1".into(), "2".into()],
                ..Default::default()
            }],
            connections: vec![FileConnection {
                source: FileEnd::new("=A+B-X1", "2"),
                target: FileEnd::new("=A+B-X2", "1"),
                ..Default::default()
            }],
            ..Default::default()
        };
        let mut source = Source::new(file, Vec::new());
        connected_only(&mut source);
        assert_eq!(source.functions[0].file.points, ["2"]);

        let mut doc = Document::default();
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        crate::command::apply_raw(&mut doc, vec![crate::command::Change::Insert(d)]);
        let f = crate::harness_hub::Filter {
            all: true,
            unassigned: true,
            ..Default::default()
        };
        let items = crate::harness_hub::items(&source, &f, &doc, document);
        let mut s = Scheme::default();
        s.templates.insert(
            Group::Part,
            Template(vec![Piece::Tag {
                formula: crate::formula::Formula {
                    steps: vec![crate::formula::Step::Property {
                        scope: crate::formula::Scope::Object,
                        key: hd::PART_KEY.into(),
                        name: "Part number".into(),
                        ty: crate::formula::Type::Text,
                    }],
                },
                color: String::new(),
            }]),
        );
        let shown = tags(
            &doc,
            document,
            &s,
            &items[0],
            &crate::harness_tags::tests::plain_format(),
        );
        assert_eq!(shown[0].text, "PLUG");
        assert!(pins(&doc, document, &items[0], true).is_empty());
        assert_eq!(pins(&doc, document, &items[0], false)[0].name, "2");
    }
}
