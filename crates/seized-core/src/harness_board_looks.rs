//! Highlights and saved views of harness drawings (T14.24, ADR-0285; spec HDOC-037): which
//! elements are drawn highlighted and in what colour, the whole path a wire runs in, and
//! named views that bring back a part of the sheet with the highlights it had.
//!
//! An Update draws the elements anew, so a view names what was highlighted by its source
//! object; only what the user drew is named by itself.

use std::collections::{BTreeMap, BTreeSet};

use seized_geom::{Point, Rect};

use crate::command::Change;
use crate::harness_board as hb;
use crate::harness_doc as hd;
use crate::harness_visibility as vis;
use crate::object::{Document, Object, ObjectId};
use crate::settings::Settings;
use crate::value::Value;

/// The palette colour of permanent highlights without a project colour (HDOC-066).
pub const HIGHLIGHT_SETTING: &str = "user.harness.highlight_color_2d";
/// Magenta.
pub const DEFAULT_HIGHLIGHT: i64 = 251;

/// A saved view, under its drawing.
pub const VIEW_CLASS: &str = "harness_board_view";
/// The part of the sheet it shows: `x0 y0 x1 y1`.
pub const AREA_KEY: &str = "harness_board_view.area";
/// What was highlighted: an object and, after a space, its project colour, per line.
pub const HIGHLIGHTS_KEY: &str = "harness_board_view.highlights";
/// Whether going to the view brings its highlights back.
pub const RESTORE_KEY: &str = "harness_board_view.restore_highlights";

/// The objects of the harness that are `source`'s whole path (HDOC-037): what a wire or
/// cable is routed in, itself included.
pub fn whole_path(doc: &Document, source: ObjectId) -> BTreeSet<ObjectId> {
    let organizers = doc
        .get(source)
        .filter(|o| o.class == hd::PATH_CLASS)
        .map(crate::harness_routing::routed)
        .unwrap_or_default();
    organizers
        .into_iter()
        .map(|r| r.organizer)
        .chain([source])
        .collect()
}

/// The elements of `page` drawn highlighted and the palette colour of each: a project colour
/// that is still defined, else the user's. With Show whole path a highlighted wire takes
/// along what it is routed in.
pub fn highlighted(doc: &Document, page: ObjectId, settings: &Settings) -> BTreeMap<ObjectId, u8> {
    let elements = crate::graphics::elements(doc, page);
    if !elements.iter().any(|e| hd::highlighted(e)) {
        return BTreeMap::new();
    }
    let colors = vis::colors(doc);
    let usual = u8::try_from(settings.int(HIGHLIGHT_SETTING)).unwrap_or(DEFAULT_HIGHLIGHT as u8);
    let color = |e: &Object| {
        let name = e.text(vis::COLOR_KEY);
        colors
            .iter()
            .find(|(n, _)| n == name)
            .map_or(usual, |(_, rgb)| crate::color::nearest_index(*rgb))
    };
    let mut out: BTreeMap<ObjectId, u8> = elements
        .iter()
        .filter(|e| hd::highlighted(e))
        .map(|e| (e.id, color(e)))
        .collect();
    if settings.bool(vis::WHOLE_PATH_SETTING) {
        let paths: BTreeMap<ObjectId, u8> = elements
            .iter()
            .filter(|e| hd::highlighted(e))
            .filter_map(|e| Some((hb::source_of(e)?, color(e))))
            .flat_map(|(s, c)| whole_path(doc, s).into_iter().map(move |o| (o, c)))
            .collect();
        for e in &elements {
            if let Some(c) = hb::source_of(e).and_then(|s| paths.get(&s)) {
                out.entry(e.id).or_insert(*c);
            }
        }
    }
    out
}

/// The elements of `page` that stand for the same as `element`: its source's, and with
/// Show whole path those of everything a wire is routed in (HDOC-037).
pub fn along(doc: &Document, page: ObjectId, element: ObjectId, whole: bool) -> BTreeSet<ObjectId> {
    let Some(source) = doc.get(element).and_then(hb::source_of) else {
        return BTreeSet::from([element]);
    };
    let sources = if whole {
        whole_path(doc, source)
    } else {
        BTreeSet::from([source])
    };
    crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| hb::source_of(e).is_some_and(|s| sources.contains(&s)))
        .map(|e| e.id)
        .collect()
}

/// Highlight permanently (HDOC-037) `elements` in project colour `color`; none is the
/// default colour.
pub fn highlight(doc: &Document, elements: &[ObjectId], color: Option<&str>) -> Vec<Change> {
    elements
        .iter()
        .filter_map(|e| doc.get(*e))
        .flat_map(|e| vis::set_highlight(e, true, color))
        .collect()
}

/// What `e` is named by in a view: Update makes the elements anew, not what they stand for.
pub fn named(e: &Object) -> ObjectId {
    hb::source_of(e).unwrap_or(e.id)
}

/// The views of drawing `board`, by name.
pub fn views(doc: &Document, board: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc
        .children(board)
        .filter(|o| o.class == VIEW_CLASS)
        .collect();
    v.sort_by(|a, b| a.text(hd::NAME_KEY).cmp(b.text(hd::NAME_KEY)));
    v
}

