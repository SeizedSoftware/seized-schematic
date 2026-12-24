//! Visibility and highlighting in harness 3D documents (T10.37; spec HPRJ-065, HPRJ-079):
//! Show all and Hide all but selected; permanent highlighting in the default colour or one of
//! the project's highlight colours, removed one by one or all at once; Show whole path, where
//! a highlighted wire keeps the bundles it runs in highlighted too; and the tooltip text of an
//! object under the mouse.
//!
//! Isolation and interactive visibility are states of the open view, not of the document;
//! the desktop keeps them.

use crate::command::Change;
use crate::harness_auxiliary as ax;
use crate::harness_background as bg;
use crate::harness_doc as hd;
use crate::harness_paths as hpa;
use crate::harness_routing as hr;
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The project's highlight colours (HPRJ-079): `name=#rrggbb` per line, on the project root.
pub const COLORS_KEY: &str = "project.harness_highlight_colors";
/// How many highlight colours a project may have (HDOC-069, HDOC-072).
pub const MAX_COLORS: usize = 15;
/// The project colour an object is highlighted in; none: the default colour.
pub const COLOR_KEY: &str = "harness.highlight_color";
/// Show whole path (HPRJ-079): highlighting a wire highlights what it runs in.
pub const WHOLE_PATH_SETTING: &str = "user.harness.show_whole_path";
/// The object under the mouse in a 3D window's tree is highlighted in the view (HLIB-041).
pub const TREE_SETTING: &str = "user.harness.tree_highlighting";
/// Enable highlighting (HPRJ-079): objects under the mouse are highlighted with a tooltip.
pub const HOVER_SETTING: &str = "user.harness.hover_highlighting";

/// The objects of a document that are shown or hidden (HPRJ-065).
pub fn shown_kinds(o: &Object) -> bool {
    [
        hd::PLACEMENT_CLASS,
        hd::PATH_CLASS,
        ax::CLASS,
        ax::ANNOTATION_CLASS,
        bg::CLASS,
    ]
    .contains(&o.class.as_str())
}

/// Show all (HPRJ-065): every hidden object of `document` shown again.
pub fn show_all(doc: &Document, document: ObjectId) -> Vec<Change> {
    doc.children(document)
        .filter(|o| shown_kinds(o) && hd::hidden(o))
        .map(|o| Change::set(o.id, hd::HIDDEN_KEY, Value::Bool(false)))
        .collect()
}

/// Hide all but selected (HPRJ-065): every other shown object of `document` hidden.
pub fn hide_all_but(doc: &Document, document: ObjectId, keep: &[ObjectId]) -> Vec<Change> {
    doc.children(document)
        .filter(|o| shown_kinds(o) && !hd::hidden(o) && !keep.contains(&o.id))
        .map(|o| Change::set(o.id, hd::HIDDEN_KEY, Value::Bool(true)))
        .collect()
}

/// The project's highlight colours, by name (HPRJ-079).
pub fn colors(doc: &Document) -> Vec<(String, [u8; 3])> {
    let Some(root) = doc.of_class(class::PROJECT).find(|o| o.parent.is_none()) else {
        return Vec::new();
    };
    root.text(COLORS_KEY)
        .lines()
        .filter_map(|l| {
            let (name, hex) = l.split_once('=')?;
            Some((name.trim().to_string(), hex_rgb(hex.trim())?))
        })
        .collect()
}

fn hex_rgb(t: &str) -> Option<[u8; 3]> {
    let h = t.strip_prefix('#')?;
    if h.len() != 6 {
        return None;
    }
    let b = |k: usize| u8::from_str_radix(&h[k..k + 2], 16).ok();
    Some([b(0)?, b(2)?, b(4)?])
}

/// The change defining highlight colour `name` as `hex` (`#rrggbb`), replacing one of that
/// name.
pub fn define_color(doc: &Document, name: &str, hex: &str) -> Result<Change, String> {
    let root = doc
        .of_class(class::PROJECT)
        .find(|o| o.parent.is_none())
        .ok_or("No project")?;
    let n = name.trim();
    if n.is_empty() || n.contains(['=', '\n']) {
        return Err("A colour needs a name without = or line breaks".into());
    }
    let rgb = hex_rgb(hex.trim()).ok_or_else(|| format!("{hex} is no #rrggbb colour"))?;
    let mut all = colors(doc);
    all.retain(|(x, _)| x != n);
    if all.len() >= MAX_COLORS {
        return Err(format!(
            "A project has at most {MAX_COLORS} highlight colours"
        ));
    }
    all.push((n.to_string(), rgb));
    Ok(Change::set(root.id, COLORS_KEY, colors_value(&all)))
}

