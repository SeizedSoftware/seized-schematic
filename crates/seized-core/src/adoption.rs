//! Device tag adoption (T3.8; spec DEV-033, DEV-035; ADR-0020): a component whose full DT
//! is the DT of the component next to it in its search direction shows none; after page
//! edits, the components that adopted take their new source's DT.

use crate::boxes::Inheritance;
use crate::command::Change;
use crate::device_tag::blocks_of;
use crate::format::Choice;
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::Point;

/// The function property choosing the search direction (DEV-035).
pub const DIRECTION_KEY: &str = "dt_adoption_search_direction";

crate::format::choice_enum!(
    /// Where a component looks for the DT it adopts (DEV-033, DEV-035).
    SearchDirection {
        PlotFrame = 0 => "According to plot frame orientation",
        Alternative = 1 => "Alternative to plot frame orientation",
        OnlyFromBoxes = 2 => "Only from boxes",
    }
);

/// The way a search goes on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Left,
    Up,
    Right,
    Down,
}

impl Way {
    /// The search direction on a frame reporting vertically or not, GOST-conform or not
    /// (DEV-033 table); none for "only from boxes".
    fn of(direction: SearchDirection, vertical: bool, gost: bool) -> Option<Way> {
        let alternative = match direction {
            SearchDirection::PlotFrame => false,
            SearchDirection::Alternative => true,
            SearchDirection::OnlyFromBoxes => return None,
        };
        Some(match (vertical, gost, alternative) {
            (true, false, false) | (false, false, true) => Way::Left,
            (true, false, true) | (false, false, false) => Way::Up,
            (true, true, false) | (false, true, true) => Way::Right,
            (true, true, true) | (false, true, false) => Way::Down,
        })
    }

    /// How far `to` lies from `from` going this way, if it lies on the way: the same
    /// height (or X) within 0.01 mm and strictly beyond.
    fn distance(self, from: Point, to: Point) -> Option<f64> {
        const SAME: f64 = 0.01;
        let (along, across) = match self {
            Way::Left => (from.x - to.x, from.y - to.y),
            Way::Right => (to.x - from.x, from.y - to.y),
            Way::Up => (to.y - from.y, from.x - to.x),
            Way::Down => (from.y - to.y, from.x - to.x),
        };
        (across.abs() <= SAME && along > SAME).then_some(along)
    }

    /// Where `p` comes in the order sources are resolved: those the search reaches last
    /// come first.
    fn order(self, p: Point) -> f64 {
        match self {
            Way::Left => p.x,
            Way::Right => -p.x,
            Way::Up => -p.y,
            Way::Down => p.y,
        }
    }
}

/// Whether `f` takes part in DT adoption (DEV-034): general functions, terminals, pins,
/// PLC points, device boxes and device connection points adopt from each other; cables
/// and shields, terminal strip and plug definitions, connection definition points and
/// connection symbols neither adopt nor give.
fn takes_part(f: &Object) -> bool {
    use crate::function_definitions::ReportRole as R;
    crate::function::Function(f).definition().is_none_or(|d| {
        matches!(
            d.report,
            R::Device
                | R::Coil
                | R::Contact
                | R::Terminal
                | R::Pin
                | R::PlcPoint
                | R::PlcBox
                | R::DeviceBox
                | R::DeviceConnectionPoint
                | R::BusbarConnectionPoint
        )
    })
}

/// The search way of component `f` on its page.
fn way_of(doc: &Document, f: &Object) -> Option<Way> {
    if !takes_part(f) {
        return None;
    }
    let page = doc.get(f.parent?)?;
    let frame = crate::plot_frame::of(doc, page);
    // DEV-033: the plot frame can make a whole page adopt only from boxes.
    if frame.adopt_only_from_boxes {
        return None;
    }
    let direction = SearchDirection::from_code(
        f.get(DIRECTION_KEY)
            .and_then(Value::as_int)
            .unwrap_or_default(),
    );
    // PLC-010: on overview pages PLC functions search upward whatever the plot frame (to the
    // left with the alternative direction).
    if crate::page::PageRef(page).page_type() == crate::page::PageType::Overview
        && crate::plc::kind(f).is_some()
    {
        return Way::of(direction, false, false);
    }
    Way::of(direction, frame.vertical, frame.gost)
}

