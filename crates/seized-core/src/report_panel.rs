//! Panel layout reports (T7.4, ADR-0106; spec GED-082, GED-083, RPT-016): the enclosure
//! legend, each mounting panel's part placements by legend item, and the numbering of the
//! legend items.

use crate::collision3d::LEGEND_KEY;
use crate::command::Change;
use crate::device_tag::Completion;
use crate::form_fill::Record;
use crate::function::{self, Function};
use crate::object::{Document, Object, ObjectId};
use crate::panel_layout as pl;
use crate::placement3d as p3;
use crate::report::Item;
use crate::value::Value;

/// The enclosure legend report type (RPT-016).
pub const ENCLOSURE_LEGEND: &str = "enclosure_legend";
/// A placement's legend item: the short number it shows instead of its DT (GED-082).
pub const LEGEND_ITEM_KEY: &str = "legend_item";
/// On a mounting panel: no window legend is generated for it (GED-082).
pub const SUPPRESS_KEY: &str = "suppress_generation_of_the_enclosure_legend";
/// On a mounting panel: the form of its enclosure legend, overriding the report settings'.
pub const FORM_KEY: &str = "enclosure_legend_form";

/// The legend item of placement `o`, on a mounting panel or in a layout space (P3D-043,
/// where it is a text); none unnumbered.
pub fn legend_item(o: &Object) -> Option<i64> {
    if p3::is_item(o) {
        return o.text(LEGEND_KEY).trim().parse().ok();
    }
    o.get(LEGEND_ITEM_KEY).and_then(Value::as_int)
}

/// The change giving placement `o` legend item `item`, or taking it away.
pub fn set_legend_item(o: &Object, item: Option<i64>) -> Change {
    let (key, value) = if p3::is_item(o) {
        (LEGEND_KEY, item.map(|n| Value::Text(n.to_string())))
    } else {
        (LEGEND_ITEM_KEY, item.map(Value::Int))
    };
    Change::SetProp {
        id: o.id,
        key: key.into(),
        slot: 0,
        value,
    }
}

/// The items of layout space `space` the Edit legend item dialog lists (P3D-043): those with
/// a part or a legend item, by legend item, unnumbered ones last.
pub fn items_of_space(doc: &Document, space: ObjectId) -> Vec<&Object> {
    let mut v: Vec<&Object> = p3::items_in(doc, space)
        .into_iter()
        .filter(|o| {
            legend_item(o).is_some() || !crate::part_reference::references(doc, o.id).is_empty()
        })
        .collect();
    v.sort_by_key(|o| legend_item(o).unwrap_or(i64::MAX));
    v
}

/// Whether mounting panel `o` suppresses its window legend (GED-082).
pub fn suppressed(o: &Object) -> bool {
    o.get(SUPPRESS_KEY).and_then(Value::as_bool) == Some(true)
}

/// The mounting panels of the project, by DT.
pub fn panels<'a>(doc: &'a Document, c: &Completion) -> Vec<&'a Object> {
    let mut v: Vec<&Object> = doc
        .of_class(function::CLASS)
        .filter(|o| pl::is_panel(o))
        .collect();
    v.sort_by(|a, b| {
        let (ta, tb) = (
            Function(a).device_tag(&c.syntax),
            Function(b).device_tag(&c.syntax),
        );
        crate::page::NaturalKey::new(&ta).cmp(&crate::page::NaturalKey::new(&tb))
    });
    v
}

/// The handle of placement `o`: the middle of its rectangle's left edge (GED-074).
fn handle(o: &Object) -> (f64, f64) {
    pl::Body::of(o).map_or((0.0, 0.0), |b| {
        let p = b.handle(pl::Handle::MiddleLeft);
        (p.x, p.y)
    })
}

/// The placements on mounting panel `panel` the enclosure legend lists (GED-082): the
/// counted ones, by legend item, unnumbered ones last in the order of their handles from
/// the top left.
pub fn placements_of<'a>(doc: &'a Document, panel: &Object) -> Vec<&'a Object> {
    let Some(page) = panel.parent else {
        return Vec::new();
    };
    let mut v: Vec<&Object> = doc
        .children(page)
        .filter(|o| pl::is_placement(o) && !pl::is_detailed(o))
        .filter(|o| pl::panel_of(doc, o) == Some(panel.id))
        .collect();
    v.sort_by(|a, b| {
        let (ha, hb) = (handle(a), handle(b));
        legend_item(a)
            .unwrap_or(i64::MAX)
            .cmp(&legend_item(b).unwrap_or(i64::MAX))
            .then(hb.1.total_cmp(&ha.1))
            .then(ha.0.total_cmp(&hb.0))
    });
    v
}

