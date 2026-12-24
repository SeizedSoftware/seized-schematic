//! The tree view of a harness 3D document (HPRJ-026, HPRJ-060, HPRJ-061, HWS-004, HWS-019,
//! HWS-035, HWS-051): every object once, under what it belongs to. A cable holds its levels and
//! conductors, a prefabricated one also the objects at its ends; a placed part its pins,
//! attached parts and accessories; a wire its two ends; a pattern, a box and a terminal
//! strip their members.

use std::collections::{BTreeMap, BTreeSet};

use crate::harness_accessories as ha;
use crate::harness_attached as at;
use crate::harness_boxes as bx;
use crate::harness_cable_map as cm;
use crate::harness_cable_place as cp;
use crate::harness_doc::{self as hd, Category};
use crate::harness_library::ItemType;
use crate::harness_manipulate as hm;
use crate::harness_navigator as hn;
use crate::harness_panel_layout as pl;
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::harness_pattern as hp;
use crate::harness_pins as pn;
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};

/// What a row of the tree stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Row {
    Object(ObjectId),
    /// A pin of a placed part; virtual ones lie under their grouped pin.
    Pin {
        placement: ObjectId,
        pin: ObjectId,
    },
    /// An end of a conductor, under its path and under the pin it is on.
    End {
        path: ObjectId,
        side: EndSide,
        on_pin: bool,
    },
}

impl Row {
    /// The object of the document the row selects.
    pub fn object(self) -> ObjectId {
        match self {
            Row::Object(id) => id,
            Row::Pin { placement, .. } => placement,
            Row::End { path, .. } => path,
        }
    }
}

/// A row and those under it, in the order they are shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    pub row: Row,
    pub children: Vec<Node>,
}

impl Node {
    fn leaf(row: Row) -> Node {
        Node {
            row,
            children: Vec::new(),
        }
    }

    /// The rows from this node down to the first that `is`, itself first; none without one.
    pub fn path_to(&self, is: &dyn Fn(Row) -> bool) -> Option<Vec<Row>> {
        if is(self.row) {
            return Some(vec![self.row]);
        }
        let mut below = self.children.iter().find_map(|c| c.path_to(is))?;
        below.insert(0, self.row);
        Some(below)
    }

    /// This node's row and all under it.
    pub fn rows(&self) -> Vec<Row> {
        let mut out = vec![self.row];
        out.extend(self.children.iter().flat_map(Node::rows));
        out
    }
}

/// A category with the rows that belong to nothing else.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub category: Category,
    pub nodes: Vec<Node>,
}

/// What `o` belongs to in the tree; none for a row of its category.
fn parent(doc: &Document, o: &Object) -> Option<Row> {
    let object = |key: &str| ObjectId::parse(o.text(key)).map(Row::Object);
    if o.class == at::CLASS {
        if let Some(path) = ObjectId::parse(o.text(at::WIRE_KEY)) {
            let side = if o.text(at::SIDE_KEY) == at::side_text(EndSide::B) {
                EndSide::B
            } else {
                EndSide::A
            };
            return Some(Row::End {
                path,
                side,
                on_pin: false,
            });
        }
        let placement = ObjectId::parse(o.text(at::PLACEMENT_KEY))?;
        return Some(match ObjectId::parse(o.text(at::PIN_KEY)) {
            Some(pin) => Row::Pin { placement, pin },
            None => Row::Object(placement),
        });
    }
    if o.class == pl::ITEM_CLASS {
        return object(pl::ENCLOSURE_KEY).or_else(|| o.parent.map(Row::Object));
    }
    if let Some(host) = object(ha::HOST_KEY) {
        return Some(match (host, ObjectId::parse(o.text(ha::PIN_KEY))) {
            (Row::Object(placement), Some(pin)) => Row::Pin { placement, pin },
            _ => host,
        });
    }
    if let Some(cable) = ObjectId::parse(o.text(cp::CABLE_KEY)) {
        // HWS-003: a level lies in the level it runs through.
        let level = hr::routed(o)
            .into_iter()
            .filter_map(|s| doc.get(s.organizer))
            .find(|p| ObjectId::parse(p.text(cp::CABLE_KEY)) == Some(cable));
        return Some(Row::Object(level.map_or(cable, |p| p.id)));
    }
    object(cm::PREFAB_KEY)
        .or_else(|| object(crate::harness_terminal_strips::STRIP_KEY))
        .or_else(|| object(bx::IN_KEY))
        .or_else(|| object(hp::MEMBER_KEY))
}