/// The object among `others` lined up nearest to `from` in its page's search direction by
/// the plot frame orientation (DEV-033's table, "according to plot frame orientation"): the
/// DT transfer of cable connection definition points (CAB-002).
pub fn nearest_along<'a>(
    doc: &Document,
    from: &Object,
    others: impl Iterator<Item = &'a Object>,
) -> Option<&'a Object> {
    let frame = crate::plot_frame::of(doc, doc.get(from.parent?)?);
    let way = Way::of(SearchDirection::PlotFrame, frame.vertical, frame.gost)?;
    let p = at(from)?;
    others
        .filter(|o| o.id != from.id)
        .filter_map(|o| Some((o, way.distance(p, at(o)?)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.id.cmp(&b.0.id)))
        .map(|(o, _)| o)
}

/// Where `o` counts as being: a component's insertion point, a box's anchor (ADR-0021).
fn at(o: &Object) -> Option<seized_geom::Point> {
    crate::boxes::anchor(o)
}

/// The component `f` adopts its DT from (DEV-033, DEV-034, EDT-021): the nearest component
/// with a DT in its search direction whose insertion point lines up with its own, among
/// those in the same device box as it (outside boxes, any); inside a device box with none
/// such, the box. None for a kind `inh` keeps from adopting.
pub fn source<'a>(doc: &'a Document, f: &Object, inh: &Inheritance) -> Option<&'a Object> {
    if !inh.adopts(f) {
        return None;
    }
    let own_box = crate::boxes::device_box(doc, f);
    let along = way_of(doc, f).and_then(|way| {
        let p = at(f)?;
        doc.children(f.parent?)
            .filter(|o| o.class == crate::function::CLASS && o.id != f.id && takes_part(o))
            .filter(|o| own_box.is_none_or(|b| b.id != o.id))
            .filter(|o| blocks_of(o).iter().any(|(_, v)| !v.is_empty()))
            .filter(|o| {
                own_box
                    .is_none_or(|b| crate::boxes::device_box(doc, o).is_some_and(|x| x.id == b.id))
            })
            .filter_map(|o| Some((o, way.distance(p, at(o)?)?)))
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.id.cmp(&b.0.id)))
            .map(|(o, _)| o)
    });
    along.or_else(|| own_box.filter(|b| takes_part(f) && !b.text(Block::Device.key()).is_empty()))
}

/// Whether component `f` adopts its DT: its full DT is its source's, so it shows none.
pub fn adopts(doc: &Document, f: &Object, inh: &Inheritance) -> bool {
    source(doc, f, inh).is_some_and(|s| blocks_of(s) == blocks_of(f))
}

/// A page's components as an edit finds them (ADR-0020, ADR-0021), noted before it for
/// [`refresh`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    /// Components showing no DT, adopting or without one, with their full DT.
    pub empty: Vec<(ObjectId, Vec<(Block, String)>)>,
    /// Components with a DT of their own.
    pub own: Vec<OwnDt>,
}

impl Snapshot {
    /// The note of copies (ADR-0022): the components renamed through `ids`, those without a
    /// copy left out. The refresh after pasting completes them in their new context, which
    /// leaves out the blocks their device structure there does not use (ADR-0023).
    pub fn for_copies(&self, ids: &std::collections::HashMap<ObjectId, ObjectId>) -> Snapshot {
        Snapshot {
            empty: self
                .empty
                .iter()
                .filter_map(|(id, blocks)| Some((*ids.get(id)?, blocks.clone())))
                .collect(),
            own: self
                .own
                .iter()
                .filter_map(|o| {
                    Some(OwnDt {
                        id: *ids.get(&o.id)?,
                        ..o.clone()
                    })
                })
                .collect(),
        }
    }

