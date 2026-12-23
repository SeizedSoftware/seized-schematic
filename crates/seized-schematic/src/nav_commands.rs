//! Pop-up menu commands shared by the navigators (FUN-014, CON-020, CON-039, CON-044,
//! TRM-028, TRM-043, CAB-029, PLC-015): Assign, Edit in table, Insert into search results,
//! List with preselection and Select in tree act on the rows' objects the same way in each.

use eframe::egui;
use seized_core::object::ObjectId;

use crate::i18n::I18n;
use crate::state::AppState;

/// A navigator's tree or list view, with the list's preselection (FUN-014, CON-020,
/// CON-039, TRM-028, TRM-043: List with preselection, Select in tree).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ListMode {
    /// The list instead of the tree.
    pub list: bool,
    /// The objects the list is restricted to.
    pub preselection: Option<Vec<ObjectId>>,
    /// The list's sorting.
    pub sort: crate::table::Sort,
}

impl ListMode {
    /// Whether the list shows `id`: within the preselection when there is one.
    pub fn shows(&self, id: ObjectId) -> bool {
        self.preselection.as_ref().is_none_or(|p| p.contains(&id))
    }

    /// The Tree and List buttons, and the preselection with Show all.
    pub fn bar(&mut self, ui: &mut egui::Ui, i: &I18n) {
        ui.selectable_value(&mut self.list, false, i.tr("Tree"));
        ui.selectable_value(&mut self.list, true, i.tr("List"));
        if let Some(p) = &self.preselection {
            ui.weak(format!("{} {}", p.len(), i.tr("preselected")));
            if ui.small_button(i.tr("Show all")).clicked() {
                self.preselection = None;
            }
        }
    }

    /// Runs List with preselection or Select in tree on the navigator's selection; other
    /// commands are not about the view and come back.
    pub fn apply(&mut self, selected: &mut Vec<ObjectId>, c: Common) -> Option<Common> {
        match c {
            Common::ListPreselect(ids) => {
                self.list = true;
                *selected = ids.clone();
                self.preselection = Some(ids);
                None
            }
            Common::SelectInTree(id) => {
                self.list = false;
                *selected = vec![id];
                None
            }
            other => Some(other),
        }
    }
}

/// A click on a row, with the keys held.
pub type Click = Option<(ObjectId, egui::Modifiers)>;

/// Selects row `id` as `keys` ask: alone, added or taken away with Ctrl, with Shift from
/// `anchor`, the row clicked before, up to it in the order `order` of the rows.
pub fn select(
    selected: &mut Vec<ObjectId>,
    anchor: &mut Option<ObjectId>,
    id: ObjectId,
    keys: egui::Modifiers,
    order: &[ObjectId],
) {
    let at = |x: ObjectId| order.iter().position(|o| *o == x);
    let from = anchor.filter(|_| keys.shift).and_then(at);
    if let (Some(a), Some(b)) = (from, at(id)) {
        *selected = order[a.min(b)..=a.max(b)].to_vec();
        return;
    }
    *anchor = Some(id);
    if keys.command {
        match selected.iter().position(|x| *x == id) {
            Some(k) => {
                selected.remove(k);
            }
            None => selected.push(id),
        }
    } else {
        *selected = vec![id];
    }
}

/// A shared command asked for in a navigator's menu.
#[derive(Debug, Clone, PartialEq)]
pub enum Common {
    /// Assign these unplaced or placed functions to components, one after the other
    /// (FUN-016).
    Assign(Vec<ObjectId>),
    /// Route the connections of these functions through the topology (CAB-046).
    Route(Vec<ObjectId>),
    /// Edit the revision marker of these objects (CON-051, CAB-075).
    EditMarker(Vec<ObjectId>),
    /// Delete the revision markers of these objects.
    DeleteMarker(Vec<ObjectId>),
    /// Add these objects to the search results (FUN-014).
    InsertIntoResults(Vec<ObjectId>),
    /// Edit these objects in a table (FUN-014, EDT-045).
    EditInTable(Vec<ObjectId>),
    /// Fill the Go to list from this function: its cross-referenced functions or all its
    /// representations (FUN-014, TRM-028, EDT-036).
    GoToList(ObjectId, seized_core::find::GoTo),
    /// The list restricted to these objects.
    ListPreselect(Vec<ObjectId>),
    /// The tree with this object selected.
    SelectInTree(ObjectId),
}

/// The Go to variants of functions.
pub const GO_TO: [(&str, seized_core::find::GoTo); 2] = [
    (
        "Go to (cross-referenced)",
        seized_core::find::GoTo::CrossReferenced,
    ),
    (
        "Go to (all representation types)",
        seized_core::find::GoTo::AllRepresentations,
    ),
];

/// What a navigator's rows are, for the shared commands that fit them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rows {
    /// Functions of the project: Go to its other representations, Assign, Route.
    Functions,
    /// 3D items, which have other representations but are no components to assign.
    Items3d,
    Other,
}