/// The tree view of `document`: what the chosen electrical configuration leaves (HPRJ-023).
pub fn tree(doc: &Document, document: ObjectId) -> Vec<Group> {
    let shown: Vec<&Object> = doc
        .children(document)
        .filter(|o| {
            [
                hd::PLACEMENT_CLASS,
                hd::PATH_CLASS,
                crate::harness_groups::HARNESS_CLASS,
                crate::harness_cable_units::CLASS,
                crate::harness_complex::CLASS,
                crate::harness_auxiliary::CLASS,
                hpa::AUX_PIN_CLASS,
                bx::CLASS,
                crate::harness_terminal_strips::CLASS,
                crate::harness_background::CLASS,
                hp::CLASS,
                ha::CLASS,
                at::CLASS,
                hm::CONSTRAINT_CLASS,
                pl::SPACE_CLASS,
            ]
            .contains(&o.class.as_str())
        })
        .filter(|o| !crate::harness_options::filtered_out(doc, document, o))
        .collect();
    let mut objects = shown.clone();
    for s in shown.iter().filter(|o| o.class == pl::SPACE_CLASS) {
        objects.extend(pl::items(doc, s.id));
    }
    let ids: BTreeSet<ObjectId> = objects.iter().map(|o| o.id).collect();
    // The placed part that shows an attached part lies under it.
    let visual: BTreeMap<ObjectId, ObjectId> = objects
        .iter()
        .filter_map(|o| Some((ObjectId::parse(o.text(at::SHOWN_KEY))?, o.id)))
        .collect();
    let mut under: BTreeMap<Row, Vec<Row>> = BTreeMap::new();
    let mut roots: BTreeMap<Category, Vec<Row>> = BTreeMap::new();
    let mut on_pins: BTreeMap<(ObjectId, ObjectId), Vec<Row>> = BTreeMap::new();
    objects.sort_by_cached_key(|o| (hd::category(o), hd::natural(&label(doc, Row::Object(o.id)))));
    for o in &objects {
        let row = Row::Object(o.id);
        let host = visual
            .get(&o.id)
            .map(|a| Row::Object(*a))
            .or_else(|| parent(doc, o));
        match host.filter(|h| ids.contains(&h.object()) && h.object() != o.id) {
            Some(h) => under.entry(h).or_default().push(row),
            // HPRJ-061: a pattern is listed with what it repeats.
            None if o.class == hp::CLASS => {
                let of = hp::members(doc, document, o.id)
                    .first()
                    .and_then(|m| doc.get(*m))
                    .map_or(Category::Other, hd::category);
                roots.entry(of).or_default().push(row);
            }
            None => roots.entry(hd::category(o)).or_default().push(row),
        }
        if o.class == hd::PATH_CLASS && cp::conductor(doc, o) {
            for side in [EndSide::A, EndSide::B] {
                if let End::Pin { placement, pin } = hpa::end(o, side) {
                    on_pins.entry((placement, pin)).or_default().push(Row::End {
                        path: o.id,
                        side,
                        on_pin: true,
                    });
                }
            }
        }
    }
    let build = Build {
        doc,
        under,
        on_pins,
    };
    // Rows no root leads to, which only a damaged file has, are listed by themselves.
    let mut seen = BTreeSet::new();
    let mut out: Vec<Group> = roots
        .into_iter()
        .map(|(category, rows)| Group {
            category,
            nodes: rows.into_iter().map(|r| build.node(r, &mut seen)).collect(),
        })
        .collect();
    let mut lost: Vec<Node> = Vec::new();
    for r in objects.iter().map(|o| Row::Object(o.id)) {
        if !seen.contains(&r) {
            lost.push(build.node(r, &mut seen));
        }
    }
    if !lost.is_empty() {
        match out.iter_mut().find(|g| g.category == Category::Other) {
            Some(g) => g.nodes.extend(lost),
            None => out.push(Group {
                category: Category::Other,
                nodes: lost,
            }),
        }
    }
    out
}

struct Build<'d> {
    doc: &'d Document,
    under: BTreeMap<Row, Vec<Row>>,
    on_pins: BTreeMap<(ObjectId, ObjectId), Vec<Row>>,
}