    /// Adds `other`'s components.
    pub fn extend(&mut self, other: Snapshot) {
        self.empty.extend(other.empty);
        self.own.extend(other.own);
    }
}

/// Removes from function `o`'s DT the blocks its device structure in `c` does not use
/// (PRJ-034, ADR-0023): for copies no refresh completes, unplaced ones.
pub fn drop_unused(o: &mut Object, c: &crate::device_tag::Completion) {
    for b in c.structures.for_function(o).unused() {
        o.props.remove(b.key(), 0);
    }
}

/// A component with a DT of its own, as an edit finds it.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnDt {
    pub id: ObjectId,
    pub blocks: Vec<(Block, String)>,
    /// Its displayed DT in its context.
    pub shown: String,
}

/// The snapshot of `page`'s components.
pub fn snapshot(doc: &Document, page: ObjectId, c: &crate::device_tag::Completion) -> Snapshot {
    note(doc, doc.children(page), c)
}

/// The snapshot of the components among `objects`, which lie in `doc` (ADR-0022: what a
/// copy notes, to be completed where it is pasted).
pub fn note<'a>(
    doc: &Document,
    objects: impl IntoIterator<Item = &'a Object>,
    c: &crate::device_tag::Completion,
) -> Snapshot {
    let mut snap = Snapshot::default();
    for o in objects.into_iter().filter(|o| {
        o.class == crate::function::CLASS
            && crate::function::Function(o).is_placed(doc)
            && takes_part(o)
    }) {
        let blocks = blocks_of(o);
        if o.text(Block::Device.key()).is_empty() || adopts(doc, o, &c.inheritance) {
            snap.empty.push((o.id, blocks));
        } else {
            let ctx = crate::boxes::context(doc, o, c);
            let shown = crate::device_tag::displayed(&blocks, &ctx, &c.syntax, &c.dt);
            snap.own.push(OwnDt {
                id: o.id,
                blocks,
                shown,
            });
        }
    }
    snap
}

/// The changes after an edit (ADR-0020, ADR-0021). First each component with its own DT
/// that the edit left alone keeps its displayed DT in its new context (device boxes from
/// the outside in, so their contents see their new DT). Then each component that showed
/// no DT takes its new source's DT, in search order so a chain takes the first DT along; one
/// finding no source gets an empty device identifier (DEV-033, EDT-021); [`orphans`] counts
/// those that had a DT.
pub fn refresh(doc: &Document, snap: &Snapshot, c: &crate::device_tag::Completion) -> Vec<Change> {
    // DEV-064: where a protected device is affected, no device tag of the page changes.
    let affected = snap
        .own
        .iter()
        .map(|o| o.id)
        .chain(snap.empty.iter().map(|(id, _)| *id));
    if affected
        .filter_map(|id| doc.get(id))
        .any(crate::protection::device)
    {
        return Vec::new();
    }
    let mut settled: std::collections::HashMap<ObjectId, Vec<(Block, String)>> = Default::default();
    let mut changes = Vec::new();
    let set = |changes: &mut Vec<Change>, o: &Object, want: &[(Block, String)]| {
        changes.extend(
            want.iter()
                .zip(&blocks_of(o))
                .filter(|(w, h)| w != h)
                .map(|((b, v), _)| Change::set(o.id, b.key(), Value::Text(v.clone()))),
        );
    };
    let mut own: Vec<(&Object, &String)> = snap
        .own
        .iter()
        .filter_map(|own| {
            let o = doc.get(own.id)?;
            (blocks_of(o) == own.blocks).then_some((o, &own.shown))
        })
        .collect();
    // Boxes first, the largest (outermost) first.
    let size = |o: &Object| {
        crate::boxes::area(o).map_or(0.0, |s| {
            let b = s.bounds();
            b.width() * b.height()
        })
    };
    own.sort_by(|a, b| size(b.0).total_cmp(&size(a.0)).then(a.0.id.cmp(&b.0.id)));
    for (o, shown) in own {
        let mut ctx = crate::boxes::context(doc, o, c);
        if let Some(b) = crate::boxes::device_box(doc, o)
            && let Some(blocks) = settled.get(&b.id)
        {
            ctx.prefix = blocks
                .iter()
                .find(|(k, _)| *k == Block::Device)
                .map_or(String::new(), |(_, v)| v.clone());
        }
        let Ok(want) = crate::device_tag::from_displayed(shown, &ctx, &c.syntax, &c.dt) else {
            continue;
        };
        if want != blocks_of(o) {
            set(&mut changes, o, &want);
            settled.insert(o.id, want);
        }
    }
    let mut todo: Vec<(&Object, f64)> = snap
        .empty
        .iter()
        .filter_map(|(id, blocks)| {
            let o = doc.get(*id)?;
            let order = match (way_of(doc, o), at(o)) {
                (Some(w), Some(p)) => w.order(p),
                _ => 0.0,
            };
            (blocks_of(o) == *blocks).then_some((o, order))
        })
        .collect();
    todo.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.id.cmp(&b.0.id)));
    for (o, _) in todo {
        let Some(src) = source(doc, o, &c.inheritance) else {
            if !o.text(Block::Device.key()).is_empty() {
                changes.push(Change::set(
                    o.id,
                    Block::Device.key(),
                    Value::Text(String::new()),
                ));
            }
            continue;
        };
        let want = settled
            .get(&src.id)
            .cloned()
            .unwrap_or_else(|| blocks_of(src));
        set(&mut changes, o, &want);
        settled.insert(o.id, want);
    }
    changes
}

