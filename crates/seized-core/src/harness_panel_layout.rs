//! Panel layout import (T10.60; spec HWS-051): the layout spaces of the source schematic
//! project brought into a harness 3D document, one way.
//!
//! Enclosures, enclosure parts, mounting panels, rails, ducts, busbars and routed
//! connections come in as non-native geometry: panel items under a panel space, each
//! with the source's model, never library parts. Terminals, connectable objects and
//! special components found in the project's parts become native placements at their
//! layout positions, held by their enclosure with a simple constraint.
//!
//! An enclosure keeps its own transform in the document. Every other item keeps its
//! transform relative to its enclosure (ADR-0119's rule: world transforms are derived),
//! so moving the enclosure moves its non-native content. A re-import adds what the layout
//! gained and removes what it lost, never the enclosure, and places new parts relative to
//! the enclosure wherever it has been moved since.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::device_tag::Completion;
use crate::harness_doc as hd;
use crate::harness_library::ItemType;
use crate::mechanics3d as m3;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// A layout space brought into a document.
pub const SPACE_CLASS: &str = "harness_panel_space";
/// A non-native item of a panel space.
pub const ITEM_CLASS: &str = "harness_panel_item";
/// The source object a panel space, item or placement stands for (its id in the source).
pub const SOURCE_KEY: &str = "harness_panel.source";
/// The panel space a native placement was imported into.
pub const SPACE_KEY: &str = "harness_panel.space";
/// An item's kind, [`Kind::key`].
pub const KIND_KEY: &str = "harness_panel.kind";
/// An item's enclosure (a panel item's id); empty for an enclosure or a free item.
pub const ENCLOSURE_KEY: &str = "harness_panel.enclosure";
/// An item's model, stored in the harness project under the source's hash (ADR-0120).
pub const MODEL_KEY: &str = "harness_panel.model";
/// A routed connection's polyline relative to its enclosure: "x,y,z;x,y,z;…".
pub const POINTS_KEY: &str = "harness_panel.points";
/// On an enclosure: the kinds hidden in its Advanced section, space-separated keys.
pub const HIDDEN_KINDS_KEY: &str = "harness_panel.hidden_kinds";

/// What a layout item is in the harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Kind {
    Enclosure,
    /// Body, door and other enclosure components.
    EnclosurePart,
    MountingPanel,
    Rail,
    Duct,
    Busbar,
    /// A routed connection (non-native wire).
    Wire,
    /// A terminal, connectable object or special component: a native part.
    Device,
}

impl Kind {
    /// The non-native kinds, in the order the import options list them.
    pub const GEOMETRY: [Kind; 7] = [
        Kind::Enclosure,
        Kind::EnclosurePart,
        Kind::MountingPanel,
        Kind::Rail,
        Kind::Duct,
        Kind::Busbar,
        Kind::Wire,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Kind::Enclosure => "enclosure",
            Kind::EnclosurePart => "enclosure_part",
            Kind::MountingPanel => "mounting_panel",
            Kind::Rail => "rail",
            Kind::Duct => "duct",
            Kind::Busbar => "busbar",
            Kind::Wire => "wire",
            Kind::Device => "device",
        }
    }

    pub fn from_key(k: &str) -> Option<Kind> {
        Kind::GEOMETRY
            .into_iter()
            .chain([Kind::Device])
            .find(|x| x.key() == k)
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Enclosure => "Enclosures",
            Kind::EnclosurePart => "Enclosure parts",
            Kind::MountingPanel => "Mounting panels",
            Kind::Rail => "Mounting rails",
            Kind::Duct => "Wire ducts",
            Kind::Busbar => "Busbars",
            Kind::Wire => "Wires",
            Kind::Device => "Terminals, connectable objects and special components",
        }
    }
}

