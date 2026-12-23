//! Planning objects made from parts (T7.27, ADR-0113; spec PRE-017).

use seized_core::object::ObjectId;
use seized_core::planning as pl;

use crate::state::AppState;

impl AppState {
    /// New device (planning object) (PRE-017): a planning object holding part `number`
    /// `variant` below `parent`, of definition `definition`;
    /// its tab opens.
    pub fn new_device_planning_object(
        &mut self,
        parent: ObjectId,
        definition: &str,
        number: &str,
        variant: &str,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        // The part must be in the project to read its templates: copied from the database.
        let wanted = [(number.to_string(), variant.to_string())];
        let mut changes = match self.parts.as_ref() {
            Some(db) if seized_core::parts::find(doc, number, variant).is_none() => {
                seized_core::part_reference::store_parts(doc, &db.session.doc, &wanted)?
            }
            _ => Vec::new(),
        };
        let (id, made) = pl::new_from_part(doc, parent, definition, number, number, variant)?;
        changes.extend(made);
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr("New device (planning object)").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.preplanning_nav.selected = vec![id];
        self.open_segment(id);
        Ok(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::segment_nav_ui::NewSegment;
    use crate::state::Dialog;
    use seized_core::command::Change;
    use seized_core::planning_place::Item;
    use seized_core::segments::{self as sg, Basic};
    use seized_core::value::Value;

    #[test]
    fn planning_object_data_from_the_app() {
        // PRE-013: HK1/HW2/MA9 with input I1 is HK1HW2MA9I1; PRE-014: two assigned pages
        // listed; PRE-017: a part makes a planning object holding it, its templates shown.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let structure = Basic::StructureSegment.builtin_name();
        let seg = |s: &mut AppState, parent, def: &str, d: &str, sym: &str| {
            let id = s
                .create_segment(&NewSegment {
                    parent,
                    definition: def.into(),
                    designation: d.into(),
                })
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "sym",
                    vec![Change::set(
                        id,
                        pl::SEGMENT_SYMBOLIC_KEY,
                        Value::Text(sym.into()),
                    )],
                )
                .unwrap();
            id
        };
        let hk = seg(&mut s, None, &structure, "Heating", "HK1");
        let hw = seg(&mut s, Some(hk), &structure, "Water", "HW2");
        let ma = seg(
            &mut s,
            Some(hw),
            &Basic::PlanningObject.builtin_name(),
            "Pump",
            "MA9",
        );
        let p1 = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let p2 = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_segment(ma);
        let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
            panic!("the tab")
        };
        let (row, c) = pl::new_plc_row(d.draft.doc(), ma, None).unwrap();
        d.draft.apply([c, pl::set_pages(ma, &[p1, p2])]);
        let i1 = Value::Text("I1".into());
        crate::segment_tabs_ui::set_plc(&mut d, row, pl::SYMBOLIC_COMPONENT_KEY, Some(i1));
        s.apply_segment(&mut d).unwrap();
        let doc = &s.session().unwrap().doc;
        let rows = pl::plc_rows(doc, ma);
        assert_eq!(rows.len(), 1);
        assert_eq!(pl::symbolic_address(doc, rows[0]), "HK1HW2MA9I1");
        let o = doc.get(ma).unwrap();
        let text = pl::pages_text(doc, o, &s.page_structure);
        assert_eq!(text.matches(", ").count(), 1, "{text}");
        assert_eq!(rows[0].text(pl::SYMBOLIC_KEY), "HK1HW2MA9I1", "automatic");
        // A part from the parts database below the structure segment.
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) = seized_core::parts::new_part(&db.session.doc, db.root, "K.1", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let coil = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::Coil
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let (_, c) = seized_core::function_template::add(&db.session.doc, part, &coil).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        let m = s
            .new_device_planning_object(hw, &Basic::PlanningObject.builtin_name(), "K.1", "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(m).unwrap();
        assert_eq!(sg::basic_of(doc, o), Some(Basic::PlanningObject));
        assert_eq!(pl::parts(doc, o), [("K.1".to_string(), String::new())]);
        assert_eq!(pl::templates(doc, o).len(), 1, "the part's template");
        assert!(
            matches!(s.dialog, Some(Dialog::Segment(_))),
            "its tab opens"
        );
        // Find on the pump: templates only.
        s.open_segment(ma);
        let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
            panic!("the tab")
        };
        crate::segment_tabs_ui::find_templates(&s, &mut d, "K.1", "").unwrap();
        s.apply_segment(&mut d).unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(ma).unwrap();
        assert!(pl::parts(doc, o).is_empty());
        assert_eq!(pl::templates(doc, o).len(), 1);
    }

    /// The pages generating from the macros of `objects` makes.
    fn generated(s: &mut AppState, objects: &[ObjectId]) -> Vec<ObjectId> {
        let pages = |s: &AppState| -> Vec<ObjectId> {
            let doc = &s.session().unwrap().doc;
            doc.of_class(seized_core::props::class::PAGE)
                .map(|p| p.id)
                .collect()
        };
        let before = pages(s);
        s.generate_from_macros(objects, None).unwrap();
        assert!(s.dialog.is_none(), "one variant each: nothing to ask");
        let mut now = pages(s);
        now.retain(|p| !before.contains(p));
        now
    }

