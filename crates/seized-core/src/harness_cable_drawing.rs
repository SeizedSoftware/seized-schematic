//! Cable drawings (T10.72; spec HDOC-014, HDOC-001~, HDOC-003~, HDOC-008~): a 2D document
//! of the cable units of workspaces and workdesks together, drawn schematically.
//!
//! Each cable or wire of a unit is a straight row of one drawn length, with its connectors'
//! names at the ends and its control points along it. Its automatic dimension shows its
//! true length, so the drawing's proportions never change a value: moving a control point
//! on the sheet leaves every dimension as it was. In the connector mode "with", the
//! dimensions run between the connectors' outer ends and add the connectors' lengths. In
//! "without", they run between the cable's ends. Each unit also gets its total length, that
//! of its longest row.
//!
//! The document, page, sources, signature and Update are the nailboard's (ADR-0158); only
//! the layout differs.

use seized_geom::{Dim, DimKind, Point, Shape};

use crate::command::Change;
use crate::harness_doc as hd;
use crate::harness_nailboard::{self as nb, Source};
use crate::harness_paths::{self as hpa, End, EndSide};
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// "with" or "without" connectors (HDOC-014's auto dimensions).
pub const MODE_KEY: &str = "harness_cable_drawing.connector_mode";
/// A connectable object's length along the cable: its part's depth (mm).
pub const CONNECTOR_LENGTH_KEY: &str = "part.depth";
/// The drawn length of a row and the distance between rows (mm).
const DRAWN: f64 = 200.0;
const ROW: f64 = 40.0;
const MARGIN: f64 = 30.0;
const DIM_OFFSET: f64 = 8.0;
const POINT: f64 = 1.5;

/// Whether the dimensions include the connectors.
pub fn with_connectors(cd: &Object) -> bool {
    cd.text(MODE_KEY) != "without"
}

/// One row: a cable or wire of a unit, its true length, and its ends' connectors with their
/// lengths.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub path: ObjectId,
    pub name: String,
    pub length: f64,
    pub ends: [(String, f64); 2],
    pub points: Vec<ObjectId>,
}

impl Row {
    /// The length the dimension shows in `with` mode or without.
    pub fn measured(&self, with: bool) -> f64 {
        if with {
            self.length + self.ends[0].1 + self.ends[1].1
        } else {
            self.length
        }
    }
}

fn end(doc: &Document, e: End) -> (String, f64) {
    match e {
        End::Pin { placement, .. } => {
            let o = doc.get(placement);
            let len = o
                .and_then(|o| {
                    crate::part_reference::stored(
                        doc,
                        o.text(hd::PART_KEY),
                        o.text(hd::VARIANT_KEY),
                    )
                })
                .and_then(|p| p.get(CONNECTOR_LENGTH_KEY))
                .and_then(|v| v.as_quantity().map(|q| q.base).or_else(|| v.as_dec()))
                .unwrap_or(0.0);
            (
                o.map(|o| o.text(hd::NAME_KEY).to_string())
                    .unwrap_or_default(),
                len,
            )
        }
        _ => (String::new(), 0.0),
    }
}

/// The units of `sources` (each a cable unit of a 3D document) with their rows.
pub fn rows(doc: &Document, sources: &[Source]) -> Vec<(String, Vec<Row>)> {
    sources
        .iter()
        .filter_map(|s| {
            let u = doc.get(s.harness)?;
            let rows = crate::harness_cable_units::content(u)
                .into_iter()
                .filter_map(|i| doc.get(i.object))
                .filter(|o| {
                    o.class == hd::PATH_CLASS
                        && matches!(o.text(hd::PATH_KIND_KEY), "cable" | "wire")
                })
                .map(|p| Row {
                    path: p.id,
                    name: p.text(hd::NAME_KEY).to_string(),
                    length: crate::harness_routing::length(doc, p),
                    ends: [
                        end(doc, hpa::end(p, EndSide::A)),
                        end(doc, hpa::end(p, EndSide::B)),
                    ],
                    points: hpa::control_points(doc, p.id)
                        .iter()
                        .map(|c| c.id)
                        .collect(),
                })
                .collect();
            Some((u.text(hd::NAME_KEY).to_string(), rows))
        })
        .collect()
}

