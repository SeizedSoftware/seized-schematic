//! The tree of the 2D panel layout navigator (GED-073, ADR-0256): the parts by status ("All
//! parts", one level per mounting panel, "Incorrectly placed"), below that by structure
//! identifiers, in the macro-based view by the part's graphical macro, by device and by
//! part. What stands on a rail is listed below the rail (GED-078).

use std::cmp::Ordering;
use std::collections::HashSet;

use crate::device_tag::Completion;
use crate::filter::function_object;
use crate::function::{self, Function};
use crate::identifier::{Block, DEVICE_BLOCKS};
use crate::object::{Document, Object, ObjectId};
use crate::page::NaturalKey;
use crate::panel_layout::{self as pl, PartRow};
use crate::part_reference as pr;
use crate::value::Value;

/// What a node of the tree stands for.
#[derive(Debug, Clone, PartialEq)]
pub enum Level {
    AllParts,
    Panel(ObjectId),
    /// Placements outside every panel: moved there after they were placed.
    Incorrect,
    /// A mounting rail with parts on it, by its number on the panel.
    Rail(usize),
    /// A structure identifier, `+O1`.
    Structure(String),
    WithoutStructure,
    /// The graphical macro of the parts below.
    Macro(String),
    /// A device by its tag, `-K1`; `new` when no function of the schematic has it.
    Device {
        name: String,
        new: bool,
    },
    WithoutDt,
    /// A part of a device, by its reference.
    Part(ObjectId),
    /// A part on a panel, by its placement.
    Placement(ObjectId),
}

/// A node of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub level: Level,
    /// The part number, for parts and placements.
    pub part: String,
    /// Whether every part below is placed.
    pub placed: bool,
    pub children: Vec<Node>,
}

/// A part's way down the tree.
struct Leaf {
    path: Vec<Level>,
    level: Level,
    part: String,
    placed: bool,
}

/// `o` with the properties of `reference` as the navigator's filter tests a part (GED-072:
/// reference data only, not the part's master data).
pub fn tested(o: &Object, reference: Option<&Object>) -> Object {
    let mut out = function_object(o);
    for (key, slot, value) in reference.iter().flat_map(|r| r.props.iter()) {
        out.props.insert_raw(key, slot, value.clone());
    }
    out
}

/// Part row `r` as the filter tests it: the function holding the part, with the legend item
/// of its placement.
pub fn tested_row(doc: &Document, r: &PartRow) -> Option<Object> {
    let mut out = tested(doc.get(r.function)?, doc.get(r.reference));
    let key = crate::report_panel::LEGEND_ITEM_KEY;
    if let Some(v) = r
        .placements
        .iter()
        .find_map(|p| doc.get(*p)?.get(key).cloned())
    {
        out.props.insert_raw(key, 0, v);
    }
    Some(out)
}

/// The name of the graphical macro stored with the part `reference` names, from the
/// project's copy of the part.
fn macro_name(doc: &Document, reference: &Object) -> Option<String> {
    let part = pr::stored(
        doc,
        reference.text(pr::NUMBER_KEY),
        reference.text(pr::VARIANT_KEY),
    )?;
    let file = crate::part_macro::graphical(part)?.file;
    let name = file.rsplit(['/', '\\']).next().unwrap_or(&file);
    Some(name.rsplit_once('.').map_or(name, |(n, _)| n).to_string())
}

