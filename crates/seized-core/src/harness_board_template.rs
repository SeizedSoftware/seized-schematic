//! Nailboard templates (T10.69; spec HDOC-009): what a drawing carries besides the harness,
//! saved to a file and applied to a new drawing.
//!
//! A template holds the plot frame, the drawing's layers (ADR-0166), the elements the user
//! drew (shapes, texts, images; nothing derived, bound or part of a table), each board
//! table's kind, hidden columns and place, and the raster. Table filters are not kept
//! (HDOC-009). Applying a template to a drawing fills its tables from that drawing's
//! harnesses. When the harness does not fit the template's paper, the next larger plot
//! frame the project has is taken.

use serde::{Deserialize, Serialize};

use crate::command::Change;
use crate::harness_board_layers as bl;
use crate::harness_board_raster::{self as br, Raster};
use crate::harness_board_tables::{self as bt, Kind, Spec};
use crate::harness_complex::Entry;
use crate::harness_nailboard as nb;
use crate::object::{Document, Object, ObjectId};
use crate::value::Value;

/// A board table as a template keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableEntry {
    pub kind: String,
    pub hidden: Vec<String>,
    pub at: [f64; 2],
    /// A notes table's file and separator; its text is read when applied.
    pub notes: Option<(String, char)>,
}

/// A raster as a template keeps it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RasterEntry {
    pub at: [f64; 2],
    pub size: [f64; 2],
    pub columns: u32,
    pub rows: u32,
    pub reverse: bool,
}

/// A nailboard template (HDOC-009).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Template {
    pub version: u32,
    pub frame: String,
    pub layers: Vec<Entry>,
    pub elements: Vec<Entry>,
    pub tables: Vec<TableEntry>,
    pub raster: Option<RasterEntry>,
}

fn page_of(board: &Object) -> Result<ObjectId, String> {
    ObjectId::parse(board.text(nb::PAGE_KEY)).ok_or_else(|| "The nailboard has no page".into())
}

/// Save as template (HDOC-009): what nailboard `board` carries besides its harness.
pub fn save(doc: &Document, board: &Object) -> Result<Template, String> {
    let page = page_of(board)?;
    let p = doc.get(page).ok_or("The nailboard's page is gone")?;
    let in_tables: Vec<ObjectId> = bt::tables(doc, page)
        .iter()
        .flat_map(|g| crate::groups::members(doc, g.id))
        .collect();
    let elements = crate::graphics::elements(doc, page)
        .into_iter()
        .filter(|e| crate::harness_board::source_of(e).is_none())
        .filter(|e| crate::harness_board_bound::bound_to(e).is_none())
        .filter(|e| e.text(bt::BALLOON_KEY).is_empty())
        .filter(|e| !in_tables.contains(&e.id))
        .map(Entry::of)
        .collect();
    let tables = bt::tables(doc, page)
        .into_iter()
        .filter_map(|g| {
            let spec = Spec::of(g);
            let kind = spec.kind?;
            // A table about one control point or object has nothing to be about elsewhere.
            if kind.needs_subject() {
                return None;
            }
            let at = bt::corner(doc, g.id)?;
            Some(TableEntry {
                kind: kind.key().to_string(),
                hidden: bt::hidden(g),
                at: [at.x, at.y],
                notes: spec.notes.map(|(f, _, sep)| (f, sep)),
            })
        })
        .collect();
    let raster = br::of_board(doc, board.id).map(|r| {
        let r = Raster::of(r);
        RasterEntry {
            at: [r.at.x, r.at.y],
            size: [r.size.0, r.size.1],
            columns: r.columns,
            rows: r.rows,
            reverse: r.reverse,
        }
    });
    Ok(Template {
        version: 1,
        frame: p.text(crate::plot_frame::FRAME_KEY).to_string(),
        layers: bl::layers(doc, board.id)
            .into_iter()
            .map(Entry::of)
            .collect(),
        elements,
        tables,
        raster,
    })
}

pub fn to_file(t: &Template) -> String {
    serde_json::to_string_pretty(t).expect("templates serialize")
}

pub fn from_file(text: &str) -> Result<Template, String> {
    serde_json::from_str(text).map_err(|e| format!("This is no nailboard template: {e}"))
}

