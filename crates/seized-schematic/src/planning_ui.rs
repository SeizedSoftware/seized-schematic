//! Planning objects and the detailed planning made from them (T7.27, T7.28, ADR-0113;
//! spec PRE-017, PRE-020, PRE-021, PRE-025): planning objects from parts, placing and
//! assigning them, and pages generated from their macros.

use seized_core::command::Change;
use seized_core::object::{Document, ObjectId};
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

/// Where a page is full of macros placed side by side, or in a column (PRE-025), mm: the
/// drawing area of the standard schematic frame.
const PAGE_FULL_X: f64 = 380.0;
const PAGE_FULL_Y: f64 = 260.0;

impl AppState {
    /// Place (PRE-020): planning object `seg`'s templates become linked functions, placed
    /// on `page` one per click.
    pub fn place_planning_object(
        &mut self,
        page: ObjectId,
        seg: ObjectId,
    ) -> Result<usize, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let root = p.root;
        let (ids, mut changes) =
            pl::functions_from_templates(&p.session.doc, root, seg, &self.completion())?;
        // PRE-038: device protection for functions placed for planning objects.
        if self.settings.bool(pl::DEVICE_PROTECTION_SETTING) {
            changes.extend(pl::protect_linked(&changes));
        }
        let label = self.i18n.tr("Place planning object").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        let n = ids.len();
        self.drop_functions(page, ids);
        Ok(n)
    }

    /// The macro file of planning object `o` with the variant asked for (PRE-015): its own
    /// macro, else its part's.
    fn planning_macro(
        &self,
        doc: &Document,
        o: &seized_core::object::Object,
    ) -> Option<(std::path::PathBuf, Option<char>)> {
        let letter = o.text(pl::VARIANT_KEY).trim().chars().next();
        let own = o.text(pl::MACRO_KEY);
        if !own.trim().is_empty() {
            return Some((self.macro_path(own)?, letter));
        }
        let (name, variant) = self.segment_part_macro(doc, o)?;
        Some((self.macro_path(&name)?, letter.or(variant.chars().next())))
    }

    /// Generate new page from macro (PRE-025): the macros of planning objects `ids` placed on
    /// new pages named from their structure identifiers, one per page, or with the setting
    /// several on one page, side by side (or in a column) until a page is full (PRE-038).
    /// The placed functions are linked to their object, the pages entered in its page list;
    /// with the protection settings on, the functions get device protection and the pages
    /// change protection. Returns the pages made.
    pub fn generate_pages_from_macros(
        &mut self,
        ids: &[ObjectId],
    ) -> Result<Vec<ObjectId>, String> {
        use seized_core::identifier::Block;
        let several = self.settings.bool(pl::SEVERAL_MACROS_SETTING);
        let below = several && self.settings.bool(pl::BELOW_SETTING);
        let margin = self.settings.dec(pl::MARGIN_SETTING);
        let spacing = self.settings.dec(pl::SPACING_SETTING);
        let protect_functions = self.settings.bool(pl::DEVICE_PROTECTION_SETTING);
        let syntax = self.completion().syntax.clone();
        let mut pages: Vec<ObjectId> = Vec::new();
        let mut current: Option<(ObjectId, f64)> = None;
        for id in ids {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let o = doc.get(*id).ok_or("No such segment")?.clone();
            let (file, letter) = self.planning_macro(doc, &o).ok_or_else(|| {
                format!(
                    "{} has no macro",
                    o.text(seized_core::segments::DESIGNATION_KEY)
                )
            })?;
            let letter = letter
                .or_else(|| {
                    seized_store::macro_file::variants(&file)
                        .ok()?
                        .first()
                        .map(|v| v.letter)
                })
                .ok_or_else(|| format!("{} holds no variant", file.display()))?;
            let function =
                seized_core::segments::complete(doc, &o, Block::FunctionDesignation, &syntax);
            let location =
                seized_core::segments::complete(doc, &o, Block::LocationDesignation, &syntax);
            // The cursor runs along X, or along Y in a column.
            let full = if below { PAGE_FULL_Y } else { PAGE_FULL_X };
            let (page, at) = match current {
                Some((page, at)) if several && at < full => (page, at),
                _ => {
                    let page = self.free_page(&function, &location)?;
                    pages.push(page);
                    (page, margin)
                }
            };
            let point = if below {
                seized_geom::Point::new(margin, at)
            } else {
                seized_geom::Point::new(at, 0.0)
            };
            let placed = self.unattended(|s| s.place_macro(&file, letter, page, point))?;
            let doc = &self.session().ok_or("no project is open")?.doc;
            let end = placed
                .iter()
                .filter_map(|e| doc.get(*e))
                .filter_map(seized_core::graphics::shape_of)
                .map(|s| {
                    let b = s.bounds();
                    if below { b.max.y } else { b.max.x }
                })
                .fold(at, f64::max);
            let mut changes: Vec<Change> = placed
                .iter()
                .filter(|e| {
                    doc.get(**e)
                        .is_some_and(|f| f.class == seized_core::function::CLASS)
                })
                .map(|e| pl::link(*e, *id))
                .collect();
            let mut assigned = pl::pages(doc, &o);
            if !assigned.contains(&page) {
                assigned.push(page);
                changes.push(pl::set_pages(*id, &assigned));
            }
            if protect_functions {
                changes.extend(pl::protect_linked(&changes));
            }
            let label = self.i18n.tr("Generate new page from macro").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
            current = Some((page, end + spacing));
        }
        // PRE-038: protected once all macros are on them, so a later macro still fits.
        if self.settings.bool(pl::PAGE_PROTECTION_SETTING) {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes: Vec<Change> = pages
                .iter()
                .filter_map(|p| doc.get(*p))
                .map(|p| {
                    seized_core::protection::set_source(
                        p,
                        seized_core::protection::Source::PrePlanning,
                        true,
                    )
                })
                .collect();
            let label = self.i18n.tr("Generate new page from macro").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit_system(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(pages)
    }

    /// A new schematic page of function designation `function` and location `location`,
    /// named by the next free number there.
    fn free_page(&mut self, function: &str, location: &str) -> Result<ObjectId, String> {
        let names: Vec<String> = self
            .session()
            .map(|s| {
                seized_core::page::pages(&s.doc, &self.page_structure)
                    .into_iter()
                    .map(|p| p.full_name(&self.page_structure))
                    .collect()
            })
            .unwrap_or_default();
        for n in 1.. {
            let name = n.to_string();
            if names.iter().any(|x| {
                x.ends_with(&format!("/{name}")) && x.contains(function) && x.contains(location)
            }) {
                continue;
            }
            if let Ok(id) = self.create_page(
                &name,
                seized_core::PageType::SchematicMultiLine,
                "",
                function,
                location,
            ) {
                return Ok(id);
            }
        }
        unreachable!("a free page name exists")
    }

    /// Assign (PRE-021): segment `seg` to the component selected on the page.
    pub fn assign_segment_to_selection(&mut self, seg: ObjectId) -> Result<(), String> {
        let target = match self
            .element_selection
            .ids
            .iter()
            .copied()
            .collect::<Vec<_>>()
            .as_slice()
        {
            [one] => *one,
            _ => return Err("Select one component on the page".into()),
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = pl::assign(doc, seg, target)?;
        // PRE-038: device protection, a read-only property, as a system change.
        let system = if self.settings.bool(pl::DEVICE_PROTECTION_SETTING) {
            pl::protect_linked(&changes)
        } else {
            Vec::new()
        };
        let page = doc
            .get(target)
            .and_then(|o| o.parent)
            .ok_or("The component lies on no page")?;
        let label = self.i18n.tr("Assign").to_string();
        self.commit_on_page_with(page, label, changes, system)
    }

    /// Split (PRE-021): the selected component's link removed.
    pub fn split_selection(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| pl::linked_segment(o).is_some())
            })
            .collect();
        let page = ids
            .first()
            .and_then(|id| doc.get(*id))
            .and_then(|o| o.parent)
            .ok_or("Select linked components")?;
        let changes = ids.into_iter().map(pl::split).collect();
        let label = self.i18n.tr("Split").to_string();
        self.commit_on_page(page, label, changes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::segment_nav_ui::NewSegment;
    use crate::state::Dialog;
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
        assert_eq!(s.place_planning_object(page, m).unwrap(), 2);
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
        let pages = s.generate_pages_from_macros(&objects).unwrap();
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
        let more = s.generate_pages_from_macros(&objects[..2]).unwrap();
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