/// The levels between the part status and the part, for function `o`; `known` are the
/// devices functions other than placements belong to.
fn levels(
    c: &Completion,
    o: &Object,
    macro_name: Option<String>,
    known: &HashSet<String>,
) -> Vec<Level> {
    let f = Function(o);
    let device = c.structures.for_function(o);
    let structure: Vec<&Block> = DEVICE_BLOCKS
        .iter()
        .filter(|b| **b != Block::Device && device.identifies(**b))
        .collect();
    let mut out: Vec<Level> = structure
        .iter()
        .map(|b| c.syntax.format_blocks([(**b, f.block(**b))]))
        .filter(|s| !s.is_empty())
        .map(Level::Structure)
        .collect();
    if out.is_empty() && !structure.is_empty() {
        out.push(Level::WithoutStructure);
    }
    out.extend(macro_name.map(Level::Macro));
    let name = c
        .syntax
        .format_blocks([(Block::Device, f.block(Block::Device))]);
    out.push(if name.is_empty() {
        Level::WithoutDt
    } else {
        let new = pl::is_placement(o) && !known.contains(&f.device_key(c));
        Level::Device { name, new }
    });
    out
}

/// The order of siblings: panels and identifiers by name, nodes for what lacks one last;
/// parts of one device stay as they come.
fn compare(doc: &Document, c: &Completion, a: &Level, b: &Level) -> Ordering {
    let rank = |l: &Level| match l {
        Level::AllParts => 0,
        Level::Panel(_) => 1,
        Level::Incorrect => 2,
        Level::Rail(_) => 3,
        Level::Structure(_) => 4,
        Level::WithoutStructure => 5,
        Level::Macro(_) => 6,
        Level::Device { .. } => 7,
        Level::WithoutDt => 8,
        Level::Part(_) | Level::Placement(_) => 9,
    };
    let name = |l: &Level| match l {
        Level::Panel(id) => doc
            .get(*id)
            .map(|o| Function(o).device_tag(&c.syntax))
            .unwrap_or_default(),
        Level::Rail(n) => n.to_string(),
        Level::Structure(s) | Level::Macro(s) | Level::Device { name: s, .. } => s.clone(),
        _ => String::new(),
    };
    rank(a)
        .cmp(&rank(b))
        .then_with(|| NaturalKey::new(&name(a)).cmp(&NaturalKey::new(&name(b))))
}

/// The nodes of `leaves` from level `depth` on.
fn grow(doc: &Document, c: &Completion, leaves: &[&Leaf], depth: usize) -> Vec<Node> {
    let mut out: Vec<Node> = Vec::new();
    let mut groups: Vec<(&Level, Vec<&Leaf>)> = Vec::new();
    for l in leaves {
        match l.path.get(depth) {
            None => out.push(Node {
                level: l.level.clone(),
                part: l.part.clone(),
                placed: l.placed,
                children: Vec::new(),
            }),
            Some(level) => match groups.iter_mut().find(|(g, _)| *g == level) {
                Some((_, v)) => v.push(l),
                None => groups.push((level, vec![l])),
            },
        }
    }
    groups.sort_by(|a, b| compare(doc, c, a.0, b.0));
    out.extend(groups.into_iter().map(|(level, leaves)| Node {
        level: level.clone(),
        part: String::new(),
        placed: leaves.iter().all(|l| l.placed),
        children: grow(doc, c, &leaves, depth + 1),
    }));
    out
}

