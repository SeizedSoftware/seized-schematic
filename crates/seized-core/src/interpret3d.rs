//! Automatic interpretation of enclosure logic (T8.14, ADR-0132; spec P3D-034): imported
//! items compared with template enclosures by count, size, position and name, ranked by a
//! quota, and the chosen template's definitions and logic transferred to the matching items.

use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::mechanics3d as m3;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use crate::value::Value;

/// The local bounds of an item, as collision checking takes them (ADR-0123).
pub type Bounds<'a> = dyn Fn(&Object) -> Option<(Vec3, Vec3)> + 'a;

/// The most results the matching dialog lists (P3D-034).
pub const MAX_RESULTS: usize = 10;

/// What an item is compared by.
#[derive(Debug, Clone, PartialEq)]
struct Feature {
    id: ObjectId,
    size: Vec3,
    centre: Vec3,
    name: String,
}

/// The features of items `ids`, centres relative to the minimum corner of all centres.
fn features(doc: &Document, ids: &[ObjectId], bounds: &Bounds<'_>) -> Vec<Feature> {
    let mut out: Vec<Feature> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(|o| {
            let (lo, hi) = bounds(o).unwrap_or_default();
            let centre = p3::world(doc, o).apply((lo + hi) * 0.5);
            Feature {
                id: o.id,
                size: hi - lo,
                centre,
                name: o
                    .text(p3::NAME_KEY)
                    .split_whitespace()
                    .collect::<String>()
                    .to_lowercase(),
            }
        })
        .collect();
    let min = out.iter().fold(v3(f64::MAX, f64::MAX, f64::MAX), |m, f| {
        v3(
            m.x.min(f.centre.x),
            m.y.min(f.centre.y),
            m.z.min(f.centre.z),
        )
    });
    for f in &mut out {
        f.centre = f.centre - min;
    }
    out
}

fn extent(fs: &[Feature]) -> f64 {
    fs.iter()
        .map(|f| f.centre.length())
        .fold(0.0, f64::max)
        .max(1e-9)
}

/// The similarity of two items, 0…1 (ADR-0132): size and position 0.45 each, name 0.10.
fn similarity(a: &Feature, b: &Feature, scale: f64) -> f64 {
    let biggest = a.size.length().max(b.size.length()).max(1e-9);
    let size = 1.0 - ((a.size - b.size).length() / biggest).min(1.0);
    if size < LEAST_SIZE {
        return 0.0;
    }
    let position = 1.0 - ((a.centre - b.centre).length() / scale).min(1.0);
    let name = if !a.name.is_empty() && a.name == b.name {
        1.0
    } else {
        0.0
    };
    0.45 * size + 0.45 * position + 0.10 * name
}

/// Items of sizes less similar than this are never the same item (P3D-034: large differences
/// leave items unassigned).
const LEAST_SIZE: f64 = 0.4;

/// The pairs (template item, new item) of a greedy matching, most similar first, and the
/// quota in percent.
fn matching(template: &[Feature], new: &[Feature]) -> (Vec<(ObjectId, ObjectId)>, f64) {
    let scale = extent(template).max(extent(new));
    let mut pairs: Vec<(f64, usize, usize)> = Vec::new();
    for (i, t) in template.iter().enumerate() {
        for (j, n) in new.iter().enumerate() {
            pairs.push((similarity(t, n, scale), i, j));
        }
    }
    pairs.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)).then(a.2.cmp(&b.2)));
    let (mut used_t, mut used_n) = (vec![false; template.len()], vec![false; new.len()]);
    let mut out = Vec::new();
    let mut total = 0.0;
    for (s, i, j) in pairs {
        if s <= 0.0 || used_t[i] || used_n[j] {
            continue;
        }
        used_t[i] = true;
        used_n[j] = true;
        total += s;
        out.push((template[i].id, new[j].id));
    }
    let count = template.len().max(new.len()).max(1) as f64;
    (out, 100.0 * total / count)
}

/// What new items can be interpreted from (P3D-034): an enclosure, a panel or a layout space
/// of an open project, or what a 3D macro holds.
pub struct Template<'a> {
    pub doc: &'a Document,
    /// None: everything in `doc`.
    pub root: Option<ObjectId>,
    pub bounds: &'a Bounds<'a>,
}

fn is_enclosure(o: &Object) -> bool {
    p3::is_item(o) && o.text(crate::function::DEFINITION_KEY) == m3::ENCLOSURE_DEFINITION
}

