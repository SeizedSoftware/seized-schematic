//! A wire harness with every kind of object a nailboard and a cable drawing show (T14.24):
//! what their tests, here and in the app, are drawn from.

use seized_geom::harness_path::Interpolation;
use seized_geom::{Shape, pt};

use crate::command::{Change, apply_raw};
use crate::harness_cable::{self as hc, Node};
use crate::harness_doc as hd;
use crate::harness_groups as hg;
use crate::harness_library::{self as hl, ItemType};
use crate::harness_nailboard::{self as nb, Source};
use crate::harness_paths::{self as hpa, Draft, End, PathKind};
use crate::harness_pins as pn;
use crate::harness_project::{self as hpj, DocKind};
use crate::object::{Document, Object, ObjectId};
use crate::props::class;
use crate::value::Value;

/// The sample's objects a test asks for.
pub struct Sample {
    pub doc: Document,
    pub workspace: ObjectId,
    pub harness: ObjectId,
    pub unit: ObjectId,
    /// X1, X2 and X3 at the ends of the bundles, X4 at the cable's far end.
    pub connectors: [ObjectId; 4],
    /// The trunk and its branch.
    pub bundles: [ObjectId; 2],
    pub cable: ObjectId,
    pub wires: Vec<ObjectId>,
    pub tie: ObjectId,
    pub label: ObjectId,
    pub splice: ObjectId,
    pub protection: ObjectId,
    pub looped: ObjectId,
}

fn part(doc: &mut Document, store: ObjectId, number: &str, t: ItemType) -> ObjectId {
    let mut p = Object::new(crate::parts::CLASS);
    p.parent = Some(store);
    p.props
        .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(number.into()));
    p.props
        .insert_raw(hl::TYPE_KEY, 0, Value::Text(t.key().into()));
    let id = p.id;
    doc.insert(p);
    id
}

/// `count` pins of part `part`, `pitch` apart.
fn pins(doc: &mut Document, part: ObjectId, count: usize, pitch: f64) -> Vec<ObjectId> {
    (0..count)
        .map(|k| {
            let mut p = Object::new(pn::PIN_CLASS);
            p.parent = Some(part);
            p.props
                .insert_raw(pn::DESIGNATION_KEY, 0, Value::Text((k + 1).to_string()));
            p.props
                .insert_raw(pn::Y_KEY, 0, Value::Dec(k as f64 * pitch));
            let id = p.id;
            doc.insert(p);
            id
        })
        .collect()
}

/// A 2D window of part `part` with `shapes`, the wire coming in at its origin.
fn window(doc: &mut Document, part: ObjectId, shapes: Vec<Shape>) {
    let (w, c) = crate::harness_window2d::add_window(doc, part);
    apply_raw(doc, vec![c]);
    for key in [
        crate::harness_window2d::CP_X_KEY,
        crate::harness_window2d::CP_Y_KEY,
    ] {
        apply_raw(doc, vec![Change::set(w, key, Value::Dec(0.0))]);
    }
    for s in shapes {
        let (_, c) = crate::graphics::new_element(w, s);
        apply_raw(doc, vec![c]);
    }
}

/// A new document of `kind`.
fn document(doc: &mut Document, kind: DocKind) -> ObjectId {
    let mut d = Object::new(hpj::DOCUMENT_CLASS);
    d.props
        .insert_raw(hpj::KIND_KEY, 0, Value::Text(kind.key().into()));
    let id = d.id;
    doc.insert(d);
    id
}

fn path(
    doc: &mut Document,
    ws: ObjectId,
    kind: PathKind,
    points: Vec<[f64; 3]>,
    ends: [End; 2],
) -> ObjectId {
    let mut d = Draft::new(kind, Interpolation::RoundedCorners);
    d.start = Some(ends[0]);
    d.points = points;
    let (p, cs) = hpa::finish(doc, ws, &d, ends[1], None).expect("a path");
    apply_raw(doc, cs);
    p
}

