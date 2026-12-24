//! Saved layout space views (T8.13, ADR-0129; spec P3D-010, NEWS-017): up to ten views per
//! layout space, each a camera and the items' shown/hidden state, applied separately.
//!
//! Harness 3D documents keep their saved views the same way (T10.38; HPRJ-066): their
//! objects' hidden state, and also which objects are highlighted permanently, each restored
//! only when the view's toggle for it is on; the first eight tiles answer F2 to F9.

use seized_geom::view3d::{Camera, View, v3};

use crate::command::Change;
use crate::devices3d::HIDDEN_KEY;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

pub const CLASS: &str = "layout_view3d";
/// The tile, 1…10.
pub const TILE_KEY: &str = "layout_view3d_tile";
pub const NAME_KEY: &str = "layout_view3d_name";
pub const DESCRIPTION_KEY: &str = "layout_view3d_description";
/// Target x, y, z, azimuth, elevation, roll and scale, comma-separated.
pub const CAMERA_KEY: &str = "layout_view3d_camera";
/// The ids of the items hidden when the view was saved, comma-separated.
pub const HIDDEN_ITEMS_KEY: &str = "layout_view3d_hidden";
pub const USE_ANGLE_KEY: &str = "layout_view3d_use_angle";
pub const USE_VISIBILITY_KEY: &str = "layout_view3d_use_visibility";
/// Harness documents (HPRJ-066): the highlighted objects when saved, and whether applying
/// restores them; whether applying sets the cutting planes.
pub const HIGHLIGHTED_ITEMS_KEY: &str = "layout_view3d_highlighted";
pub const USE_HIGHLIGHT_KEY: &str = "layout_view3d_use_highlight";
pub const USE_CUTTING_KEY: &str = "layout_view3d_use_cutting";
/// The tiles F2 to F9 apply (HPRJ-066): a harness document always has them, and as many more
/// as views were added.
pub const KEYED_TILES: i64 = 8;

/// The tiles of a layout space (P3D-010).
pub const TILES: i64 = 10;

/// The saved views of layout space `space`, by tile.
pub fn views(doc: &Document, space: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = doc.children(space).filter(|o| o.class == CLASS).collect();
    v.sort_by_key(|o| tile(o));
    v
}

pub fn tile(o: &Object) -> i64 {
    match o.get(TILE_KEY) {
        Some(Value::Int(n)) => *n,
        _ => 0,
    }
}

/// The view on tile `n` of layout space `space`.
pub fn on_tile(doc: &Document, space: ObjectId, n: i64) -> Option<&Object> {
    views(doc, space).into_iter().find(|o| tile(o) == n)
}

/// The tiles of `space`: ten of a layout space, of a harness document those with a key and
/// each other one that holds a view.
pub fn tiles(doc: &Document, space: ObjectId) -> Vec<i64> {
    if !is_harness(doc, space) {
        return (1..=TILES).collect();
    }
    let more = views(doc, space).into_iter().map(tile);
    (1..=KEYED_TILES)
        .chain(more.filter(|n| *n > KEYED_TILES))
        .collect()
}

/// The tile Add current view takes (HPRJ-066): the first empty one, in a harness document
/// else a new one after the last.
pub fn free_tile(doc: &Document, space: ObjectId) -> Option<i64> {
    let all = tiles(doc, space);
    let empty = all.iter().find(|n| on_tile(doc, space, **n).is_none());
    let next = || Some(all.last()? + 1);
    empty
        .copied()
        .or_else(|| next().filter(|_| is_harness(doc, space)))
}

fn flag(o: &Object, key: &str) -> bool {
    !matches!(o.get(key), Some(Value::Bool(false)))
}

/// Whether applying `o` sets the camera (P3D-010: on unless switched off).
pub fn uses_angle(o: &Object) -> bool {
    flag(o, USE_ANGLE_KEY)
}

/// Whether applying `o` sets the items' shown/hidden state.
pub fn uses_visibility(o: &Object) -> bool {
    flag(o, USE_VISIBILITY_KEY)
}