impl Template<'_> {
    /// Its items, and whether they are those of an enclosure.
    fn items(&self) -> (Vec<ObjectId>, bool) {
        let doc = self.doc;
        let root = self.root.and_then(|id| doc.get(id));
        let top: Vec<&Object> = match root {
            Some(o) if p3::is_item(o) => vec![o],
            Some(o) => doc.children(o.id).filter(|c| p3::is_item(c)).collect(),
            None => doc
                .of_class(crate::function::CLASS)
                .filter(|o| p3::is_item(o))
                .filter(|o| o.parent.is_none_or(|p| doc.get(p).is_none()))
                .collect(),
        };
        match top[..] {
            [o] if is_enclosure(o) => (items_below(doc, o.id), true),
            _ => (top.iter().map(|o| o.id).collect(), false),
        }
    }
}

/// The layout spaces of `doc` with the enclosures and panels in them, the templates offered
/// (P3D-034); without items `except`, and without layout spaces that hold nothing else.
pub fn templates<'a>(doc: &'a Document, except: &[ObjectId]) -> Vec<(&'a Object, Vec<&'a Object>)> {
    crate::layout_space::layout_spaces(doc)
        .into_iter()
        .filter_map(|space| {
            let inside = p3::items_in(doc, space.id);
            let other = inside.iter().any(|o| !except.contains(&o.id));
            let of = |o: &&Object| {
                !except.contains(&o.id)
                    && (is_enclosure(o)
                        || o.text(crate::function::DEFINITION_KEY) == m3::MOUNTING_PANEL_DEFINITION)
            };
            other.then(|| (space, inside.iter().copied().filter(of).collect()))
        })
        .collect()
}

fn items_below(doc: &Document, o: ObjectId) -> Vec<ObjectId> {
    doc.children(o)
        .filter(|c| p3::is_item(c))
        .map(|c| c.id)
        .collect()
}

/// The similarity of new items `new` to `templates` in percent (P3D-034): the index of each
/// and its quota, the most similar first, at most [`MAX_RESULTS`].
pub fn rank(
    doc: &Document,
    new: &[ObjectId],
    templates: &[Template<'_>],
    bounds: &Bounds<'_>,
) -> Vec<(usize, f64)> {
    let n = features(doc, new, bounds);
    let mut out: Vec<(usize, f64)> = templates
        .iter()
        .map(|t| matching(&features(t.doc, &t.items().0, t.bounds), &n).1)
        .enumerate()
        .collect();
    out.sort_by(|a, b| b.1.total_cmp(&a.1));
    out.truncate(MAX_RESULTS);
    out
}

/// The properties a new item takes over from the item it matches (P3D-034). What says where
/// it stands, how it is drawn or which device it is stays its own.
pub const TRANSFERRED: [&str; 12] = [
    crate::function::DEFINITION_KEY,
    p3::NAME_KEY,
    "item_description",
    "dt_id",
    m3::TRANSPARENCY_KEY,
    crate::format::COLOR_KEY,
    crate::layers::LAYER_KEY,
    crate::arrangement::KEY,
    crate::project_arrangements::REF_KEY,
    p3::ATTACHED_KEY,
    crate::machining::REQUIRES_HOLES_KEY,
    crate::mounting_list::OUTPUT_KEY,
];

/// What applying a template did.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// The new "Enclosure" node, when the template is an enclosure.
    pub enclosure: Option<ObjectId>,
    /// The new items left unassigned, to be defined by hand.
    pub unassigned: Vec<ObjectId>,
}

/// How a template item's box becomes that of the new item: for each axis, `from` goes to `to`
/// and lengths are multiplied by `by`.
#[derive(Clone, Copy)]
struct Fit {
    from: Vec3,
    to: Vec3,
    by: Vec3,
}

impl Fit {
    fn new(from: (Vec3, Vec3), to: (Vec3, Vec3)) -> Fit {
        let ratio = |a: f64, b: f64| if a > 1e-6 && b > 1e-6 { b / a } else { 1.0 };
        let (a, b) = (from.1 - from.0, to.1 - to.0);
        Fit {
            from: from.0,
            to: to.0,
            by: v3(ratio(a.x, b.x), ratio(a.y, b.y), ratio(a.z, b.z)),
        }
    }

    /// The factor of lengths along `axis`.
    fn along(&self, axis: Vec3) -> f64 {
        v3(axis.x * self.by.x, axis.y * self.by.y, axis.z * self.by.z).length()
    }
}