/// Adds the sample to `doc`, under its project root and parts store, made when missing.
pub fn build(mut doc: Document) -> Sample {
    let root = doc
        .of_class(class::PROJECT)
        .find(|o| o.parent.is_none())
        .map(|o| o.id);
    let root = match root {
        Some(id) => id,
        None => {
            let o = Object::new(class::PROJECT);
            let id = o.id;
            doc.insert(o);
            id
        }
    };
    let store = crate::part_reference::store(&doc).map(|o| o.id);
    let store = match store {
        Some(id) => id,
        None => {
            let mut o = Object::new(crate::parts::DATABASE_CLASS);
            o.parent = Some(root);
            let id = o.id;
            doc.insert(o);
            id
        }
    };
    let set = |doc: &mut Document, id, k: &str, v| apply_raw(doc, vec![Change::set(id, k, v)]);
    // Parts.
    let six = part(&mut doc, store, "CON-6", ItemType::Connector);
    set(&mut doc, six, "part.depth", Value::Dec(30.0));
    let six_pins = pins(&mut doc, six, 6, 0.0);
    let mut housing = vec![
        Shape::rect(pt(0.0, -14.0), pt(24.0, 14.0)),
        Shape::rect(pt(24.0, -10.0), pt(30.0, 10.0)),
    ];
    housing.extend((0..6).map(|k| Shape::Circle {
        center: pt(6.0 + 6.0 * f64::from(k % 3), if k < 3 { 5.0 } else { -5.0 }),
        radius: 1.5,
    }));
    window(&mut doc, six, housing);
    let two = part(&mut doc, store, "CON-2", ItemType::Connector);
    set(&mut doc, two, "part.depth", Value::Dec(18.0));
    let two_pins = pins(&mut doc, two, 2, 0.0);
    window(
        &mut doc,
        two,
        vec![
            Shape::rect(pt(0.0, -6.0), pt(18.0, 6.0)),
            Shape::Line {
                a: pt(12.0, -6.0),
                b: pt(12.0, 6.0),
            },
        ],
    );
    let splice_part = part(&mut doc, store, "SPL-1", ItemType::Splice);
    pins(&mut doc, splice_part, 2, 0.0);
    let tie_part = part(&mut doc, store, "TIE-100", ItemType::CableTie);
    let label_part = part(&mut doc, store, "LAB-20", ItemType::Label);
    set(
        &mut doc,
        label_part,
        crate::harness_special::LABEL_TEXT_KEY,
        Value::Text("$NAME$".into()),
    );
    let tape = part(&mut doc, store, "TAPE-19", ItemType::WrapTape);
    let hatch = crate::harness_style::Hatch {
        first: Some(crate::harness_style::HatchLine {
            angle: 60.0,
            distance: 6.0,
            thickness: 0.18,
            offset: 0.0,
        }),
        ..Default::default()
    };
    let shrink = part(&mut doc, store, "SHR-6", ItemType::ShrinkTubing);
    let cable_part = part(&mut doc, store, "CAB-2X", ItemType::Cable);
    let mut above = cable_part;
    for (kind, name) in [
        (Node::Insulator, "Jacket"),
        (Node::Shield, "Shield"),
        (Node::Twisted, "Pair"),
    ] {
        let (id, c) = hc::add_node(&doc, cable_part, above, kind, name).expect("a node");
        apply_raw(&mut doc, vec![c]);
        above = id;
    }
    for (name, color) in [("Core 1", "BN"), ("Core 2", "WH")] {
        let (id, c) = hc::add_node(&doc, cable_part, above, Node::Wire, name).expect("a core");
        apply_raw(&mut doc, vec![c]);
        set(&mut doc, id, hc::NODE_COLOR_KEY, Value::Text(color.into()));
        set(&mut doc, id, hc::NODE_DIAMETER_KEY, Value::Dec(1.4));
    }
    // The workspace: X1 and X2 on the trunk's ends, X3 on its branch, X4 on the cable.
    let ws = document(&mut doc, DocKind::Workspace);
    let (harness, c) = hg::create(&doc, ws, Some("WH1")).expect("a harness");
    apply_raw(&mut doc, vec![c]);
    let mut connectors = Vec::new();
    for (n, number, at) in [
        ("X1", "CON-6", [0.0, 0.0, 0.0]),
        ("X2", "CON-6", [700.0, 180.0, 0.0]),
        ("X3", "CON-2", [400.0, -260.0, 0.0]),
        ("X4", "CON-2", [1000.0, 340.0, 0.0]),
    ] {
        let (id, c) = hd::new_placement(ws, number, "", ItemType::Connector, n, at);
        apply_raw(&mut doc, vec![c]);
        connectors.push(id);
    }
    let trunk = path(
        &mut doc,
        ws,
        PathKind::Bundle,
        vec![[400.0, 0.0, 0.0], [540.0, 60.0, 0.0]],
        [End::Free([60.0, 0.0, 0.0]), End::Free([640.0, 160.0, 0.0])],
    );
    let branch = path(
        &mut doc,
        ws,
        PathKind::Bundle,
        vec![[400.0, -120.0, 0.0]],
        [
            End::Free([400.0, 0.0, 0.0]),
            End::Free([400.0, -200.0, 0.0]),
        ],
    );
    for (b, name, d) in [(trunk, "B1", 9.0), (branch, "B2", 5.0)] {
        set(&mut doc, b, hd::NAME_KEY, Value::Text(name.into()));
        set(&mut doc, b, hpa::DIAMETER_KEY, Value::Dec(d));
        set(&mut doc, b, hpa::RADIUS_KEY, Value::Dec(30.0));
    }
    let mut wires = Vec::new();
    for (k, (from, to, color)) in [
        ((0, 0), (1, 0), "RD"),
        ((0, 1), (1, 1), "BU"),
        ((0, 2), (1, 2), "GN"),
        ((0, 3), (2, 0), "BK"),
        ((0, 4), (2, 1), "YE"),
    ]
    .into_iter()
    .enumerate()
    {
        let end = |(c, p): (usize, usize)| End::Pin {
            placement: connectors[c],
            pin: if c < 2 { six_pins[p] } else { two_pins[p] },
        };
        let w = path(
            &mut doc,
            ws,
            PathKind::Wire,
            Vec::new(),
            [end(from), end(to)],
        );
        set(
            &mut doc,
            w,
            hd::NAME_KEY,
            Value::Text(format!("W{}", k + 1)),
        );
        set(&mut doc, w, hpa::COLOR_KEY, Value::Text(color.into()));
        let into = crate::harness_routing::Targets {
            into_bundles: true,
            ..Default::default()
        };
        let cs = crate::harness_routing::auto_route(&doc, ws, w, &into).expect("a route");
        apply_raw(&mut doc, cs);
        wires.push(w);
    }
    // W4's end at X3 coated, on the stripped length.
    set(
        &mut doc,
        wires[3],
        crate::harness_connections::COATING_KEYS[1],
        Value::Bool(true),
    );
    set(
        &mut doc,
        wires[3],
        crate::harness_connections::COATING_LENGTH_KEYS[1],
        Value::Dec(8.0),
    );
    let cable_ends = [([720.0, 190.0, 0.0], 1), ([980.0, 330.0, 0.0], 3)];
    let (cable, cs) = crate::harness_cable_place::place(
        &doc,
        ws,
        "CAB-2X",
        "",
        End::Free(cable_ends[0].0),
        &[[860.0, 190.0, 0.0]],
        End::Free(cable_ends[1].0),
        false,
    )
    .expect("a cable");
    apply_raw(&mut doc, cs);
    set(&mut doc, cable, hd::NAME_KEY, Value::Text("C1".into()));
    set(&mut doc, cable, hpa::COLOR_KEY, Value::Text("GY".into()));
    let cores: Vec<ObjectId> = doc
        .children(ws)
        .filter(|o| o.text(hd::NAME_KEY).starts_with("Core"))
        .map(|o| o.id)
        .collect();
    for (k, w) in cores.into_iter().enumerate() {
        for (side, pins, at) in [
            (hpa::EndSide::A, [six_pins[4], six_pins[5]], connectors[1]),
            (hpa::EndSide::B, [two_pins[0], two_pins[1]], connectors[3]),
        ] {
            let cs = hpa::end_changes(
                w,
                side,
                End::Pin {
                    placement: at,
                    pin: pins[k % 2],
                },
            );
            apply_raw(&mut doc, cs);
        }
        wires.push(w);
    }
    // What sits on the paths.
    let own = |doc: &Document, p| doc.get(p).expect("the part").clone();
    let tie_of = own(&doc, tie_part);
    let (tie, cs) = crate::harness_ties::place(&doc, ws, &tie_of, trunk, 90.0).expect("a tie");
    apply_raw(&mut doc, cs);
    let label_of = own(&doc, label_part);
    let (label, cs) =
        crate::harness_ties::place(&doc, ws, &label_of, trunk, 240.0).expect("a label");
    apply_raw(&mut doc, cs);
    let point = hpa::control_points(&doc, branch)[0].id;
    let splice_of = own(&doc, splice_part);
    let (splice, cs) = crate::harness_path_parts::place_on_path(&doc, ws, &splice_of, point, None)
        .expect("a splice");
    apply_raw(&mut doc, cs);
    let bend = hpa::control_points(&doc, trunk)[1].id;
    let (looped, c) = crate::harness_loops::add(&doc, ws, bend, 25.0, 2).expect("a loop");
    apply_raw(&mut doc, vec![c]);
    let tape_of = own(&doc, tape);
    let (protection, c) =
        crate::harness_protection::place(&doc, ws, &tape_of, branch).expect("a protection");
    apply_raw(&mut doc, vec![c]);
    set(&mut doc, protection, hd::NAME_KEY, Value::Text("P1".into()));
    set(
        &mut doc,
        protection,
        crate::harness_style::OWN_HATCH_KEY,
        Value::Text(serde_json::to_string(&hatch).expect("a hatch")),
    );
    let shrink_of = own(&doc, shrink);
    let (_, c) = crate::harness_protection::attach_shrink(
        &doc,
        ws,
        connectors[2],
        &shrink_of,
        crate::harness_protection::Shrink {
            length: 25.0,
            overlapping: true,
            outer: 12.0,
            inner: 6.0,
        },
    )
    .expect("shrink tubing");
    apply_raw(&mut doc, vec![c]);
    // All of it in the harness and in the cable unit.
    let all: Vec<ObjectId> = doc
        .children(ws)
        .filter(|o| o.class == hd::PLACEMENT_CLASS || o.class == hd::PATH_CLASS)
        .map(|o| o.id)
        .collect();
    for o in &all {
        let cs = hg::assign(&doc, ws, *o, Some(harness), false);
        apply_raw(&mut doc, cs);
    }
    let (unit, cs) = crate::harness_cable_units::ensure(&doc, ws, "CU1");
    apply_raw(&mut doc, cs);
    let c = crate::harness_cable_units::add(&doc, ws, unit, &all).expect("a cable unit");
    apply_raw(&mut doc, vec![c]);
    Sample {
        doc,
        workspace: ws,
        harness,
        unit,
        connectors: [connectors[0], connectors[1], connectors[2], connectors[3]],
        bundles: [trunk, branch],
        cable,
        wires,
        tie,
        label,
        splice,
        protection,
        looped,
    }
}