/// Whether applying `o` restores the permanent highlights (HPRJ-066).
pub fn uses_highlight(o: &Object) -> bool {
    flag(o, USE_HIGHLIGHT_KEY)
}

/// Whether applying `o` sets the cutting planes (HPRJ-066).
pub fn uses_cutting(o: &Object) -> bool {
    flag(o, USE_CUTTING_KEY)
}

fn is_harness(doc: &Document, space: ObjectId) -> bool {
    doc.get(space)
        .is_some_and(|o| o.class == crate::harness_project::DOCUMENT_CLASS)
}

/// The items of `space` whose shown state a view keeps, with the key that hides each: a
/// layout space's items (not through an item they are mounted on), a harness document's
/// shown objects.
fn items(doc: &Document, space: ObjectId) -> Vec<(&Object, &'static str)> {
    if is_harness(doc, space) {
        doc.children(space)
            .filter(|o| crate::harness_visibility::shown_kinds(o))
            .map(|o| (o, crate::harness_doc::HIDDEN_KEY))
            .collect()
    } else {
        p3::items_in(doc, space)
            .into_iter()
            .map(|o| (o, HIDDEN_KEY))
            .collect()
    }
}

/// The items hidden by their own flag in `space`.
pub fn hidden_items(doc: &Document, space: ObjectId) -> Vec<ObjectId> {
    items(doc, space)
        .into_iter()
        .filter(|(o, key)| matches!(o.get(key), Some(Value::Bool(true))))
        .map(|(o, _)| o.id)
        .collect()
}

/// Ids as stored: comma-separated.
pub fn ids_text(ids: &[ObjectId]) -> String {
    ids.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(",")
}

/// Ids stored by [`ids_text`].
pub fn parse_ids(t: &str) -> Vec<ObjectId> {
    t.split(',').filter_map(ObjectId::parse).collect()
}

/// The ids stored in view `o`.
pub fn stored_hidden(o: &Object) -> Vec<ObjectId> {
    parse_ids(o.text(HIDDEN_ITEMS_KEY))
}

/// The items view `o` of a layout space shows: without what it hides and what is mounted on
/// that. A view that leaves the visibility alone shows what is shown now.
pub fn shown_items<'a>(doc: &'a Document, o: &Object) -> Vec<&'a Object> {
    let Some(space) = o.parent else {
        return Vec::new();
    };
    let off = if uses_visibility(o) {
        stored_hidden(o)
    } else {
        hidden_items(doc, space)
    };
    let mut hidden: std::collections::HashSet<ObjectId> = off.into_iter().collect();
    // An item comes after the one it is mounted on.
    let mut out = Vec::new();
    for item in p3::items_in(doc, space) {
        if hidden.contains(&item.id) || item.parent.is_some_and(|p| hidden.contains(&p)) {
            hidden.insert(item.id);
        } else if crate::mechanics3d::visible(item) {
            out.push(item);
        }
    }
    out
}

/// A camera as stored: target x, y, z, azimuth, elevation, roll and scale.
pub fn camera_text(cam: &Camera) -> String {
    let t = cam.target;
    format!(
        "{},{},{},{},{},{},{}",
        t.x, t.y, t.z, cam.view.azimuth, cam.view.elevation, cam.view.roll, cam.scale
    )
}

/// The camera stored in view `o`.
pub fn camera(o: &Object) -> Option<Camera> {
    parse_camera(o.text(CAMERA_KEY))
}

/// A camera stored by [`camera_text`].
pub fn parse_camera(text: &str) -> Option<Camera> {
    let v: Vec<f64> = text
        .split(',')
        .filter_map(|t| t.trim().parse().ok())
        .collect();
    let [x, y, z, azimuth, elevation, roll, scale] = <[f64; 7]>::try_from(v).ok()?;
    Some(Camera {
        target: v3(x, y, z),
        view: View {
            azimuth,
            elevation,
            roll,
        },
        scale,
        ..Camera::default()
    })
}