/// The tree of the parts `rows` and of the placements `shown` lets through; `by_macro` adds
/// the level of the parts' graphical macros. "All parts" and the panels are there even with
/// nothing below them.
pub fn tree(
    doc: &Document,
    c: &Completion,
    rows: &[PartRow],
    by_macro: bool,
    shown: impl Fn(&Object, Option<&Object>) -> bool,
) -> Vec<Node> {
    let known: HashSet<String> = doc
        .of_class(function::CLASS)
        .filter(|o| !pl::is_placement(o))
        .map(|o| Function(o).device_key(c))
        .collect();
    let mut leaves: Vec<Leaf> = Vec::new();
    for r in rows {
        let (Some(o), Some(reference)) = (doc.get(r.function), doc.get(r.reference)) else {
            continue;
        };
        let m = by_macro.then(|| macro_name(doc, reference)).flatten();
        let mut path = vec![Level::AllParts];
        path.extend(levels(c, o, m, &known));
        leaves.push(Leaf {
            path,
            level: Level::Part(r.reference),
            part: r.number.clone(),
            placed: r.unplaced() == 0,
        });
    }
    let mut placements: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| pl::is_placement(o))
        .collect();
    placements.sort_by_key(|o| o.id);
    let panels: Vec<ObjectId> = doc
        .of_class(function::CLASS)
        .filter(|o| pl::is_panel(o))
        .map(|o| o.id)
        .collect();
    let mut rails: Vec<(Option<ObjectId>, &str)> = Vec::new();
    for o in placements {
        let refs = pr::references(doc, o.id);
        let reference = refs.first().copied();
        if !shown(o, reference) {
            continue;
        }
        let panel = pl::panel_of(doc, o);
        let mut path = vec![panel.map_or(Level::Incorrect, Level::Panel)];
        let rail = o.text(pl::RAIL_KEY);
        if !rail.is_empty() {
            let known = rails.iter().position(|r| *r == (panel, rail));
            if known.is_none() {
                rails.push((panel, rail));
            }
            // Its number among the rails of its panel.
            let at = known.unwrap_or(rails.len() - 1);
            let n = rails[..=at].iter().filter(|r| r.0 == panel).count();
            path.push(Level::Rail(n));
        }
        let m = reference
            .filter(|_| by_macro)
            .and_then(|r| macro_name(doc, r));
        path.extend(levels(c, o, m, &known));
        leaves.push(Leaf {
            path,
            level: Level::Placement(o.id),
            part: reference.map_or_else(String::new, |r| r.text(pr::NUMBER_KEY).to_string()),
            placed: true,
        });
    }
    let all: Vec<&Leaf> = leaves.iter().collect();
    let mut out = grow(doc, c, &all, 0);
    for level in std::iter::once(Level::AllParts).chain(panels.into_iter().map(Level::Panel)) {
        if !out.iter().any(|n| n.level == level) {
            out.push(Node {
                level,
                part: String::new(),
                placed: false,
                children: Vec::new(),
            });
        }
    }
    out.sort_by(|a, b| compare(doc, c, &a.level, &b.level));
    out
}

/// The parts and placements below `nodes`, in the tree's order.
pub fn ids(nodes: &[Node]) -> Vec<ObjectId> {
    nodes
        .iter()
        .flat_map(|n| match n.level {
            Level::Part(id) | Level::Placement(id) => vec![id],
            _ => ids(&n.children),
        })
        .collect()
}

