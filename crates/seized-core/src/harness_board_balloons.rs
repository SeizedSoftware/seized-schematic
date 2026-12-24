//! Balloons on nailboards and cable drawings (T10.67, T14.24; spec HDOC-012, HDOC-025,
//! HWS-011, HLIB-076): the item number a part has in the bill of materials, in a box with a
//! line to the part, drawn as the display configuration says.
//!
//! An assembly or device follows its two flags. Broken up in the bill, its parts have the
//! numbers, a group each; drawn by its own symbol, the groups stand there, else at each
//! part's symbol. Neither drawn by its symbol nor broken up, it has none.
//!
//! A balloon is placed by command and is the user's: one deleted stays away until the
//! command is run again, one moved keeps its place against its part. Update draws those on
//! the page again, with the numbers of the day.

use seized_geom::{Point, Shape, pt};

use crate::command::Change;
use crate::harness_board_tables::{self as bt, Numbers};
use crate::harness_callout::{self as co, Style};
use crate::harness_display::DisplaySet;
use crate::harness_drawing_layout::Layout;
use crate::harness_nailboard as nb;
use crate::harness_protection as pr;
use crate::harness_report_cells::{self as cells, Entry};
use crate::harness_report_types as types;
use crate::harness_reports::RowKind;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A balloon's part placement or protection, on each of its elements.
pub const OF_KEY: &str = "harness_board.balloon_of";
/// `dx dy x y`: how far it was moved when the element was drawn, and where that put the
/// element, to tell how far it was moved since.
pub const AT_KEY: &str = "harness_board.balloon_at";

/// A number with the accessories that go with it.
#[derive(Debug, Clone, PartialEq)]
struct Group {
    at: Point,
    /// Empty for a part kept out of bills of materials (HLIB-076).
    number: String,
    /// The accessories' numbers and how many of each.
    accessories: Vec<(String, usize)>,
}

fn stored<'d>(doc: &'d Document, o: &Object) -> Option<&'d Object> {
    let (n, v) = cells::part_of(o);
    crate::part_reference::stored(doc, &n, &v)
}

/// What a balloon can point at on the drawing laid out as `l`, each once: the symbols, the
/// parts on the paths and the protections, with their places.
fn targets(doc: &Document, board: &Object, l: &Layout) -> Vec<(ObjectId, Point)> {
    let mut out: Vec<(ObjectId, Point)> = Vec::new();
    let mut add = |o: ObjectId, at: Point| {
        if !out.iter().any(|(x, _)| *x == o) {
            out.push((o, at));
        }
    };
    for (o, n, _) in &l.symbols {
        add(*o, l.point(*n));
    }
    for (o, n) in &l.marks {
        add(*o, l.point(*n));
    }
    for o in nb::objects(doc, board) {
        if o.class != pr::CLASS {
            continue;
        }
        let covers = pr::covers(o);
        let on = l.segments.iter().find(|s| {
            covers
                .iter()
                .any(|c| c.organizer == s.source && c.index == s.index)
        });
        if let Some(s) = on {
            let (a, b) = (l.point(s.a), l.point(s.b));
            add(o.id, pt((a.x + b.x) / 2.0, (a.y + b.y) / 2.0));
        }
    }
    out
}