/// The cable units of every workspace and workdesk (HDOC-003~: they mix).
pub fn offered(doc: &Document, cd: &Object) -> Vec<Source> {
    let have = nb::sources(cd);
    doc.of_class(crate::harness_project::DOCUMENT_CLASS)
        .filter(|d| crate::harness_project::kind(d).is_some_and(|k| k.is_3d()))
        .flat_map(|d| {
            crate::harness_cable_units::units(doc, d.id)
                .into_iter()
                .map(move |u| Source {
                    document: d.id,
                    harness: u.id,
                })
        })
        .filter(|s| !have.contains(s))
        .collect()
}

/// Whether every one of `want` is a cable unit of a 3D document.
pub fn check_sources(doc: &Document, want: &[Source]) -> Result<(), String> {
    for s in want {
        let ok = doc.get(s.harness).is_some_and(|u| {
            u.class == crate::harness_cable_units::CLASS && u.parent == Some(s.document)
        }) && doc
            .get(s.document)
            .and_then(crate::harness_project::kind)
            .is_some_and(|k| k.is_3d());
        if !ok {
            return Err("A cable drawing takes cable units of workspaces and workdesks".into());
        }
    }
    Ok(())
}

/// The signature of `sources` for a cable drawing: what its rows read.
pub fn signature(doc: &Document, sources: &[Source]) -> String {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for (name, rows) in rows(doc, sources) {
        name.hash(&mut h);
        for r in rows {
            (r.path, &r.name, r.length.to_bits(), &r.points).hash(&mut h);
            for (n, l) in &r.ends {
                (n, l.to_bits()).hash(&mut h);
            }
        }
    }
    format!("{:016x}", h.finish())
}

fn tag(c: Change, of: ObjectId, role: &str) -> Change {
    match c {
        Change::Insert(mut o) => {
            o.props
                .insert_raw(nb::OF_KEY, 0, Value::Text(of.0.to_string()));
            o.props.insert_raw(
                crate::harness_display::ROLE_KEY,
                0,
                Value::Text(role.into()),
            );
            Change::Insert(o)
        }
        other => other,
    }
}

fn text(page: ObjectId, at: Point, s: String) -> Change {
    crate::text::new_text(page, at, [(crate::text::CONTENT_KEY, Value::Text(s))]).1
}

fn mm(v: f64) -> String {
    format!("{}", (v * 10.0).round() / 10.0)
}