/// Save view (HDOC-037): `area` of `page` and its highlights as view `name` of `board`, in
/// place of the one of that name.
pub fn save_view(
    doc: &Document,
    board: ObjectId,
    page: ObjectId,
    name: &str,
    area: Rect,
) -> Result<Vec<Change>, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name the view".into());
    }
    let highlights: BTreeSet<String> = crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| hd::highlighted(e))
        .map(|e| format!("{} {}", named(e), e.text(vis::COLOR_KEY)))
        .collect();
    let highlights: Vec<String> = highlights.into_iter().collect();
    let (a, b) = (area.min, area.max);
    let values = [
        (
            AREA_KEY,
            Value::Text(format!("{} {} {} {}", a.x, a.y, b.x, b.y)),
        ),
        (HIGHLIGHTS_KEY, Value::Text(highlights.join("\n"))),
    ];
    if let Some(v) = views(doc, board)
        .into_iter()
        .find(|v| v.text(hd::NAME_KEY) == name)
    {
        return Ok(values
            .into_iter()
            .map(|(k, x)| Change::set(v.id, k, x))
            .collect());
    }
    let mut o = Object::new(VIEW_CLASS);
    o.parent = Some(board);
    for (k, x) in values.into_iter().chain([
        (hd::NAME_KEY, Value::Text(name.into())),
        (RESTORE_KEY, Value::Bool(true)),
    ]) {
        o.props.insert_raw(k, 0, x);
    }
    Ok(vec![Change::Insert(o)])
}

/// The part of the sheet view `v` shows.
pub fn area(v: &Object) -> Option<Rect> {
    let n: Vec<f64> = v
        .text(AREA_KEY)
        .split(' ')
        .filter_map(|x| x.parse().ok())
        .collect();
    let [x0, y0, x1, y1] = n[..] else { return None };
    Some(Rect::from_corners(Point::new(x0, y0), Point::new(x1, y1)))
}

pub fn restores(v: &Object) -> bool {
    v.get(RESTORE_KEY).and_then(Value::as_bool) == Some(true)
}

/// The changes giving `page` the highlights of view `v`, when it restores them.
pub fn restore(doc: &Document, page: ObjectId, v: &Object) -> Vec<Change> {
    if !restores(v) {
        return Vec::new();
    }
    let want: BTreeMap<&str, &str> = v
        .text(HIGHLIGHTS_KEY)
        .lines()
        .filter_map(|l| l.split_once(' '))
        .collect();
    let mut out = Vec::new();
    for e in crate::graphics::elements(doc, page) {
        let to = want.get(named(e).to_string().as_str());
        let now = hd::highlighted(e).then(|| e.text(vis::COLOR_KEY));
        if to.copied() != now {
            let color = to.copied().filter(|c| !c.is_empty());
            out.extend(vis::set_highlight(e, to.is_some(), color));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    #[test]
    fn a_view_brings_its_highlights_back_after_an_update() {
        // HDOC-037 AC: save a view with highlights, clear them, restore the view.
        let (mut doc, board, page, ..) = hb::tests::board();
        let settings = Settings::new(crate::settings::SettingsRegistry::standard());
        let source = |doc: &Document| {
            crate::graphics::elements(doc, page)
                .into_iter()
                .find(|e| e.text(crate::harness_display::ROLE_KEY) == "bundle")
                .map(|e| (e.id, hb::source_of(e).unwrap()))
                .unwrap()
        };
        let (line, of) = source(&doc);
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let c = vis::define_color(&doc, "Power", "#ff0000").unwrap();
        assert!(matches!(&c, Change::SetProp { id, .. } if *id == root));
        apply_raw(&mut doc, vec![c]);
        let cs = highlight(&doc, &[line], Some("Power"));
        apply_raw(&mut doc, cs);
        let red = crate::color::nearest_index([255, 0, 0]);
        assert_eq!(highlighted(&doc, page, &settings).get(&line), Some(&red));
        let area = Rect::from_corners(Point::new(0.0, 0.0), Point::new(50.0, 40.0));
        let cs = save_view(&doc, board, page, "Supply", area).unwrap();
        apply_raw(&mut doc, cs);
        let cs = hb::clear_state(&doc, page, hd::HIGHLIGHTED_KEY);
        apply_raw(&mut doc, cs);
        assert!(highlighted(&doc, page, &settings).is_empty());
        // The page is drawn anew in between.
        let cs = crate::harness_nailboard::update(&doc, doc.get(board).unwrap(), &settings, 0);
        apply_raw(&mut doc, cs.unwrap());
        let v = views(&doc, board)[0].clone();
        assert_eq!(super::area(&v), Some(area));
        let cs = restore(&doc, page, &v);
        apply_raw(&mut doc, cs);
        let now = highlighted(&doc, page, &settings);
        assert!(!now.is_empty() && now.values().all(|c| *c == red));
        for e in now.keys() {
            assert_eq!(hb::source_of(doc.get(*e).unwrap()), Some(of));
        }
        // Taking the project colour away falls back to the default one.
        let c = Change::set(root, vis::COLORS_KEY, Value::Text(String::new()));
        apply_raw(&mut doc, vec![c]);
        let now = highlighted(&doc, page, &settings);
        assert!(now.values().all(|c| i64::from(*c) == DEFAULT_HIGHLIGHT));
        // Without the switch the view leaves the highlights alone.
        apply_raw(
            &mut doc,
            vec![Change::set(v.id, RESTORE_KEY, Value::Bool(false))],
        );
        let v = doc.get(v.id).unwrap();
        assert!(restore(&doc, page, v).is_empty());
    }
}
