//! Terminal strips (T10.51; spec HWS-035): non-graphical groups of placed terminals. A
//! strip's position comes from its first terminal and stays when more are added; Move to
//! center puts it at the middle of its members; Move and Rotate turn the strip's members
//! about it. Each member has a terminal device position, unique within the strip, and is
//! called after the strip and itself. Place all accessories places the strip's and its
//! terminals' accessories in a row along it, by the strip's part sorting.

use crate::command::Change;
use crate::harness_accessories as ac;
use crate::harness_doc as hd;
use crate::harness_library::{self as hl, ItemType};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;
use seized_geom::view3d::{Vec3, v3};

/// A terminal strip, under its document.
pub const CLASS: &str = "harness_terminal_strip";
/// Its position, the pivot of its members.
pub const AT_KEYS: [&str; 3] = [
    "harness_terminal_strip.x",
    "harness_terminal_strip.y",
    "harness_terminal_strip.z",
];
/// On a placement: the strip it is in, by id.
pub const STRIP_KEY: &str = "harness_placement.terminal_strip";
/// On a terminal: its place along the strip (Terminal device position).
pub const POSITION_KEY: &str = "harness_placement.terminal_device_position";
/// On a strip: in which order Place all takes its accessories, a [`Sorting`] key.
pub const SORTING_KEY: &str = "harness_terminal_strip.part_sorting";
/// The step between accessories placed in a row, mm.
pub const ACCESSORY_STEP: f64 = 10.0;

/// The strips of `document`.
pub fn strips(doc: &Document, document: ObjectId) -> Vec<&Object> {
    doc.children(document)
        .filter(|o| o.class == CLASS)
        .collect()
}

fn strip(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| o.class == CLASS)
        .ok_or_else(|| "Choose a terminal strip".to_string())
}

/// Strip `s`'s position, if it has one yet.
pub fn position(s: &Object) -> Option<[f64; 3]> {
    let v: Vec<f64> = AT_KEYS
        .iter()
        .filter_map(|k| s.get(k).and_then(Value::as_dec))
        .collect();
    match v[..] {
        [x, y, z] => Some([x, y, z]),
        _ => None,
    }
}

fn set_position(id: ObjectId, p: [f64; 3]) -> Vec<Change> {
    AT_KEYS
        .iter()
        .zip(p)
        .map(|(k, v)| Change::set(id, k, Value::Dec(v)))
        .collect()
}

/// The placements in strip `s` (its terminals and placed accessories).
pub fn members(doc: &Document, document: ObjectId, s: ObjectId) -> Vec<ObjectId> {
    let t = s.0.to_string();
    doc.children(document)
        .filter(|o| o.text(STRIP_KEY) == t)
        .map(|o| o.id)
        .collect()
}

/// Strip `s`'s terminals by device position.
pub fn terminals(doc: &Document, document: ObjectId, s: ObjectId) -> Vec<ObjectId> {
    let mut v: Vec<&Object> = members(doc, document, s)
        .iter()
        .filter_map(|m| doc.get(*m))
        .filter(|o| hd::item_type(o) == Some(ItemType::Terminal))
        .collect();
    v.sort_by_key(|o| device_position(o));
    v.into_iter().map(|o| o.id).collect()
}

/// Terminal `o`'s device position (0 when unset).
pub fn device_position(o: &Object) -> i64 {
    o.get(POSITION_KEY).and_then(Value::as_int).unwrap_or(0)
}

/// Create (HWS-035): an empty strip named `name`, or X1, X2 … .
pub fn create(
    doc: &Document,
    document: ObjectId,
    name: Option<&str>,
) -> Result<(ObjectId, Change), String> {
    let taken: Vec<&str> = strips(doc, document)
        .iter()
        .map(|s| s.text(hd::NAME_KEY))
        .collect();
    let name = match name.map(str::trim).filter(|n| !n.is_empty()) {
        Some(n) if taken.contains(&n) => return Err(format!("{n} exists already")),
        Some(n) => n.to_string(),
        None => (1..)
            .map(|n| format!("X{n}"))
            .find(|c| !taken.contains(&c.as_str()))
            .expect("a free name"),
    };
    let mut s = Object::new(CLASS);
    s.parent = Some(document);
    s.props.insert_raw(hd::NAME_KEY, 0, Value::Text(name));
    Ok((s.id, Change::Insert(s)))
}