/// The plot frame a drawing of `size` takes from template frame `frame` (HDOC-009): the
/// frame itself when the drawing fits, else the smallest larger one of `frames` it fits,
/// else the largest.
pub fn frame_for(frames: &[(String, (f64, f64))], frame: &str, size: (f64, f64)) -> String {
    let fits = |s: (f64, f64)| s.0 >= size.0 && s.1 >= size.1;
    let area = |s: (f64, f64)| s.0 * s.1;
    let own = frames.iter().find(|(n, _)| n == frame);
    if own.is_some_and(|(_, s)| fits(*s)) {
        return frame.to_string();
    }
    let floor = own.map_or(0.0, |(_, s)| area(*s));
    let mut larger: Vec<&(String, (f64, f64))> =
        frames.iter().filter(|(_, s)| area(*s) >= floor).collect();
    larger.sort_by(|a, b| area(a.1).total_cmp(&area(b.1)));
    larger
        .iter()
        .find(|(_, s)| fits(*s))
        .or(larger.last())
        .map_or_else(|| frame.to_string(), |(n, _)| n.clone())
}

/// Apply template `t` to nailboard `board` (HDOC-009). `read` gives a notes file's text.
pub fn apply(
    doc: &Document,
    board: &Object,
    t: &Template,
    read: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<Change>, String> {
    let page = page_of(board)?;
    let mut out = Vec::new();
    // The frame, the next larger when the harness does not fit (with a margin round it).
    let frames: Vec<(String, (f64, f64))> = crate::plot_frame::frames(doc)
        .into_iter()
        .map(|n| {
            let s = crate::plot_frame::named(doc, &n).size_mm;
            (n, s)
        })
        .collect();
    let extent =
        crate::graphics::extent(doc, page).map_or((0.0, 0.0), |r| (r.max.x + 20.0, r.max.y + 20.0));
    if !t.frame.is_empty() {
        let name = frame_for(&frames, &t.frame, extent);
        out.push(Change::set(
            page,
            crate::plot_frame::FRAME_KEY,
            Value::Text(name),
        ));
    }
    // Layers with new ids; the elements keep theirs through the map.
    let mut ids: std::collections::BTreeMap<String, ObjectId> = Default::default();
    for e in &t.layers {
        let mut o = e.object();
        let id = ObjectId::new();
        ids.insert(o.id.to_string(), id);
        o.id = id;
        o.parent = Some(board.id);
        out.push(Change::Insert(o));
    }
    for e in &t.elements {
        let mut o = e.object();
        o.id = ObjectId::new();
        o.parent = Some(page);
        if let Some(l) = ids.get(o.text(bl::ELEMENT_KEY)).copied() {
            o.props
                .insert_raw(bl::ELEMENT_KEY, 0, Value::Text(l.to_string()));
        }
        out.push(Change::Insert(o));
    }
    // Tables filled from this drawing's harnesses.
    for te in &t.tables {
        let Some(kind) = Kind::of(&te.kind) else {
            continue;
        };
        let notes = te
            .notes
            .as_ref()
            .map(|(f, sep)| (f.clone(), read(f).unwrap_or_default(), *sep));
        let spec = Spec {
            notes,
            ..Spec::new(kind)
        };
        out.extend(bt::place_hiding(
            doc,
            board,
            &spec,
            &te.hidden,
            seized_geom::pt(te.at[0], te.at[1]),
        )?);
    }
    if let Some(r) = &t.raster
        && br::of_board(doc, board.id).is_none()
    {
        out.extend(br::place(
            doc,
            board,
            Raster {
                at: seized_geom::pt(r.at[0], r.at[1]),
                size: (r.size[0], r.size[1]),
                columns: r.columns,
                rows: r.rows,
                reverse: r.reverse,
            },
        )?);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::apply_raw;
    use crate::harness_board_tables::tests::{board, update};
    use crate::harness_nailboard::tests::document;
    use crate::harness_project::DocKind;
    use seized_geom::{Point, Shape, pt};

    /// A second nailboard of the first one's harness, updated.
    fn second(doc: &mut Document, first: ObjectId) -> ObjectId {
        let n = document(doc, DocKind::Nailboard);
        let root = doc
            .of_class(crate::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        let mut page = Object::new(crate::props::class::PAGE);
        page.parent = Some(root);
        let pid = page.id;
        doc.insert(page);
        let src = nb::sources(doc.get(first).unwrap());
        let c = nb::set_sources(doc, doc.get(n).unwrap(), &src).unwrap();
        apply_raw(
            doc,
            vec![
                c,
                Change::set(n, nb::PAGE_KEY, Value::Text(pid.0.to_string())),
            ],
        );
        update(doc, n);
        n
    }

    #[test]
    fn a_drawing_from_a_template_with_a_wire_list_has_the_list_filled() {
        // T10.69 AC: a new drawing from a template with a wire list has the list filled.
        let (mut doc, n, page, _) = board();
        let (l, c) = bl::add(&doc, n, "Notes layer").unwrap();
        apply_raw(&mut doc, vec![c]);
        let (line, c) = crate::graphics::new_element(
            page,
            Shape::Line {
                a: Point::new(0.0, 0.0),
                b: Point::new(50.0, 0.0),
            },
        );
        apply_raw(
            &mut doc,
            vec![
                c,
                Change::set(line, bl::ELEMENT_KEY, Value::Text(l.to_string())),
            ],
        );
        for (kind, y) in [(Kind::WireList, 300.0), (Kind::Bom, 150.0)] {
            let cs = bt::place(&doc, doc.get(n).unwrap(), &Spec::new(kind), pt(0.0, y)).unwrap();
            apply_raw(&mut doc, cs);
        }
        let bom = bt::tables(&doc, page)
            .into_iter()
            .find(|g| g.text(bt::KIND_KEY) == "bom")
            .unwrap()
            .id;
        let cs = bt::set_column(&doc, doc.get(n).unwrap(), &[bom], "variant", false);
        apply_raw(&mut doc, cs);
        let t = from_file(&to_file(&save(&doc, doc.get(n).unwrap()).unwrap())).unwrap();
        assert_eq!(t.elements.len(), 1, "the drawn line only");
        assert_eq!(t.tables.len(), 2);
        let m = second(&mut doc, n);
        let cs = apply(&doc, doc.get(m).unwrap(), &t, &|_| None).unwrap();
        apply_raw(&mut doc, cs);
        let page2 = ObjectId::parse(doc.get(m).unwrap().text(nb::PAGE_KEY)).unwrap();
        let tables = bt::tables(&doc, page2);
        let wires = tables
            .iter()
            .find(|g| g.text(bt::KIND_KEY) == "wire_list")
            .unwrap();
        assert_eq!(
            crate::harness_table::of(&doc, wires.id)
                .unwrap()
                .cells
                .len(),
            3,
            "two wires"
        );
        let bom = tables
            .iter()
            .find(|g| g.text(bt::KIND_KEY) == "bom")
            .unwrap();
        assert_eq!(bt::hidden(bom), ["variant"]);
        // The line came over on the new drawing's own copy of its layer.
        let layers = bl::layers(&doc, m);
        assert_eq!(layers.len(), 1);
        let copied = crate::graphics::elements(&doc, page2)
            .into_iter()
            .find(|e| e.text(bl::ELEMENT_KEY) == layers[0].id.to_string());
        assert!(copied.is_some());
    }

    #[test]
    fn a_drawing_too_big_for_the_paper_takes_the_next_larger_frame() {
        let frames = vec![
            ("A4".to_string(), (210.0, 297.0)),
            ("A2".to_string(), (594.0, 420.0)),
            ("A3".to_string(), (420.0, 297.0)),
        ];
        assert_eq!(frame_for(&frames, "A4", (200.0, 200.0)), "A4");
        assert_eq!(frame_for(&frames, "A4", (300.0, 200.0)), "A3");
        assert_eq!(frame_for(&frames, "A4", (500.0, 400.0)), "A2");
        assert_eq!(
            frame_for(&frames, "A3", (5000.0, 4000.0)),
            "A2",
            "the largest"
        );
    }

    #[test]
    fn an_unlocked_header_field_leaves_the_general_info_alone() {
        // T10.69 AC: a field unlocked and edited in a header leaves the source unchanged.
        let (mut doc, n, page, _) = board();
        apply_raw(
            &mut doc,
            crate::harness_doc::set_info(n, crate::harness_doc::REVISION_KEY, "B", 1),
        );
        let cs = bt::place(
            &doc,
            doc.get(n).unwrap(),
            &Spec::new(Kind::Header),
            pt(0.0, 100.0),
        )
        .unwrap();
        apply_raw(&mut doc, cs);
        let value = |doc: &Document| {
            let g = bt::tables(doc, page)[0].id;
            crate::harness_table::of(doc, g)
                .unwrap()
                .cells
                .into_iter()
                .find(|r| r[0] == "Revision")
                .unwrap()[1]
                .clone()
        };
        assert_eq!(value(&doc), "B");
        let g = bt::tables(&doc, page)[0].id;
        let cs = bt::set_header_field(&doc, doc.get(n).unwrap(), g, "Revision", Some("X")).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(value(&doc), "X");
        assert_eq!(
            doc.get(n).unwrap().text(crate::harness_doc::REVISION_KEY),
            "B"
        );
        update(&mut doc, n);
        assert_eq!(value(&doc), "X", "kept through Update");
        let g = bt::tables(&doc, page)[0].id;
        let cs = bt::set_header_field(&doc, doc.get(n).unwrap(), g, "Revision", None).unwrap();
        apply_raw(&mut doc, cs);
        assert_eq!(value(&doc), "B", "locked again");
    }
}