/// The enclosure legend's records (GED-082, RPT-016): per mounting panel, one per
/// placement by legend item, the panel the header. The device a record belongs to is its
/// panel, so manual selection picks panels (RPT-026), and each panel starts a page.
/// Assemblies and modules `break_up` breaks up have a record per single part (GED-082),
/// under the placement's legend item.
pub fn records<'a>(
    doc: &'a Document,
    c: &Completion,
    break_up: &crate::report::BreakUp,
) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for panel in panels(doc, c) {
        let name = Function(panel).device_tag(&c.syntax);
        let (panel_refs, panel_parts) = crate::report::parts_of(doc, panel);
        let (identifiers, placement, output_group) = crate::report::sorting_of(doc, panel);
        for (k, o) in placements_of(doc, panel).into_iter().enumerate() {
            let mut r = Record::with("record", o);
            r.objects.insert("part_placement".into(), vec![o]);
            let (refs, parts) = crate::report::parts_of(doc, o);
            r.objects.insert("part_reference".into(), refs);
            let parts: Vec<&Object> = parts.into_iter().map(|(_, p)| p).collect();
            // The single parts of what is broken up, each with the position naming it.
            let single: Vec<(Option<&Object>, &Object)> =
                parts.iter().flat_map(|p| break_up.expand(doc, p)).collect();
            r.objects.insert("part".into(), parts);
            let device = pl::main_function_of(doc, c, o.id).and_then(|id| doc.get(id));
            r.objects.insert("device".into(), vec![device.unwrap_or(o)]);
            r.objects.insert("mounting_panel".into(), vec![panel]);
            r.objects
                .insert("mounting_panel_part_reference".into(), panel_refs.clone());
            r.objects.insert(
                "mounting_panel_part".into(),
                panel_parts.iter().map(|(_, p)| *p).collect(),
            );
            r.header = Some(panel);
            r.group = name.clone();
            r.device = name.clone();
            r.name = name.clone();
            r.page_break = name.clone();
            let own = panel.text(FORM_KEY);
            r.form = (!own.is_empty()).then(|| own.to_string());
            let lines = if single.iter().any(|(position, _)| position.is_some()) {
                single
                    .into_iter()
                    .map(|(position, part)| {
                        let mut line = r.clone();
                        line.objects.insert("part".into(), vec![part]);
                        if let Some(p) = position {
                            line.objects.insert("record".into(), vec![p]);
                        }
                        line
                    })
                    .collect()
            } else {
                vec![r]
            };
            for (n, mut line) in lines.into_iter().enumerate() {
                line.sort_keys = vec![name.clone(), format!("{k:08}"), format!("{n:04}")];
                out.push(Item {
                    record: line,
                    identifiers: identifiers.clone(),
                    placement: placement.clone(),
                    output_group: output_group.clone(),
                    ends: Vec::new(),
                });
            }
        }
    }
    out.extend(view_records(doc));
    out
}

/// The enclosure legends of model views (P3D-055): one per view not suppressing it, listing
/// the items the view shows by legend item, the view the header and page break.
fn view_records(doc: &Document) -> Vec<Item<'_>> {
    use crate::model_view as mv;
    let mut out = Vec::new();
    // A drilling view's legend is the cut-out legend (MFG-018).
    for view in mv::views(doc)
        .into_iter()
        .filter(|v| !crate::drilling_view::is(v))
    {
        if matches!(view.get(mv::SUPPRESS_LEGEND_KEY), Some(Value::Bool(true))) {
            continue;
        }
        let name = format!("{} {}", "Model view", view.text(mv::NAME_KEY));
        let mut items = mv::shown(doc, view);
        items.sort_by_key(|o| legend_item(o).unwrap_or(i64::MAX));
        for (k, o) in items.into_iter().enumerate() {
            let mut r = Record::with("record", o);
            r.objects.insert("part_placement".into(), vec![o]);
            let (refs, parts) = crate::report::parts_of(doc, o);
            r.objects.insert("part_reference".into(), refs);
            r.objects
                .insert("part".into(), parts.into_iter().map(|(_, p)| p).collect());
            r.objects.insert("device".into(), vec![o]);
            r.objects.insert("3d_model_view".into(), vec![view]);
            r.header = Some(view);
            r.form = mv::legend_form(view);
            r.group = name.clone();
            r.device = name.clone();
            r.name = crate::devices3d::label(doc, o);
            r.page_break = name.clone();
            r.sort_keys = vec![name.clone(), format!("{k:08}")];
            out.push(crate::report::plain(r));
        }
    }
    out
}