/// Add to (HWS-035): placed terminals `ids` into strip `s`, each at the next free device
/// position; the first terminal of an empty strip gives it its position.
pub fn add(
    doc: &Document,
    document: ObjectId,
    s: ObjectId,
    ids: &[ObjectId],
) -> Result<Vec<Change>, String> {
    let st = strip(doc, s)?;
    let mut out = Vec::new();
    let mut next = members(doc, document, s)
        .iter()
        .filter_map(|m| doc.get(*m))
        .map(device_position)
        .max()
        .unwrap_or(0);
    let mut placed = position(st).is_some();
    for id in ids {
        let o = doc
            .get(*id)
            .filter(|o| o.parent == Some(document) && hd::item_type(o) == Some(ItemType::Terminal))
            .ok_or("Only placed terminals go into a terminal strip")?;
        match ObjectId::parse(o.text(STRIP_KEY)) {
            Some(x) if x == s => continue,
            Some(x) => {
                let other = doc.get(x).map_or("", |x| x.text(hd::NAME_KEY));
                return Err(format!(
                    "{} is in terminal strip {other} already",
                    o.text(hd::NAME_KEY)
                ));
            }
            None => {}
        }
        if !placed {
            out.extend(set_position(s, hd::position(o)));
            placed = true;
        }
        next += 1;
        out.push(Change::set(*id, STRIP_KEY, Value::Text(s.0.to_string())));
        out.push(Change::set(*id, POSITION_KEY, Value::Int(next)));
    }
    Ok(out)
}

/// Remove from (HWS-035): `ids` out of their strips; they stay in the document.
pub fn remove(doc: &Document, ids: &[ObjectId]) -> Vec<Change> {
    ids.iter()
        .filter(|id| doc.get(**id).is_some_and(|o| !o.text(STRIP_KEY).is_empty()))
        .flat_map(|id| {
            // Cleared, not emptied: the device position is a number.
            [STRIP_KEY, POSITION_KEY].map(|key| Change::SetProp {
                id: *id,
                key: key.into(),
                slot: 0,
                value: None,
            })
        })
        .collect()
}

/// Terminal `id`'s device position set to `n`.
pub fn set_device_position(doc: &Document, id: ObjectId, n: i64) -> Result<Change, String> {
    let o = doc.get(id).ok_or("No such terminal")?;
    if o.text(STRIP_KEY).is_empty() {
        return Err("The terminal is in no terminal strip".into());
    }
    if n < 1 {
        return Err("A device position counts from 1".into());
    }
    Ok(Change::set(id, POSITION_KEY, Value::Int(n)))
}

/// The device positions held by more than one terminal of strip `s`, with those terminals
/// (HWS-035: what the uniqueness task reports, T10.55).
pub fn duplicate_positions(
    doc: &Document,
    document: ObjectId,
    s: ObjectId,
) -> Vec<(i64, Vec<ObjectId>)> {
    let mut out: Vec<(i64, Vec<ObjectId>)> = Vec::new();
    for t in terminals(doc, document, s) {
        let n = doc.get(t).map_or(0, device_position);
        match out.iter_mut().find(|(p, _)| *p == n) {
            Some((_, v)) => v.push(t),
            None => out.push((n, vec![t])),
        }
    }
    out.retain(|(_, v)| v.len() > 1);
    out
}

/// Move to center (HWS-035): strip `s` at the middle of its members.
pub fn move_to_center(
    doc: &Document,
    document: ObjectId,
    s: ObjectId,
) -> Result<Vec<Change>, String> {
    strip(doc, s)?;
    let ps: Vec<[f64; 3]> = members(doc, document, s)
        .iter()
        .filter_map(|m| doc.get(*m))
        .map(hd::position)
        .collect();
    if ps.is_empty() {
        return Err("The terminal strip has no members".into());
    }
    let n = ps.len() as f64;
    let c = [0, 1, 2].map(|k| ps.iter().map(|p| p[k]).fold(0.0, |a, x| a + x) / n);
    Ok(set_position(s, c))
}

/// What terminal `o` is called with its strip's name before its own (HWS-035), as in
/// `X1:3`; one whose name starts with the strip's already, or in no strip, as it is.
pub fn designation(doc: &Document, o: &Object) -> String {
    let own = o.text(hd::NAME_KEY);
    match ObjectId::parse(o.text(STRIP_KEY)).and_then(|s| doc.get(s)) {
        Some(s) if hd::item_type(o) == Some(ItemType::Terminal) => {
            let strip = s.text(hd::NAME_KEY);
            if strip.is_empty() || own.starts_with(strip) {
                own.to_string()
            } else {
                format!("{strip}:{own}")
            }
        }
        _ => own.to_string(),
    }
}

