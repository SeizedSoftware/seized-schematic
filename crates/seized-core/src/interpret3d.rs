//! Automatic interpretation of enclosure logic (T8.14, ADR-0132; spec P3D-034): imported
//! items compared with template enclosures by count, size, position and name, ranked by a
//! quota, and the chosen template's definitions and logic transferred to the matching items.

use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::mechanics3d as m3;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;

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
    let position = 1.0 - ((a.centre - b.centre).length() / scale).min(1.0);
    let name = if !a.name.is_empty() && a.name == b.name {
        1.0
    } else {
        0.0
    };
    0.45 * size + 0.45 * position + 0.10 * name
}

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
        if used_t[i] || used_n[j] {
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

/// The template enclosures of the project (P3D-034): enclosure nodes with items below.
pub fn templates<'a>(doc: &'a Document, except: &[ObjectId]) -> Vec<&'a Object> {
    doc.of_class(crate::function::CLASS)
        .filter(|o| {
            p3::is_item(o) && o.text(crate::function::DEFINITION_KEY) == m3::ENCLOSURE_DEFINITION
        })
        .filter(|o| !except.contains(&o.id))
        .filter(|o| doc.children(o.id).any(p3::is_item))
        .collect()
}

fn items_below(doc: &Document, o: ObjectId) -> Vec<ObjectId> {
    doc.children(o)
        .filter(|c| p3::is_item(c))
        .map(|c| c.id)
        .collect()
}

/// A row of the matching results (P3D-034).
#[derive(Debug, Clone, PartialEq)]
pub struct Ranked {
    pub template: ObjectId,
    /// Similarity in percent.
    pub quota: f64,
}

/// The templates `candidates` ranked for new items `new` (P3D-034): by quota, at most
/// [`MAX_RESULTS`].
pub fn rank(
    doc: &Document,
    new: &[ObjectId],
    candidates: &[ObjectId],
    bounds: &Bounds<'_>,
) -> Vec<Ranked> {
    let n = features(doc, new, bounds);
    let mut out: Vec<Ranked> = candidates
        .iter()
        .map(|t| {
            let tf = features(doc, &items_below(doc, *t), bounds);
            Ranked {
                template: *t,
                quota: matching(&tf, &n).1,
            }
        })
        .collect();
    out.sort_by(|a, b| b.quota.total_cmp(&a.quota));
    out.truncate(MAX_RESULTS);
    out
}

/// What applying a template did.
#[derive(Debug, Clone, PartialEq)]
pub struct Applied {
    /// The new "Enclosure" node.
    pub enclosure: ObjectId,
    /// The new items left unassigned, to be defined by hand.
    pub unassigned: Vec<ObjectId>,
}

/// Applies template `template` to new items `new` (P3D-034, ADR-0132): an "Enclosure" node
/// at their minimum corner takes them, matched items get the template item's definition,
/// name, transparency and logic.
pub fn apply(
    doc: &Document,
    new: &[ObjectId],
    template: ObjectId,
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
    if doc
        .get(template)
        .is_none_or(|t| t.text(crate::function::DEFINITION_KEY) != m3::ENCLOSURE_DEFINITION)
    {
        return Err("Choose an enclosure as the template".into());
    }
    let corner = items.iter().fold(v3(f64::MAX, f64::MAX, f64::MAX), |m, o| {
        let t = p3::world(doc, o).translation;
        v3(m.x.min(t.x), m.y.min(t.y), m.z.min(t.z))
    });
    let frame = Rigid {
        translation: corner,
        rotation: Quat::IDENTITY,
    };
    let node = p3::new_item(space, "Enclosure", "", &frame, m3::ENCLOSURE_DEFINITION);
    let node_id = node.id;
    let mut changes = vec![Change::Insert(node)];
    for o in &items {
        changes.push(Change::SetParent {
            id: o.id,
            parent: Some(node_id),
        });
        changes.extend(p3::set_placement(
            o.id,
            &frame.inverse().then_inner(&p3::world(doc, o)),
        ));
    }
    let tf = features(doc, &items_below(doc, template), bounds);
    let nf = features(doc, new, bounds);
    let (pairs, _) = matching(&tf, &nf);
    for (t, n) in &pairs {
        let src = doc.get(*t).ok_or("the template changed")?;
        for key in [
            crate::function::DEFINITION_KEY,
            p3::NAME_KEY,
            m3::TRANSPARENCY_KEY,
        ] {
            if let Some(v) = src.get(key) {
                changes.push(Change::set(*n, key, v.clone()));
            }
        }
        let logic: Vec<Object> = crate::logic3d::of_item(doc, *t)
            .into_iter()
            .cloned()
            .collect();
        // Parents before children: a grid follows its surface.
        let mut ordered: Vec<Object> = Vec::new();
        let mut rest = logic;
        while !rest.is_empty() {
            let before = rest.len();
            let (ready, wait): (Vec<Object>, Vec<Object>) = rest.into_iter().partition(|o| {
                o.parent == Some(*t) || ordered.iter().any(|x| Some(x.id) == o.parent)
            });
            ordered.extend(ready);
            rest = wait;
            if rest.len() == before {
                break;
            }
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
            enclosure: node_id,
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
                "mechanics/system_accessories/housings/panel/panel",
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
        // The import: one box like template A's panel, one unrelated box.
        let new = imported(
            &mut s,
            root_id,
            "Import",
            &[
                ("Mounting panel", tpl_size, tpl_at + v3(5000.0, 0.0, 0.0)),
                ("Bolt", v3(10.0, 10.0, 10.0), v3(5400.0, 900.0, 0.0)),
            ],
        );
        let candidates: Vec<ObjectId> = templates(&s.doc, &[]).iter().map(|o| o.id).collect();
        let ranked = rank(&s.doc, &new, &candidates, &|o: &Object| {
            crate::collision3d::stored_bounds(&s.doc, o)
        });
        assert_eq!(ranked.len(), 2);
        assert_eq!(ranked[0].template, tpl[0], "the wide one is more similar");
        assert!(ranked[0].quota > ranked[1].quota, "{ranked:?}");
        assert!(ranked[0].quota <= 100.0);
        let (applied, c) = apply(&s.doc, &new, tpl[0], &|o: &Object| {
            crate::collision3d::stored_bounds(&s.doc, o)
        })
        .unwrap();
        s.commit("apply", c).unwrap();
        // The panel took the template panel's definition and its mounting surface.
        let p = s.doc.get(new[0]).unwrap();
        assert_eq!(p.parent, Some(applied.enclosure));
        assert_eq!(
            p.text(crate::function::DEFINITION_KEY),
            m3::MOUNTING_PANEL_DEFINITION
        );
        assert!(
            lg::of_item(&s.doc, new[0])
                .iter()
                .any(|o| lg::kind(o) == Some(Kind::MountingSurface))
        );
        // It stayed where it was.
        assert!(
            (p3::world(&s.doc, p).translation - (tpl_at + v3(5000.0, 0.0, 0.0))).length() < 1e-6
        );
        // The second new item matched the template's body or door, or nothing.
        assert!(applied.unassigned.len() <= 1);
        assert_eq!(
            s.doc.get(applied.enclosure).unwrap().text(p3::NAME_KEY),
            "Enclosure"
        );
        // Only enclosures are templates.
        assert!(
            apply(&s.doc, &new, new[0], &|o: &Object| {
                crate::collision3d::stored_bounds(&s.doc, o)
            })
            .is_err()
        );
    }
}