/// The report types that are wiring diagrams on a mounting panel (GED-085, RPT-026):
/// device, terminal and pin connection diagrams, each listing its devices in panel order.
pub const WIRING_TYPES: [&str; 3] = [
    crate::report_connections::DEVICE_CONNECTION_DIAGRAM,
    crate::report_terminals::TERMINAL_CONNECTION_DIAGRAM,
    crate::report_terminals::PIN_CONNECTION_DIAGRAM,
];

/// The mounting-panel selection of a wiring diagram (GED-085, RPT-026): of `devices`, the
/// names the report lists, those placed on `panel`, in panel order (the legend's order;
/// coordinates and sizes do not matter otherwise). A terminal connection diagram's names
/// are strips and a pin connection diagram's plugs, so only those are offered. With
/// `hide_reported`, a device with a device box of its DT has been reported and is left
/// out.
pub fn panel_sequence(
    doc: &Document,
    c: &Completion,
    panel: &Object,
    devices: &[String],
    hide_reported: bool,
) -> Vec<String> {
    let boxed: Vec<String> = if hide_reported {
        doc.of_class(function::CLASS)
            .filter(|o| crate::boxes::is_device_box(o))
            .flat_map(|o| {
                [
                    Function(o).device_tag(&c.syntax),
                    crate::device_tag::shown(doc, o, c),
                ]
            })
            .collect()
    } else {
        Vec::new()
    };
    let mut out: Vec<String> = Vec::new();
    for o in placements_of(doc, panel) {
        let names = [
            Function(o).device_tag(&c.syntax),
            crate::device_tag::shown(doc, o, c),
        ];
        let Some(name) = devices.iter().find(|d| names.contains(d)) else {
            continue;
        };
        if !out.contains(name) && !boxed.contains(name) {
            out.push(name.clone());
        }
    }
    out
}

crate::format::choice_enum!(
    /// The numbering direction of legend items (GED-083).
    NumberingDirection {
        Given = 0 => "Given sequence",
        Horizontal = 1 => "Horizontal",
        Vertical = 2 => "Vertical",
        Automatic = 3 => "Automatic",
    }
);

impl NumberingDirection {
    /// The directions for placements on a panel, or for items of a layout space (`space`),
    /// which lie on several surfaces and so have no common left or top (GED-083).
    pub fn offered(space: bool) -> &'static [NumberingDirection] {
        use NumberingDirection::{Automatic, Given, Horizontal, Vertical};
        if space {
            &[Given, Automatic]
        } else {
            &[Given, Horizontal, Vertical]
        }
    }
}

/// How legend items are numbered (GED-083).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Numbering {
    pub start: i64,
    pub increment: i64,
    pub direction: NumberingDirection,
    /// Identical devices (equal parts) share one number.
    pub same_for_identical: bool,
}

impl Default for Numbering {
    fn default() -> Numbering {
        Numbering {
            start: 1,
            increment: 1,
            direction: NumberingDirection::Given,
            same_for_identical: false,
        }
    }
}

/// The parts of placement `o`, by number and variant, sorted: what makes devices identical.
fn identity(doc: &Document, o: &Object) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> = crate::part_reference::references(doc, o.id)
        .into_iter()
        .map(|r| {
            (
                r.text(crate::part_reference::NUMBER_KEY).to_string(),
                r.text(crate::part_reference::VARIANT_KEY).to_string(),
            )
        })
        .collect();
    v.sort();
    v
}