/// The shared entries of a row's menu for `these` (the selection when it holds the row).
/// `rows`: what they are. `mode`: the navigator's view,
/// when it has a list: List with preselection in the tree, Select in tree in the list.
pub fn menu(
    ui: &mut egui::Ui,
    i: &I18n,
    these: &[ObjectId],
    rows: Rows,
    mode: Option<&ListMode>,
) -> Option<Common> {
    let mut ask = None;
    if rows != Rows::Other
        && let Some(id) = these.first()
    {
        for (label, which) in GO_TO {
            if ui.button(i.tr(label)).clicked() {
                ask = Some(Common::GoToList(*id, which));
                ui.close();
            }
        }
    }
    match mode {
        Some(m) if m.list => {
            if let Some(id) = these.first()
                && ui.button(i.tr("Select in tree")).clicked()
            {
                ask = Some(Common::SelectInTree(*id));
                ui.close();
            }
        }
        Some(_)
            if ui
                .button(i.tr("List with preselection"))
                .on_hover_text(i.tr("Show the selected functions in the list"))
                .clicked() =>
        {
            ask = Some(Common::ListPreselect(these.to_vec()));
            ui.close();
        }
        _ => {}
    }
    if rows == Rows::Functions && ui.button(i.tr("Assign")).clicked() {
        ask = Some(Common::Assign(these.to_vec()));
        ui.close();
    }
    if rows == Rows::Functions && ui.button(i.tr("Route (topology)")).clicked() {
        ask = Some(Common::Route(these.to_vec()));
        ui.close();
    }
    if ui.button(i.tr("Edit in table")).clicked() {
        ask = Some(Common::EditInTable(these.to_vec()));
        ui.close();
    }
    if ui.button(i.tr("Edit revision marker…")).clicked() {
        ask = Some(Common::EditMarker(these.to_vec()));
        ui.close();
    }
    if ui.button(i.tr("Delete revision marker")).clicked() {
        ask = Some(Common::DeleteMarker(these.to_vec()));
        ui.close();
    }
    if ui.button(i.tr("Insert into search results")).clicked() {
        ask = Some(Common::InsertIntoResults(these.to_vec()));
        ui.close();
    }
    ask
}

impl AppState {
    /// Synchronize selection (EDT-038): the objects selected in the editor (else in the
    /// device navigator) are selected in every navigator listing them, and their pages in
    /// the page navigator, the tree opened down to them. Returns how many objects.
    pub fn synchronize_selection(&mut self) -> usize {
        let ids: Vec<ObjectId> = if self.element_selection.ids.is_empty() {
            self.device_nav.selected.clone()
        } else {
            self.element_selection.ids.iter().copied().collect()
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return 0;
        };
        let (mut functions, mut connections, mut cables, mut boxes, mut placeholders) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
        let mut pages: Vec<ObjectId> = Vec::new();
        for o in ids.iter().filter_map(|id| doc.get(*id)) {
            let page = if o.class == seized_core::props::class::PAGE {
                Some(o.id)
            } else {
                o.parent.filter(|p| {
                    doc.get(*p)
                        .is_some_and(|p| p.class == seized_core::props::class::PAGE)
                })
            };
            if let Some(p) = page.filter(|p| !pages.contains(p)) {
                pages.push(p);
            }
            if seized_core::cable::is_cable(o) {
                cables.push(o.id);
            } else if o.class == seized_core::connection::CLASS {
                connections.push(o.id);
            } else if seized_core::macro_box::is(o) {
                boxes.push(o.id);
            } else if seized_core::placeholder::is(o) {
                placeholders.push(o.id);
            } else if o.class == seized_core::function::CLASS {
                functions.push(o.id);
            }
        }
        let n = ids.len();
        // The pages first: selecting pages clears the device navigator's selection.
        if !pages.is_empty() {
            crate::navigator::select_pages(self, &pages);
            self.nav.cursor_group = None;
            self.nav.reveal = true;
        }
        for (list, target) in [
            (functions, &mut self.device_nav.selected),
            (connections, &mut self.connection_nav.selected),
            (cables, &mut self.cable_nav.selected),
            (boxes, &mut self.macro_nav.selected),
            (placeholders, &mut self.placeholder_nav.selected),
        ] {
            if !list.is_empty() {
                *target = list;
            }
        }
        n
    }
}

/// The Edit revision marker window (CON-051, CAB-075).
#[derive(Debug, Clone, PartialEq)]
pub struct MarkerDialog {
    pub ids: Vec<ObjectId>,
    pub marker: seized_core::revision::Marker,
    pub text: String,
}

impl AppState {
    fn edit_marker(&mut self, ids: Vec<ObjectId>) {
        use seized_core::revision as rv;
        let first = self
            .session()
            .and_then(|s| ids.iter().find_map(|id| s.doc.get(*id)));
        self.marker_dialog = Some(MarkerDialog {
            marker: first.and_then(rv::marker).unwrap_or(rv::Marker::Changed),
            text: first
                .map(|o| o.text(rv::MARKER_TEXT_KEY).to_string())
                .unwrap_or_default(),
            ids,
        });
    }