/// The kind of source 3D item `o`; none for what the import leaves out (mechanical items
/// of no listed kind).
pub fn kind_of(o: &Object) -> Option<Kind> {
    let def = o.text(crate::function::DEFINITION_KEY);
    if def == m3::ENCLOSURE_DEFINITION {
        return Some(Kind::Enclosure);
    }
    if def == m3::MOUNTING_PANEL_DEFINITION {
        return Some(Kind::MountingPanel);
    }
    if let Some(l) = m3::length_kind(o) {
        return Some(match l {
            m3::LengthKind::WireDuct => Kind::Duct,
            _ => Kind::Rail,
        });
    }
    if def == m3::WIRE_DUCT_DEFINITION {
        return Some(Kind::Duct);
    }
    if def.starts_with("mechanics/current_distribution/") {
        return Some(Kind::Busbar);
    }
    if def.starts_with("mechanics/enclosure_system/")
        || def.starts_with("mechanics/system_accessories/housings/")
    {
        return Some(Kind::EnclosurePart);
    }
    (!crate::devices3d::is_mechanical(o)).then_some(Kind::Device)
}

/// One item of a source layout space, in that space's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceItem {
    /// The source object's id.
    pub key: String,
    pub kind: Kind,
    /// The full device tag, else the item's own name.
    pub name: String,
    /// The device's part, for devices.
    pub part: String,
    pub variant: String,
    pub model: String,
    pub world: Rigid,
    /// The enclosure it lies in (its key).
    pub enclosure: Option<String>,
    /// A routed connection's polyline.
    pub points: Vec<Vec3>,
}

/// A source layout space.
#[derive(Debug, Clone, PartialEq)]
pub struct SourceSpace {
    pub key: String,
    pub name: String,
    pub items: Vec<SourceItem>,
}

/// The layout spaces of source project `doc`, with what the import takes from each.
pub fn read(doc: &Document, c: &Completion) -> Vec<SourceSpace> {
    // A device's part: the first reference of any of its functions.
    let mut parts: BTreeMap<ObjectId, (String, String)> = BTreeMap::new();
    for d in crate::function::devices(doc, c) {
        let part = d.functions.iter().find_map(|f| {
            crate::part_reference::references(doc, *f)
                .into_iter()
                .next()
                .map(|r| {
                    (
                        r.text(crate::part_reference::NUMBER_KEY).to_string(),
                        r.text(crate::part_reference::VARIANT_KEY).to_string(),
                    )
                })
        });
        if let Some(p) = part {
            for f in d.functions {
                parts.insert(f, p.clone());
            }
        }
    }
    crate::layout_space::layout_spaces(doc)
        .into_iter()
        .map(|space| {
            let mut items = Vec::new();
            for o in p3::items_in(doc, space.id) {
                let Some(kind) = kind_of(o) else { continue };
                let enclosure = enclosure_of(doc, o).map(|e| e.to_string());
                let mut dt = crate::device_tag::full(&crate::device_tag::blocks_of(o), &c.syntax);
                // A terminal is named as the hub names it, with its designation.
                let designation = crate::terminal::designation(o);
                if !dt.is_empty() && crate::terminal::is_terminal(o) && !designation.is_empty() {
                    dt = format!("{dt}:{designation}");
                }
                let (part, variant) = parts.get(&o.id).cloned().unwrap_or_default();
                items.push(SourceItem {
                    key: o.id.to_string(),
                    kind,
                    name: if dt.is_empty() {
                        crate::devices3d::label(doc, o)
                    } else {
                        dt
                    },
                    part,
                    variant,
                    model: o.text(p3::MODEL_KEY).to_string(),
                    world: p3::world(doc, o),
                    enclosure,
                    points: Vec::new(),
                });
            }
            // Routed connections: their polylines are in the space's coordinates already.
            for r in doc
                .of_class(crate::routing::CLASS)
                .filter(|r| ObjectId::parse(r.text(crate::route3d::SPACE_KEY)) == Some(space.id))
            {
                let points = crate::route3d::route_points(r);
                if points.len() < 2 {
                    continue;
                }
                // A wire belongs to the enclosure its first point lies in, if any.
                let enclosure = items
                    .iter()
                    .filter(|i| i.kind == Kind::Enclosure)
                    .find(|e| inside(doc, e, points[0]))
                    .map(|e| e.key.clone());
                items.push(SourceItem {
                    key: r.id.to_string(),
                    kind: Kind::Wire,
                    name: String::new(),
                    part: String::new(),
                    variant: String::new(),
                    model: String::new(),
                    world: Rigid::IDENTITY,
                    enclosure,
                    points,
                });
            }
            SourceSpace {
                key: space.id.to_string(),
                name: crate::layout_space::label(space),
                items,
            }
        })
        .collect()
}