/// In which order Place all takes the accessories (HWS-035: the strip's part sorting).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sorting {
    /// The terminals' by device position, then the strip's own, which close it.
    #[default]
    Terminals,
    PartNumber,
    /// By item type, then part number.
    PartType,
}

impl Sorting {
    pub const ALL: [Sorting; 3] = [Sorting::Terminals, Sorting::PartNumber, Sorting::PartType];

    pub fn key(self) -> &'static str {
        match self {
            Sorting::Terminals => "terminals",
            Sorting::PartNumber => "part_number",
            Sorting::PartType => "part_type",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Sorting::Terminals => "By terminal",
            Sorting::PartNumber => "By part number",
            Sorting::PartType => "By part type",
        }
    }

    pub fn of(s: &Object) -> Sorting {
        let key = s.text(SORTING_KEY);
        Sorting::ALL
            .into_iter()
            .find(|x| x.key() == key)
            .unwrap_or_default()
    }
}

/// Which way strip members `ms` run: from the first terminal to the last, or along the only
/// one's own X axis.
fn direction(doc: &Document, terminals: &[ObjectId], members: &[ObjectId]) -> Vec3 {
    let at = |id: &ObjectId| doc.get(*id).map(hd::frame);
    let of = if terminals.is_empty() {
        members
    } else {
        terminals
    };
    let (Some(first), Some(last)) = (of.first().and_then(at), of.last().and_then(at)) else {
        return v3(1.0, 0.0, 0.0);
    };
    let along = last.t - first.t;
    if along.length() > 1e-6 {
        along * (1.0 / along.length())
    } else {
        first.q.rotate(v3(1.0, 0.0, 0.0))
    }
}

/// Place all (HWS-035): the non-graphical accessories of strip `s` and its terminals placed
/// as parts of the strip, in the strip's part sorting, in a row that goes on where its
/// members end: along the line of its terminals and turned as the last member is, each kept
/// on its host. A part takes the width between its handles (HLIB-054), else a fixed step.
pub fn place_all_accessories(
    doc: &Document,
    document: ObjectId,
    s: ObjectId,
) -> Result<Vec<Change>, String> {
    let st = strip(doc, s)?;
    let ms = members(doc, document, s);
    let ts = terminals(doc, document, s);
    let along = direction(doc, &ts, &ms);
    let mut hosts = ts.clone();
    hosts.extend(ms.iter().copied().filter(|m| !ts.contains(m)));
    hosts.push(s);
    let mut parts = Vec::new();
    for h in hosts {
        for a in ac::of_host(doc, document, h)
            .into_iter()
            .filter(|a| a.class == ac::CLASS)
        {
            let (n, v) = (a.text(ac::PART_KEY), a.text(ac::VARIANT_KEY));
            let part = crate::part_reference::stored(doc, n, v)
                .ok_or_else(|| format!("{n} is not in the project"))?;
            let t = hl::item_type(part).ok_or_else(|| format!("{n} has no harness type"))?;
            parts.push((h, a, part, t));
        }
    }
    // Stable, so that equal parts stay in the order of the terminals.
    match Sorting::of(st) {
        Sorting::Terminals => {}
        Sorting::PartNumber => parts.sort_by_key(|(_, a, ..)| hd::natural(a.text(ac::PART_KEY))),
        Sorting::PartType => {
            parts.sort_by_key(|(_, a, _, t)| (t.label(), hd::natural(a.text(ac::PART_KEY))));
        }
    }
    let width = |part: Option<&Object>| {
        part.and_then(|p| crate::harness_part_logic::strip_width(doc, p.id))
            .unwrap_or(ACCESSORY_STEP)
    };
    let last = ms.iter().filter_map(|m| doc.get(*m)).max_by(|a, b| {
        let far = |o: &Object| hd::frame(o).t.dot(along);
        far(a).total_cmp(&far(b))
    });
    let mut at = last.map_or_else(
        || {
            let [x, y, z] = position(st).unwrap_or([0.0; 3]);
            v3(x, y, z)
        },
        |o| hd::frame(o).t,
    );
    let turn = last.map(hd::frame).map(|f| f.q);
    let mut step = width(last.and_then(|o| {
        crate::part_reference::stored(doc, o.text(hd::PART_KEY), o.text(hd::VARIANT_KEY))
    }));
    let mut out = Vec::new();
    let mut work = doc.clone();
    for (h, a, part, t) in parts {
        at = at + along * step;
        step = width(Some(part));
        let (name, counter) = crate::harness_navigator::next_designation(&work, document, t);
        let (id, c) = hd::new_placement(
            document,
            a.text(ac::PART_KEY),
            a.text(ac::VARIANT_KEY),
            t,
            &name,
            [at.x, at.y, at.z],
        );
        let mut cs = vec![c];
        cs.extend(counter);
        if let Some(q) = turn {
            let keys = hd::TRANSFORM_KEYS[3..].iter();
            cs.extend(
                keys.zip([q.w, q.x, q.y, q.z])
                    .map(|(k, v)| Change::set(id, k, Value::Dec(v))),
            );
        }
        cs.extend([
            Change::set(id, ac::HOST_KEY, Value::Text(h.0.to_string())),
            Change::set(id, STRIP_KEY, Value::Text(s.0.to_string())),
            Change::Remove(a.id),
        ]);
        crate::command::apply_raw(&mut work, cs.clone());
        out.extend(cs);
    }
    Ok(out)
}