/// Logic element `o` of a template item as it lies on the new item: its place and its size
/// follow the item's; the pitch of a grid stays, with as many lines as there is room for.
/// `above` is its frame's parent in item coordinates, `own` the factors of that parent's
/// directions for elements on a surface.
fn fitted(o: &mut Object, fit: &Fit, above: Option<(f64, f64)>) -> (f64, f64) {
    use crate::logic3d as lg;
    let mut t = p3::placement(o);
    let (sx, sy) = match above {
        // On a surface that was fitted already: in its plane, by its own factors.
        Some((sx, sy)) => {
            t.translation = v3(t.translation.x * sx, t.translation.y * sy, t.translation.z);
            (sx, sy)
        }
        None => {
            let p = t.translation - fit.from;
            t.translation = fit.to + v3(p.x * fit.by.x, p.y * fit.by.y, p.z * fit.by.z);
            let axis = |v: Vec3| t.rotation.rotate(v);
            (
                fit.along(axis(v3(1.0, 0.0, 0.0))),
                fit.along(axis(v3(0.0, 1.0, 0.0))),
            )
        }
    };
    p3::put(o, &t);
    let scale = |o: &mut Object, key: &str, by: f64| {
        if let Some(Value::Dec(v)) = o.get(key) {
            let v = Value::Dec(v * by);
            o.props.insert_raw(key, 0, v);
        }
    };
    scale(o, lg::WIDTH_KEY, sx);
    scale(o, lg::HEIGHT_KEY, sy);
    let outline: Vec<String> = lg::outline(o)
        .into_iter()
        .map(|(x, y)| format!("{},{}", x * sx, y * sy))
        .collect();
    if !outline.is_empty() {
        let v = Value::Text(outline.join(";"));
        o.props.insert_raw(lg::OUTLINE_KEY, 0, v);
    }
    let field: Vec<f64> = o
        .text(lg::FIELD_KEY)
        .split(',')
        .filter_map(|v| v.trim().parse().ok())
        .collect();
    if let [x, y, w, h] = field[..] {
        let v = format!("{},{},{},{}", x * sx, y * sy, w * sx, h * sy);
        o.props.insert_raw(lg::FIELD_KEY, 0, Value::Text(v));
    }
    for (key, by) in [(lg::GRID_NX_KEY, sx), (lg::GRID_NY_KEY, sy)] {
        // 0: to the surface's end; one line stays one.
        if let Some(Value::Int(n)) = o.get(key).filter(|v| matches!(v, Value::Int(2..))) {
            let n = ((*n - 1) as f64 * by + 1e-6).floor() as i64 + 1;
            o.props.insert_raw(key, 0, Value::Int(n.max(2)));
        }
    }
    (sx, sy)
}

