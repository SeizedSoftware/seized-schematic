//! 3D macros (T8.14, ADR-0131; spec P3D-044): items of a layout space stored as a macro
//! variant relative to a handle, and placed onto a mounting surface at a point in one of
//! four 90° steps.

use std::collections::HashSet;

use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

use crate::command::Change;
use crate::logic3d;
use crate::macros;
use crate::object::{Document, Object, ObjectId};
use crate::placeholder;
use crate::placement3d as p3;
use crate::value::Value;

/// The representation of 3D macro variants: "3D mounting layout".
pub fn representation() -> i64 {
    crate::function::Representation::MountingLayout3d.code()
}

/// Stands in a stored placeholder object for the layout space it was made in: placed, it means
/// the layout space it is placed in (P3D-044).
const SPACE: ObjectId = ObjectId(uuid::Uuid::from_u128(1));

/// The frame of a macro whose first item is `item` (P3D-044): its origin on the plane of the
/// item's placement area, or of the bottom of its box `(lo, hi)` without one, its Z out of
/// that plane towards the item. An area lying as the item does leaves the axes of the layout
/// space; one that was turned, or put on another face, turns the macro with it (P3D-031).
fn ground(doc: &Document, item: &Object, (lo, _): (Vec3, Vec3)) -> Rigid {
    let world = p3::world(doc, item);
    // An assembly stands on the area of one of its items.
    let mut below = doc
        .subtree(item.id)
        .into_iter()
        .filter_map(|id| doc.get(id));
    let area = below.find(|o| logic3d::kind(o) == Some(logic3d::Kind::PlacementArea));
    let Some(area) = area else {
        return Rigid {
            translation: world.apply(lo),
            rotation: Quat::IDENTITY,
        };
    };
    let turn = |rotation| Rigid {
        translation: Vec3::default(),
        rotation,
    };
    let holder = area.parent.and_then(|p| doc.get(p)).unwrap_or(item);
    let on = turn(p3::world(doc, holder).rotation);
    let faced = turn(p3::placement(area).rotation).then_inner(&logic3d::flip());
    let t = on.then_inner(&faced).then_inner(&on.inverse());
    Rigid {
        translation: logic3d::world(doc, area).translation,
        rotation: t.rotation,
    }
}

/// The handle frame a macro of `item` first, with the box `bounds` in its own coordinates, is
/// saved with (P3D-044): at `at`, projected onto the plane it stands on, or at the item's
/// upper left corner there.
pub fn handle_frame(
    doc: &Document,
    item: &Object,
    bounds: (Vec3, Vec3),
    at: Option<Vec3>,
) -> Rigid {
    let ground = ground(doc, item, bounds);
    let seen = ground.inverse();
    let p = match at {
        Some(p) => seen.apply(p),
        None => {
            let world = p3::world(doc, item);
            let (lo, hi) = bounds;
            let corners = (0..8).map(|k| {
                let pick = |bit: u8, a: f64, b: f64| if k & bit == 0 { a } else { b };
                let p = v3(
                    pick(1, lo.x, hi.x),
                    pick(2, lo.y, hi.y),
                    pick(4, lo.z, hi.z),
                );
                seen.apply(world.apply(p))
            });
            corners
                .reduce(|a, b| v3(a.x.min(b.x), a.y.max(b.y), 0.0))
                .unwrap_or_default()
        }
    };
    Rigid {
        translation: ground.apply(v3(p.x, p.y, 0.0)),
        ..ground
    }
}