/// The changes numbering the legend items of `placements` (GED-083): in the given order,
/// or by the position of their handles: horizontal left to right (equal ones from the
/// top); vertical top to bottom (equal ones from the left). With `same_for_identical`, a placement
/// whose parts equal an earlier one's takes its number; a placement without parts is never
/// identical to another.
pub fn number(doc: &Document, placements: &[ObjectId], n: &Numbering) -> Vec<Change> {
    numbers(doc, placements, n)
        .into_iter()
        .filter_map(|(id, item)| Some((doc.get(id)?, item)))
        .filter(|(o, item)| legend_item(o) != Some(*item))
        .map(|(o, item)| set_legend_item(o, Some(item)))
        .collect()
}

/// Where item `o` of a layout space comes in the automatic order (GED-083): the category
/// and group of its function definition as the library lists them, then its place, from the
/// top down, from the left, from the front.
fn automatic_key(doc: &Document, o: &Object) -> (usize, usize, [f64; 3]) {
    let lib = crate::function_definitions::library();
    let first = |levels: usize| {
        let path = &Function(o).definition()?.path;
        lib.definitions
            .iter()
            .position(|d| d.path[..levels] == path[..levels])
    };
    let t = p3::world(doc, o).translation;
    (
        first(3).unwrap_or(usize::MAX),
        first(4).unwrap_or(usize::MAX),
        [-t.z, t.x, t.y],
    )
}