impl Sample {
    /// The sample's nailboard, or its cable drawing, on page `page`, updated.
    pub fn drawing(
        &mut self,
        kind: DocKind,
        page: Option<ObjectId>,
        settings: &crate::settings::Settings,
    ) -> (ObjectId, ObjectId) {
        let board = document(&mut self.doc, kind);
        let page = page.unwrap_or_else(|| {
            let mut p = Object::new(class::PAGE);
            p.parent = self
                .doc
                .of_class(class::PROJECT)
                .find(|o| o.parent.is_none())
                .map(|o| o.id);
            let id = p.id;
            self.doc.insert(p);
            id
        });
        let source = Source {
            document: self.workspace,
            harness: if kind == DocKind::CableDrawing {
                self.unit
            } else {
                self.harness
            },
        };
        let c = nb::set_sources(&self.doc, self.doc.get(board).expect("new"), &[source])
            .expect("the source");
        apply_raw(
            &mut self.doc,
            vec![
                c,
                Change::set(board, nb::PAGE_KEY, Value::Text(page.to_string())),
            ],
        );
        self.update(board, settings);
        (board, page)
    }

    pub fn update(&mut self, board: ObjectId, settings: &crate::settings::Settings) {
        let b = self.doc.get(board).expect("the drawing");
        let cs = nb::update(&self.doc, b, settings, 0).expect("an update");
        apply_raw(&mut self.doc, cs);
    }
}