/// The elements of a 3D macro variant (P3D-044): items `ids` of one layout space with
/// everything below them, the top-level ones placed relative to `handle` (a frame in the
/// layout space). An item below another chosen one comes along with it, not on its own. The
/// routing paths among `ids` become part of the first item (RTE-007: a clamp's 3D macro holds
/// the path that wires take through it). Placeholder objects among them keep what they bind
/// of the items and of the layout space. They are copies with ids of their own, so the same items can be saved as several variants.
pub fn elements(doc: &Document, ids: &[ObjectId], handle: &Rigid) -> Result<Vec<Object>, String> {
    let chosen: HashSet<ObjectId> = ids.iter().copied().collect();
    let below_chosen = |o: &Object| {
        let mut at = o.parent;
        let mut depth = 0;
        while let Some(p) = at.filter(|_| depth < 256) {
            if chosen.contains(&p) {
                return true;
            }
            at = doc.get(p).and_then(|x| x.parent);
            depth += 1;
        }
        false
    };
    let tops: Vec<&Object> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| p3::is_item(o) && !below_chosen(o))
        .collect();
    let first = *tops.first().ok_or("Select the items the macro holds")?;
    let to_handle = handle.inverse();
    let mut out = Vec::new();
    for top in tops {
        let mut t = top.clone();
        p3::put(&mut t, &to_handle.then_inner(&p3::world(doc, top)));
        let below: Vec<Object> = doc
            .subtree(t.id)
            .into_iter()
            .skip(1)
            .filter_map(|id| doc.get(id).cloned())
            .collect();
        out.push(t);
        out.extend(below);
    }
    let paths = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| o.class == crate::routing3d::PATH_CLASS && !below_chosen(o));
    out.extend(paths.map(|o| crate::routing3d::path_on(doc, o, first)));
    let placeholders = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .filter(|o| placeholder::is(o));
    out.extend(placeholders.cloned());
    let ids: HashSet<ObjectId> = out.iter().map(|o| o.id).collect();
    let tops: Vec<bool> = out
        .iter()
        .map(|o| o.parent.is_none_or(|p| !ids.contains(&p)))
        .collect();
    let mut copies = crate::layout_space::clone_objects(doc, &out, ObjectId::new());
    let space = p3::layout_space_of(doc, first).map(|space| (space, SPACE));
    placeholder::follow(&out, &mut copies, space, None);
    for (o, top) in copies.iter_mut().zip(tops) {
        if top {
            o.parent = None;
        }
    }
    Ok(copies)
}

/// A turn of `steps` × 90° counter-clockwise about Z (P3D-044: Change rotation angle).
pub fn quarter_turns(steps: u8) -> Rigid {
    let (s, c) = match steps % 4 {
        0 => (0.0, 1.0),
        1 => (1.0, 0.0),
        2 => (0.0, -1.0),
        _ => (-1.0, 0.0),
    };
    Rigid {
        translation: v3(0.0, 0.0, 0.0),
        rotation: Quat::from_axes(v3(c, s, 0.0), v3(-s, c, 0.0), v3(0.0, 0.0, 1.0)),
    }
}

/// Places a variant's `objects` (as loaded, parents before children) onto mounting surface
/// `surface` with the handle at `(x, y)` of the surface, turned by `steps` × 90° (P3D-044):
/// fresh ids, top-level items marked with the insertion. Returns the top-level items.
pub fn place(
    doc: &Document,
    objects: &[Object],
    surface: &Object,
    (x, y): (f64, f64),
    steps: u8,
    source: (&str, char),
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    let frame = Rigid {
        translation: v3(x, y, 0.0),
        rotation: Quat::IDENTITY,
    }
    .then_inner(&quarter_turns(steps));
    place_at(doc, objects, surface, &frame, source)
}

/// [`place`] with the handle at `frame`, in the surface's coordinates, turned any way
/// (ADR-0186: generated macros take any angle).
pub fn place_at(
    doc: &Document,
    objects: &[Object],
    surface: &Object,
    frame: &Rigid,
    source: (&str, char),
) -> Result<(Vec<ObjectId>, Vec<Change>), String> {
    if logic3d::kind(surface) != Some(logic3d::Kind::MountingSurface) {
        return Err("Place 3D macros on a mounting surface".into());
    }
    let parent = surface
        .parent
        .ok_or("the mounting surface belongs to no item")?;
    let at = p3::placement(surface).then_inner(frame);
    Ok(place_in(doc, objects, parent, &at, source))
}

/// [`place_at`] below `parent`, a layout space or an item, with the handle at `at` there.
pub(crate) fn place_in(
    doc: &Document,
    objects: &[Object],
    parent: ObjectId,
    at: &Rigid,
    source: (&str, char),
) -> (Vec<ObjectId>, Vec<Change>) {
    let ids: HashSet<ObjectId> = objects.iter().map(|o| o.id).collect();
    let is_top = |o: &Object| o.parent.is_none_or(|p| !ids.contains(&p));
    let tops: Vec<bool> = objects.iter().map(is_top).collect();
    let space = doc.get(parent).and_then(|p| match p.class.as_str() {
        crate::layout_space::CLASS => Some(p.id),
        _ => p3::layout_space_of(doc, p),
    });
    let mut clones = crate::layout_space::clone_objects(doc, objects, parent);
    let moved = space.map(|space| (SPACE, space));
    placeholder::follow(objects, &mut clones, moved, None);
    let instance = ObjectId::new().to_string();
    let mut out_ids = Vec::new();
    for (o, top) in clones.iter_mut().zip(tops) {
        if !top {
            continue;
        }
        o.props
            .insert_raw(macros::INSTANCE_KEY, 0, Value::Text(instance.clone()));
        o.props.insert_raw(
            macros::SOURCE_FILE_KEY,
            0,
            Value::Text(format!("{}\n{}", source.0, source.1)),
        );
        if placeholder::is(o) {
            o.parent = space;
            continue;
        }
        let local = at.then_inner(&p3::placement(o));
        p3::put(o, &local);
        out_ids.push(o.id);
    }
    // Placeholder objects lie in a layout space only.
    clones.retain(|o| o.parent.is_some());
    (out_ids, clones.into_iter().map(Change::Insert).collect())
}