/// The legend items [`number`] gives `placements`, each with its placement, in numbering
/// order: what the Edit legend item dialog shows before it applies them.
pub fn numbers(doc: &Document, placements: &[ObjectId], n: &Numbering) -> Vec<(ObjectId, i64)> {
    let mut v: Vec<&Object> = placements.iter().filter_map(|id| doc.get(*id)).collect();
    match n.direction {
        NumberingDirection::Given => {}
        NumberingDirection::Horizontal => v.sort_by(|a, b| {
            let (ha, hb) = (handle(a), handle(b));
            ha.0.total_cmp(&hb.0).then(hb.1.total_cmp(&ha.1))
        }),
        NumberingDirection::Vertical => v.sort_by(|a, b| {
            let (ha, hb) = (handle(a), handle(b));
            hb.1.total_cmp(&ha.1).then(ha.0.total_cmp(&hb.0))
        }),
        NumberingDirection::Automatic => {
            let mut keyed: Vec<_> = v.iter().map(|o| (automatic_key(doc, o), *o)).collect();
            keyed.sort_by(|((ca, ga, a), _), ((cb, gb, b), _)| {
                (ca, ga)
                    .cmp(&(cb, gb))
                    .then(a[0].total_cmp(&b[0]))
                    .then(a[1].total_cmp(&b[1]))
                    .then(a[2].total_cmp(&b[2]))
            });
            v = keyed.into_iter().map(|(_, o)| o).collect();
        }
    }
    let mut next = n.start;
    let mut given: Vec<(Vec<(String, String)>, i64)> = Vec::new();
    let mut out = Vec::new();
    for o in v {
        let key = identity(doc, o);
        let shared = (n.same_for_identical && !key.is_empty())
            .then(|| given.iter().find(|(k, _)| *k == key).map(|(_, x)| *x))
            .flatten();
        let item = match shared {
            Some(x) => x,
            None => {
                let x = next;
                next += n.increment;
                given.push((key, x));
                x
            }
        };
        out.push((o.id, item));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Session;
    use crate::identifier::Block;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::{Point, Rect};

    struct Fixture {
        s: Session,
        page: ObjectId,
        c: Completion,
    }

    fn fixture() -> Fixture {
        let root = Object::new(class::PROJECT);
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root.id);
        page.props
            .insert_raw("page_type", 0, Value::Text("panel_layout".into()));
        let id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        Fixture {
            s,
            page: id,
            c: Completion::default(),
        }
    }

    fn part(number: &str) -> Object {
        let mut o = Object::new(crate::parts::CLASS);
        o.props
            .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(number.into()));
        o.props
            .insert_raw(crate::part_data::WIDTH_KEY, 0, Value::Dec(20.0));
        o.props
            .insert_raw(crate::part_data::HEIGHT_KEY, 0, Value::Dec(20.0));
        o
    }

    fn tag(dt: &str) -> Vec<(Block, String)> {
        vec![(Block::Device, dt.into())]
    }

    impl Fixture {
        fn panel(&mut self, dt: &str, x0: f64) -> ObjectId {
            let r = Rect::from_corners(Point::new(x0, 0.0), Point::new(x0 + 200.0, 200.0));
            let (id, ch) = pl::new_panel(&self.s.doc, self.page, r, &tag(dt), &self.c).unwrap();
            self.s.commit("t", ch).unwrap();
            id
        }

        fn place(&mut self, p: &Object, dt: &str, x: f64, y: f64) -> ObjectId {
            let (id, ch) = pl::place(
                &self.s.doc,
                self.page,
                Point::new(x, y),
                &pl::Item::new(p, tag(dt)),
                &pl::Placing::default(),
                &self.c,
            )
            .unwrap();
            self.s.commit("t", ch).unwrap();
            id
        }
    }

    #[test]
    fn horizontal_numbering_gives_the_left_most_item_1() {
        // GED-083 acceptance: start 1, increment 1, horizontal: the left-most is 1.
        let mut f = fixture();
        let panel = f.panel("MP1", 0.0);
        let (a, b) = (part("A"), part("B"));
        let k1 = f.place(&a, "K1", 120.0, 150.0);
        let k2 = f.place(&a, "K2", 10.0, 50.0);
        let k3 = f.place(&b, "K3", 60.0, 150.0);
        let ids: Vec<ObjectId> = placements_of(&f.s.doc, f.s.doc.get(panel).unwrap())
            .iter()
            .map(|o| o.id)
            .collect();
        assert_eq!(ids.len(), 3);
        let n = Numbering {
            direction: NumberingDirection::Horizontal,
            ..Numbering::default()
        };
        let ch = number(&f.s.doc, &ids, &n);
        f.s.commit("n", ch).unwrap();
        let item = |id| legend_item(f.s.doc.get(id).unwrap());
        assert_eq!((item(k2), item(k3), item(k1)), (Some(1), Some(2), Some(3)));
        // Vertical: the top row first, left to right; identical devices share a number.
        let n = Numbering {
            direction: NumberingDirection::Vertical,
            start: 10,
            increment: 5,
            same_for_identical: true,
        };
        let ch = number(&f.s.doc, &ids, &n);
        f.s.commit("n", ch).unwrap();
        let item = |id| legend_item(f.s.doc.get(id).unwrap());
        assert_eq!(
            (item(k3), item(k1), item(k2)),
            (Some(10), Some(15), Some(15))
        );
        // The given sequence: as listed.
        let ch = number(&f.s.doc, &[k1, k2, k3], &Numbering::default());
        f.s.commit("n", ch).unwrap();
        let item = |id| legend_item(f.s.doc.get(id).unwrap());
        assert_eq!((item(k1), item(k2), item(k3)), (Some(1), Some(2), Some(3)));
    }

    #[test]
    fn the_legend_lists_each_panel_by_legend_item() {
        // GED-082, RPT-016: per panel its placements by legend item, the panel the device
        // manual selection picks.
        let mut f = fixture();
        let p1 = f.panel("MP1", 0.0);
        f.panel("MP2", 300.0);
        let a = part("A");
        let k1 = f.place(&a, "K1", 10.0, 100.0);
        let k2 = f.place(&a, "K2", 50.0, 100.0);
        f.place(&a, "K3", 310.0, 100.0);
        f.s.commit(
            "n",
            vec![
                Change::set(k1, LEGEND_ITEM_KEY, Value::Int(2)),
                Change::set(k2, LEGEND_ITEM_KEY, Value::Int(1)),
            ],
        )
        .unwrap();
        let items = records(&f.s.doc, &f.c, &crate::report::BreakUp::NONE);
        let rows: Vec<(String, ObjectId)> = items
            .iter()
            .map(|i| (i.record.device.clone(), i.record.objects["record"][0].id))
            .collect();
        assert_eq!(rows.len(), 3);
        assert_eq!(
            &rows[..2],
            &[("-MP1".to_string(), k2), ("-MP1".to_string(), k1)]
        );
        assert_eq!(rows[2].0, "-MP2");
        assert_eq!(items[0].record.header.map(|h| h.id), Some(p1));
        assert!(crate::report::RESOLVED_TYPES.contains(&ENCLOSURE_LEGEND));
    }

    #[test]
    fn an_assembly_on_a_panel_is_listed_by_its_single_parts_on_request() {
        // GED-082: broken up as the parts list's setting says, every line under the
        // placement's legend item; each line counts one towards the total amount.
        use crate::part_structure::{POS_PART_KEY, POSITIONS, Setting};
        let mut f = fixture();
        f.panel("MP1", 0.0);
        let mut central = Document::new();
        let db = crate::parts::new_database("C");
        let db_id = db.id;
        central.insert(db);
        let mut assembly = None;
        for number in ["ASM", "P1", "P2"] {
            let mut p = part(number);
            p.parent = Some(db_id);
            if number == "ASM" {
                let kind = crate::format::Choice::code(crate::parts::RecordType::Assembly);
                p.props
                    .insert_raw(crate::parts::RECORD_TYPE_KEY, 0, Value::Int(kind));
                assembly = Some(p.clone());
            }
            central.insert(p);
        }
        let assembly = assembly.unwrap();
        for child in ["P1", "P2"] {
            let fields = [(POS_PART_KEY, Value::Text(child.into()))];
            let (_, c) = POSITIONS.add(&central, assembly.id, &fields);
            let Change::Insert(o) = c else { panic!() };
            central.insert(o);
        }
        let all: Vec<(String, String)> = ["ASM", "P1", "P2"]
            .map(|n| (n.to_string(), String::new()))
            .to_vec();
        let stored = crate::part_reference::store_parts(&f.s.doc, &central, &all).unwrap();
        f.s.commit("parts", stored).unwrap();
        let k1 = f.place(&assembly, "K1", 10.0, 100.0);
        let lines = |f: &Fixture, layer| {
            let break_up = crate::report::BreakUp {
                key: crate::part_structure::BREAK_UP_KEYS[0],
                layer: Some(layer),
            };
            records(&f.s.doc, &f.c, &break_up)
                .into_iter()
                .map(|i| {
                    let r = &i.record.objects;
                    assert_eq!(r["part_placement"][0].id, k1);
                    let count = r["part_reference"][0].get(crate::part_reference::COUNT_KEY);
                    assert_eq!(count, Some(&Value::Int(1)));
                    r["part"][0].text(crate::parts::NUMBER_KEY).to_string()
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(lines(&f, Setting::No), ["ASM"]);
        assert_eq!(lines(&f, Setting::Yes(1)), ["P1", "P2"]);
    }

    #[test]
    fn a_page_with_two_model_views_gives_two_legends_and_one_when_suppressed() {
        // P3D-055 AC.
        use crate::command::{Change, Session};
        use crate::model_view as mv;
        use crate::props::{PropertyRegistry, class};
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        let page_id = page.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root), Change::Insert(page)])
            .unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut store = |_m: &seized_geom::model3d::Model| Ok("0".repeat(64));
        for x in [0.0, 1000.0] {
            let (_, c) = crate::mechanics3d::mounting_panel(
                &s.doc,
                &[],
                space,
                &seized_geom::model3d::Rigid {
                    translation: seized_geom::view3d::v3(x, 0.0, 0.0),
                    rotation: seized_geom::model3d::Quat::IDENTITY,
                },
                (600.0, 800.0, 3.0),
                &mut store,
            )
            .unwrap();
            s.commit("panel", c).unwrap();
        }
        let frame = |x: f64| seized_geom::Rect {
            min: seized_geom::pt(x, 0.0),
            max: seized_geom::pt(x + 100.0, 100.0),
        };
        let mut views = Vec::new();
        for x in [0.0, 200.0] {
            let (v, c) = mv::new(&s.doc, page_id, frame(x), &mv::Settings::new(space));
            s.commit("view", vec![c]).unwrap();
            views.push(v);
        }
        let legends = |s: &Session| {
            let mut v: Vec<String> = view_records(&s.doc)
                .into_iter()
                .map(|i| i.record.page_break)
                .collect();
            v.dedup();
            v
        };
        assert_eq!(legends(&s).len(), 2);
        s.commit(
            "suppress",
            vec![Change::set(
                views[1],
                mv::SUPPRESS_LEGEND_KEY,
                Value::Bool(true),
            )],
        )
        .unwrap();
        assert_eq!(legends(&s), ["Model view 1"]);
        // Each lists what its view shows: the two panels.
        assert_eq!(view_records(&s.doc).len(), 2);
    }
}