/// The components adopting `f`'s DT along its chain, in order (DEV-036): the one whose
/// source is `f`, the one whose source is that one, and so on.
pub fn followers<'a>(doc: &'a Document, f: &Object, inh: &Inheritance) -> Vec<&'a Object> {
    let Some(page) = f.parent else {
        return Vec::new();
    };
    let mut chain: Vec<&Object> = Vec::new();
    let mut current = f.id;
    loop {
        let next = doc
            .children(page)
            .filter(|o| o.class == crate::function::CLASS && o.id != f.id)
            .filter(|o| !chain.iter().any(|c| c.id == o.id))
            .filter(|o| source(doc, o, inh).is_some_and(|s| s.id == current) && adopts(doc, o, inh))
            .min_by_key(|o| o.id);
        match next {
            Some(o) => {
                current = o.id;
                chain.push(o);
            }
            None => return chain,
        }
    }
}

/// The values `entered` at the first of a chain distributed over its members, `counts`
/// connection points each (DEV-036): the first takes its share (missing ones cleared); a
/// follower takes the next share only when values are left for it (otherwise it stays
/// untouched, `None`); values past the total are dropped. An empty value clears its point.
pub fn distribute(entered: &[String], counts: &[usize]) -> Vec<Option<Vec<Option<String>>>> {
    let mut used = 0;
    counts
        .iter()
        .enumerate()
        .map(|(k, &n)| {
            if k > 0 && entered.len() <= used {
                return None;
            }
            let share = (used..used + n)
                .map(|i| {
                    entered
                        .get(i)
                        .map(|v| v.trim())
                        .filter(|v| !v.is_empty())
                        .map(str::to_string)
                })
                .collect();
            used += n;
            Some(share)
        })
        .collect()
}

/// The designation sets offered at the first of a chain of `members` (DEV-036): the
/// definition's `sets` not used elsewhere in the device, and, for a chain, the first
/// `members` of them joined into one that serves the whole chain.
pub fn chain_sets(
    sets: &[Vec<String>],
    used_elsewhere: &[Vec<String>],
    members: usize,
) -> Vec<Vec<String>> {
    let free: Vec<Vec<String>> = sets
        .iter()
        .filter(|s| !used_elsewhere.contains(s))
        .cloned()
        .collect();
    let mut out = free.clone();
    if members > 1 && free.len() >= members {
        out.push(free[..members].concat());
    }
    out
}