/// The nearest enclosure `o` is mounted in, itself excluded.
fn enclosure_of(doc: &Document, o: &Object) -> Option<ObjectId> {
    let mut at = o.parent.and_then(|p| doc.get(p));
    while let Some(p) = at.filter(|p| p3::is_item(p)) {
        if kind_of(p) == Some(Kind::Enclosure) {
            return Some(p.id);
        }
        at = p.parent.and_then(|q| doc.get(q));
    }
    None
}

/// Whether `p` lies within enclosure `e`'s outer size (MFG-045's box), when it has one.
fn inside(doc: &Document, e: &SourceItem, p: Vec3) -> bool {
    let Some(o) = ObjectId::parse(&e.key).and_then(|id| doc.get(id)) else {
        return false;
    };
    let size: Vec<f64> = o
        .text(m3::ENCLOSURE_SIZE_KEY)
        .split(',')
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    let [w, d, h] = size[..] else { return false };
    let l = e.world.inverse().apply(p);
    (0.0..=w).contains(&l.x) && (0.0..=d).contains(&l.y) && (0.0..=h).contains(&l.z)
}

/// The import's options (HWS-051's data filter and options).
#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    /// The layout spaces to import (their keys); none: all.
    pub spaces: Option<BTreeSet<String>>,
    /// The non-native kinds to import; enclosures always come.
    pub kinds: BTreeSet<Kind>,
    /// Import terminals, connectable objects and special components, placed at their layout
    /// positions when their part is in the project.
    pub devices: bool,
}

impl Default for Options {
    fn default() -> Options {
        Options {
            spaces: None,
            kinds: Kind::GEOMETRY.into_iter().collect(),
            devices: true,
        }
    }
}

/// A document object's transform (placements and panel items alike).
pub fn transform_of(o: &Object) -> Rigid {
    let at = hd::frame(o);
    Rigid {
        translation: at.t,
        rotation: at.q,
    }
}

fn set_transform(o: &mut Object, t: &Rigid) {
    let q = t.rotation;
    let values = [
        t.translation.x,
        t.translation.y,
        t.translation.z,
        q.w,
        q.x,
        q.y,
        q.z,
    ];
    for (k, v) in hd::TRANSFORM_KEYS.iter().zip(values) {
        o.props.insert_raw(k, 0, Value::Dec(v));
    }
}

/// Panel item `o`'s transform in the document: its own, through its enclosure's.
pub fn world(doc: &Document, o: &Object) -> Rigid {
    let own = transform_of(o);
    match ObjectId::parse(o.text(ENCLOSURE_KEY)).and_then(|e| doc.get(e)) {
        Some(e) => transform_of(e).then_inner(&own),
        None => own,
    }
}

/// A routed connection item's polyline in the document.
pub fn world_points(doc: &Document, o: &Object) -> Vec<Vec3> {
    let t = world(doc, o);
    parse_points(o.text(POINTS_KEY))
        .into_iter()
        .map(|p| t.apply(p))
        .collect()
}

fn parse_points(s: &str) -> Vec<Vec3> {
    s.split(';')
        .filter_map(|p| {
            let mut it = p.split(',').map(|x| x.trim().parse::<f64>());
            Some(v3(it.next()?.ok()?, it.next()?.ok()?, it.next()?.ok()?))
        })
        .collect()
}

fn points_text(points: &[Vec3]) -> String {
    points
        .iter()
        .map(|p| format!("{},{},{}", p.x, p.y, p.z))
        .collect::<Vec<_>>()
        .join(";")
}