/// The solids of a variant's `objects` as loaded, relative to its handle (CLD-042: a part's
/// macro looked at without a project).
pub fn solids(
    name: &str,
    objects: &[Object],
    models: &crate::model_view::Models<'_>,
) -> Result<Vec<crate::export3d::Solid>, String> {
    let root = Object::new(crate::props::class::PROJECT);
    let root_id = root.id;
    let mut session =
        crate::command::Session::new(Document::new(), crate::props::PropertyRegistry::standard());
    let mut commit = |changes| session.commit_system("macro", changes);
    commit(vec![Change::Insert(root)]).map_err(|e| e.to_string())?;
    let (space, change) = crate::layout_space::create(&Document::new(), root_id, name, "")?;
    commit(vec![change]).map_err(|e| e.to_string())?;
    let (_, changes) = place_in(
        &Document::new(),
        objects,
        space,
        &Rigid::IDENTITY,
        (name, 'A'),
    );
    commit(changes).map_err(|e| e.to_string())?;
    Ok(crate::export3d::solids(&session.doc, space, models, 3))
}

/// The properties of a layout space that say what its 3D macro is (P3D-044), written when
/// it is saved or generated: `name`, variant, description, version and source project.
pub mod space {
    use super::*;
    use crate::macro_box::{self, MacroName};

    pub const NAME_KEY: &str = "macro3d.name";
    pub const DESCRIPTION_KEY: &str = "macro3d.description";
    /// The variant's letter.
    pub const VARIANT_KEY: &str = "macro3d.variant";
    pub const VERSION_KEY: &str = "macro3d.version";
    pub const SOURCE_PROJECT_KEY: &str = "macro3d.source_project";
    pub const SOURCE_REFERENCE_KEY: &str = "macro3d.source_reference";
    /// The names after the first of its Macro definition (P3D-002), as those of a macro box.
    pub const DEFINITION_KEY: &str = "macro3d.macro_definition";
    /// Where its handle was defined in the layout space, "x y z"; without it, the upper left
    /// corner of the first item.
    pub const HANDLE_KEY: &str = "macro3d.handle";

    /// The name of the macro layout space `o` is generated as: as entered, with a folder
    /// perhaps, else the layout space's own.
    pub fn name(o: &Object) -> &str {
        match o.text(NAME_KEY).trim() {
            "" => o.text(crate::layout_space::NAME_KEY),
            name => name,
        }
    }

    /// The macros layout space `o` is generated as (P3D-002): [`name`] with its description,
    /// then the further rows of its Macro definition.
    pub fn names(o: &Object) -> Vec<MacroName> {
        macro_box::names_from(name(o), o.text(DESCRIPTION_KEY), o.text(DEFINITION_KEY))
    }

    /// The changes storing `rows` as the Macro definition of layout space `id`.
    pub fn set_names(id: ObjectId, rows: &[MacroName]) -> Vec<Change> {
        macro_box::names_to(id, [NAME_KEY, DESCRIPTION_KEY, DEFINITION_KEY], rows)
    }

    pub fn letter(o: &Object) -> char {
        let first = o.text(VARIANT_KEY).trim().chars().next();
        first.filter(char::is_ascii_uppercase).unwrap_or('A')
    }

    pub fn handle(o: &Object) -> Option<Vec3> {
        let mut v = o.text(HANDLE_KEY).split_whitespace().map(str::parse);
        match [v.next()?, v.next()?, v.next()?] {
            [Ok(x), Ok(y), Ok(z)] => Some(v3(x, y, z)),
            _ => None,
        }
    }