/// The groups of `o`'s balloon (HWS-011's table), `at` its place on the drawing.
fn groups(
    doc: &Document,
    board: &Object,
    l: &Layout,
    numbers: &Numbers,
    o: &Object,
    at: Point,
) -> Vec<Group> {
    let of = |e: &Entry| numbers.get(&e.part).unwrap_or_default().to_string();
    let count = |list: Vec<Entry>| {
        let mut out: Vec<(String, usize)> = Vec::new();
        for e in list {
            let n = of(&e);
            if n.is_empty() {
                continue;
            }
            let many = (e.quantity.round() as usize).max(1);
            match out.iter_mut().find(|(x, _)| *x == n) {
                Some((_, c)) => *c += many,
                None => out.push((n, many)),
            }
        }
        out
    };
    let own = || -> Vec<Entry> {
        o.parent
            .map(|d| crate::harness_accessories::of_host(doc, d, o.id))
            .unwrap_or_default()
            .into_iter()
            .map(|a| types::accessory(doc, RowKind::Main, a))
            .collect()
    };
    let number = of(&Entry::of(doc, RowKind::Main, o));
    let part = stored(doc, o).filter(|p| crate::harness_report_types::is_assembly(p));
    let Some(part) = part else {
        return vec![Group {
            at,
            number,
            accessories: count(own()),
        }];
    };
    let inside = crate::harness_report_types::accessories_inside(doc, o);
    match (bt::prefers_symbol(part), types::breaks_up(part)) {
        (true, false) => vec![Group {
            at,
            number,
            accessories: count(own().into_iter().chain(inside).collect()),
        }],
        (false, false) => Vec::new(),
        (prefer, true) => {
            let cable = nb::is_cable_drawing(board);
            // One balloon per object: at its first place, as `targets` has it.
            let end = l.symbols.iter().find(|(x, ..)| *x == o.id);
            let places = end
                .map(|e| crate::harness_drawing::symbol_places(doc, cable, l, *e))
                .unwrap_or_default();
            let mut inside = Some(count(inside));
            types::contents(doc, part, o, RowKind::Main)
                .into_iter()
                .filter(|(i, _)| i.graphical)
                .enumerate()
                .map(|(k, (_, e))| Group {
                    at: match places.iter().find(|p| p.item == Some(k)) {
                        Some(p) if !prefer => p.at,
                        _ => at,
                    },
                    number: of(&e),
                    // The model does not say which part an accessory inside serves.
                    accessories: inside.take().unwrap_or_default(),
                })
                .collect()
        }
    }
}

/// The balloon of `o` drawn, `moved` from where the configuration puts it.
fn draw(
    page: ObjectId,
    o: ObjectId,
    groups: &[Group],
    set: &DisplaySet,
    moved: Point,
) -> Vec<Change> {
    let style = Style::of(set, "balloon");
    let accessory = Style {
        shape: style
            .shape
            .is_some()
            .then(|| set.text("balloon.accessory_box")),
        ..style.clone()
    };
    let (distance, angle) = (
        set.number("balloon.distance"),
        set.number("balloon.angle").to_radians(),
    );
    let out_by = pt(distance * angle.cos(), distance * angle.sin());
    let mut drawn: Vec<Change> = Vec::new();
    let mut stacked: Vec<(Point, f64)> = Vec::new();
    for g in groups {
        let half = style.half(&g.number);
        // Groups at one place stand above each other.
        let up = match stacked.iter_mut().find(|(at, _)| *at == g.at) {
            Some((_, up)) => {
                *up += 2.0 * half.1 + 1.0;
                *up
            }
            None => {
                stacked.push((g.at, 0.0));
                0.0
            }
        };
        let plain = g.at + out_by + pt(0.0, up);
        let to = plain + moved;
        drawn.extend(co::draw(page, Some(g.at), to, &g.number, &style));
        if !set.flag("balloon.show_accessory") {
            continue;
        }
        let mut right = to.x + half.0;
        for (number, many) in &g.accessories {
            let aggregate = set.flag("balloon.aggregate");
            let times = if aggregate { 1 } else { *many };
            for _ in 0..times {
                let h = accessory.half(number);
                let c = pt(right + h.0, to.y);
                right += 2.0 * h.0;
                drawn.extend(co::draw(page, None, c, number, &accessory));
                if aggregate && *many > 1 {
                    let q = Style {
                        shape: None,
                        font: set.number("balloon.quantifier_font").round() as i64,
                        text_color: set.color("balloon.quantifier_color"),
                        angle: set.number("balloon.quantifier_angle"),
                        size: style.size * 0.8,
                        ..style.clone()
                    };
                    let text = format!("{many}x");
                    let w = q.half(&text);
                    let place = set.text("balloon.quantifier_position");
                    let by = match place.as_str() {
                        "Left" => pt(-h.0 - w.0, 0.0),
                        "Above" => pt(0.0, h.1 + w.1),
                        "Below" => pt(0.0, -h.1 - w.1),
                        _ => pt(h.0 + w.0, 0.0),
                    };
                    if place == "Right" {
                        right += 2.0 * w.0;
                    }
                    drawn.extend(co::draw(page, None, c + by, &text, &q));
                }
            }
        }
    }
    if drawn.is_empty() {
        return drawn;
    }
    let mut members = Vec::new();
    let mut out: Vec<Change> = drawn
        .into_iter()
        .map(|c| {
            let Change::Insert(mut e) = c else { return c };
            members.push(e.id);
            e.props.insert_raw(OF_KEY, 0, Value::Text(o.to_string()));
            if let Some(b) = crate::graphics::shape_of(&e).map(Shape::bounds) {
                let text = format!("{} {} {} {}", moved.x, moved.y, b.min.x, b.min.y);
                e.props.insert_raw(AT_KEY, 0, Value::Text(text));
            }
            Change::Insert(e)
        })
        .collect();
    out.extend(crate::groups::group(page, &members, None).1);
    out
}

