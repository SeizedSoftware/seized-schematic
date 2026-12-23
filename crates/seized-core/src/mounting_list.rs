//! Mounting lists (T8.14; spec P3D-046, RPT-016~): per 3D placement flagged "Output in
//! mounting list", a list whose header is the placement and whose data rows are the
//! placements directly below it, by legend item.

use crate::device_tag::Completion;
use crate::form_fill::Record;
use crate::object::{Document, Object};
use crate::placement3d as p3;
use crate::report::Item;
use crate::value::Value;

/// The mounting list report type (P3D-046).
pub const MOUNTING_LIST: &str = "mounting_list";
/// On a 3D placement: it gets a mounting list of its own.
pub const OUTPUT_KEY: &str = "output_in_mounting_list";

/// Whether placement `o` is flagged for a mounting list.
pub fn flagged(o: &Object) -> bool {
    matches!(o.get(OUTPUT_KEY), Some(Value::Bool(true)))
}

/// A header's label: a placement's navigator label, a copper bundle's name.
fn label(doc: &Document, o: &Object) -> String {
    if o.class == crate::copper::BUNDLE_CLASS {
        return o.text(crate::copper::BUNDLE_NAME_KEY).to_string();
    }
    crate::devices3d::label(doc, o)
}

/// The placements and copper bundles (MFG-031) with mounting lists, by label.
pub fn headers(doc: &Document) -> Vec<&Object> {
    let v: Vec<&Object> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| p3::is_item(o) && flagged(o))
        .chain(crate::bending::listed_bundles(doc))
        .collect();
    let mut keyed: Vec<(String, &Object)> = v.into_iter().map(|o| (label(doc, o), o)).collect();
    keyed.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.0).cmp(&crate::page::NaturalKey::new(&b.0))
    });
    let v: Vec<&Object> = keyed.into_iter().map(|(_, o)| o).collect();
    v
}

fn legend(o: &Object) -> i64 {
    o.text(crate::collision3d::LEGEND_KEY)
        .trim()
        .parse()
        .unwrap_or(i64::MAX)
}

/// The rows of `header`'s mounting list (P3D-046): the placements on the level directly
/// below it, by legend item, the unnumbered ones last by label. Deeper levels need their
/// own flag.
pub fn rows<'a>(doc: &'a Document, header: &Object) -> Vec<&'a Object> {
    // MFG-031: a copper bundle lists its busbars.
    let below: Vec<&Object> = if header.class == crate::copper::BUNDLE_CLASS {
        crate::copper::rails_of(doc, header.id)
    } else {
        doc.children(header.id).filter(|o| p3::is_item(o)).collect()
    };
    let mut keyed: Vec<(i64, String, &Object)> = below
        .into_iter()
        .map(|o| (legend(o), crate::devices3d::label(doc, o), o))
        .collect();
    keyed.sort_by(|a, b| {
        a.0.cmp(&b.0).then_with(|| {
            crate::page::NaturalKey::new(&a.1).cmp(&crate::page::NaturalKey::new(&b.1))
        })
    });
    let v: Vec<&Object> = keyed.into_iter().map(|(_, _, o)| o).collect();
    v
}

