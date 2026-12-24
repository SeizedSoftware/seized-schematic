//! Groups and blocks in the editor (T2.18; spec GED-025, GED-028, GED-056; ADR-0011): group,
//! ungroup, block, break up, and the block's properties.

use std::collections::HashSet;

use eframe::egui;
use seized_core::command::Change;
use seized_core::groups::{self, BLOCK_NAME_KEY, GROUP_KEY};
use seized_core::object::{Document, ObjectId};
use seized_core::props::class;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The block properties dialog (GED-056).
#[derive(Debug, Clone, PartialEq)]
pub struct BlockDialog {
    pub block: ObjectId,
    pub name: String,
}

/// Whether text `o` is language-neutral (GED-028: blocks take only such texts).
fn neutral(o: &seized_core::object::Object) -> bool {
    match o.get(seized_core::text::CONTENT_KEY) {
        Some(Value::MlText(ml)) => ml.0.keys().all(|l| l.0.is_empty()),
        _ => true,
    }
}

impl AppState {
    /// Whether element `id` is in a group the construction commands must not take apart
    /// (GED-015: ungroup it, switch Grouping off or hold Shift). Blocks never come apart.
    pub(crate) fn locked_in_group(&self, id: ObjectId) -> bool {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return false;
        };
        let grouping =
            self.settings.bool(seized_core::groups::GROUPING_SETTING) && !self.shift_held;
        groups::unit_of(doc, id, grouping) != id
    }

    /// The outermost groups, blocks and loose elements of the selection, with Grouping
    /// honoured as `grouping` says.
    fn selected_units(&self, grouping: bool) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for id in &self.element_selection.ids {
            let u = groups::unit_of(doc, *id, grouping);
            if !out.contains(&u) {
                out.push(u);
            }
        }
        out
    }

    /// Group (GED-025): the selected units become one group. Needs Grouping on and two
    /// units or more.
    pub fn group_selection(&mut self) -> Result<(), String> {
        if !self.settings.bool(seized_core::groups::GROUPING_SETTING) {
            return Err("Grouping is off".into());
        }
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let units = self.selected_units(true);
        if units.len() < 2 {
            return Err("select two elements or groups at least".into());
        }
        let (_, changes) = groups::group(page, &units, None);
        let label = self.i18n.tr("Group").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Group > Device (FUN-021): in a macro project, the selected units become a device
    /// group when their elements pass the criteria; else the reason, and no group.
    pub fn device_group_selection(&mut self) -> Result<(), String> {
        if !self.is_macro_project() {
            return Err(self
                .i18n
                .tr("Device groups are made in macro projects")
                .to_string());
        }
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let units = self.selected_units(true);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let elements: Vec<ObjectId> = units
            .iter()
            .flat_map(|u| groups::members(doc, *u))
            .collect();
        groups::check_device_group(doc, &elements)?;
        let (_, changes) = groups::device_group(doc, page, &units);
        let label = self.i18n.tr("Group as device").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Ungroup (GED-025) or break up (GED-028): the outermost groups (or blocks) of the
    /// selection lose one level.
    fn dissolve_selected(&mut self, kind: &str, label: &str) -> Result<(), String> {
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        // FUN-021: outside macro projects Ungroup handles element groups only.
        let macro_project = self.is_macro_project();
        let changes: Vec<Change> = self
            .selected_units(kind == class::GROUP)
            .into_iter()
            .filter(|u| {
                doc.get(*u).is_some_and(|o| {
                    o.class == kind && (macro_project || !groups::is_device_group(o))
                })
            })
            .flat_map(|u| groups::dissolve(doc, u))
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        self.commit_on_page(page, label, changes)
    }

    pub fn ungroup_selection(&mut self) -> Result<(), String> {
        if !self.settings.bool(seized_core::groups::GROUPING_SETTING) {
            return Err("Grouping is off".into());
        }
        self.dissolve_selected(class::GROUP, "Ungroup")
    }

    pub fn break_up_selection(&mut self) -> Result<(), String> {
        self.dissolve_selected(class::BLOCK, "Break up block")
    }

    /// Block (GED-028): the selected graphics and language-neutral texts become a block; the
    /// groups in the selection are dissolved first, blocks in it stay whole inside.
    pub fn block_selection(&mut self) -> Result<(), String> {
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let selected: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        if selected.is_empty() {
            return Err("no elements are selected".into());
        }
        if selected
            .iter()
            .filter_map(|id| doc.get(*id))
            .any(|o| o.class == class::TEXT && !neutral(o))
        {
            return Err(self
                .i18n
                .tr("A block takes only graphics and language-neutral texts")
                .to_string());
        }
        // GED-028: one component may take graphics into its block; more logical objects
        // cannot share one.
        if selected
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| o.class == seized_core::function::CLASS)
            .count()
            > 1
        {
            return Err(self
                .i18n
                .tr("A block takes one component at most")
                .to_string());
        }
        let dropped: HashSet<ObjectId> = selected
            .iter()
            .flat_map(|id| groups::groups_of(doc, [*id], true))
            .filter(|g| g.class == class::GROUP)
            .map(|g| g.id)
            .collect();
        let mut changes = dissolve_all(doc, page, &dropped);
        let units: Vec<ObjectId> = {
            let mut out = Vec::new();
            for id in &selected {
                // Blocks inside stay whole; dropped groups no longer count.
                let u = groups::unit_of(doc, *id, false);
                if !out.contains(&u) {
                    out.push(u);
                }
            }
            out
        };
        let n = self.session().map_or(0, |s| {
            s.doc
                .children(page)
                .filter(|o| o.class == class::BLOCK)
                .count()
        });
        let name = format!("{}{}", self.i18n.tr("Block"), n + 1);
        let (_, block) = groups::group(page, &units, Some(&name));
        changes.extend(block);
        let label = self.i18n.tr("Block").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// The one component of block `block`, if it is a component with graphics (GED-028).
    pub fn block_component(&self, block: ObjectId) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let functions: Vec<ObjectId> = groups::members(doc, block)
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::function::CLASS)
            })
            .collect();
        match functions[..] {
            [f] => Some(f),
            _ => None,
        }
    }

    /// The function whose properties a double-click on element `id` opens: the component
    /// itself, or, with Grouping on, the function its group's properties go to (GED-012).
    pub fn properties_target(&self, id: ObjectId) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let grouping =
            self.settings.bool(seized_core::groups::GROUPING_SETTING) && !self.shift_held;
        let unit = groups::unit_of(doc, id, grouping);
        if unit != id {
            return groups::property_target(doc, unit, Some(id));
        }
        (doc.get(id)?.class == seized_core::function::CLASS).then_some(id)
    }

    /// The block the selection is (the outermost block of its first element).
    pub fn selected_block(&self) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let first = *self.element_selection.ids.first()?;
        let u = groups::unit_of(doc, first, false);
        (doc.get(u)?.class == class::BLOCK).then_some(u)
    }

    pub fn open_block_dialog(&mut self) {
        let Some(block) = self.selected_block() else {
            return;
        };
        let name = self
            .session()
            .and_then(|s| s.doc.get(block))
            .map(|o| o.text(BLOCK_NAME_KEY).to_string())
            .unwrap_or_default();
        self.dialog = Some(crate::state::Dialog::Block(BlockDialog { block, name }));
    }
}