/// How far the balloon element `e` stands from where the configuration puts it: as far as
/// it was moved when drawn, and by the user since.
fn moved(e: &Object) -> Option<Point> {
    let v: Vec<f64> = e
        .text(AT_KEY)
        .split(' ')
        .filter_map(|x| x.parse().ok())
        .collect();
    let [x, y, at_x, at_y] = v[..] else {
        return None;
    };
    let now = crate::graphics::shape_of(e)?.bounds().min;
    Some(pt(x + now.x - at_x, y + now.y - at_y))
}

/// The balloon elements on `page` by what they are of.
fn on_page(doc: &Document, page: ObjectId) -> Vec<(ObjectId, Vec<&Object>)> {
    let mut out: Vec<(ObjectId, Vec<&Object>)> = Vec::new();
    for e in crate::graphics::elements(doc, page) {
        let Some(o) = ObjectId::parse(e.text(OF_KEY)) else {
            continue;
        };
        match out.iter_mut().find(|(x, _)| *x == o) {
            Some((_, v)) => v.push(e),
            None => out.push((o, vec![e])),
        }
    }
    out
}

/// Balloons (HDOC-025): one beside each object of `board`'s drawing that has none, or only
/// beside those of `only`.
pub fn place(
    doc: &Document,
    board: &Object,
    only: Option<&[ObjectId]>,
) -> Result<Vec<Change>, String> {
    let page = ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or("The nailboard has no page")?;
    let have = on_page(doc, page);
    let l = nb::layout(doc, board);
    let set = crate::harness_display::active(doc, board);
    let numbers = Numbers::of(doc, board);
    Ok(targets(doc, board, &l)
        .into_iter()
        .filter(|(o, _)| !have.iter().any(|(x, _)| x == o))
        .filter(|(o, _)| only.is_none_or(|v| v.contains(o)))
        .filter_map(|(o, at)| Some((doc.get(o)?, at)))
        .flat_map(|(o, at)| {
            let g = groups(doc, board, &l, &numbers, o, at);
            draw(page, o.id, &g, &set, pt(0.0, 0.0))
        })
        .collect())
}

/// Update: the balloons of `page` drawn again at their objects as laid out in `l`, those of
/// objects no longer on the drawing removed.
pub fn refresh(doc: &Document, board: &Object, page: ObjectId, l: &Layout) -> Vec<Change> {
    let have = on_page(doc, page);
    if have.is_empty() {
        return Vec::new();
    }
    let set = crate::harness_display::active(doc, board);
    let numbers = Numbers::of(doc, board);
    let targets = targets(doc, board, l);
    let mut out = Vec::new();
    for (o, elements) in have {
        let mut gone: Vec<ObjectId> = elements.iter().map(|e| e.id).collect();
        gone.extend(elements.iter().filter_map(|e| crate::groups::group_of(e)));
        gone.sort();
        gone.dedup();
        out.extend(gone.into_iter().map(Change::Remove));
        // The box or its text says where the balloon stands; its line may only be bent.
        let by = elements
            .iter()
            .find(|e| e.class == crate::props::class::TEXT)
            .or(elements.first())
            .and_then(|e| moved(e))
            .unwrap_or(pt(0.0, 0.0));
        if let (Some((_, at)), Some(obj)) = (targets.iter().find(|(x, _)| *x == o), doc.get(o)) {
            let g = groups(doc, board, l, &numbers, obj, *at);
            out.extend(draw(page, o, &g, &set, by));
        }
    }
    out
}