/// Add current view (P3D-010): `camera` and the hidden items of `space` saved onto tile `n`,
/// replacing the view there (its name and flags kept).
pub fn save(
    doc: &Document,
    space: ObjectId,
    n: i64,
    cam: &Camera,
) -> Result<(ObjectId, Vec<Change>), String> {
    if n < 1 || (n > TILES && !is_harness(doc, space)) {
        return Err(format!("Choose a tile from 1 to {TILES}"));
    }
    let camera = camera_text(cam);
    let hidden = Value::Text(ids_text(&hidden_items(doc, space)));
    let highlighted: Vec<ObjectId> = if is_harness(doc, space) {
        highlighted_items(doc, space)
    } else {
        Vec::new()
    };
    let highlighted = Value::Text(ids_text(&highlighted));
    // HPRJ-069: a harness document's view keeps its cutting planes too.
    let cutting = doc
        .get(space)
        .filter(|_| is_harness(doc, space))
        .map(crate::harness_cutting::view_copy);
    if let Some(old) = on_tile(doc, space, n) {
        let mut out = vec![
            Change::set(old.id, CAMERA_KEY, Value::Text(camera)),
            Change::set(old.id, HIDDEN_ITEMS_KEY, hidden),
            Change::set(old.id, HIGHLIGHTED_ITEMS_KEY, highlighted),
        ];
        if let Some(c) = cutting {
            out.push(Change::set(
                old.id,
                crate::harness_cutting::VIEW_PLANES_KEY,
                c,
            ));
        }
        return Ok((old.id, out));
    }
    let mut o = Object::new(CLASS);
    o.parent = Some(space);
    o.props.insert_raw(TILE_KEY, 0, Value::Int(n));
    o.props
        .insert_raw(NAME_KEY, 0, Value::Text(format!("View {n}")));
    o.props.insert_raw(CAMERA_KEY, 0, Value::Text(camera));
    o.props.insert_raw(HIDDEN_ITEMS_KEY, 0, hidden);
    o.props.insert_raw(HIGHLIGHTED_ITEMS_KEY, 0, highlighted);
    if let Some(c) = cutting {
        o.props
            .insert_raw(crate::harness_cutting::VIEW_PLANES_KEY, 0, c);
    }
    Ok((o.id, vec![Change::Insert(o)]))
}

/// The changes applying view `o`'s visibility to its layout space (P3D-010): stored items
/// hidden, all others shown. None when the view does not apply visibility.
pub fn visibility_changes(doc: &Document, o: &Object) -> Vec<Change> {
    let Some(space) = o.parent.filter(|_| uses_visibility(o)) else {
        return Vec::new();
    };
    visibility_to(doc, space, &stored_hidden(o))
}

/// The changes hiding exactly `hidden` among `space`'s items, showing the others.
pub fn visibility_to(doc: &Document, space: ObjectId, hidden: &[ObjectId]) -> Vec<Change> {
    let mut out = Vec::new();
    for (item, key) in items(doc, space) {
        let is = matches!(item.get(key), Some(Value::Bool(true)));
        let want = hidden.contains(&item.id);
        if want && !is {
            out.push(Change::set(item.id, key, Value::Bool(true)));
        } else if !want && item.get(key).is_some() {
            out.push(Change::SetProp {
                id: item.id,
                key: key.into(),
                slot: 0,
                value: None,
            });
        }
    }
    out
}

/// The changes restoring view `o`'s permanent highlights in its harness document (HPRJ-066):
/// the stored objects highlighted, the others not. None when the view does not restore
/// highlights.
pub fn highlight_changes(doc: &Document, o: &Object) -> Vec<Change> {
    let Some(space) = o
        .parent
        .filter(|s| uses_highlight(o) && is_harness(doc, *s))
    else {
        return Vec::new();
    };
    highlights_to(doc, space, &parse_ids(o.text(HIGHLIGHTED_ITEMS_KEY)))
}

/// Harness document `space`'s objects highlighted permanently.
pub fn highlighted_items(doc: &Document, space: ObjectId) -> Vec<ObjectId> {
    doc.children(space)
        .filter(|o| crate::harness_doc::highlighted(o))
        .map(|o| o.id)
        .collect()
}