/// Changes that remove the groups `dropped` from `page`: every member of one takes the
/// nearest group above it that stays, or none.
fn dissolve_all(doc: &Document, page: ObjectId, dropped: &HashSet<ObjectId>) -> Vec<Change> {
    let mut changes = Vec::new();
    for o in doc.children(page) {
        let Some(g) = groups::group_of(o).filter(|g| dropped.contains(g)) else {
            continue;
        };
        let mut above = doc.get(g).and_then(groups::group_of);
        while let Some(a) = above.filter(|a| dropped.contains(a)) {
            above = doc.get(a).and_then(groups::group_of);
        }
        changes.push(Change::SetProp {
            id: o.id,
            key: GROUP_KEY.into(),
            slot: 0,
            value: above.map(|a| Value::Text(a.to_string())),
        });
    }
    changes.extend(dropped.iter().map(|g| Change::Remove(*g)));
    changes
}

/// The block properties dialog (GED-056): its name (for DXF), how many objects it holds and
/// how many references show it, and Break up. True when it closes.
pub fn block_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut BlockDialog,
) -> bool {
    let objects = state
        .session()
        .map_or(0, |s| groups::members(&s.doc, d.block).len());
    egui::Grid::new("block_props")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Block name"));
            ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Number of objects"));
            ui.label(objects.to_string());
            ui.end_row();
            ui.label(i.tr("Number of references"));
            ui.label("1");
            ui.end_row();
        });
    if ui.button(i.tr("Break up block")).clicked() {
        if let Err(e) = state.break_up_selection() {
            state.status = e;
        }
        return true;
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let page = state
                .session()
                .and_then(|s| s.doc.get(d.block))
                .and_then(|o| o.parent);
            if let Some(page) = page {
                let change = Change::set(d.block, BLOCK_NAME_KEY, Value::Text(d.name.clone()));
                let label = i.tr("Block properties").to_string();
                if let Err(e) = state.commit_on_page(page, label, vec![change]) {
                    state.status = e;
                }
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// How Arrange moves things (GED-026).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Arrange {
    /// Evenly spaced between the first and the last, along x or y.
    Space { horizontal: bool },
    /// On one line through the middle of the two farthest apart.
    Align { horizontal: bool },
}

impl AppState {
    /// Foreground or Background (GED-026): the selected elements go to the top or the bottom
    /// of the page's stack, keeping their order among themselves.
    pub fn restack_selection(&mut self, how: seized_core::graphics::Restack) -> Result<(), String> {
        use seized_core::graphics::Restack;
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let chosen: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        let changes = seized_core::graphics::restack(doc, page, &chosen, how);
        let label = self.i18n.tr(match how {
            Restack::Front => "Foreground",
            Restack::Back => "Background",
            Restack::Forward => "Bring forward",
            Restack::Backward => "Send backward",
        });
        self.commit_on_page(page, label.to_string(), changes)
    }

    /// Space or align (GED-026) the selected elements that have an insertion point (texts
    /// and placed components). The grid is not considered: Align on grid afterwards.
    pub fn arrange_selection(&mut self, how: Arrange) -> Result<(), String> {
        let page = self
            .element_selection
            .page
            .ok_or("no elements are selected")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut points: Vec<(ObjectId, seized_geom::Point)> = self
            .element_selection
            .ids
            .iter()
            .filter_map(|id| doc.get(*id))
            // GED-026: texts and placed components, by their insertion points.
            .filter(|o| {
                o.class == class::TEXT
                    || (o.class == seized_core::function::CLASS
                        && seized_core::function::Function(o).is_placed(doc))
            })
            .filter_map(|o| match seized_core::graphics::shape_of(o) {
                Some(seized_geom::Shape::Point { at }) => Some((o.id, *at)),
                _ => None,
            })
            .collect();
        if points.len() < 2 {
            return Err("select two texts or symbols at least".into());
        }
        let moved: Vec<(ObjectId, seized_geom::Point)> = match how {
            Arrange::Space { horizontal } => {
                let along = |p: &seized_geom::Point| if horizontal { p.x } else { p.y };
                points.sort_by(|a, b| along(&a.1).total_cmp(&along(&b.1)));
                let (first, last) = (along(&points[0].1), along(&points[points.len() - 1].1));
                let step = (last - first) / (points.len() - 1) as f64;
                points
                    .iter()
                    .enumerate()
                    .map(|(k, (id, p))| {
                        let v = first + step * k as f64;
                        let q = if horizontal {
                            seized_geom::pt(v, p.y)
                        } else {
                            seized_geom::pt(p.x, v)
                        };
                        (*id, q)
                    })
                    .collect()
            }
            Arrange::Align { horizontal } => {
                let mut far = (points[0].1, points[0].1);
                for a in &points {
                    for b in &points {
                        if a.1.distance(b.1) > far.0.distance(far.1) {
                            far = (a.1, b.1);
                        }
                    }
                }
                let mid = far.0.mid(far.1);
                points
                    .iter()
                    .map(|(id, p)| {
                        let q = if horizontal {
                            seized_geom::pt(p.x, mid.y)
                        } else {
                            seized_geom::pt(mid.x, p.y)
                        };
                        (*id, q)
                    })
                    .collect()
            }
        };
        let changes = moved
            .into_iter()
            .map(|(id, at)| seized_core::graphics::set_shape(id, seized_geom::Shape::Point { at }))
            .collect();
        let label = self.i18n.tr(match how {
            Arrange::Space { .. } => "Space",
            Arrange::Align { .. } => "Align",
        });
        self.commit_on_page(page, label.to_string(), changes)
    }
}

#[cfg(test)]
mod symbol_tests {
    use crate::actions::tests::{Checked, test_state};
    use seized_core::command::Change;
    use seized_core::object::ObjectId;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::{Shape, pt};

    fn with_page() -> (tempfile::TempDir, Checked, ObjectId) {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s.open_pages()[0];
        (tmp, s, page)
    }

    fn at(s: &Checked, id: ObjectId) -> seized_geom::Point {
        match seized_core::graphics::shape_of(s.session().unwrap().doc.get(id).unwrap()) {
            Some(Shape::Point { at }) => *at,
            other => panic!("{other:?}"),
        }
    }

    fn select(s: &mut Checked, page: ObjectId, ids: &[ObjectId]) {
        s.element_selection.page = Some(page);
        s.element_selection.ids = ids.iter().copied().collect();
    }

    #[test]
    fn symbols_are_spaced_and_aligned_by_their_insertion_points() {
        // GED-026 acceptance: four symbols spaced horizontally have equal gaps between the
        // first and the last.
        let (_tmp, mut s, page) = with_page();
        let ids: Vec<ObjectId> = [
            (60.0, 200.0),
            (100.0, 204.0),
            (180.0, 196.0),
            (300.0, 200.0),
        ]
        .into_iter()
        .map(|(x, y)| {
            s.place_symbol(page, pt(x, y), "IEC_Symbol", 1, VariantName::A)
                .unwrap()
        })
        .collect();
        select(&mut s, page, &ids);
        s.arrange_selection(super::Arrange::Space { horizontal: true })
            .unwrap();
        let xs: Vec<f64> = ids.iter().map(|id| at(&s, *id).x).collect();
        assert_eq!(xs, [60.0, 140.0, 220.0, 300.0]);
        s.arrange_selection(super::Arrange::Align { horizontal: true })
            .unwrap();
        assert!(ids.iter().all(|id| at(&s, *id).y == 200.0));
    }

    #[test]
    fn a_component_takes_graphics_into_its_block_and_groups_open_their_main_function() {
        // GED-028: one component with graphics forms a block that still opens the
        // component; two components cannot share one. GED-012/025: a group of a symbol and
        // a graphic opens the symbol's properties from the graphic.
        let (_tmp, mut s, page) = with_page();
        let coil = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let other = s
            .place_symbol(page, pt(200.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let (line, change) = seized_core::graphics::new_element(
            page,
            Shape::Line {
                a: pt(90.0, 180.0),
                b: pt(110.0, 180.0),
            },
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("line", vec![change])
            .unwrap();
        select(&mut s, page, &[coil, other, line]);
        let err = s.block_selection().unwrap_err();
        assert!(err.contains("one component"), "{err}");
        select(&mut s, page, &[coil, line]);
        s.block_selection().unwrap();
        let block = s.selected_block().expect("a block");
        assert_eq!(s.block_component(block), Some(coil));
        // Break it up again, then group the symbol with the line.
        s.break_up_selection().unwrap();
        s.set_setting(seized_core::groups::GROUPING_SETTING, Value::Bool(true))
            .unwrap();
        select(&mut s, page, &[coil, line]);
        s.group_selection().unwrap();
        assert_eq!(s.properties_target(line), Some(coil));
        assert_eq!(
            s.properties_target(other),
            Some(other),
            "a loose component opens itself"
        );
    }

    #[test]
    fn a_property_value_that_is_a_hyperlink_is_placed_as_one() {
        // GED-045: placed, a property value holding a web address is a hyperlink.
        use seized_core::arrangement::{Arrangement, KEY, PlacedProperty};
        use seized_core::symbol::Placeholder;
        let (_tmp, mut s, page) = with_page();
        let coil = s
            .place_symbol(page, pt(100.0, 200.0), "IEC_Symbol", 1, VariantName::A)
            .unwrap();
        let arrangement = Arrangement {
            variant: VariantName::A,
            properties: vec![PlacedProperty::of(&Placeholder {
                rotated: None,
                property: "object_description".into(),
                slot: 0,
                at: pt(0.0, -10.0),
                align: 0,
                angle: 0.0,
            })],
        };
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "link",
                vec![
                    Change::set(
                        coil,
                        "object_description",
                        Value::Text("https://example.com/k1".into()),
                    ),
                    Change::set(coil, KEY, Value::Text(arrangement.to_text())),
                ],
            )
            .unwrap();
        let content = s.page_content(page).unwrap();
        let item = content
            .items
            .iter()
            .find(|it| it.id == coil && it.text.is_some())
            .expect("the placed text");
        assert_eq!(item.link.as_deref(), Some("https://example.com/k1"));
        assert!(s.open_document("https://example.com/k1"));
    }
}

#[cfg(test)]
mod device_group_tests {
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::function::{MAIN_KEY, REPRESENTATION_KEY, Representation};
    use seized_core::groups;
    use seized_core::macro_box as mb;
    use seized_core::value::Value;
    use seized_geom::pt;

    #[test]
    fn device_groups_are_made_in_macro_projects_only_and_explain_a_refusal() {
        // FUN-021 acceptance: a group failing the criteria gives an explanatory message and
        // no group; in a schematic project Ungroup leaves a device group alone.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let place = |s: &mut crate::state::AppState, x: f64| {
            s.place_symbol(
                page,
                pt(x, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap()
        };
        let (k1, q1) = (place(&mut s, 60.0), place(&mut s, 160.0));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "kinds",
                vec![
                    Change::set(k1, MAIN_KEY, Value::Bool(true)),
                    Change::set(q1, MAIN_KEY, Value::Bool(true)),
                    Change::set(
                        q1,
                        REPRESENTATION_KEY,
                        Value::Int(Representation::PairCrossReference.code()),
                    ),
                ],
            )
            .unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [k1, q1].into_iter().collect();
        let groups_on = |s: &crate::state::AppState| {
            s.session()
                .unwrap()
                .doc
                .of_class(seized_core::props::class::GROUP)
                .filter(|g| groups::is_device_group(g))
                .count()
        };
        assert!(s.device_group_selection().is_err(), "a schematic project");
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        // Only the multi-line main function: refused with the reason, no group.
        s.element_selection.ids = [k1].into_iter().collect();
        let e = s.device_group_selection().unwrap_err();
        assert!(e.contains("pair cross-reference"), "{e}");
        assert_eq!(groups_on(&s), 0);
        s.element_selection.ids = [k1, q1].into_iter().collect();
        s.device_group_selection().unwrap();
        assert_eq!(groups_on(&s), 1);
        // FUN-021: the placement goes, and comes back, as a whole. One function's placement
        // removed removes the group's, and placing the unplaced one brings the group along.
        let group = groups::device_group_of(&s.session().unwrap().doc, k1).unwrap();
        s.set_setting(groups::GROUPING_SETTING, Value::Bool(true))
            .unwrap();
        s.delete_placements(&[q1]).unwrap();
        let doc = &s.session().unwrap().doc;
        for id in [k1, q1] {
            let f = seized_core::function::Function(doc.get(id).unwrap());
            assert!(!f.is_placed(doc), "both functions lose their placement");
        }
        assert_eq!(
            groups::device_group_of(doc, k1),
            Some(group),
            "still a group"
        );
        assert_eq!(groups::with_device_groups(doc, &[q1]), [q1, k1]);
        s.place_existing(
            page,
            k1,
            pt(60.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(group).unwrap().parent, Some(page));
        assert_eq!(groups::device_group_of(doc, q1), Some(group));
        // Off, a function is on its own, and the group stays with the one placed.
        s.place_existing(
            page,
            q1,
            pt(160.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        s.set_setting(groups::GROUPING_SETTING, Value::Bool(false))
            .unwrap();
        s.delete_placements(&[q1]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(seized_core::function::Function(doc.get(k1).unwrap()).is_placed(doc));
        assert_eq!(doc.get(group).unwrap().parent, Some(page));
        // A schematic project's Ungroup handles element groups only.
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::SCHEMATIC_PROJECT.into()),
        )
        .unwrap();
        s.set_setting(groups::GROUPING_SETTING, Value::Bool(true))
            .unwrap();
        s.ungroup_selection().unwrap();
        assert_eq!(groups_on(&s), 1, "kept");
    }
}