/// The legend item of placement `o` as the navigator lists it.
pub fn legend_text(doc: &Document, r: &PartRow) -> String {
    let mut v: Vec<i64> = r
        .placements
        .iter()
        .filter_map(|p| doc.get(*p))
        .filter_map(|o| o.get(crate::report_panel::LEGEND_ITEM_KEY))
        .filter_map(Value::as_int)
        .collect();
    v.sort_unstable();
    v.dedup();
    let texts: Vec<String> = v.iter().map(i64::to_string).collect();
    texts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::panel_layout::{Item, Placing};
    use crate::props::{PropertyRegistry, class};
    use seized_geom::{Point, Rect, Shape};

    fn tag(location: &str, dt: &str) -> Vec<(Block, String)> {
        vec![
            (Block::LocationDesignation, location.into()),
            (Block::Device, dt.into()),
        ]
    }

    /// The tree as indented lines, `*` after what is placed.
    fn lines(nodes: &[Node], depth: usize) -> Vec<String> {
        let mut out = Vec::new();
        for n in nodes {
            let label = match &n.level {
                Level::AllParts => "All parts".to_string(),
                Level::Panel(_) => "Panel".into(),
                Level::Incorrect => "Incorrect".into(),
                Level::Rail(k) => format!("Rail {k}"),
                Level::Structure(s) => s.clone(),
                Level::WithoutStructure => "Without structure".into(),
                Level::Macro(s) => format!("[{s}]"),
                Level::Device { name, new } => format!("{name}{}", if *new { " new" } else { "" }),
                Level::WithoutDt => "Without DT".into(),
                Level::Part(_) | Level::Placement(_) => n.part.clone(),
            };
            let mark = if n.placed { "*" } else { "" };
            out.push(format!("{}{label}{mark}", " ".repeat(depth)));
            out.extend(lines(&n.children, depth + 1));
        }
        out
    }

    #[test]
    fn parts_are_listed_by_status_structure_macro_rail_and_device() {
        // GED-073, GED-078: the identifier-based and the macro-based tree.
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        page.props
            .insert_raw("page_type", 0, Value::Text("panel_layout".into()));
        // The project's copy of part A names a graphical macro.
        let mut a = Object::new(crate::parts::CLASS);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        a.parent = Some(store.id);
        for (k, v) in [
            (crate::parts::NUMBER_KEY, Value::Text("A".into())),
            (
                crate::part_macro::GRAPHICAL_KEY,
                Value::Text("maker/relay.sschwm".into()),
            ),
            (crate::part_data::WIDTH_KEY, Value::Dec(20.0)),
            (crate::part_data::HEIGHT_KEY, Value::Dec(20.0)),
        ] {
            a.props.insert_raw(k, 0, v);
        }
        let (project, page_id, part) = (root.id, page.id, a.clone());
        let (rail, line) = crate::graphics::new_element(
            page.id,
            Shape::Line {
                a: Point::new(10.0, 200.0),
                b: Point::new(300.0, 200.0),
            },
        );
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system(
            "p",
            vec![
                Change::Insert(root),
                Change::Insert(page),
                Change::Insert(store),
                Change::Insert(a),
                line,
            ],
        )
        .unwrap();
        let c = Completion::default();
        let bounds = Rect::from_corners(Point::new(0.0, 0.0), Point::new(400.0, 300.0));
        let (_, ch) = pl::new_panel(&s.doc, page_id, bounds, &tag("O1", "MP1"), &c).unwrap();
        s.commit("panel", ch).unwrap();
        // -K1 of the schematic with two of A, one of them on the rail; -K9 on the panel only.
        let key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::Device)
            .unwrap()
            .key
            .clone();
        let (k1, ch) = function::create(&s.doc, project, &key, &tag("O1", "K1"), &c).unwrap();
        s.commit("k1", ch).unwrap();
        let mut row = pr::Row::new("A", "");
        row.count = 2;
        let ch = pr::set_rows(&s.doc, k1, &[row]).unwrap();
        s.commit("parts", ch).unwrap();
        for (location, dt, x, rail) in [("O1", "K1", 50.0, Some(rail)), ("", "K9", 200.0, None)] {
            let mut item = Item::new(&part, tag(location, dt));
            item.rail = rail;
            let at = Point::new(x, 100.0);
            let (_, ch) = pl::place(&s.doc, page_id, at, &item, &Placing::default(), &c).unwrap();
            s.commit("place", ch).unwrap();
        }
        let rows = pl::part_rows(&s.doc, &c);
        let plain = tree(&s.doc, &c, &rows, false, |_, _| true);
        assert_eq!(
            lines(&plain, 0),
            [
                "All parts",
                " +O1",
                "  -K1",
                "   A",
                " Without structure*",
                "  -K9 new*",
                "   A*",
                "Panel*",
                " Rail 1*",
                "  +O1*",
                "   -K1*",
                "    A*",
                " Without structure*",
                "  -K9 new*",
                "   A*",
            ]
        );
        assert_eq!(ids(&plain).len(), 4);
        let by_macro = lines(&tree(&s.doc, &c, &rows, true, |_, _| true), 0);
        assert_eq!(by_macro[..4], ["All parts", " +O1", "  [relay]", "   -K1"]);
        // A filter leaves the panel's node and nothing below it.
        let none = tree(&s.doc, &c, &[], false, |_, _| false);
        assert_eq!(lines(&none, 0), ["All parts", "Panel"]);
    }
}