/// Where the layout has placement `o` now (HWS-043's position mismatch), relative to its
/// enclosure as that stands in the document; none for a part no layout space places.
pub fn layout_place(
    doc: &Document,
    document: ObjectId,
    source: &[SourceSpace],
    o: &Object,
) -> Option<Rigid> {
    let space = source.iter().find(|s| s.key == o.text(SPACE_KEY))?;
    let item = space.items.iter().find(|i| i.key == o.text(SOURCE_KEY))?;
    let Some(key) = item.enclosure.as_deref() else {
        return Some(item.world);
    };
    let e = space.items.iter().find(|i| i.key == key)?;
    let relative = e.world.inverse().then_inner(&item.world);
    let there = spaces(doc, document)
        .into_iter()
        .filter(|s| s.text(SOURCE_KEY) == space.key)
        .flat_map(|s| items(doc, s.id))
        .find(|x| x.text(SOURCE_KEY) == key)?;
    Some(transform_of(there).then_inner(&relative))
}

/// Whether two places are one, but for what the arithmetic leaves.
pub fn same_place(a: &Rigid, b: &Rigid) -> bool {
    let (p, q) = (a.rotation, b.rotation);
    let turned = (p.w * q.w + p.x * q.x + p.y * q.y + p.z * q.z).abs();
    (a.translation - b.translation).length() < 1e-3 && turned > 1.0 - 1e-9
}

/// The changes putting placement `id` at `t`.
pub fn move_to(id: ObjectId, t: &Rigid) -> Vec<Change> {
    let q = t.rotation;
    let values = [
        t.translation.x,
        t.translation.y,
        t.translation.z,
        q.w,
        q.x,
        q.y,
        q.z,
    ];
    hd::TRANSFORM_KEYS
        .iter()
        .zip(values)
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect()
}

/// Whether `o` is an imported enclosure: the one panel item that moves (HWS-051).
pub fn is_enclosure(o: &Object) -> bool {
    o.class == ITEM_CLASS && kind(o) == Some(Kind::Enclosure)
}

/// The panel spaces of `document`.
pub fn spaces(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == SPACE_CLASS)
        .collect()
}

/// The panel items of panel space `space`.
pub fn items(doc: &Document, space: ObjectId) -> Vec<&Object> {
    doc.children(space)
        .filter(|o| o.class == ITEM_CLASS)
        .collect()
}

/// An item's kind.
pub fn kind(o: &Object) -> Option<Kind> {
    Kind::from_key(o.text(KIND_KEY))
}

/// Whether panel item `o` shows: its enclosure has not hidden its kind (HWS-051's
/// Advanced section).
pub fn shown(doc: &Document, o: &Object) -> bool {
    let Some(k) = kind(o) else { return true };
    // The enclosure's own model is its body: it goes with the enclosure parts, which is
    // how the content inside becomes visible (the viewport draws no transparency).
    let (enclosure, k) = match k {
        Kind::Enclosure => (Some(o), Kind::EnclosurePart),
        _ => (
            ObjectId::parse(o.text(ENCLOSURE_KEY)).and_then(|e| doc.get(e)),
            k,
        ),
    };
    !enclosure.is_some_and(|e| hidden_kinds(e).contains(&k))
}

/// The kinds enclosure `e` hides.
pub fn hidden_kinds(e: &Object) -> BTreeSet<Kind> {
    e.text(HIDDEN_KINDS_KEY)
        .split_whitespace()
        .filter_map(Kind::from_key)
        .collect()
}

/// The change showing or hiding kind `k` in enclosure `e`.
pub fn set_kind_shown(e: &Object, k: Kind, shown: bool) -> Change {
    let mut h = hidden_kinds(e);
    if shown {
        h.remove(&k);
    } else {
        h.insert(k);
    }
    let text = h.iter().map(|k| k.key()).collect::<Vec<_>>().join(" ");
    Change::set(e.id, HIDDEN_KINDS_KEY, Value::Text(text))
}