/// Applies `template` to new items `new` (P3D-034, ADR-0132): matched items get the template
/// item's properties ([`TRANSFERRED`]) and its logic, fitted to their size. When the template
/// is an enclosure, an "Enclosure" node at the minimum corner of the new items takes them.
pub fn apply(
    doc: &Document,
    new: &[ObjectId],
    template: &Template<'_>,
    bounds: &Bounds<'_>,
) -> Result<(Applied, Vec<Change>), String> {
    let items: Vec<&Object> = new
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| p3::is_item(o))
        .collect();
    let first = items.first().ok_or("Select the imported items")?;
    let space = p3::layout_space_of(doc, first).ok_or("the items lie in no layout space")?;
    if items
        .iter()
        .any(|o| p3::layout_space_of(doc, o) != Some(space))
    {
        return Err("The items lie in different layout spaces".into());
    }
    let (from, enclosure) = template.items();
    if from.is_empty() {
        return Err("The template holds no items".into());
    }
    let mut changes = Vec::new();
    let node = enclosure.then(|| {
        let corner = items.iter().fold(v3(f64::MAX, f64::MAX, f64::MAX), |m, o| {
            let t = p3::world(doc, o).translation;
            v3(m.x.min(t.x), m.y.min(t.y), m.z.min(t.z))
        });
        let frame = Rigid {
            translation: corner,
            rotation: Quat::IDENTITY,
        };
        let node = p3::new_item(space, "Enclosure", "", &frame, m3::ENCLOSURE_DEFINITION);
        let id = node.id;
        changes.push(Change::Insert(node));
        for o in &items {
            changes.push(Change::SetParent {
                id: o.id,
                parent: Some(id),
            });
            let at = frame.inverse().then_inner(&p3::world(doc, o));
            changes.extend(p3::set_placement(o.id, &at));
        }
        id
    });
    let tf = features(template.doc, &from, template.bounds);
    let nf = features(doc, new, bounds);
    let (pairs, _) = matching(&tf, &nf);
    for (t, n) in &pairs {
        let src = template.doc.get(*t).ok_or("the template changed")?;
        let to = doc.get(*n).ok_or("the items changed")?;
        for key in TRANSFERRED {
            if let Some(v) = src.get(key) {
                changes.push(Change::set(*n, key, v.clone()));
            }
        }
        let fit = Fit::new(
            (template.bounds)(src).unwrap_or_default(),
            bounds(to).unwrap_or_default(),
        );
        let own = crate::logic3d::of_item(doc, *n).into_iter();
        let defined: Vec<_> = own.map(crate::logic3d::kind).collect();
        // Parents before children: a grid follows its surface.
        let mut ordered: Vec<Object> = Vec::new();
        let mut rest: Vec<(Object, Option<(f64, f64)>)> = template
            .doc
            .children(*t)
            .filter(|o| o.class == crate::logic3d::CLASS)
            // What the item has already stays, also when it is interpreted a second time.
            .filter(|o| !defined.contains(&crate::logic3d::kind(o)))
            .map(|o| (o.clone(), None))
            .collect();
        while let Some((mut o, above)) = rest.pop() {
            let factors = fitted(&mut o, &fit, above);
            let below = template.doc.children(o.id);
            let below = below.filter(|c| c.class == crate::logic3d::CLASS);
            rest.extend(below.map(|c| (c.clone(), Some(factors))));
            ordered.push(o);
        }
        changes.extend(
            crate::layout_space::clone_objects(doc, &ordered, *n)
                .into_iter()
                .map(Change::Insert),
        );
    }
    let unassigned = new
        .iter()
        .copied()
        .filter(|id| !pairs.iter().any(|(_, n)| n == id))
        .collect();
    Ok((
        Applied {
            enclosure: node,
            unassigned,
        },
        changes,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::logic3d::{self as lg, Kind};
    use crate::props::{PropertyRegistry, class};

    fn store() -> impl FnMut(&seized_geom::model3d::Model) -> Result<String, String> {
        |_m| Ok("0".repeat(64))
    }

    /// Imported boxes (name, size, position) in a layout space of their own.
    fn imported(
        s: &mut Session,
        root: ObjectId,
        name: &str,
        boxes: &[(&str, Vec3, Vec3)],
    ) -> Vec<ObjectId> {
        let (space, c) = crate::layout_space::create(&s.doc, root, name, "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut ids = Vec::new();
        for (n, size, at) in boxes {
            let mut o = p3::new_item(
                space,
                n,
                &"0".repeat(64),
                &Rigid {
                    translation: *at,
                    rotation: Quat::IDENTITY,
                },
                crate::mechanics3d::WALL_PANEL_DEFINITION,
            );
            for (k, v) in m3::PANEL_SIZE_KEYS.iter().zip([size.x, size.y, size.z]) {
                o.props.insert_raw(k, 0, crate::value::Value::Dec(v));
            }
            ids.push(o.id);
            s.commit_system("i", vec![Change::Insert(o)]).unwrap();
        }
        ids
    }

    #[test]
    fn a_new_enclosure_interpreted_from_two_templates_gets_ranked_results_and_surfaces() {
        // P3D-034 AC.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        // Template 1: an 800 × 1000 enclosure (body, door, panel); template 2: a narrow one.
        let mut tpl = Vec::new();
        for (name, w) in [("A", 800.0), ("B", 300.0)] {
            let (space, c) = crate::layout_space::create(&s.doc, root_id, name, "").unwrap();
            s.commit("ls", vec![c]).unwrap();
            let (enc, _, c) = m3::enclosure(
                &s.doc,
                space,
                &Rigid::IDENTITY,
                (w, 300.0, 1000.0),
                m3::EnclosureType::Component,
                &mut store(),
            )
            .unwrap();
            s.commit("enc", c).unwrap();
            tpl.push(enc);
        }
        let panel_of = |s: &Session, enc: ObjectId| {
            items_below(&s.doc, enc)
                .into_iter()
                .find(|id| s.doc.get(*id).unwrap().text(p3::NAME_KEY) == "Mounting panel")
                .unwrap()
        };
        let tpl_panel = s.doc.get(panel_of(&s, tpl[0])).unwrap();
        let tpl_size = crate::collision3d::stored_bounds(&s.doc, tpl_panel)
            .unwrap()
            .1;
        let tpl_at = p3::world(&s.doc, tpl_panel).translation;
        // The import: one box like template A's panel, a tenth wider, and a bolt.
        let wide = v3(tpl_size.x * 1.1, tpl_size.y, tpl_size.z);
        let new = imported(
            &mut s,
            root_id,
            "Import",
            &[
                ("Mounting panel", wide, tpl_at + v3(5000.0, 0.0, 0.0)),
                ("Bolt", v3(10.0, 10.0, 10.0), v3(5400.0, 900.0, 0.0)),
            ],
        );
        // What the template panel has, the new one takes over.
        let tpl_panel = panel_of(&s, tpl[0]);
        let surface = |s: &Session, item: ObjectId| {
            let all = lg::of_item(&s.doc, item).into_iter();
            let mut surfaces = all.filter(|o| lg::kind(o) == Some(Kind::MountingSurface));
            surfaces.next().cloned().unwrap()
        };
        let from = surface(&s, tpl_panel);
        let grid = lg::mounting_grid(&from, "G", (0.0, 0.0), (25.0, 25.0), (11, 0)).unwrap();
        s.commit(
            "grid",
            vec![
                Change::Insert(grid),
                Change::set(tpl_panel, p3::ATTACHED_KEY, Value::Bool(true)),
            ],
        )
        .unwrap();
        // The layout spaces with something else than the import, their enclosures and panels.
        let offered = templates(&s.doc, &new);
        let names: Vec<usize> = offered.iter().map(|(_, below)| below.len()).collect();
        assert_eq!(names, [2, 2]);
        let bounds = |o: &Object| crate::collision3d::stored_bounds(&s.doc, o);
        let of = |root: ObjectId| Template {
            doc: &s.doc,
            root: Some(root),
            bounds: &bounds,
        };
        // A layout space stands for the one enclosure in it.
        let candidates = [of(tpl[1]), of(offered[0].0.id)];
        let ranked = rank(&s.doc, &new, &candidates, &bounds);
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].0, 1, "the wide one is more similar");
        assert!(
            ranked[0].1 > ranked[1].1 && ranked[0].1 <= 100.0,
            "{ranked:?}"
        );
        let (applied, c) = apply(&s.doc, &new, &candidates[1], &bounds).unwrap();
        let nothing = Template {
            doc: &Document::new(),
            root: None,
            bounds: &bounds,
        };
        assert!(apply(&s.doc, &new, &nothing, &bounds).is_err());
        s.commit("apply", c).unwrap();
        // The panel took the template panel's properties and its mounting surface, as much
        // wider as it is itself; the grid on it keeps its pitch.
        let p = s.doc.get(new[0]).unwrap();
        assert_eq!(p.parent, applied.enclosure);
        assert_eq!(
            p.text(crate::function::DEFINITION_KEY),
            m3::MOUNTING_PANEL_DEFINITION
        );
        assert_eq!(p.get(p3::ATTACHED_KEY), Some(&Value::Bool(true)));
        let to = surface(&s, new[0]);
        let dec = |o: &Object, key: &str| match o.get(key) {
            Some(Value::Dec(v)) => *v,
            _ => panic!("{key}"),
        };
        for (key, by) in [(lg::WIDTH_KEY, 1.1), (lg::HEIGHT_KEY, 1.0)] {
            assert!((dec(&to, key) - dec(&from, key) * by).abs() < 1e-6, "{key}");
        }
        let grids = lg::grids_on(&s.doc, to.id);
        let grid = s.doc.get(grids[0]).unwrap();
        assert_eq!(lg::grid_step(grid), (25.0, 25.0));
        assert_eq!(grid.get(lg::GRID_NX_KEY), Some(&Value::Int(12)));
        assert_eq!(grid.get(lg::GRID_NY_KEY), Some(&Value::Int(0)));
        // It stayed where it was.
        assert!(
            (p3::world(&s.doc, p).translation - (tpl_at + v3(5000.0, 0.0, 0.0))).length() < 1e-6
        );
        // Again: the surface is there already.
        let bounds = |o: &Object| crate::collision3d::stored_bounds(&s.doc, o);
        let template = Template {
            doc: &s.doc,
            root: Some(tpl[1]),
            bounds: &bounds,
        };
        let (_, c) = apply(&s.doc, &new, &template, &bounds).unwrap();
        let logic = |c: &&Change| matches!(c, Change::Insert(o) if o.class == lg::CLASS);
        assert_eq!(c.iter().filter(logic).count(), 0);
        // The bolt is like nothing of the enclosure.
        assert_eq!(applied.unassigned, [new[1]]);
        let node = s.doc.get(applied.enclosure.unwrap()).unwrap();
        assert_eq!(node.text(p3::NAME_KEY), "Enclosure");
    }
}