/// The change taking highlight colour `name` away: what has it falls back to the default.
pub fn remove_color(doc: &Document, name: &str) -> Option<Change> {
    let root = doc
        .of_class(class::PROJECT)
        .find(|o| o.parent.is_none())?
        .id;
    let mut all = colors(doc);
    all.retain(|(x, _)| x != name);
    Some(Change::set(root, COLORS_KEY, colors_value(&all)))
}

fn colors_value(all: &[(String, [u8; 3])]) -> Value {
    let text: Vec<String> = all
        .iter()
        .map(|(x, c)| format!("{x}=#{:02x}{:02x}{:02x}", c[0], c[1], c[2]))
        .collect();
    Value::Text(text.join("\n"))
}

/// Highlight permanently (HPRJ-079): `o` highlighted, in project colour `color` when given,
/// or no longer highlighted. Its colour is remembered for the next time (HDOC-037).
pub fn set_highlight(o: &Object, on: bool, color: Option<&str>) -> Vec<Change> {
    let mut out = vec![Change::set(o.id, hd::HIGHLIGHTED_KEY, Value::Bool(on))];
    if on {
        out.push(Change::SetProp {
            id: o.id,
            key: COLOR_KEY.into(),
            slot: 0,
            value: color.map(|c| Value::Text(c.to_string())),
        });
    }
    out
}

/// Remove all highlights (HPRJ-079) in `document`.
pub fn remove_all_highlights(doc: &Document, document: ObjectId) -> Vec<Change> {
    doc.children(document)
        .filter(|o| hd::highlighted(o))
        .flat_map(|o| set_highlight(o, false, None))
        .collect()
}

/// The objects of `document` drawn highlighted, with their project colour when they have
/// one that is still defined: the permanently highlighted ones and, with `whole_path`, the
/// organizers each highlighted path runs in (HPRJ-079).
pub fn highlighted(
    doc: &Document,
    document: ObjectId,
    whole_path: bool,
) -> Vec<(ObjectId, Option<[u8; 3]>)> {
    let colors = colors(doc);
    let color_of = |o: &Object| {
        let n = o.text(COLOR_KEY);
        colors.iter().find(|(x, _)| x == n).map(|(_, c)| *c)
    };
    let mut out: Vec<(ObjectId, Option<[u8; 3]>)> = Vec::new();
    for o in doc.children(document).filter(|o| hd::highlighted(o)) {
        let c = color_of(o);
        let with = if whole_path { whole(o) } else { vec![o.id] };
        for id in with {
            if !out.iter().any(|(x, _)| *x == id) {
                out.push((id, c));
            }
        }
    }
    out
}

/// Object `o`, and the organizers it runs in when it is a path (HPRJ-079: Show whole path).
pub fn whole(o: &Object) -> Vec<ObjectId> {
    let mut out = vec![o.id];
    if o.class == hd::PATH_CLASS {
        for s in hr::routed(o) {
            if !out.contains(&s.organizer) {
                out.push(s.organizer);
            }
        }
    }
    out
}

/// The tooltip of object `o` under the mouse (HPRJ-079): a wire's ends and length, a part's
/// name, number and pin count, a bundle's diameter and length.
pub fn tooltip(doc: &Document, o: &Object) -> String {
    let name = o.text(hd::NAME_KEY);
    if o.class == hd::PLACEMENT_CLASS {
        let number = o.text(hd::PART_KEY);
        let pins = crate::part_reference::stored(doc, number, o.text(hd::VARIANT_KEY))
            .map(|p| crate::harness_pins::pins(doc, p.id).len())
            .unwrap_or(0);
        return format!("{name}: {number}, {pins} pins");
    }
    if o.class == hd::PATH_CLASS {
        let length = hr::length(doc, o);
        if o.text(hd::PATH_KIND_KEY) == hpa::PathKind::Bundle.key() {
            let d = o
                .get(hpa::DIAMETER_KEY)
                .and_then(Value::as_dec)
                .unwrap_or(hpa::DEFAULT_BUNDLE_DIAMETER);
            return format!("{name}: diameter {d:.1} mm, length {length:.1} mm");
        }
        let pins = hpa::connected_pins(doc, o);
        let from = pins.first().cloned().unwrap_or_else(|| "-".into());
        let to = pins.get(1).cloned().unwrap_or_else(|| "-".into());
        return format!("{name}: {from} to {to}, length {length:.1} mm");
    }
    name.to_string()
}
