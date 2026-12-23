//! The rows of a library part's 3D window's navigation tree (T14.25, ADR-0160; spec
//! HLIB-040): its groups with their members, its bodies, auxiliary objects and pins.

use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_pins as pn;
use seized_core::harness_window3d as w3;
use seized_core::object::{Document, Object, ObjectId};

use crate::harness_tree_ui::Row;
use crate::i18n::I18n;

pub fn rows(doc: &Document, part: ObjectId, i: &I18n) -> Vec<Row<ObjectId>> {
    let t = doc
        .get(part)
        .and_then(hl::item_type)
        .unwrap_or(ItemType::Connector);
    let label = |o: &Object| {
        if o.class == pn::PIN_CLASS {
            let kind = match pn::kind(o) {
                pn::PinKind::Single => "Pin",
                pn::PinKind::Grouped => "Grouped pin",
                pn::PinKind::RibbonGrouped => "Ribbon grouped pin",
                pn::PinKind::Connection => "Connection pin",
            };
            return format!("{} {}", i.tr(kind), pn::full_name(t, o))
                .trim()
                .to_string();
        }
        o.text(w3::NAME_KEY).to_string()
    };
    let members = |id: ObjectId| -> Vec<&Object> {
        doc.children(id)
            .filter(|o| o.class == w3::CLASS || o.class == pn::PIN_CLASS)
            .collect()
    };
    let mut out = Vec::new();
    let mut stack: Vec<(usize, &Object)> =
        members(part).into_iter().rev().map(|o| (0, o)).collect();
    while let Some((depth, o)) = stack.pop() {
        let inner = members(o.id);
        out.push(Row {
            id: o.id,
            depth,
            label: label(o),
            parent: !inner.is_empty(),
        });
        stack.extend(inner.into_iter().rev().map(|c| (depth + 1, c)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::command::apply_raw;
    use seized_geom::primitives::{Placement, Primitive};

    #[test]
    fn the_tree_nests_groups() {
        let mut doc = Document::new();
        let p = Object::new(seized_core::parts::CLASS);
        let part = p.id;
        doc.insert(p);
        let mut add = |name: &str| {
            let ball = Primitive::Sphere { r: 1.0 };
            let (id, cs) = w3::add_primitive(part, &ball, &Placement::default(), name).unwrap();
            apply_raw(&mut doc, cs);
            id
        };
        let (a, b) = (add("A"), add("B"));
        add("C");
        let (_, cs) = w3::group(&doc, part, &[a, b], "G").unwrap();
        apply_raw(&mut doc, cs);
        let names: Vec<(usize, String, bool)> = rows(&doc, part, &I18n::default())
            .into_iter()
            .map(|r| (r.depth, r.label, r.parent))
            .collect();
        let row = |d: usize, n: &str, parent: bool| (d, n.to_string(), parent);
        let want = [
            row(0, "C", false),
            row(0, "G", true),
            row(1, "A", false),
            row(1, "B", false),
        ];
        assert_eq!(names, want);
    }
}