impl Build<'_> {
    fn node(&self, row: Row, seen: &mut BTreeSet<Row>) -> Node {
        let mut out = Node::leaf(row);
        if !seen.insert(row) {
            return out;
        }
        let doc = self.doc;
        match row {
            Row::Object(id) => {
                let Some(o) = doc.get(id) else { return out };
                if o.class == hd::PLACEMENT_CLASS {
                    let part = crate::part_reference::stored(
                        doc,
                        o.text(hd::PART_KEY),
                        o.text(hd::VARIANT_KEY),
                    );
                    // HWS-009: mechanical parts have no electrical pins.
                    let pins = part
                        .filter(|_| hd::item_type(o).is_some_and(ItemType::is_connectable))
                        .map(|p| pn::top_pins(doc, p.id))
                        .unwrap_or_default();
                    out.children.extend(pins.into_iter().map(|p| {
                        let row = Row::Pin {
                            placement: id,
                            pin: p.id,
                        };
                        self.node(row, seen)
                    }));
                } else if o.class == hd::PATH_CLASS && cp::conductor(doc, o) {
                    for side in [EndSide::A, EndSide::B] {
                        let row = Row::End {
                            path: id,
                            side,
                            on_pin: false,
                        };
                        out.children.push(self.node(row, seen));
                    }
                }
            }
            Row::Pin { placement, pin } => {
                let ends = self.on_pins.get(&(placement, pin));
                let ends = ends.into_iter().flatten();
                out.children.extend(ends.map(|r| Node::leaf(*r)));
                let virtuals = doc.children(pin).filter(|o| o.class == pn::PIN_CLASS);
                out.children.extend(virtuals.map(|v| {
                    let row = Row::Pin {
                        placement,
                        pin: v.id,
                    };
                    self.node(row, seen)
                }));
            }
            Row::End { .. } => {}
        }
        let below = self.under.get(&row).into_iter().flatten();
        out.children.extend(below.map(|r| self.node(*r, seen)));
        out
    }
}

/// What row `row` is called: an object's name, or its part's number where it has none.
pub fn label(doc: &Document, row: Row) -> String {
    let name = |id: ObjectId| {
        doc.get(id)
            .map(|o| o.text(hd::NAME_KEY).to_string())
            .unwrap_or_default()
    };
    match row {
        Row::Object(id) => {
            let Some(o) = doc.get(id) else {
                return String::new();
            };
            if o.class == hm::CONSTRAINT_CLASS {
                return hm::ends(o)
                    .map(|(m, s)| format!("{} > {}", name(m), named(doc, s)))
                    .unwrap_or_default();
            }
            named(doc, o.id)
        }
        Row::Pin { placement, pin } => match (doc.get(placement), doc.get(pin)) {
            (Some(o), Some(p)) => {
                let t = hd::item_type(o).unwrap_or(ItemType::Connector);
                match hn::placed_pin_name(t, o, p) {
                    // A pin nobody named still needs a row to click.
                    n if n.trim().is_empty() => format!("{}:?", name(placement)),
                    n => n,
                }
            }
            _ => String::new(),
        },
        Row::End {
            path, on_pin: true, ..
        } => name(path),
        Row::End {
            path,
            side,
            on_pin: false,
        } => doc
            .get(path)
            .map(|o| crate::harness_connections::end_name(doc, hpa::end(o, side)))
            .unwrap_or_default(),
    }
}

/// The name of object `id`, a control point's by its path and number.
fn named(doc: &Document, id: ObjectId) -> String {
    let Some(o) = doc.get(id) else {
        return String::new();
    };
    if o.class == hpa::CONTROL_POINT_CLASS
        && let Some(path) = o.parent.and_then(|p| doc.get(p))
    {
        let points = hpa::control_points(doc, path.id);
        let k = points.iter().position(|c| c.id == id).unwrap_or(0) + 1;
        return format!("{}.{k}", path.text(hd::NAME_KEY));
    }
    let tag = crate::harness_terminal_strips::designation(doc, o);
    if !tag.is_empty() {
        return tag;
    }
    [
        hp::NAME_KEY,
        crate::harness_background::NAME_KEY,
        ha::PART_KEY,
        at::PART_KEY,
        crate::harness_auxiliary::TEXT_KEY,
    ]
    .into_iter()
    .map(|k| o.text(k))
    .find(|t| !t.is_empty())
    .unwrap_or_default()
    .to_string()
}