/// What an import did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub added: usize,
    pub removed: usize,
    /// Devices whose part is not in the project: not placed.
    pub unplaced: Vec<String>,
}

/// Import (HWS-051) of `source` into `document` by `o`: per layout space, what is new is
/// added, what is gone is removed (never an enclosure), what is there stays where it is.
pub fn import(
    doc: &Document,
    document: ObjectId,
    source: &[SourceSpace],
    o: &Options,
) -> (Vec<Change>, Summary) {
    let mut out = Vec::new();
    let mut summary = Summary::default();
    for s in source
        .iter()
        .filter(|s| o.spaces.as_ref().is_none_or(|k| k.contains(&s.key)))
    {
        import_space(doc, document, s, o, &mut out, &mut summary);
    }
    (out, summary)
}

fn import_space(
    doc: &Document,
    document: ObjectId,
    s: &SourceSpace,
    o: &Options,
    out: &mut Vec<Change>,
    summary: &mut Summary,
) {
    let space = match spaces(doc, document)
        .into_iter()
        .find(|x| x.text(SOURCE_KEY) == s.key)
    {
        Some(x) => x.id,
        None => {
            let mut x = Object::new(SPACE_CLASS);
            x.parent = Some(document);
            x.props
                .insert_raw(SOURCE_KEY, 0, Value::Text(s.key.clone()));
            x.props
                .insert_raw(hd::NAME_KEY, 0, Value::Text(s.name.clone()));
            let id = x.id;
            out.push(Change::Insert(x));
            id
        }
    };
    // What the document has of this space, by source key.
    let mut have: BTreeMap<String, ObjectId> = items(doc, space)
        .into_iter()
        .map(|i| (i.text(SOURCE_KEY).to_string(), i.id))
        .collect();
    let placed: BTreeMap<String, ObjectId> = doc
        .children(document)
        .filter(|p| p.class == hd::PLACEMENT_CLASS && p.text(SPACE_KEY) == s.key)
        .map(|p| (p.text(SOURCE_KEY).to_string(), p.id))
        .collect();
    let wanted = |i: &SourceItem| match i.kind {
        Kind::Enclosure => true,
        Kind::Device => o.devices,
        k => o.kinds.contains(&k),
    };
    let by_key: BTreeMap<&str, &SourceItem> = s.items.iter().map(|i| (i.key.as_str(), i)).collect();
    // Enclosures first, so their content finds them; a new one goes where the layout has it.
    let mut enclosures: BTreeMap<String, (ObjectId, Rigid)> = BTreeMap::new();
    for i in s.items.iter().filter(|i| i.kind == Kind::Enclosure) {
        let at = match have.get(&i.key).and_then(|id| doc.get(*id)) {
            Some(e) => (e.id, transform_of(e)),
            None => {
                let mut e = new_item(space, i);
                set_transform(&mut e, &i.world);
                let id = e.id;
                out.push(Change::Insert(e));
                summary.added += 1;
                have.insert(i.key.clone(), id);
                (id, i.world)
            }
        };
        enclosures.insert(i.key.clone(), at);
    }
    for i in s
        .items
        .iter()
        .filter(|i| i.kind != Kind::Enclosure && wanted(i))
    {
        if have.contains_key(&i.key) || placed.contains_key(&i.key) {
            continue;
        }
        // Relative to its enclosure in the layout, then through the enclosure as it is in
        // the document now.
        let enclosure = i
            .enclosure
            .as_deref()
            .and_then(|k| Some((by_key.get(k)?, enclosures.get(k)?)));
        let relative = match enclosure {
            Some((src, _)) => src.world.inverse().then_inner(&i.world),
            None => i.world,
        };
        if i.kind == Kind::Device {
            let Some(item_type) = crate::part_reference::stored(doc, &i.part, &i.variant)
                .and_then(crate::harness_library::item_type)
                .filter(|t| {
                    matches!(t, ItemType::Terminal | ItemType::Connector)
                        || t.is_special_component()
                })
            else {
                summary.unplaced.push(i.name.clone());
                continue;
            };
            let at = match enclosure {
                Some((_, (_, harness))) => harness.then_inner(&relative),
                None => relative,
            };
            let (id, c) = hd::new_placement(
                document,
                &i.part,
                &i.variant,
                item_type,
                &i.name,
                [at.translation.x, at.translation.y, at.translation.z],
            );
            let Change::Insert(mut p) = c else {
                unreachable!()
            };
            set_transform(&mut p, &at);
            p.props
                .insert_raw(SOURCE_KEY, 0, Value::Text(i.key.clone()));
            p.props.insert_raw(SPACE_KEY, 0, Value::Text(s.key.clone()));
            p.props.insert_raw(
                crate::harness_hub::PLACEMENT_SOURCE_KEY,
                0,
                Value::Text(i.name.clone()),
            );
            out.push(Change::Insert(p));
            // Connectable objects are slaves of their enclosure (HWS-051).
            if let Some((_, (e, _))) = enclosure {
                out.extend(
                    crate::harness_manipulate::add_constraints(
                        doc,
                        document,
                        *e,
                        &[id],
                        crate::harness_manipulate::SIMPLE,
                        0.0,
                    )
                    .unwrap_or_default(),
                );
            }
            summary.added += 1;
            continue;
        }
        let mut x = new_item(space, i);
        match enclosure {
            Some((src, (e, _))) => {
                set_transform(&mut x, &relative);
                x.props
                    .insert_raw(ENCLOSURE_KEY, 0, Value::Text(e.to_string()));
                if i.kind == Kind::Wire {
                    // A wire's points are in the space; its own transform is the identity.
                    let inv = src.world.inverse();
                    let pts: Vec<Vec3> = i.points.iter().map(|p| inv.apply(*p)).collect();
                    x.props
                        .insert_raw(POINTS_KEY, 0, Value::Text(points_text(&pts)));
                    set_transform(&mut x, &Rigid::IDENTITY);
                }
            }
            None => {
                set_transform(&mut x, &relative);
                if i.kind == Kind::Wire {
                    x.props
                        .insert_raw(POINTS_KEY, 0, Value::Text(points_text(&i.points)));
                }
            }
        }
        out.push(Change::Insert(x));
        summary.added += 1;
    }
    // Gone from the layout, or no longer wanted: removed, enclosures aside.
    for (key, id) in &have {
        let keep = by_key
            .get(key.as_str())
            .is_some_and(|i| i.kind == Kind::Enclosure || wanted(i));
        let enclosure = doc.get(*id).and_then(kind) == Some(Kind::Enclosure);
        if !keep && !enclosure {
            out.push(Change::Remove(*id));
            summary.removed += 1;
        }
    }
    let gone: Vec<ObjectId> = placed
        .iter()
        .filter(|(k, _)| !by_key.get(k.as_str()).is_some_and(|i| wanted(i)))
        .map(|(_, id)| *id)
        .collect();
    if !gone.is_empty() {
        summary.removed += gone.len();
        out.extend(crate::harness_delete::delete(doc, document, &gone));
    }
}