/// Update (ADR-0158, HDOC-014): cable drawing `cd`'s derived content drawn again from its
/// units: rows, connector names, control points, automatic dimensions and unit totals.
pub fn update(
    doc: &Document,
    cd: &Object,
    settings: &crate::settings::Settings,
    now: i64,
) -> Result<Vec<Change>, String> {
    let page = ObjectId::parse(cd.text(nb::PAGE_KEY)).ok_or("The cable drawing has no page")?;
    doc.get(page).ok_or("The cable drawing's page is gone")?;
    let src = nb::sources(cd);
    let kept = crate::harness_board::kept_states(doc, page);
    let mut out: Vec<Change> = doc
        .children(page)
        .filter(|o| !o.text(nb::OF_KEY).is_empty())
        .map(|o| Change::Remove(o.id))
        .collect();
    let with = with_connectors(cd);
    let mut y = MARGIN + ROW;
    let mut positions = std::collections::BTreeMap::new();
    for (unit, rows) in rows(doc, &src) {
        out.push(tag(
            text(page, Point::new(MARGIN, y + ROW / 2.0), unit),
            cd.id,
            "title",
        ));
        let mut total: f64 = 0.0;
        for r in &rows {
            let (a, b) = (Point::new(MARGIN, y), Point::new(MARGIN + DRAWN, y));
            out.push(tag(
                crate::graphics::new_element(page, Shape::Line { a, b }).1,
                r.path,
                "segment",
            ));
            out.push(tag(
                text(page, Point::new(a.x - 25.0, y), r.ends[0].0.clone()),
                r.path,
                "pin_label",
            ));
            out.push(tag(
                text(page, Point::new(b.x + 3.0, y), r.ends[1].0.clone()),
                r.path,
                "pin_label",
            ));
            out.push(tag(
                text(page, Point::new(a.x, y + 3.0), r.name.clone()),
                r.path,
                "name",
            ));
            let n = r.points.len() as f64;
            for (k, cp) in r.points.iter().enumerate() {
                let at = Point::new(MARGIN + DRAWN * (k as f64 + 1.0) / (n + 1.0), y);
                positions.insert(*cp, at);
                let c = crate::graphics::new_element(
                    page,
                    Shape::Circle {
                        center: at,
                        radius: POINT,
                    },
                )
                .1;
                out.push(tag(c, *cp, "control_point"));
            }
            let value = r.measured(with);
            total = total.max(value);
            let dim = Dim {
                kind: DimKind::Aligned,
                chain: Default::default(),
                points: vec![a, b],
                angle: 0.0,
                offset: -DIM_OFFSET,
                radius: 0.0,
                value_at: None,
            };
            let (_, c) = crate::dimension::new_dimension(page, dim, settings);
            let c = match c {
                Change::Insert(mut o) => {
                    o.props
                        .insert_raw(crate::dimension::AUTOMATIC_KEY, 0, Value::Bool(false));
                    o.props
                        .insert_raw(crate::dimension::MANUAL_KEY, 0, Value::Text(mm(value)));
                    Change::Insert(o)
                }
                other => other,
            };
            out.push(tag(c, r.path, "auto_dimension"));
            y += ROW;
        }
        out.push(tag(
            text(
                page,
                Point::new(MARGIN + DRAWN + 40.0, y - ROW),
                format!("Total: {} mm", mm(total)),
            ),
            cd.id,
            "total",
        ));
        y += ROW;
    }
    // What the user hid, made unselectable or highlighted stays so; bound objects follow.
    for c in &mut out {
        if let Change::Insert(o) = c
            && let Some(states) = crate::harness_board::source_of(o).and_then(|s| kept.get(&s))
        {
            for k in states {
                o.props.insert_raw(k, 0, Value::Bool(true));
            }
        }
    }
    out.extend(crate::harness_board_bound::follow(doc, page, &positions));
    out.push(Change::set(
        cd.id,
        nb::SIGNATURE_KEY,
        Value::Text(signature(doc, &src)),
    ));
    out.push(Change::set(cd.id, nb::UPDATED_KEY, Value::Int(now)));
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_library::ItemType;
    use crate::harness_nailboard::tests::document;
    use crate::harness_paths::{Draft, PathKind};
    use crate::harness_project::DocKind;
    use seized_geom::harness_path::Interpolation;

    /// Connectors X1 (part C, 20 mm deep) and X2 (part D, 15 mm deep) wired through one
    /// control point, the wire in cable unit CU1, and a cable drawing of it, updated.
    fn drawing() -> (Document, ObjectId, ObjectId, ObjectId) {
        let mut doc = Document::new();
        let root = Object::new(crate::props::class::PROJECT);
        let rid = root.id;
        let mut store = Object::new(crate::parts::DATABASE_CLASS);
        store.parent = Some(rid);
        let sid = store.id;
        doc.insert(root);
        doc.insert(store);
        let mut pins = Vec::new();
        for (n, depth) in [("C", 20.0), ("D", 15.0)] {
            let mut p = Object::new(crate::parts::CLASS);
            p.parent = Some(sid);
            p.props
                .insert_raw(crate::parts::NUMBER_KEY, 0, Value::Text(n.into()));
            p.props.insert_raw(
                crate::harness_library::TYPE_KEY,
                0,
                Value::Text(ItemType::Connector.key().into()),
            );
            p.props
                .insert_raw(CONNECTOR_LENGTH_KEY, 0, Value::Dec(depth));
            let mut pin = Object::new(crate::harness_pins::PIN_CLASS);
            pin.parent = Some(p.id);
            pin.props.insert_raw(
                crate::harness_pins::DESIGNATION_KEY,
                0,
                Value::Text("1".into()),
            );
            pins.push(pin.id);
            doc.insert(p);
            doc.insert(pin);
        }
        let ws = document(&mut doc, DocKind::Workspace);
        let (x1, c) = hd::new_placement(ws, "C", "", ItemType::Connector, "X1", [0.0; 3]);
        let (x2, c2) =
            hd::new_placement(ws, "D", "", ItemType::Connector, "X2", [300.0, 400.0, 0.0]);
        apply_raw(&mut doc, vec![c, c2]);
        let mut d = Draft::new(PathKind::Wire, Interpolation::RoundedCorners);
        d.start = Some(End::Pin {
            placement: x1,
            pin: pins[0],
        });
        d.points = vec![[300.0, 0.0, 0.0]];
        let (w, cs) = hpa::finish(
            &doc,
            ws,
            &d,
            End::Pin {
                placement: x2,
                pin: pins[1],
            },
            None,
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let (u, cs) = crate::harness_cable_units::ensure(&doc, ws, "CU1");
        apply_raw(&mut doc, cs);
        let c = crate::harness_cable_units::add(&doc, ws, u, &[w]).unwrap();
        apply_raw(&mut doc, vec![c]);
        let cd = document(&mut doc, DocKind::CableDrawing);
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(rid);
        let pid = page.id;
        doc.insert(page);
        let c = nb::set_sources(
            &doc,
            doc.get(cd).unwrap(),
            &[Source {
                document: ws,
                harness: u,
            }],
        )
        .unwrap();
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(cd, nb::PAGE_KEY, Value::Text(pid.0.to_string())),
            ],
        );
        update_cd(&mut doc, cd);
        (doc, cd, pid, w)
    }

    fn update_cd(doc: &mut Document, cd: ObjectId) {
        let settings =
            crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
        let cs = nb::update(doc, doc.get(cd).unwrap(), &settings, 0).unwrap();
        apply_raw(doc, cs);
    }

    fn value(doc: &Document, page: ObjectId) -> f64 {
        crate::graphics::elements(doc, page)
            .into_iter()
            .find(|e| e.text(crate::harness_display::ROLE_KEY) == "auto_dimension")
            .and_then(|e| e.text(crate::dimension::MANUAL_KEY).parse().ok())
            .unwrap()
    }

    #[test]
    fn dragging_a_control_point_leaves_the_auto_dimensions_and_the_mode_adds_the_connectors() {
        // T10.72 AC: dragging a cable drawing control point leaves the auto dimension values
        // unchanged; switching the connector mode to "without" changes the dimensions by the
        // connector lengths.
        let (mut doc, cd, page, w) = drawing();
        let true_length = crate::harness_routing::length(&doc, doc.get(w).unwrap());
        assert!(!nb::outdated(&doc, doc.get(cd).unwrap()));
        let with = value(&doc, page);
        assert!(
            (with - (true_length + 20.0 + 15.0)).abs() < 0.06,
            "{with} {true_length}"
        );
        // Drag the control point on the sheet.
        let cp = crate::graphics::elements(&doc, page)
            .into_iter()
            .find(|e| e.text(crate::harness_display::ROLE_KEY) == "control_point")
            .unwrap();
        let moved = crate::graphics::shape_of(cp)
            .unwrap()
            .transform(&seized_geom::Transform::translate(Point::new(40.0, 25.0)));
        let c = crate::graphics::set_shape(cp.id, moved);
        apply_raw(&mut doc, vec![c]);
        assert_eq!(value(&doc, page), with);
        update_cd(&mut doc, cd);
        assert_eq!(value(&doc, page), with);
        // Without connectors: the connectors' 35 mm fewer.
        apply_raw(
            &mut doc,
            vec![Change::set(cd, MODE_KEY, Value::Text("without".into()))],
        );
        update_cd(&mut doc, cd);
        assert!((with - value(&doc, page) - 35.0).abs() < 0.11);
        // A nailboard's harness is no cable drawing source.
        let ws = doc.get(w).unwrap().parent.unwrap();
        assert!(
            check_sources(
                &doc,
                &[Source {
                    document: ws,
                    harness: w
                }]
            )
            .is_err()
        );
        assert_eq!(offered(&doc, doc.get(cd).unwrap()).len(), 0, "CU1 is taken");
    }
}