/// The tree view filter (HPRJ-027): the rows whose name holds `text` (any case) with what
/// they lie under, and only the categories left with rows. An empty filter keeps everything.
pub fn filter(doc: &Document, groups: Vec<Group>, text: &str) -> Vec<Group> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return groups;
    }
    fn keep(doc: &Document, mut n: Node, text: &str) -> Option<Node> {
        n.children = n
            .children
            .into_iter()
            .filter_map(|c| keep(doc, c, text))
            .collect();
        (!n.children.is_empty() || label(doc, n.row).to_lowercase().contains(text)).then_some(n)
    }
    groups
        .into_iter()
        .filter_map(|mut g| {
            g.nodes = g
                .nodes
                .into_iter()
                .filter_map(|n| keep(doc, n, &text))
                .collect();
            (!g.nodes.is_empty()).then_some(g)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, apply_raw};
    use crate::value::Value;

    fn find(groups: &[Group], row: Row) -> Vec<Row> {
        groups
            .iter()
            .flat_map(|g| &g.nodes)
            .find_map(|n| n.path_to(&|r| r == row))
            .unwrap_or_default()
    }

    #[test]
    fn every_object_is_once_in_the_tree_under_what_it_belongs_to() {
        let s = crate::harness_sample::build(Document::new());
        let mut doc = s.doc;
        let [x1, ..] = s.connectors;
        let pin = pn::pins(
            &doc,
            crate::part_reference::stored(&doc, doc.get(x1).unwrap().text(hd::PART_KEY), "")
                .unwrap()
                .id,
        )[0]
        .id;
        let number = doc.get(x1).unwrap().text(hd::PART_KEY).to_string();
        let (acc, c) = ha::attach(&doc, s.workspace, (x1, Some(pin)), &number, "", "").unwrap();
        apply_raw(&mut doc, vec![c]);
        let t = tree(&doc, s.workspace);
        let rows: Vec<Row> = t
            .iter()
            .flat_map(|g| g.nodes.iter().flat_map(Node::rows))
            .collect();
        for g in hd::tree(&doc, s.workspace) {
            for id in g.rows {
                let n = rows.iter().filter(|r| **r == Row::Object(id)).count();
                assert_eq!(n, 1, "{}", label(&doc, Row::Object(id)));
            }
        }
        // HWS-019: an accessory on a pin lies under it.
        let on = Row::Pin { placement: x1, pin };
        assert_eq!(
            find(&t, Row::Object(acc)),
            [Row::Object(x1), on, Row::Object(acc)]
        );
        // HWS-003: the cable's wires lie in it, not beside it.
        let content = cp::content(&doc, s.workspace, s.cable);
        let path = find(&t, Row::Object(content[0].id));
        assert_eq!(path[0], Row::Object(s.cable));
        // HPRJ-026: a wire's end names its pin, and the pin lists the wire.
        let w = s.wires[0];
        let End::Pin { placement, pin } = hpa::end(doc.get(w).unwrap(), EndSide::A) else {
            panic!("the sample's wires end on pins");
        };
        let end = |on_pin| Row::End {
            path: w,
            side: EndSide::A,
            on_pin,
        };
        assert!(find(&t, end(true)).contains(&Row::Pin { placement, pin }));
        assert!(find(&t, end(false)).contains(&Row::Object(w)));
        assert!(label(&doc, end(false)).contains(':'));
    }

    #[test]
    fn a_filter_keeps_what_a_match_lies_in_and_a_ring_is_no_trap() {
        let s = crate::harness_sample::build(Document::new());
        let mut doc = s.doc;
        let wire = cp::content(&doc, s.workspace, s.cable)[0].id;
        let set = |id, t: &str| Change::set(id, hd::NAME_KEY, Value::Text(t.into()));
        apply_raw(&mut doc, vec![set(wire, "qqq")]);
        let t = filter(&doc, tree(&doc, s.workspace), "QQ");
        assert_eq!(t.len(), 1);
        assert_eq!(t[0].nodes[0].row, Row::Object(s.cable));
        assert_eq!(t[0].nodes[0].children.len(), 1);
        // Two boxes in each other, as only a damaged file has them.
        let ids: Vec<ObjectId> = (0..2)
            .map(|_| {
                let mut o = Object::new(bx::CLASS);
                o.parent = Some(s.workspace);
                let id = o.id;
                doc.insert(o);
                id
            })
            .collect();
        for (a, b) in [(0, 1), (1, 0)] {
            let v = Value::Text(ids[b].0.to_string());
            apply_raw(&mut doc, vec![Change::set(ids[a], bx::IN_KEY, v)]);
        }
        let rows: Vec<Row> = tree(&doc, s.workspace)
            .iter()
            .flat_map(|g| g.nodes.iter().flat_map(Node::rows))
            .collect();
        assert!(ids.iter().all(|id| rows.contains(&Row::Object(*id))));
    }
}