fn new_item(space: ObjectId, i: &SourceItem) -> Object {
    let mut x = Object::new(ITEM_CLASS);
    x.parent = Some(space);
    for (k, v) in [
        (SOURCE_KEY, i.key.as_str()),
        (KIND_KEY, i.kind.key()),
        (hd::NAME_KEY, i.name.as_str()),
        (MODEL_KEY, i.model.as_str()),
    ] {
        x.props.insert_raw(k, 0, Value::Text(v.into()));
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::identifier::Block;
    use seized_geom::model3d::Rigid;

    fn at(x: f64, y: f64, z: f64) -> Rigid {
        Rigid {
            translation: v3(x, y, z),
            rotation: seized_geom::model3d::Quat::IDENTITY,
        }
    }

    /// The schematic project: layout space L1 with enclosure S1 at x 1000 (600 × 300 × 800),
    /// a mounting panel in it at (10, 10, 10), terminal X1 (part TB) on the panel at
    /// (50, 0, 100), a wire duct on the panel and a routed connection inside.
    struct Source {
        doc: Document,
        panel: ObjectId,
        duct: ObjectId,
    }

    fn terminal(panel: ObjectId, dt: &str, x: f64) -> Vec<Object> {
        let mut t = p3::new_item(
            panel,
            dt,
            "",
            &at(x, 0.0, 100.0),
            "electrical_engineering/terminals/terminal",
        );
        t.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        let mut r = Object::new(crate::part_reference::CLASS);
        r.parent = Some(t.id);
        r.props.insert_raw(
            crate::part_reference::NUMBER_KEY,
            0,
            Value::Text("TB".into()),
        );
        vec![t, r]
    }

    fn source() -> Source {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut space = Object::new(crate::layout_space::CLASS);
        space.parent = Some(root.id);
        space
            .props
            .insert_raw(crate::layout_space::NAME_KEY, 0, Value::Text("1".into()));
        let mut e = p3::new_item(
            space.id,
            "S1",
            "e",
            &at(1000.0, 0.0, 0.0),
            m3::ENCLOSURE_DEFINITION,
        );
        e.props
            .insert_raw(m3::ENCLOSURE_SIZE_KEY, 0, Value::Text("600,300,800".into()));
        let p = p3::new_item(
            e.id,
            "MP1",
            "p",
            &at(10.0, 10.0, 10.0),
            m3::MOUNTING_PANEL_DEFINITION,
        );
        let d = p3::new_item(
            p.id,
            "D",
            "d",
            &at(0.0, 0.0, 300.0),
            m3::WIRE_DUCT_DEFINITION,
        );
        let mut r = Object::new(crate::routing::CLASS);
        r.parent = Some(root.id);
        r.props.insert_raw(
            crate::route3d::SPACE_KEY,
            0,
            Value::Text(space.id.to_string()),
        );
        r.props.insert_raw(
            crate::route3d::POINTS_KEY,
            0,
            Value::Text("1100,20,50;1200,20,50".into()),
        );
        let (panel, duct) = (p.id, d.id);
        let ts = terminal(p.id, "X1", 50.0);
        for o in [root, space, e, p, d, r].into_iter().chain(ts) {
            doc.insert(o);
        }
        Source { doc, panel, duct }
    }

    /// The harness project: part TB (a terminal) and a document.
    fn harness() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let mut tb = Object::new(crate::parts::CLASS);
        tb.parent = Some(store.id);
        tb.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("TB".into()));
        tb.props.insert_raw(
            crate::harness_library::TYPE_KEY,
            0,
            Value::Text(ItemType::Terminal.key().into()),
        );
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        for o in [root, store, tb, d] {
            doc.insert(o);
        }
        (doc, document)
    }

    fn placements(doc: &Document, document: ObjectId) -> Vec<&Object> {
        doc.children(document)
            .filter(|o| o.class == hd::PLACEMENT_CLASS)
            .collect()
    }

    fn close(a: [f64; 3], b: [f64; 3]) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
    }

    #[test]
    fn new_terminals_land_relative_to_a_moved_enclosure_on_reimport() {
        // T10.60 AC: after moving the enclosure and re-importing, new terminals land in the
        // right relative position.
        let mut src = source();
        let c = Completion::default();
        let (mut doc, document) = harness();
        let (cs, sum) = import(&doc, document, &read(&src.doc, &c), &Options::default());
        apply_raw(&mut doc, cs);
        assert_eq!(sum.added, 5, "{sum:?}");
        let space = spaces(&doc, document)[0].id;
        let e = items(&doc, space)
            .into_iter()
            .find(|i| is_enclosure(i))
            .unwrap()
            .id;
        let x1 = placements(&doc, document)[0].id;
        assert!(close(
            hd::position(doc.get(x1).unwrap()),
            [1060.0, 10.0, 110.0]
        ));
        assert_eq!(doc.get(x1).unwrap().text(hd::NAME_KEY), "-X1");
        // The enclosure moves its terminal (a constraint) and its panel (relative).
        let cs =
            crate::harness_manipulate::move_objects(&doc, document, &[e], [0.0, 500.0, 0.0], false)
                .unwrap();
        apply_raw(&mut doc, cs);
        assert!(close(
            hd::position(doc.get(x1).unwrap()),
            [1060.0, 510.0, 110.0]
        ));
        let panel = items(&doc, space)
            .into_iter()
            .find(|i| kind(i) == Some(Kind::MountingPanel))
            .unwrap();
        let w = world(&doc, panel).translation;
        assert!(close([w.x, w.y, w.z], [1010.0, 510.0, 10.0]));
        let wire = items(&doc, space)
            .into_iter()
            .find(|i| kind(i) == Some(Kind::Wire))
            .unwrap();
        let p = world_points(&doc, wire)[0];
        assert!(close([p.x, p.y, p.z], [1100.0, 520.0, 50.0]));
        // The layout gains X2 and loses its duct, and the enclosure is gone from it too.
        for o in terminal(src.panel, "X2", 150.0) {
            src.doc.insert(o);
        }
        src.doc.remove(src.duct);
        let gone_enclosure = read(&src.doc, &c);
        let (cs, sum) = import(&doc, document, &gone_enclosure, &Options::default());
        apply_raw(&mut doc, cs);
        assert_eq!((sum.added, sum.removed), (1, 1), "{sum:?}");
        let x2 = placements(&doc, document)
            .into_iter()
            .find(|p| p.text(hd::NAME_KEY) == "-X2")
            .unwrap();
        assert!(close(hd::position(x2), [1160.0, 510.0, 110.0]));
        assert!(
            !items(&doc, space)
                .iter()
                .any(|i| kind(i) == Some(Kind::Duct))
        );
        // X1 stays where the move took it.
        assert!(close(
            hd::position(doc.get(x1).unwrap()),
            [1060.0, 510.0, 110.0]
        ));
        // The enclosure always stays, even when the layout lost it.
        let mut no_enclosure = gone_enclosure.clone();
        no_enclosure[0].items.retain(|i| i.kind != Kind::Enclosure);
        let (cs, _) = import(&doc, document, &no_enclosure, &Options::default());
        apply_raw(&mut doc, cs);
        assert!(doc.get(e).is_some());
    }

    #[test]
    fn parts_not_in_the_project_stay_unplaced_and_kinds_hide_per_enclosure() {
        let src = source();
        let (mut doc, document) = harness();
        let tb = crate::part_reference::stored(&doc, "TB", "").unwrap().id;
        doc.remove(tb);
        let o = Options {
            kinds: [Kind::MountingPanel].into_iter().collect(),
            ..Options::default()
        };
        let (cs, sum) = import(&doc, document, &read(&src.doc, &Completion::default()), &o);
        apply_raw(&mut doc, cs);
        assert_eq!(sum.unplaced, ["-X1"]);
        assert!(placements(&doc, document).is_empty());
        let space = spaces(&doc, document)[0].id;
        let kinds: BTreeSet<Kind> = items(&doc, space).into_iter().filter_map(kind).collect();
        assert_eq!(
            kinds,
            [Kind::Enclosure, Kind::MountingPanel].into_iter().collect()
        );
        let e = items(&doc, space)
            .into_iter()
            .find(|i| is_enclosure(i))
            .unwrap()
            .clone();
        let panel = items(&doc, space)
            .into_iter()
            .find(|i| kind(i) == Some(Kind::MountingPanel))
            .unwrap()
            .id;
        apply_raw(
            &mut doc,
            vec![set_kind_shown(&e, Kind::MountingPanel, false)],
        );
        assert!(!shown(&doc, doc.get(panel).unwrap()));
        assert!(shown(&doc, doc.get(e.id).unwrap()));
        let e = doc.get(e.id).unwrap().clone();
        apply_raw(
            &mut doc,
            vec![set_kind_shown(&e, Kind::EnclosurePart, false)],
        );
        assert!(!shown(&doc, doc.get(e.id).unwrap()));
    }
}