    /// The changes noting that layout space `o` was saved as `variant` of macro `name`, its
    /// handle defined at `handle` if at all; what is so already gives none.
    pub fn note(
        o: &Object,
        name: &str,
        variant: &macros::Variant,
        handle: Option<Vec3>,
    ) -> Vec<Change> {
        let at = handle.map_or(o.text(HANDLE_KEY).to_string(), |h| {
            format!("{} {} {}", h.x, h.y, h.z)
        });
        [
            (NAME_KEY, name),
            (VARIANT_KEY, &variant.letter.to_string()),
            (DESCRIPTION_KEY, &variant.description),
            (SOURCE_PROJECT_KEY, &variant.source_project),
            (HANDLE_KEY, &at),
        ]
        .into_iter()
        .filter(|(key, v)| o.text(key) != *v)
        .map(|(key, v)| Change::set(o.id, key, Value::Text(v.into())))
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::mechanics3d as m3;
    use crate::props::{PropertyRegistry, class};

    fn store() -> impl FnMut(&seized_geom::model3d::Model) -> Result<String, String> {
        |_m| Ok("0".repeat(64))
    }

    #[test]
    fn variant_b_placed_and_rotated_twice_ends_at_the_computed_position() {
        // P3D-044 AC (the core part): two variants of a rail; B placed at (100, 200) of a
        // panel's surface, turned twice, lies 180° round the handle.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (600.0, 800.0, 3.0),
            &mut store(),
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        // Variant A: a rail from (0,0) to (300,0); variant B: one from (0,0) to (0,150),
        // both handled at the surface point (0,0).
        let mut stored = Vec::new();
        for (end, _) in [((300.0, 0.0), 'A'), ((0.0, 150.0), 'B')] {
            let (rail, c) = m3::length_item(
                &surface,
                m3::LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 0.0), end),
                m3::LengthHandle::Center,
                &mut store(),
            )
            .unwrap();
            s.commit("rail", c).unwrap();
            let handle = p3::world(&s.doc, &surface);
            stored.push(elements(&s.doc, &[rail], &handle).unwrap());
            s.commit(
                "del",
                crate::devices3d::delete_with_subordinates(&s.doc, rail),
            )
            .unwrap();
        }
        assert_eq!(p3::models(&stored[1]).len(), 1);
        let world = |s: &Session, id: ObjectId| p3::world(&s.doc, s.doc.get(id).unwrap());
        let surface_world = p3::world(&s.doc, &surface);
        let stored_b = p3::placement(&stored[1][0]);
        let expect = |steps: u8| {
            surface_world
                .then_inner(&Rigid {
                    translation: v3(100.0, 200.0, 0.0),
                    rotation: Quat::IDENTITY,
                })
                .then_inner(&quarter_turns(steps))
                .then_inner(&stored_b)
        };
        let close = |a: &Rigid, b: &Rigid| {
            (a.translation - b.translation).length() < 1e-6
                && (a.apply_direction(v3(1.0, 0.0, 0.0)) - b.apply_direction(v3(1.0, 0.0, 0.0)))
                    .length()
                    < 1e-9
        };
        let (top, c) = place(&s.doc, &stored[1], &surface, (100.0, 200.0), 0, ("R", 'B')).unwrap();
        s.commit("place", c).unwrap();
        assert!(close(&world(&s, top[0]), &expect(0)));
        // Turned twice: half a turn round the handle point.
        let (top2, c) = place(&s.doc, &stored[1], &surface, (100.0, 200.0), 2, ("R", 'B')).unwrap();
        s.commit("place", c).unwrap();
        let w2 = world(&s, top2[0]);
        assert!(close(&w2, &expect(2)));
        let handle = surface_world.apply(v3(100.0, 200.0, 0.0));
        let a = world(&s, top[0]).translation - handle;
        let b = w2.translation - handle;
        assert!(
            (a + b).length() < 1e-6,
            "mirrored round the handle: {a:?} {b:?}"
        );
        let o = s.doc.get(top2[0]).unwrap();
        assert_eq!(o.text(macros::SOURCE_FILE_KEY), "R\nB");
        assert_ne!(
            o.text(macros::INSTANCE_KEY),
            s.doc.get(top[0]).unwrap().text(macros::INSTANCE_KEY)
        );
        // The rail's logic came along with it.
        assert!(!crate::logic3d::of_item(&s.doc, top2[0]).is_empty());
        // Only on mounting surfaces.
        let p = s.doc.get(panel).unwrap().clone();
        assert!(place(&s.doc, &stored[1], &p, (0.0, 0.0), 0, ("R", 'B')).is_err());
    }

    #[test]
    fn a_handle_lies_on_the_placement_area_at_the_upper_left_or_where_it_was_picked() {
        // P3D-044: the default handle, one picked above the area, and an area turned.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let at = crate::edit3d::shift(v3(10.0, 20.0, 5.0));
        let o = p3::new_item(space, "Box", &"0".repeat(64), &at, m3::BODY_DEFINITION);
        let size = (40.0, 60.0, 30.0);
        let bounds = (Vec3::default(), v3(size.0, size.1, size.2));
        let logic = crate::devices3d::device_logic(o.id, size);
        let area = logic[0].id;
        let mut c = vec![Change::Insert(o.clone())];
        c.extend(logic.into_iter().map(Change::Insert));
        s.commit("box", c).unwrap();
        let frame = |s: &Session, at| handle_frame(&s.doc, &o, bounds, at);
        let near = |a: Vec3, b: Vec3| (a - b).length() < 1e-6;
        let f = frame(&s, None);
        assert!(near(f.translation, v3(10.0, 80.0, 5.0)), "{f:?}");
        assert!(near(
            f.apply_direction(v3(1.0, 0.0, 0.0)),
            v3(1.0, 0.0, 0.0)
        ));
        let f = frame(&s, Some(v3(30.0, 50.0, 35.0)));
        assert!(near(f.translation, v3(30.0, 50.0, 5.0)), "{f:?}");
        // Turned in its plane, the area turns the macro.
        let c = logic3d::rotate_area(s.doc.get(area).unwrap(), 90.0);
        s.commit("turn", c).unwrap();
        let x = frame(&s, None).apply_direction(v3(1.0, 0.0, 0.0));
        assert!(
            near(x, v3(0.0, 1.0, 0.0)) || near(x, v3(0.0, -1.0, 0.0)),
            "{x:?}"
        );
        let z = frame(&s, None).apply_direction(v3(0.0, 0.0, 1.0));
        assert!(near(z, v3(0.0, 0.0, 1.0)), "{z:?}");
    }

    #[test]
    fn placeholders_of_a_macro_bind_its_items_and_the_layout_space_it_is_placed_in() {
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let mut spaces = Vec::new();
        for name in ["1", "2"] {
            let (space, c) = crate::layout_space::create(&s.doc, root_id, name, "").unwrap();
            s.commit("ls", vec![c]).unwrap();
            spaces.push(space);
        }
        let panel = |s: &mut Session, space| {
            let (p, c) = m3::mounting_panel(
                &s.doc,
                &[],
                space,
                &Rigid::IDENTITY,
                (600.0, 800.0, 3.0),
                &mut |_: &seized_geom::model3d::Model| Ok("0".repeat(64)),
            )
            .unwrap();
            s.commit("panel", c).unwrap();
            p
        };
        let item = panel(&mut s, spaces[0]);
        let mut data = placeholder::Data::default();
        data.bind(item, "dt_id", 0, "<A>").unwrap();
        let description = crate::layout_space::DESCRIPTION_KEY;
        data.bind(spaces[0], description, 0, "<B>").unwrap();
        let (ph, c) = placeholder::new(spaces[0], Default::default(), "P", &data);
        s.commit("ph", vec![c]).unwrap();
        let stored = elements(&s.doc, &[item, ph], &Rigid::IDENTITY).unwrap();
        let below = panel(&mut s, spaces[1]);
        let (tops, c) = place_in(&s.doc, &stored, below, &Rigid::IDENTITY, ("M", 'A'));
        s.commit("place", c).unwrap();
        assert_eq!(tops.len(), 1);
        let placed = s.doc.children(spaces[1]).find(|o| placeholder::is(o));
        let bound = placeholder::Data::of(placed.unwrap()).assignments;
        let bound: Vec<_> = bound
            .iter()
            .map(|a| (a.object, a.expression.as_str()))
            .collect();
        assert_eq!(bound, [(tops[0], "<A>"), (spaces[1], "<B>")]);
        // A copy of the layout space binds what it copied.
        let copy = crate::layout_space::copy(&s.doc, spaces[1]).unwrap();
        let rows = [crate::layout_space::PasteRow {
            target: "3".into(),
            ..crate::layout_space::paste_rows(std::slice::from_ref(&copy), &[])[0].clone()
        }];
        let mode = crate::numbering::CopyMode::Keep;
        let (ids, c) =
            crate::layout_space::paste(&s.doc, root_id, &[copy], &rows, false, mode).unwrap();
        s.commit("paste", c).unwrap();
        let copied = s.doc.children(ids[0]).find(|o| placeholder::is(o)).unwrap();
        let bound = placeholder::Data::of(copied).assignments;
        assert_eq!(bound[1].object, ids[0]);
        assert_eq!(
            p3::layout_space_of(&s.doc, s.doc.get(bound[0].object).unwrap()),
            Some(ids[0])
        );
    }
}