/// The changes deleting strips `gone`: their members stay, out of any strip.
pub(crate) fn release(doc: &Document, document: ObjectId, gone: &[ObjectId]) -> Vec<Change> {
    gone.iter()
        .filter(|s| doc.get(**s).is_some_and(|o| o.class == CLASS))
        .flat_map(|s| remove(doc, &members(doc, document, *s)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;

    fn fixture() -> (Document, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(root.id);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut p = Object::new(crate::parts::CLASS);
        p.parent = Some(sid);
        p.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text("END".into()));
        p.props
            .insert_raw(hl::TYPE_KEY, 0, Value::Text(ItemType::Part.key().into()));
        doc.insert(p);
        let d = Object::new(crate::harness_project::DOCUMENT_CLASS);
        let document = d.id;
        doc.insert(d);
        (doc, document)
    }

    fn terminal(doc: &mut Document, document: ObjectId, x: f64) -> ObjectId {
        let (id, c) = hd::new_placement(
            document,
            "T",
            "",
            ItemType::Terminal,
            &format!("T{x}"),
            [x, 0.0, 0.0],
        );
        apply_raw(doc, vec![c]);
        id
    }

    #[test]
    fn two_terminals_at_device_position_two_are_reported() {
        let (mut doc, document) = fixture();
        let ts: Vec<ObjectId> = [10.0, 20.0, 30.0]
            .map(|x| terminal(&mut doc, document, x))
            .to_vec();
        let (s, c) = create(&doc, document, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = add(&doc, document, s, &ts).unwrap();
        apply_raw(&mut doc, cs);
        // The first terminal gave the strip its position.
        assert_eq!(position(doc.get(s).unwrap()), Some([10.0, 0.0, 0.0]));
        assert_eq!(terminals(&doc, document, s), ts);
        assert!(duplicate_positions(&doc, document, s).is_empty());
        let c = set_device_position(&doc, ts[2], 2).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert_eq!(
            duplicate_positions(&doc, document, s),
            vec![(2, vec![ts[1], ts[2]])]
        );
        // In one strip only; a non-terminal is refused.
        let (s2, c) = create(&doc, document, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        assert!(add(&doc, document, s2, &[ts[0]]).is_err());
        assert!(add(&doc, document, s2, &[s]).is_err());
    }

    #[test]
    fn the_strip_moves_its_terminals_about_its_position_and_moves_to_their_centre() {
        let (mut doc, document) = fixture();
        let ts: Vec<ObjectId> = [0.0, 20.0]
            .map(|x| terminal(&mut doc, document, x))
            .to_vec();
        let (s, c) = create(&doc, document, Some("X9")).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = add(&doc, document, s, &ts).unwrap();
        apply_raw(&mut doc, cs);
        // A quarter turn about Z through the strip's position, the first terminal's.
        let cs = crate::harness_manipulate::rotate_objects(&doc, document, &[s], 2, 90.0, false)
            .unwrap();
        apply_raw(&mut doc, cs);
        let p = hd::position(doc.get(ts[1]).unwrap());
        assert!(p[0].abs() < 1e-9 && (p[1] - 20.0).abs() < 1e-9, "{p:?}");
        let cs =
            crate::harness_manipulate::move_objects(&doc, document, &[s], [5.0, 0.0, 0.0], false)
                .unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(position(doc.get(s).unwrap()), Some([5.0, 0.0, 0.0]));
        let cs = move_to_center(&doc, document, s).unwrap();
        apply_raw(&mut doc, cs);
        let c = position(doc.get(s).unwrap()).unwrap();
        assert!((c[0] - 5.0).abs() < 1e-9 && (c[1] - 10.0).abs() < 1e-9);
        // Deleting the strip leaves its terminals.
        let cs = crate::harness_delete::delete(&doc, document, &[s]);
        apply_raw(&mut doc, cs);
        assert!(doc.get(ts[0]).is_some_and(|o| o.text(STRIP_KEY).is_empty()));
    }

    #[test]
    fn place_all_puts_the_accessories_in_a_row_after_the_terminals() {
        let (mut doc, document) = fixture();
        let t = terminal(&mut doc, document, 40.0);
        let (s, c) = create(&doc, document, None).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = add(&doc, document, s, &[t]).unwrap();
        apply_raw(&mut doc, cs);
        for host in [s, t] {
            let (_, c) = ac::attach(&doc, document, (host, None), "END", "", "1").unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let cs = place_all_accessories(&doc, document, s).unwrap();
        apply_raw(&mut doc, cs);
        assert!(doc.children(document).all(|o| o.class != ac::CLASS));
        let placed: Vec<&Object> = doc
            .children(document)
            .filter(|o| {
                o.text(STRIP_KEY) == s.0.to_string() && hd::item_type(o) == Some(ItemType::Part)
            })
            .collect();
        assert_eq!(placed.len(), 2);
        let mut xs: Vec<f64> = placed.iter().map(|o| hd::position(o)[0]).collect();
        xs.sort_by(f64::total_cmp);
        assert_eq!(xs, vec![50.0, 60.0]);
    }

    #[test]
    fn a_strip_up_the_wall_takes_its_accessories_on_in_its_sorting() {
        let (mut doc, document) = fixture();
        let sid = doc
            .of_class(crate::parts::DATABASE_CLASS)
            .next()
            .unwrap()
            .id;
        for n in ["C-10", "C-9"] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props
                .insert_raw(hl::TYPE_KEY, 0, Value::Text(ItemType::Part.key().into()));
            doc.insert(p);
        }
        // Two terminals one above the other, turned a quarter about Y.
        let ts = [0.0, 20.0].map(|x| terminal(&mut doc, document, x));
        let (s, c) = create(&doc, document, Some("X9")).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cs = add(&doc, document, s, &ts).unwrap();
        apply_raw(&mut doc, cs);
        let cs = crate::harness_manipulate::rotate_objects(&doc, document, &[s], 1, -90.0, false)
            .unwrap();
        apply_raw(&mut doc, cs);
        for (host, n) in [(ts[0], "C-10"), (ts[1], "END"), (s, "C-9")] {
            let (_, c) = ac::attach(&doc, document, (host, None), n, "", "1").unwrap();
            apply_raw(&mut doc, vec![c]);
        }
        let order = |sorting: Sorting| {
            let mut doc = doc.clone();
            let c = Change::set(s, SORTING_KEY, Value::Text(sorting.key().into()));
            apply_raw(&mut doc, vec![c]);
            let cs = place_all_accessories(&doc, document, s).unwrap();
            apply_raw(&mut doc, cs);
            let mut placed: Vec<(f64, String)> = members(&doc, document, s)
                .iter()
                .filter(|m| !ts.contains(m))
                .map(|m| {
                    let o = doc.get(*m).unwrap();
                    let [x, y, z] = hd::position(o);
                    assert!(x.abs() < 1e-9 && y.abs() < 1e-9, "on the strip's line");
                    let turned = hd::frame(o).q.rotate(v3(1.0, 0.0, 0.0));
                    assert!(
                        (turned.z - 1.0).abs() < 1e-9,
                        "as its terminals: {turned:?}"
                    );
                    (z, o.text(hd::PART_KEY).to_string())
                })
                .collect();
            placed.sort_by(|a, b| a.0.total_cmp(&b.0));
            assert!((placed[0].0 - 30.0).abs() < 1e-9 && (placed[2].0 - 50.0).abs() < 1e-9);
            placed.into_iter().map(|p| p.1).collect::<Vec<_>>()
        };
        assert_eq!(order(Sorting::Terminals), ["C-10", "END", "C-9"]);
        assert_eq!(order(Sorting::PartNumber), ["C-9", "C-10", "END"]);
        // The strip's name goes before its terminals' own, once.
        assert_eq!(designation(&doc, doc.get(ts[0]).unwrap()), "X9:T0");
        let named = Change::set(ts[0], hd::NAME_KEY, Value::Text("X9:1".into()));
        apply_raw(&mut doc, vec![named]);
        assert_eq!(designation(&doc, doc.get(ts[0]).unwrap()), "X9:1");
        let row = crate::harness_tree::Row::Object(ts[1]);
        assert_eq!(crate::harness_tree::label(&doc, row), "X9:T20");
    }
}