    /// Gives `ids` revision marker `marker` with its note, or takes theirs away.
    pub fn set_markers(
        &mut self,
        ids: &[ObjectId],
        marker: Option<seized_core::revision::Marker>,
        text: &str,
    ) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr("Edit revision marker").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = seized_core::revision::set_object_markers(&p.session.doc, ids, marker, text);
        if changes.is_empty() {
            return Err("The selection has no revision markers".into());
        }
        // The markers are the program's own data, read-only to edits of properties.
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }
}

/// The Edit revision marker window, while open.
pub fn marker_window(state: &mut AppState, ctx: &egui::Context) {
    use seized_core::format::Choice;
    use seized_core::revision::Marker;
    let Some(mut d) = state.marker_dialog.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Edit revision marker"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::ComboBox::from_label(i.tr("Revision marker"))
                .selected_text(i.tr(d.marker.name()))
                .show_ui(ui, |ui| {
                    for m in Marker::ALL {
                        ui.selectable_value(&mut d.marker, *m, i.tr(m.name()));
                    }
                });
            let l = ui.label(i.tr("Text"));
            ui.text_edit_singleline(&mut d.text).labelled_by(l.id);
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    match answer {
        Some(true) => {
            if let Err(e) = state.set_markers(&d.ids, Some(d.marker), &d.text) {
                state.status = e;
            }
        }
        Some(false) => {}
        None => state.marker_dialog = Some(d),
    }
}

/// A navigator's view and selection.
pub type View = fn(&mut AppState) -> (&mut ListMode, &mut Vec<ObjectId>);

/// Runs a shared command; failures go to the status line. `view` gives the navigator's
/// view and selection for the commands about them.
pub fn run(state: &mut AppState, c: Common, view: Option<View>) {
    let c = match view {
        Some(view) => {
            let (mode, selected) = view(state);
            match mode.apply(selected, c) {
                Some(c) => c,
                None => return,
            }
        }
        None => c,
    };
    match c {
        Common::Assign(queue) => {
            if state.open_pages().is_empty() {
                state.status = state
                    .i18n
                    .tr("Open a page to assign functions on")
                    .to_string();
            } else {
                state.start_tool(crate::tools::Tool::AssignFunction { queue });
            }
        }
        Common::Route(ids) => {
            if let Err(e) = state.route_selection(&ids) {
                state.status = e;
            }
        }
        Common::EditMarker(ids) => state.edit_marker(ids),
        Common::DeleteMarker(ids) => {
            if let Err(e) = state.set_markers(&ids, None, "") {
                state.status = e;
            }
        }
        Common::InsertIntoResults(ids) => {
            if let Err(e) = state.insert_into_results(&ids) {
                state.status = e;
            }
        }
        Common::GoToList(id, which) => {
            if let Err(e) = state.fill_go_to(id, which) {
                state.status = e;
            }
        }
        Common::EditInTable(ids) => {
            if let Err(e) = state.open_table_edit(ids) {
                state.status = e;
            }
        }
        // Only navigators with a list offer them.
        Common::ListPreselect(_) | Common::SelectInTree(_) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_with_preselection_and_select_in_tree() {
        // FUN-014, CON-039, TRM-028: List with preselection restricts the list to the
        // objects and selects them; Select in tree goes back to the tree with one selected.
        let (a, b, c) = (ObjectId::new(), ObjectId::new(), ObjectId::new());
        let mut mode = ListMode::default();
        let mut selected = vec![c];
        assert!(mode.shows(c));
        assert_eq!(
            mode.apply(&mut selected, Common::ListPreselect(vec![a, b])),
            None
        );
        assert!(mode.list);
        assert_eq!(selected, vec![a, b]);
        assert!(mode.shows(a) && !mode.shows(c));
        assert_eq!(mode.apply(&mut selected, Common::SelectInTree(b)), None);
        assert!(!mode.list);
        assert_eq!(selected, vec![b]);
        // Other commands are not about the view.
        let assign = Common::Assign(vec![a]);
        assert_eq!(mode.apply(&mut selected, assign.clone()), Some(assign));
    }

    #[test]
    fn the_editors_selection_is_synchronised_into_the_navigators() {
        // EDT-038: Synchronize selection selects a function selected in the editor in the
        // device navigator and its page in the page navigator.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let other = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let page = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                page,
                seized_geom::Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.selected_page = Some(other);
        s.element_selection.page = Some(page);
        s.element_selection.ids = [k].into_iter().collect();
        assert_eq!(s.synchronize_selection(), 1);
        assert_eq!(s.device_nav.selected, [k]);
        assert_eq!(s.selected_page, Some(page));
    }
}