    #[test]
    fn detailed_planning_from_planning_objects() {
        // PRE-020 acceptance: an object with two templates places two linked functions.
        // PRE-025 acceptance: three objects with macros, several per page: side by side on
        // one page. PRE-019: a pre-planning macro inserted elsewhere gives the same tree.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let structure = Basic::StructureSegment.builtin_name();
        let object = Basic::PlanningObject.builtin_name();
        let b = s
            .create_segment(&NewSegment {
                parent: None,
                definition: structure.clone(),
                designation: "B".into(),
            })
            .unwrap();
        // The starter fuse's exact definition, so placing finds its symbol (PRE-020).
        let coil = seized_core::project_symbols::find(&s.session().unwrap().doc, "IEC_Symbol", 14)
            .unwrap()
            .function
            .unwrap();
        let m = s
            .create_segment(&NewSegment {
                parent: Some(b),
                definition: object.clone(),
                designation: "M".into(),
            })
            .unwrap();
        for _ in 0..2 {
            let doc = &s.session().unwrap().doc;
            let (_, c) = seized_core::function_template::add(doc, m, &coil).unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("t", vec![c])
                .unwrap();
        }
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        assert_eq!(
            s.place_planning_items(page, &[Item::segment(m)], None)
                .unwrap(),
            2
        );
        assert!(
            s.dialog.is_none(),
            "the coil symbol fits: no symbol selection"
        );
        for x in [60.0, 160.0] {
            s.pick_with(page, seized_geom::Point::new(x, 200.0), 1.0, false)
                .unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let linked = pl::linked_functions(doc, m);
        assert_eq!(linked.len(), 2);
        assert!(
            linked
                .iter()
                .all(|f| doc.get(*f).unwrap().parent == Some(page)),
            "placed"
        );
        // A window macro of a 50 mm rectangle and a coil.
        let mut rect =
            seized_core::object::Object::new(seized_core::props::class::GRAPHICAL_ELEMENT);
        rect.props.insert_raw(
            seized_core::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Rectangle {
                corner: seized_geom::Point::new(0.0, 0.0),
                width: 50.0,
                height: 30.0,
                angle: 0.0,
            }),
        );
        let file = seized_store::macro_file::path_of(
            &s.macros_dir,
            "Feeder",
            seized_core::macros::Kind::Window,
        );
        let v = seized_core::macros::Variant::new('A');
        seized_store::macro_file::save(
            &file,
            seized_store::macro_file::NewVariant {
                name: "Feeder",
                kind: seized_core::macros::Kind::Window,
                variant: &v,
                elements: vec![rect],
                dts: &seized_core::adoption::Snapshot::default(),
                page: None,
                preview: None,
            },
            false,
        )
        .unwrap();
        let mut objects = Vec::new();
        for n in 0..3 {
            let o = s
                .create_segment(&NewSegment {
                    parent: Some(b),
                    definition: object.clone(),
                    designation: format!("F{n}"),
                })
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "macro",
                    vec![Change::set(o, pl::MACRO_KEY, Value::Text("Feeder".into()))],
                )
                .unwrap();
            objects.push(o);
        }
        s.settings
            .set(pl::SEVERAL_MACROS_SETTING, Value::Bool(true))
            .unwrap();
        let pages = generated(&mut s, &objects);
        assert_eq!(pages.len(), 1, "one page for all three");
        let doc = &s.session().unwrap().doc;
        let mut lefts: Vec<f64> = doc
            .children(pages[0])
            .filter(|o| o.class == seized_core::props::class::GRAPHICAL_ELEMENT)
            .filter_map(|o| seized_core::graphics::shape_of(o).map(|s| s.bounds().min.x))
            .collect();
        lefts.sort_by(f64::total_cmp);
        assert_eq!(lefts.len(), 3);
        assert!(
            lefts[1] >= lefts[0] + 50.0 && lefts[2] >= lefts[1] + 50.0,
            "side by side: {lefts:?}"
        );
        for o in &objects {
            assert_eq!(pl::pages(doc, doc.get(*o).unwrap()), [pages[0]]);
        }
        // One per page without the option; PRE-038 acceptance: with change protection on,
        // the generated pages refuse edits.
        s.settings
            .set(pl::SEVERAL_MACROS_SETTING, Value::Bool(false))
            .unwrap();
        s.settings
            .set(pl::PAGE_PROTECTION_SETTING, Value::Bool(true))
            .unwrap();
        let more = generated(&mut s, &objects[..2]);
        assert_eq!(more.len(), 2);
        let doc = &s.session().unwrap().doc;
        assert!(seized_core::protection::own(doc.get(more[0]).unwrap()));
        let element = doc.children(more[0]).next().unwrap().id;
        let err = s
            .project
            .as_mut()
            .unwrap()
            .session
            .commit("delete", vec![Change::Remove(element)])
            .unwrap_err();
        assert!(err.to_string().contains("change-protected"), "{err}");
    }
}