/// The designations a component of definition `definition` takes when it adopts `source`'s DT
/// (DEV-036, compatibility option): the first designation set not used by a function of the
/// device. None when every set is used, or the project does not adopt designations.
pub fn adopted_designations(
    doc: &Document,
    source: &Object,
    definition: &str,
    c: &crate::device_tag::Completion,
) -> Option<Vec<String>> {
    if !c.online.adopt_designations || c.online.new_mode != crate::numbering::NewMode::Number {
        return None;
    }
    let sets = match c.online.designation_sets.get(definition) {
        Some(s) => s.clone(),
        None => crate::function_definitions::library()
            .get(definition)?
            .designations
            .clone(),
    };
    let used: Vec<Vec<String>> = crate::function::device_of(doc, source.id, c)
        .into_iter()
        .filter_map(|id| doc.get(id))
        .map(|f| {
            (1..=crate::function::Function(f).point_count())
                .map(|n| {
                    f.props
                        .get(crate::symbol::POINT_DESIGNATION, n as u16)
                        .and_then(crate::value::Value::as_text)
                        .unwrap_or("")
                        .to_string()
                })
                .collect()
        })
        .collect();
    chain_sets(&sets, &used, 1).into_iter().next()
}

/// The components that adopted a DT before the edit and, after it, have none: they found
/// nothing to adopt (DEV-033 warning).
pub fn orphans(doc: &Document, snap: &Snapshot, inh: &Inheritance) -> usize {
    snap.empty
        .iter()
        .filter(|(_, blocks)| {
            blocks
                .iter()
                .any(|(b, v)| *b == Block::Device && !v.is_empty())
        })
        .filter_map(|(id, _)| doc.get(*id))
        .filter(|o| o.text(Block::Device.key()).is_empty() && source(doc, o, inh).is_none())
        .count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use seized_geom::pt;

    fn page(s: &mut Session) -> ObjectId {
        let p = Object::new(crate::props::class::PAGE);
        let id = p.id;
        s.commit("page", vec![Change::Insert(p)]).unwrap();
        id
    }

    fn component(s: &mut Session, page: ObjectId, at: Point, dt: &str) -> ObjectId {
        let mut o = Object::new(crate::function::CLASS);
        o.parent = Some(page);
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point { at }),
        );
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        let id = o.id;
        s.commit("component", vec![Change::Insert(o)]).unwrap();
        id
    }

    fn dt(s: &Session, id: ObjectId) -> String {
        s.doc.get(id).unwrap().text(Block::Device.key()).to_string()
    }

    #[test]
    fn an_adopting_component_takes_the_next_free_designations() {
        // DEV-036 compatibility option: -K1's contact uses the first set of its
        // definition; one adopting -K1 takes the next set; off, nothing changes.
        let key = "electrical_engineering/coils_contacts_and_protective_circuits/no_contact/no_contact_2_connection_points/no_contact_general";
        let sets = crate::function_definitions::library()
            .get(key)
            .unwrap()
            .designations
            .clone();
        assert!(sets.len() >= 2, "{sets:?}");
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let p = page(&mut s);
        let k1 = component(&mut s, p, pt(10.0, 10.0), "K1");
        let mut changes = vec![Change::set(
            k1,
            crate::function::DEFINITION_KEY,
            Value::Text(key.into()),
        )];
        for (n, v) in sets[0].iter().enumerate() {
            changes.push(Change::SetProp {
                id: k1,
                key: crate::symbol::POINT_DESIGNATION.into(),
                slot: n as u16 + 1,
                value: Some(Value::Text(v.clone())),
            });
        }
        s.commit("contact", changes).unwrap();
        let mut c = crate::device_tag::Completion::default();
        let src = s.doc.get(k1).unwrap();
        assert_eq!(
            adopted_designations(&s.doc, src, key, &c),
            None,
            "option off"
        );
        c.online.adopt_designations = true;
        assert_eq!(
            adopted_designations(&s.doc, src, key, &c),
            Some(sets[1].clone())
        );
    }

    #[test]
    fn copies_keep_their_displayed_dt_where_they_are_pasted() {
        // ADR-0022: -K1 shown with its own location +L9 on page =A1+L1, pasted on page
        // =A2+L2: it still shows +L9-K1, now under =A2. Where devices have no location
        // (PRJ-034, ADR-0023) the location goes.
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::builtin());
        let c = crate::device_tag::Completion::default();
        let (a, b) = (page(&mut s), page(&mut s));
        let (fd, loc) = (Block::FunctionDesignation, Block::LocationDesignation);
        s.commit(
            "structure",
            vec![
                Change::set(a, fd.key(), Value::Text("A1".into())),
                Change::set(a, loc.key(), Value::Text("L1".into())),
                Change::set(b, fd.key(), Value::Text("A2".into())),
                Change::set(b, loc.key(), Value::Text("L2".into())),
            ],
        )
        .unwrap();
        let k1 = component(&mut s, a, pt(0.0, 0.0), "K1");
        s.commit(
            "own",
            vec![
                Change::set(k1, fd.key(), Value::Text("A1".into())),
                Change::set(k1, loc.key(), Value::Text("L9".into())),
            ],
        )
        .unwrap();
        let note = super::note(&s.doc, s.doc.get(k1), &c);
        assert_eq!(note.own[0].shown, "+L9-K1");
        // The target's device structure: with or without locations (ADR-0023).
        let paste = |s: &mut Session, unused: &[Block]| {
            let mut target = c.clone();
            let used: Vec<Block> = crate::device_structure::STRUCTURE_BLOCKS
                .into_iter()
                .filter(|b| !unused.contains(b))
                .collect();
            for cat in crate::device_structure::DeviceCategory::ALL {
                target.structures.set(
                    cat,
                    crate::device_structure::DeviceScheme::identifying(&used),
                );
            }
            let c = target;
            let mut copy = s.doc.get(k1).unwrap().clone();
            copy.id = ObjectId::new();
            copy.parent = Some(b);
            let ids = [(k1, copy.id)].into_iter().collect();
            let mut before = snapshot(&s.doc, b, &c);
            before.extend(note.for_copies(&ids));
            let id = copy.id;
            s.commit_edit_then(
                "paste",
                crate::command::Edit {
                    user: vec![Change::Insert(copy)],
                    system: Vec::new(),
                },
                |doc| refresh(doc, &before, &c),
            )
            .unwrap();
            let o = s.doc.get(id).unwrap();
            (
                o.text(fd.key()).to_string(),
                o.text(loc.key()).to_string(),
                dt(s, id),
            )
        };
        assert_eq!(paste(&mut s, &[]), ("A2".into(), "L9".into(), "K1".into()));
        assert_eq!(
            paste(&mut s, &[loc]),
            ("A2".into(), String::new(), "K1".into()),
            "devices of the target have no location, not even the page's (ADR-0023)"
        );
    }

    #[test]
    fn a_plot_frame_can_make_its_pages_adopt_only_from_boxes() {
        // DEV-033: "only from boxes" set for a whole page through its plot frame.
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let root = Object::new(crate::props::class::PROJECT);
        s.commit("root", vec![Change::Insert(root)]).unwrap();
        let p = page(&mut s);
        component(&mut s, p, pt(100.0, 200.0), "K1");
        let contact = component(&mut s, p, pt(140.0, 200.0), "K1");
        assert!(adopts(
            &s.doc,
            s.doc.get(contact).unwrap(),
            &Inheritance::default()
        ));
        let mut frame = crate::plot_frame::built_in()[0].clone();
        frame.name = "Boxes".into();
        frame.adopt_only_from_boxes = true;
        let mut c = crate::plot_frame::store_copy(&s.doc, &frame).unwrap();
        c.push(Change::set(
            p,
            crate::plot_frame::FRAME_KEY,
            Value::Text("Boxes".into()),
        ));
        s.commit("frame", c).unwrap();
        assert!(!adopts(
            &s.doc,
            s.doc.get(contact).unwrap(),
            &Inheritance::default()
        ));
    }

    #[test]
    fn a_contact_right_of_a_coil_adopts_its_dt() {
        // DEV-033 acceptance (IEC, vertical frame): the contact to the right of the coil at
        // the same height adopts the coil's DT and shows none.
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let p = page(&mut s);
        let coil = component(&mut s, p, pt(100.0, 200.0), "K1");
        let contact = component(&mut s, p, pt(140.0, 200.0), "K1");
        let other = component(&mut s, p, pt(140.0, 180.0), "K1");
        let doc = &s.doc;
        assert_eq!(
            source(doc, doc.get(contact).unwrap(), &Inheritance::default())
                .unwrap()
                .id,
            coil
        );
        assert!(adopts(
            doc,
            doc.get(contact).unwrap(),
            &Inheritance::default()
        ));
        assert!(
            !adopts(doc, doc.get(coil).unwrap(), &Inheritance::default()),
            "nothing left of it"
        );
        assert!(
            !adopts(doc, doc.get(other).unwrap(), &Inheritance::default()),
            "another height"
        );
        // Renaming the coil: the contact follows in the same step.
        let before = snapshot(&s.doc, p, &Default::default());
        let rename = vec![Change::set(
            coil,
            Block::Device.key(),
            Value::Text("K2".into()),
        )];
        s.commit_edit_then(
            "rename",
            crate::command::Edit {
                user: rename,
                system: Vec::new(),
            },
            |doc| refresh(doc, &before, &Default::default()),
        )
        .unwrap();
        assert_eq!(dt(&s, contact), "K2");
        assert_eq!(dt(&s, other), "K1", "did not adopt");
        s.undo().unwrap();
        assert_eq!((dt(&s, coil), dt(&s, contact)), ("K1".into(), "K1".into()));
        // Moved where nothing lines up, it finds no DT: an empty one and a warning.
        let before = snapshot(&s.doc, p, &Default::default());
        let away = vec![Change::set(
            contact,
            crate::graphics::GEOMETRY_KEY,
            Value::Shape(seized_geom::Shape::Point {
                at: pt(140.0, 50.0),
            }),
        )];
        s.commit_edit_then(
            "move",
            crate::command::Edit {
                user: away,
                system: Vec::new(),
            },
            |doc| refresh(doc, &before, &Default::default()),
        )
        .unwrap();
        assert_eq!(dt(&s, contact), "");
        assert_eq!(orphans(&s.doc, &before, &Inheritance::default()), 1);
        // DEV-034: a cable neither gives nor adopts a DT.
        let cable_key = crate::function_definitions::library()
            .definitions
            .iter()
            .find(|d| d.report == crate::function_definitions::ReportRole::Cable)
            .map(|d| d.key.clone())
            .unwrap();
        let cable = component(&mut s, p, pt(120.0, 200.0), "W1");
        s.commit(
            "cable",
            vec![Change::set(
                cable,
                crate::function::DEFINITION_KEY,
                Value::Text(cable_key),
            )],
        )
        .unwrap();
        let row = component(&mut s, p, pt(140.0, 200.0), "W1");
        let doc = &s.doc;
        assert_eq!(
            source(doc, doc.get(row).unwrap(), &Inheritance::default())
                .unwrap()
                .id,
            coil,
            "past the cable"
        );
        assert_eq!(
            source(doc, doc.get(cable).unwrap(), &Inheritance::default()),
            None,
            "the cable adopts nothing"
        );
    }

    #[test]
    fn designations_entered_at_the_first_contact_go_along_the_chain() {
        // DEV-036 entry behaviours: three contacts of two points each.
        let v = |s: &str| -> Vec<String> {
            if s.is_empty() {
                Vec::new()
            } else {
                s.split(';').map(str::to_string).collect()
            }
        };
        let some = |s: &[&str]| -> Option<Vec<Option<String>>> {
            Some(
                s.iter()
                    .map(|x| (!x.is_empty()).then(|| x.to_string()))
                    .collect(),
            )
        };
        let counts = [2, 2, 2];
        assert_eq!(
            distribute(&v("1;2;3;4;5;6"), &counts),
            [some(&["1", "2"]), some(&["3", "4"]), some(&["5", "6"])]
        );
        assert_eq!(
            distribute(&v("1;2"), &counts),
            [some(&["1", "2"]), None, None]
        );
        assert_eq!(
            distribute(&v("1;2;3;4"), &counts),
            [some(&["1", "2"]), some(&["3", "4"]), None]
        );
        assert_eq!(
            distribute(&v("1;2;;;;"), &counts),
            [some(&["1", "2"]), some(&["", ""]), some(&["", ""])]
        );
        assert_eq!(distribute(&v(""), &counts), [some(&["", ""]), None, None]);
        assert_eq!(distribute(&v("1"), &counts), [some(&["1", ""]), None, None]);
        assert_eq!(
            distribute(&v(";2"), &counts),
            [some(&["", "2"]), None, None]
        );
        assert_eq!(
            distribute(&v("1;2;3;4;5;6;A;B;C;D"), &counts),
            [some(&["1", "2"]), some(&["3", "4"]), some(&["5", "6"])],
            "the surplus is dropped"
        );
        // The worked example's offers.
        let s = |x: &str| x.split(';').map(str::to_string).collect::<Vec<_>>();
        let sets = vec![s("1;2"), s("3;4"), s("5;6")];
        assert_eq!(
            chain_sets(&sets, &[], 3),
            [s("1;2"), s("3;4"), s("5;6"), s("1;2;3;4;5;6")]
        );
        assert_eq!(
            chain_sets(&sets, &[s("1;2")], 2),
            [s("3;4"), s("5;6"), s("3;4;5;6")]
        );
    }

    #[test]
    fn the_alternative_direction_adopts_from_above_and_chains_settle_in_order() {
        // DEV-035 acceptance: alternative on an IEC function, the DT comes from above.
        let mut s = Session::new(Document::new(), crate::props::PropertyRegistry::standard());
        let p = page(&mut s);
        let top = component(&mut s, p, pt(100.0, 200.0), "Q1");
        let left = component(&mut s, p, pt(60.0, 180.0), "K5");
        let below = component(&mut s, p, pt(100.0, 180.0), "Q1");
        s.commit(
            "alternative",
            vec![Change::set(
                below,
                DIRECTION_KEY,
                Value::Int(SearchDirection::Alternative.code()),
            )],
        )
        .unwrap();
        let doc = &s.doc;
        assert_eq!(
            source(doc, doc.get(below).unwrap(), &Inheritance::default())
                .unwrap()
                .id,
            top
        );
        assert_ne!(
            source(doc, doc.get(below).unwrap(), &Inheritance::default())
                .unwrap()
                .id,
            left
        );
        // A row of three: the third adopts through the second.
        let a = component(&mut s, p, pt(100.0, 100.0), "K7");
        let b = component(&mut s, p, pt(120.0, 100.0), "K7");
        let c = component(&mut s, p, pt(140.0, 100.0), "K7");
        let before = snapshot(&s.doc, p, &Default::default());
        assert!(
            before.empty.iter().any(|(id, _)| *id == b)
                && before.empty.iter().any(|(id, _)| *id == c)
        );
        s.commit_edit_then(
            "rename",
            crate::command::Edit {
                user: vec![Change::set(
                    a,
                    Block::Device.key(),
                    Value::Text("K8".into()),
                )],
                system: Vec::new(),
            },
            |doc| refresh(doc, &before, &Default::default()),
        )
        .unwrap();
        assert_eq!((dt(&s, b), dt(&s, c)), ("K8".into(), "K8".into()));
        let ids: Vec<ObjectId> = followers(&s.doc, s.doc.get(a).unwrap(), &Default::default())
            .iter()
            .map(|o| o.id)
            .collect();
        assert_eq!(ids, [b, c]);
    }
}