/// The mounting lists' records (P3D-046): one per row, its header placement the page
/// header and page break, so each flagged placement gets a list of its own.
pub fn records<'a>(doc: &'a Document, _c: &Completion) -> Vec<Item<'a>> {
    let mut out = Vec::new();
    for header in headers(doc) {
        let name = label(doc, header);
        let (header_refs, header_parts) =
            crate::report::parts_of(doc, p3::part_holder(doc, header));
        for (k, o) in rows(doc, header).into_iter().enumerate() {
            let mut r = Record::with("record", o);
            r.objects.insert("part_placement".into(), vec![o]);
            r.objects.insert("device".into(), vec![o]);
            let (refs, parts) = crate::report::parts_of(doc, p3::part_holder(doc, o));
            r.objects.insert("part_reference".into(), refs);
            r.objects
                .insert("part".into(), parts.into_iter().map(|(_, p)| p).collect());
            r.objects
                .insert("part_placement_header_object".into(), vec![header]);
            r.objects
                .insert("device_header_object".into(), vec![header]);
            r.objects
                .insert("part_reference_header_object".into(), header_refs.clone());
            r.objects.insert(
                "part_header_object".into(),
                header_parts.iter().map(|(_, p)| *p).collect(),
            );
            r.header = Some(header);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::{Change, Session};
    use crate::mechanics3d as m3;
    use crate::props::{PropertyRegistry, class};
    use seized_geom::model3d::Rigid;

    #[test]
    fn an_enclosure_and_a_panel_flagged_give_two_lists_of_their_direct_children() {
        // P3D-046 AC.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut store = |_m: &seized_geom::model3d::Model| Ok("0".repeat(64));
        let (enc, _, c) = m3::enclosure(
            &s.doc,
            space,
            &Rigid::IDENTITY,
            (800.0, 300.0, 1000.0),
            m3::EnclosureType::Component,
            &mut store,
        )
        .unwrap();
        s.commit("enc", c).unwrap();
        let panel = p3::items_in(&s.doc, space)
            .into_iter()
            .find(|o| o.text(p3::NAME_KEY) == "Mounting panel")
            .unwrap()
            .id;
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        let mut rails = Vec::new();
        for y in [100.0, 300.0] {
            let (rail, c) = m3::length_item(
                &surface,
                m3::LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, y), (400.0, y)),
                m3::LengthHandle::Center,
                &mut store,
            )
            .unwrap();
            s.commit("rail", c).unwrap();
            rails.push(rail);
        }
        // The rail at 300 is legend item 1, so it comes first.
        s.commit(
            "legend",
            vec![Change::set(
                rails[1],
                crate::collision3d::LEGEND_KEY,
                Value::Text("1".into()),
            )],
        )
        .unwrap();
        assert!(
            records(&s.doc, &Completion::default()).is_empty(),
            "nothing flagged"
        );
        s.commit(
            "flag",
            vec![
                Change::set(enc, OUTPUT_KEY, Value::Bool(true)),
                Change::set(panel, OUTPUT_KEY, Value::Bool(true)),
            ],
        )
        .unwrap();
        let recs = records(&s.doc, &Completion::default());
        let by_header: Vec<(String, String)> = recs
            .iter()
            .map(|i| {
                (
                    crate::devices3d::label(&s.doc, i.record.header.unwrap()),
                    i.record.name.clone(),
                )
            })
            .collect();
        let enclosure_rows: Vec<&str> = by_header
            .iter()
            .filter(|(h, _)| h == &crate::devices3d::label(&s.doc, s.doc.get(enc).unwrap()))
            .map(|(_, n)| n.as_str())
            .collect();
        let panel_label = crate::devices3d::label(&s.doc, s.doc.get(panel).unwrap());
        let panel_rows: Vec<&str> = by_header
            .iter()
            .filter(|(h, _)| *h == panel_label)
            .map(|(_, n)| n.as_str())
            .collect();
        // The enclosure lists its body, door and panel, not the rails on the panel.
        assert_eq!(enclosure_rows.len(), 3, "{by_header:?}");
        assert!(enclosure_rows.iter().any(|n| *n == panel_label));
        // The panel lists its two rails, legend item 1 first.
        assert_eq!(panel_rows.len(), 2, "{by_header:?}");
        let first = recs
            .iter()
            .find(|i| i.record.header.map(|h| h.id) == Some(panel))
            .unwrap();
        assert_eq!(first.record.objects["part_placement"][0].id, rails[1]);
        assert_eq!(first.record.page_break, panel_label);
    }

    #[test]
    fn a_flagged_copper_bundle_of_three_rails_gives_three_lines() {
        // MFG-031 AC.
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let (space, c) = crate::layout_space::create(&s.doc, root_id, "1", "").unwrap();
        s.commit("ls", vec![c]).unwrap();
        let mut store = |_m: &seized_geom::model3d::Model| Ok("0".repeat(64));
        let (panel, c) = m3::mounting_panel(
            &s.doc,
            &[],
            space,
            &Rigid::IDENTITY,
            (800.0, 600.0, 3.0),
            &mut store,
        )
        .unwrap();
        s.commit("panel", c).unwrap();
        let surface = crate::logic3d::of_item(&s.doc, panel)
            .into_iter()
            .find(|o| crate::logic3d::kind(o) == Some(crate::logic3d::Kind::MountingSurface))
            .unwrap()
            .clone();
        let rail = crate::copper::Rail {
            path: vec![(0.0, 0.0), (300.0, 0.0)],
            radius: 10.0,
            radii: Vec::new(),
            style: crate::copper::Style::Flat,
            width: 30.0,
            thickness: 5.0,
            delivery: 0.0,
        };
        let mut last = None;
        for y in [100.0, 200.0, 300.0] {
            let (id, c) =
                crate::copper::place(&s.doc, &surface, (100.0, y), &rail, &mut store).unwrap();
            s.commit("rail", c).unwrap();
            last = Some(id);
        }
        let bundle = crate::copper::bundle_of(s.doc.get(last.unwrap()).unwrap()).unwrap();
        assert!(records(&s.doc, &Completion::default()).is_empty());
        s.commit(
            "flag",
            vec![Change::set(bundle, OUTPUT_KEY, Value::Bool(true))],
        )
        .unwrap();
        assert_eq!(records(&s.doc, &Completion::default()).len(), 3);
    }
}
