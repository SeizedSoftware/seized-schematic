//! The simplified representation (T8.23, ADR-0139; spec P3D-011): a terminal strip's
//! placements drawn as one block and placed 3D macros as cuboids of their extent, without
//! changing the placements.

use std::collections::BTreeMap;

use crate::device_tag::Completion;
use crate::function::Function;
use crate::object::{Document, Object, ObjectId};
use crate::placement3d as p3;
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Vec3, v3};

pub const STRIPS_SETTING: &str = "project.view3d.simplified_terminal_strips";
pub const MACROS_SETTING: &str = "project.view3d.simplified_macros";

/// A block drawn instead of its members: a box in the axes of `at`, and its label.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub label: String,
    /// Turned as the first of its members is.
    pub at: Rigid,
    pub min: Vec3,
    pub max: Vec3,
    /// The placements it stands for, which are not drawn.
    pub members: Vec<ObjectId>,
}

impl Block {
    /// The middle of its front, where its label stands.
    pub fn front(&self) -> Vec3 {
        let c = (self.min + self.max) * 0.5;
        self.at.apply(v3(c.x, c.y, self.max.z))
    }
}

/// The box in the axes of `at` around item `o` and its descendants, from their stored
/// bounds.
fn extent(doc: &Document, o: &Object, at: &Rigid) -> Option<(Vec3, Vec3)> {
    let mut lo = v3(f64::MAX, f64::MAX, f64::MAX);
    let mut hi = v3(f64::MIN, f64::MIN, f64::MIN);
    let mut found = false;
    let to_block = at.inverse();
    let mut stack = vec![o];
    while let Some(i) = stack.pop() {
        if let Some((a, b)) = crate::collision3d::stored_bounds(doc, i) {
            let w = to_block.then_inner(&p3::world(doc, i));
            for x in [a.x, b.x] {
                for y in [a.y, b.y] {
                    for z in [a.z, b.z] {
                        let p = w.apply(v3(x, y, z));
                        lo = v3(lo.x.min(p.x), lo.y.min(p.y), lo.z.min(p.z));
                        hi = v3(hi.x.max(p.x), hi.y.max(p.y), hi.z.max(p.z));
                        found = true;
                    }
                }
            }
        }
        stack.extend(doc.children(i.id).filter(|c| p3::is_item(c)));
    }
    found.then_some((lo, hi))
}

fn descendants(doc: &Document, id: ObjectId, out: &mut Vec<ObjectId>) {
    out.push(id);
    for c in doc.children(id).filter(|c| p3::is_item(c)) {
        descendants(doc, c.id, out);
    }
}

/// The blocks of layout space `space` (P3D-011): one per terminal strip with `strips`, one
/// per placed 3D macro top item with `macros`.
pub fn blocks(
    doc: &Document,
    space: ObjectId,
    strips: bool,
    macros: bool,
    c: &Completion,
) -> Vec<Block> {
    let items = p3::items_in(doc, space);
    let mut out = Vec::new();
    if strips {
        let mut by_strip: BTreeMap<String, Vec<&Object>> = BTreeMap::new();
        for o in &items {
            if Function(o)
                .definition()
                .is_some_and(|d| d.report == crate::function_definitions::ReportRole::Terminal)
            {
                let key = Function(o).device_key(c);
                if !key.is_empty() {
                    by_strip.entry(key).or_default().push(o);
                }
            }
        }
        for terms in by_strip.into_values() {
            let mut lo = v3(f64::MAX, f64::MAX, f64::MAX);
            let mut hi = v3(f64::MIN, f64::MIN, f64::MIN);
            let mut members = Vec::new();
            let at = p3::world(doc, terms[0]);
            for t in &terms {
                if let Some((a, b)) = extent(doc, t, &at) {
                    lo = v3(lo.x.min(a.x), lo.y.min(a.y), lo.z.min(a.z));
                    hi = v3(hi.x.max(b.x), hi.y.max(b.y), hi.z.max(b.z));
                    descendants(doc, t.id, &mut members);
                }
            }
            if !members.is_empty() {
                out.push(Block {
                    label: crate::device_tag::shown(doc, terms[0], c),
                    at,
                    min: lo,
                    max: hi,
                    members,
                });
            }
        }
    }
    if macros {
        for o in items
            .iter()
            .filter(|o| !o.text(crate::macros::SOURCE_FILE_KEY).is_empty())
        {
            let at = p3::world(doc, o);
            if let Some((min, max)) = extent(doc, o, &at) {
                let mut members = Vec::new();
                descendants(doc, o.id, &mut members);
                out.push(Block {
                    label: crate::devices3d::label(doc, o),
                    at,
                    min,
                    max,
                    members,
                });
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::identifier::Block as Dt;
    use crate::props::{PropertyRegistry, class};
    use crate::value::Value;
    use seized_geom::model3d::Model;

    #[test]
    fn a_terminal_strip_is_one_block() {
        // P3D-011 AC: a terminal strip reduced to one block.
        use crate::logic3d::{self as lg, Kind};
        use crate::mechanics3d as m3;
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut n = 0u32;
        let mut st = move |_m: &Model| {
            n += 1;
            Ok(format!("{n:064x}"))
        };
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (1000.0, 1000.0, 3.0),
            &mut st,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = lg::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| lg::kind(o) == Some(Kind::MountingSurface))
            .unwrap()
            .clone();
        let terminal = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == crate::function_definitions::ReportRole::Terminal && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let mut fs = Vec::new();
        for point in ["1", "2", "3"] {
            let mut f = Object::new(crate::function::CLASS);
            f.parent = Some(root_id);
            for (k, v) in [
                (Dt::Device.key(), "X1".to_string()),
                (crate::function::DEFINITION_KEY, terminal.clone()),
                ("terminal_designation", point.to_string()),
            ] {
                f.props.insert_raw(k, 0, Value::Text(v));
            }
            fs.push(f.id);
            s.commit_system("f", vec![Change::Insert(f)]).unwrap();
        }
        let to_place: Vec<crate::devices3d::ToPlace> = fs
            .iter()
            .map(|f| crate::devices3d::ToPlace {
                function: *f,
                size: (6.0, 45.0, 40.0),
                body: None,
                pattern: None,
            })
            .collect();
        let (_, c) = crate::devices3d::place_devices(
            &s.doc,
            &surface,
            (100.0, 100.0),
            &to_place,
            (0.0, m3::DistanceReference::Edges),
            &mut st,
        )
        .unwrap();
        s.commit("place", c).unwrap();
        let c = Completion::default();
        assert!(blocks(&s.doc, space, false, false, &c).is_empty());
        let b = blocks(&s.doc, space, true, false, &c);
        assert_eq!(b.len(), 1, "{b:?}");
        assert_eq!(b[0].members.len(), 3);
        assert!((b[0].max.x - b[0].min.x - 18.0).abs() < 1e-6, "{b:?}");
        // The panel turned: the block turns with its strip and keeps its size.
        let t = crate::logic3d::about_z(30.0);
        s.commit("turn", p3::set_placement(panel, &t)).unwrap();
        let turned = blocks(&s.doc, space, true, false, &c);
        assert!((turned[0].max.x - turned[0].min.x - 18.0).abs() < 1e-6);
        let front = t.apply(b[0].front());
        assert!((turned[0].front() - front).length() < 1e-6, "{turned:?}");
    }
}
