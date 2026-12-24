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

/// The placements and copper bundles (MFG-031) with mounting lists, by label. Those of the
/// same label are told apart by their layout space, else by a number, so that each has a list
/// and an entry in the manual selection of its own.
pub fn headers(doc: &Document) -> Vec<(String, &Object)> {
    let v: Vec<&Object> = doc
        .of_class(crate::function::CLASS)
        .filter(|o| p3::is_item(o) && flagged(o))
        .chain(crate::bending::listed_bundles(doc))
        .collect();
    let mut keyed: Vec<(String, &Object)> = v.into_iter().map(|o| (label(doc, o), o)).collect();
    keyed.sort_by(|a, b| {
        crate::page::NaturalKey::new(&a.0).cmp(&crate::page::NaturalKey::new(&b.0))
    });
    let twice = |v: &[(String, &Object)], name: &str| v.iter().filter(|x| x.0 == name).count() > 1;
    let labels = keyed.clone();
    for (name, o) in &mut keyed {
        if twice(&labels, name)
            && let Some(space) = p3::layout_space_of(doc, o).and_then(|s| doc.get(s))
        {
            *name = format!("{name} ({})", crate::layout_space::label(space));
        }
    }
    let spaced = keyed.clone();
    for (k, (name, _)) in keyed.iter_mut().enumerate() {
        if twice(&spaced, name) {
            let n = spaced[..=k].iter().filter(|x| x.0 == *name).count();
            *name = format!("{name} #{n}");
        }
    }
    keyed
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
    for (name, header) in headers(doc) {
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
    fn panels_of_one_name_have_lists_of_their_own_without_supplemental_parts() {
        // P3D-046: each earmarked placement is an entry of the manual selection; the record
        // type of the parts filters the rows, not that of the header's part.
        use crate::filter::{Criterion, Filter, Operator, Row};
        use crate::format::Choice;
        use crate::report::{ReportSettings, apply_settings};
        let root = Object::new(class::PROJECT);
        let root_id = root.id;
        let mut s = Session::new(Document::new(), PropertyRegistry::standard());
        s.commit_system("p", vec![Change::Insert(root)]).unwrap();
        let mut store = |_m: &seized_geom::model3d::Model| Ok("0".repeat(64));
        for space in ["1", "2", "2"] {
            let known = crate::layout_space::layout_spaces(&s.doc)
                .into_iter()
                .find(|o| o.text(crate::layout_space::NAME_KEY) == space)
                .map(|o| o.id);
            let space = known.unwrap_or_else(|| {
                let (id, c) = crate::layout_space::create(&s.doc, root_id, space, "").unwrap();
                s.commit("ls", vec![c]).unwrap();
                id
            });
            let at = Rigid::IDENTITY;
            let size = (600.0, 800.0, 3.0);
            let (panel, mut c) =
                m3::mounting_panel(&s.doc, &[], space, &at, size, &mut store).unwrap();
            c.push(Change::set(panel, OUTPUT_KEY, Value::Bool(true)));
            c.push(Change::set(
                panel,
                p3::NAME_KEY,
                Value::Text("Panel".into()),
            ));
            let sign = crate::mechanics3d::GROUPING_KEY;
            c.push(Change::set(panel, sign, Value::Text("MP1".into())));
            s.commit("panel", c).unwrap();
        }
        let names: Vec<String> = headers(&s.doc).into_iter().map(|(n, _)| n).collect();
        assert_eq!(names.len(), 3);
        let mut own = names.clone();
        own.dedup();
        assert_eq!(own, names);
        assert!(
            names[0].ends_with("(1)") && names[1].ends_with("(2) #1"),
            "{names:?}"
        );

        let mut part = Object::new(crate::parts::CLASS);
        use crate::parts::RecordType;
        let kind = |k: RecordType| Value::Int(k.code());
        part.props.insert_raw(
            crate::parts::RECORD_TYPE_KEY,
            0,
            kind(RecordType::Supplemental),
        );
        let mut header = part.clone();
        header.props.insert_raw(
            crate::parts::RECORD_TYPE_KEY,
            0,
            kind(RecordType::Component),
        );
        let bare = Object::new(crate::function::CLASS);
        let registry = crate::settings::SettingsRegistry::standard();
        let own = crate::settings::Settings::new(registry);
        let fmt = crate::value::DisplayFormat::from_settings(&own, crate::value::Lang::new("en"));
        let rows = |filter: &str| {
            let items = [Some(&part), None].map(|p| {
                let mut r = Record::with("record", &bare);
                r.objects.insert("part".into(), p.into_iter().collect());
                r.objects.insert("part_header_object".into(), vec![&header]);
                crate::report::plain(r)
            });
            let settings = ReportSettings {
                filter: Some(Filter {
                    rows: vec![Row::Criterion(Criterion::new(
                        crate::parts::RECORD_TYPE_KEY,
                        Operator::Equal,
                        filter,
                    ))],
                }),
                ..ReportSettings::default()
            };
            apply_settings(items.into(), &settings, &fmt).len()
        };
        assert_eq!(rows(&RecordType::Supplemental.code().to_string()), 1);
        assert_eq!(rows(&RecordType::Component.code().to_string()), 0);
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
        let path = [(0.0, 0.0), (300.0, 0.0)];
        let flat = crate::copper_rail::Style::Flat;
        let rail = crate::copper_rail::Rail::in_plane(&path, flat, 10.0, (30.0, 5.0), 0.0);
        let how = crate::copper::Placing::default();
        let mut last = None;
        for y in [100.0, 200.0, 300.0] {
            let (id, c) =
                crate::copper::place(&s.doc, &surface, (100.0, y), &rail, how, &mut store).unwrap();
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
