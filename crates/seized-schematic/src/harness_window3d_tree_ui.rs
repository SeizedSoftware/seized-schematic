//! The navigation tree of a library part's 3D window (T14.25, ADR-0160; spec HLIB-040): its
//! groups with their members, its bodies, auxiliary objects and pins; Ctrl and Shift select
//! several, + and - open and close what is selected, * and / open and close everything.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_pins as pn;
use seized_core::harness_window3d as w3;
use seized_core::object::{Document, Object, ObjectId};

use crate::i18n::I18n;

/// What of the tree is kept between frames.
#[derive(Debug, Clone, Default)]
pub struct Tree {
    closed: BTreeSet<ObjectId>,
    /// Where a Shift range starts.
    from: Option<ObjectId>,
}

/// A row: its object, how deep it lies, its label, and whether it holds others.
#[derive(Debug, PartialEq)]
struct Row {
    id: ObjectId,
    depth: usize,
    label: String,
    parent: bool,
}

fn rows(doc: &Document, part: ObjectId, tree: &Tree, i: &I18n) -> Vec<Row> {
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
        if !tree.closed.contains(&o.id) {
            stack.extend(inner.into_iter().rev().map(|c| (depth + 1, c)));
        }
    }
    out
}

/// What a click on row `at` makes of `selection`: with Ctrl the row joins or leaves it, with
/// Shift it is everything from the row clicked before.
fn click(
    rows: &[Row],
    tree: &mut Tree,
    selection: &mut Vec<ObjectId>,
    at: usize,
    held: egui::Modifiers,
) {
    let id = rows[at].id;
    let from = tree.from.and_then(|f| rows.iter().position(|r| r.id == f));
    if let (true, Some(from)) = (held.shift, from) {
        *selection = rows[from.min(at)..=from.max(at)]
            .iter()
            .map(|r| r.id)
            .collect();
        return;
    }
    tree.from = Some(id);
    if !held.command {
        *selection = vec![id];
    } else if let Some(k) = selection.iter().position(|x| *x == id) {
        selection.remove(k);
    } else {
        selection.push(id);
    }
}

/// `key` typed over the tree.
fn fold(doc: &Document, part: ObjectId, tree: &mut Tree, selection: &[ObjectId], key: &str) {
    match key {
        "+" => {
            for id in selection {
                tree.closed.remove(id);
            }
        }
        "-" => tree.closed.extend(selection),
        "*" => tree.closed.clear(),
        "/" => tree.closed.extend(doc.subtree(part)),
        _ => {}
    }
}

/// The tree; the object under the mouse in it.
pub fn show(
    ui: &mut egui::Ui,
    i: &I18n,
    doc: &Document,
    part: ObjectId,
    tree: &mut Tree,
    selection: &mut Vec<ObjectId>,
) -> Option<ObjectId> {
    let all = rows(doc, part, tree, i);
    let mut hovered = None;
    let mut chosen = None;
    let height = ui.text_style_height(&egui::TextStyle::Body).max(18.0);
    let out = egui::ScrollArea::vertical()
        .id_salt("w3d_tree")
        .auto_shrink([false, true])
        .show_rows(ui, height, all.len(), |ui, range| {
            for k in range {
                let r = &all[k];
                ui.horizontal(|ui| {
                    ui.add_space(14.0 * r.depth as f32);
                    if r.parent {
                        let closed = tree.closed.contains(&r.id);
                        let sign = if closed { "+" } else { "−" };
                        let b = ui.add(egui::Button::new(sign).small().frame(false));
                        if b.clicked() && !tree.closed.remove(&r.id) {
                            tree.closed.insert(r.id);
                        }
                    }
                    let row = ui.selectable_label(selection.contains(&r.id), &r.label);
                    if row.hovered() {
                        hovered = Some(r.id);
                    }
                    if row.clicked() {
                        chosen = Some(k);
                    }
                });
            }
        });
    if let Some(k) = chosen {
        let held = ui.input(|i| i.modifiers);
        click(&all, tree, selection, k, held);
    }
    let over = ui
        .input(|i| i.pointer.hover_pos())
        .is_some_and(|p| out.inner_rect.contains(p));
    if over && !ui.ctx().egui_wants_keyboard_input() {
        let typed: Vec<String> = ui.input(|i| {
            i.events
                .iter()
                .filter_map(|e| match e {
                    egui::Event::Text(t) => Some(t.clone()),
                    _ => None,
                })
                .collect()
        });
        for t in typed {
            fold(doc, part, tree, selection, &t);
        }
    }
    hovered
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::command::apply_raw;
    use seized_geom::primitives::{Placement, Primitive};

    #[test]
    fn the_tree_nests_groups_folds_with_the_keys_and_selects_ranges() {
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
        let (a, b, c) = (add("A"), add("B"), add("C"));
        let (g, cs) = w3::group(&doc, part, &[a, b], "G").unwrap();
        apply_raw(&mut doc, cs);
        let i = I18n::default();
        let mut t = Tree::default();
        let names = |t: &Tree, doc: &Document| -> Vec<(usize, String)> {
            rows(doc, part, t, &i)
                .into_iter()
                .map(|r| (r.depth, r.label))
                .collect()
        };
        let row = |d: usize, n: &str| (d, n.to_string());
        let open = names(&t, &doc);
        assert_eq!(open, [row(0, "C"), row(0, "G"), row(1, "A"), row(1, "B")]);
        let mut sel = vec![g];
        fold(&doc, part, &mut t, &sel, "-");
        assert_eq!(names(&t, &doc), [row(0, "C"), row(0, "G")]);
        fold(&doc, part, &mut t, &sel, "*");
        assert_eq!(names(&t, &doc).len(), 4);
        fold(&doc, part, &mut t, &sel, "/");
        assert_eq!(names(&t, &doc).len(), 2);
        fold(&doc, part, &mut t, &sel, "+");
        assert_eq!(names(&t, &doc).len(), 4);
        // HLIB-040: Ctrl adds and takes away, Shift takes the range.
        let all = rows(&doc, part, &t, &i);
        let with = |command: bool, shift: bool| egui::Modifiers {
            command,
            shift,
            ..Default::default()
        };
        click(&all, &mut t, &mut sel, 0, with(false, false));
        assert_eq!(sel, [c]);
        click(&all, &mut t, &mut sel, 2, with(true, false));
        assert_eq!(sel, [c, a]);
        click(&all, &mut t, &mut sel, 0, with(true, false));
        assert_eq!(sel, [a]);
        click(&all, &mut t, &mut sel, 2, with(false, true));
        assert_eq!(sel, [c, g, a]);
    }
}