/// The texts of the balloon of `o` on `page`, if it has one.
pub fn texts(doc: &Document, page: ObjectId, o: ObjectId) -> Option<Vec<String>> {
    let (_, elements) = on_page(doc, page).into_iter().find(|(x, _)| *x == o)?;
    Some(
        elements
            .into_iter()
            .filter(|e| e.class == crate::props::class::TEXT)
            .map(|e| e.text(crate::text::CONTENT_KEY).to_string())
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_board_tables::tests::{board, update};
    use crate::harness_display::{self as hdi, Setting};

    fn all(doc: &mut Document, n: ObjectId) -> usize {
        let cs = place(doc, doc.get(n).unwrap(), None).unwrap();
        let c = cs.len();
        apply_raw(doc, cs);
        c
    }

    fn with(doc: &mut Document, n: ObjectId, values: &[(&str, Setting)]) {
        let mut set = DisplaySet::new("B");
        for (k, v) in values {
            set.set(k, v.clone()).unwrap();
        }
        let cs = hdi::put(doc, set).unwrap();
        apply_raw(doc, cs);
        let c = hdi::apply(doc, n, "B").unwrap();
        apply_raw(doc, vec![c]);
        update(doc, n);
    }

    #[test]
    fn a_deleted_balloon_returns_with_its_number_and_a_suppressed_part_gets_an_empty_one() {
        // T10.67 AC: a deleted balloon returns with its number when the command is rerun;
        // clearing the BOM flag shows an empty balloon.
        let (mut doc, n, page, [x1, x2, x3]) = board();
        all(&mut doc, n);
        assert_eq!(texts(&doc, page, x1).unwrap(), ["1"]);
        assert_eq!(texts(&doc, page, x2).unwrap(), ["1"]);
        assert!(
            texts(&doc, page, x3).unwrap().is_empty(),
            "kept out of the bill"
        );
        let gone = |doc: &Document| -> Vec<Change> {
            on_page(doc, page)
                .into_iter()
                .filter(|(o, _)| *o == x2)
                .flat_map(|(_, v)| v)
                .map(|e| Change::Remove(e.id))
                .collect()
        };
        let cs = gone(&doc);
        apply_raw(&mut doc, cs);
        // Update leaves a deleted balloon away.
        update(&mut doc, n);
        assert_eq!(texts(&doc, page, x2), None);
        assert_eq!(texts(&doc, page, x1).unwrap(), ["1"]);
        // For selected objects only.
        let cs = place(&doc, doc.get(n).unwrap(), Some(&[x1])).unwrap();
        assert!(cs.is_empty());
        all(&mut doc, n);
        assert_eq!(texts(&doc, page, x2).unwrap(), ["1"]);
        assert_eq!(all(&mut doc, n), 0, "none is missing");
    }

    #[test]
    fn a_moved_balloon_keeps_its_place_against_its_part() {
        let (mut doc, n, page, [x1, ..]) = board();
        all(&mut doc, n);
        let at = |doc: &Document| -> Point {
            let (_, v) = on_page(doc, page)
                .into_iter()
                .find(|(o, _)| *o == x1)
                .unwrap();
            let e = v.into_iter().find(|e| e.class == "text").unwrap();
            crate::graphics::shape_of(e).unwrap().bounds().min
        };
        let before = at(&doc);
        let moves: Vec<Change> = on_page(&doc, page)
            .into_iter()
            .filter(|(o, _)| *o == x1)
            .flat_map(|(_, v)| v)
            .map(|e| {
                let t = seized_geom::Transform::translate(pt(5.0, -30.0));
                let s = crate::graphics::shape_of(e).unwrap().transform(&t);
                Change::set(e.id, crate::graphics::GEOMETRY_KEY, Value::Shape(s))
            })
            .collect();
        apply_raw(&mut doc, moves);
        for _ in 0..2 {
            update(&mut doc, n);
            let d = at(&doc) - before;
            assert!(
                (d.x - 5.0).abs() < 1e-9 && (d.y + 30.0).abs() < 1e-9,
                "{d:?}"
            );
        }
    }

    #[test]
    fn accessories_have_balloons_of_their_own_or_together() {
        // HDOC-012: show accessory, aggregate accessories with a quantifier.
        let (mut doc, n, page, [x1, ..]) = board();
        let ws = doc.get(x1).unwrap().parent.unwrap();
        let h = nb::sources(doc.get(n).unwrap())[0].harness;
        for _ in 0..2 {
            let mut a = Object::new(crate::harness_accessories::CLASS);
            a.parent = Some(ws);
            for (k, v) in [
                (crate::harness_accessories::HOST_KEY, x1.0.to_string()),
                (crate::harness_accessories::PART_KEY, "CAP".to_string()),
                (crate::harness_groups::MEMBER_KEY, h.0.to_string()),
            ] {
                a.props.insert_raw(k, 0, Value::Text(v));
            }
            doc.insert(a);
        }
        with(
            &mut doc,
            n,
            &[("balloon.show_accessory", Setting::Bool(true))],
        );
        all(&mut doc, n);
        assert_eq!(texts(&doc, page, x1).unwrap(), ["1", "2", "2"]);
        with(
            &mut doc,
            n,
            &[
                ("balloon.show_accessory", Setting::Bool(true)),
                ("balloon.aggregate", Setting::Bool(true)),
            ],
        );
        assert_eq!(texts(&doc, page, x1).unwrap(), ["1", "2", "2x"]);
    }

    #[test]
    fn an_assembly_s_two_flags_give_the_four_balloon_outcomes() {
        // HWS-011 AC.
        use crate::harness_library::{self as hl, ItemType};
        use crate::harness_path_parts as pp;
        let (mut doc, n, page, [x1, ..]) = board();
        let store = doc
            .of_class(crate::parts::DATABASE_CLASS)
            .next()
            .unwrap()
            .id;
        // X1 becomes an assembly of two connectors C and D's like, and a cap.
        let c = doc
            .of_class(crate::parts::CLASS)
            .find(|p| p.text(crate::parts::NUMBER_KEY) == "C")
            .unwrap()
            .id;
        apply_raw(
            &mut doc,
            vec![Change::set(
                c,
                hl::TYPE_KEY,
                Value::Text(ItemType::Assembly.key().into()),
            )],
        );
        for number in ["P1", "P2"] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(store);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(number.into()));
            doc.insert(p);
        }
        for (number, graphical) in [("P1", true), ("P2", true), ("CAP", false)] {
            let mut i = Object::new(crate::harness_window3d::CLASS);
            i.parent = Some(c);
            let ins = crate::harness_part_logic::Insert {
                number: number.into(),
                variant: String::new(),
                graphical,
                length: None,
            };
            i.props.insert_raw(
                crate::harness_part_logic::INSERT_KEY,
                0,
                Value::Text(serde_json::to_string(&ins).unwrap()),
            );
            doc.insert(i);
        }
        let flags = |doc: &mut Document, prefer: bool, up: bool| {
            apply_raw(
                doc,
                vec![
                    Change::set(c, pp::PREFER_SYMBOL_KEY, Value::Bool(prefer)),
                    Change::set(c, pp::BREAK_UP_KEY, Value::Bool(up)),
                ],
            );
        };
        with(
            &mut doc,
            n,
            &[("balloon.show_accessory", Setting::Bool(true))],
        );
        all(&mut doc, n);
        // Neither: none on the assembly.
        flags(&mut doc, false, false);
        update(&mut doc, n);
        assert_eq!(texts(&doc, page, x1), None);
        // Its symbol only: one group.
        flags(&mut doc, true, false);
        all(&mut doc, n);
        assert_eq!(
            texts(&doc, page, x1).unwrap().len(),
            1,
            "the cap has no number"
        );
        // Both: a group per part, CAP 1, P1 2 and P2 3 in the bill.
        flags(&mut doc, true, true);
        update(&mut doc, n);
        assert_eq!(texts(&doc, page, x1).unwrap(), ["2", "1", "3"]);
        // Broken up only: the same groups, at the parts' symbols.
        flags(&mut doc, false, true);
        update(&mut doc, n);
        assert_eq!(texts(&doc, page, x1).unwrap(), ["2", "1", "3"]);
    }
}