/// The changes highlighting exactly `want` among harness document `space`'s objects.
pub fn highlights_to(doc: &Document, space: ObjectId, want: &[ObjectId]) -> Vec<Change> {
    doc.children(space)
        .filter(|x| crate::harness_doc::highlighted(x) != want.contains(&x.id))
        .map(|x| {
            Change::set(
                x.id,
                crate::harness_doc::HIGHLIGHTED_KEY,
                Value::Bool(want.contains(&x.id)),
            )
        })
        .collect()
}

/// NEWS-017 compression: stored ids that are no longer items of the view's layout space
/// dropped. Returns the changes and how many views changed.
pub fn compress(doc: &Document) -> (Vec<Change>, usize) {
    let mut out = Vec::new();
    for v in doc.of_class(CLASS) {
        let Some(space) = v.parent else { continue };
        let stored = stored_hidden(v);
        let kept: Vec<ObjectId> = stored
            .iter()
            .copied()
            .filter(|id| {
                doc.get(*id).is_some_and(|o| {
                    if is_harness(doc, space) {
                        o.parent == Some(space)
                    } else {
                        p3::is_item(o) && p3::layout_space_of(doc, o) == Some(space)
                    }
                })
            })
            .collect();
        if kept.len() != stored.len() {
            out.push(Change::set(
                v.id,
                HIDDEN_ITEMS_KEY,
                Value::Text(ids_text(&kept)),
            ));
        }
    }
    let n = out.len();
    (out, n)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::Rigid;

    #[test]
    fn a_view_restores_hidden_items_and_compress_drops_deleted_ones() {
        // P3D-010 and NEWS-017 ACs.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let items: Vec<ObjectId> = (0..3)
            .map(|k| {
                let o = p3::new_item(space, &format!("I{k}"), "h", &Rigid::IDENTITY, "d");
                let id = o.id;
                s.commit_system("i", vec![Change::Insert(o)]).unwrap();
                id
            })
            .collect();
        s.commit("hide", crate::devices3d::hide(&s.doc, &items[..1]))
            .unwrap();
        let mut cam = Camera {
            scale: 2.5,
            ..Default::default()
        };
        cam.view.azimuth = 30.0;
        let (v, c) = save(&s.doc, space, 3, &cam).unwrap();
        s.commit("save", c).unwrap();
        assert!(save(&s.doc, space, 11, &cam).is_err());
        let view = s.doc.get(v).unwrap();
        assert_eq!(view.text(NAME_KEY), "View 3");
        assert_eq!(camera(view), Some(cam));
        // Hide the others, show the first: applying tile 3 restores the saved state.
        s.commit("hide", crate::devices3d::hide(&s.doc, &items[1..]))
            .unwrap();
        s.commit("show", crate::devices3d::show_selection(&s.doc, items[0]))
            .unwrap();
        let shown = |s: &Session| -> Vec<ObjectId> {
            let v = s.doc.get(v).unwrap();
            shown_items(&s.doc, v).iter().map(|o| o.id).collect()
        };
        assert_eq!(shown(&s), items[1..], "its picture, before it is applied");
        let c = visibility_changes(&s.doc, s.doc.get(v).unwrap());
        s.commit("apply", c).unwrap();
        let hidden: Vec<bool> = items
            .iter()
            .map(|i| crate::devices3d::hidden(&s.doc, s.doc.get(*i).unwrap()))
            .collect();
        assert_eq!(hidden, [true, false, false]);
        // Without visibility only the camera would be applied.
        s.commit(
            "flag",
            vec![Change::set(v, USE_VISIBILITY_KEY, Value::Bool(false))],
        )
        .unwrap();
        assert!(visibility_changes(&s.doc, s.doc.get(v).unwrap()).is_empty());
        // NEWS-017: the deleted item's reference goes.
        s.commit(
            "del",
            crate::devices3d::delete_with_subordinates(&s.doc, items[0]),
        )
        .unwrap();
        let (c, n) = compress(&s.doc);
        assert_eq!(n, 1);
        s.commit("compress", c).unwrap();
        assert!(stored_hidden(s.doc.get(v).unwrap()).is_empty());
        assert_eq!(compress(&s.doc).1, 0);
    }
}
