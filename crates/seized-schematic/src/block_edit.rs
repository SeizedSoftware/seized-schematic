//! Properties of the objects chosen in a navigator or the results list (EDT-042): one object
//! opens its own dialog, several are block-edited together. A selection mixing types edits
//! one of them, chosen in the dialog; differing values show as `<<...>>` and a value typed
//! over them unifies them.

use eframe::egui;
use seized_core::logic3d as lg;
use seized_core::object::ObjectId;

use crate::i18n::I18n;
use crate::property_panel::{self, Mode, ObjectType};
use crate::state::{AppState, Dialog};

/// Block editing of several objects (EDT-042).
#[derive(Debug, Clone, PartialEq)]
pub struct BlockEditDialog {
    pub ids: Vec<ObjectId>,
    /// The type edited when the objects mix types.
    pub object_type: Option<String>,
    pub mode: Mode,
    pub find: String,
    /// The Logic tab of a handle is shown (P3D-028).
    pub logic: bool,
}

/// The object selection before the properties of a selection holding bus ports and PLC
/// connection points (NEWS-015): which of its types to edit.
#[derive(Debug, Clone, PartialEq)]
pub struct ObjectSelectionDialog {
    pub types: Vec<ObjectType>,
    pub chosen: usize,
}

/// What the objects of a block edit belong to: these never mix (EDT-042: pages only within
/// the page navigator, projects only in project management).
#[derive(PartialEq)]
enum Kind {
    Schematic,
    Page,
    Project,
}

impl AppState {
    /// Properties of `ids` (EDT-042): one function, connection, interruption point,
    /// potential or definition point opens its own dialog, pages the page properties,
    /// anything else the block editing dialog.
    pub fn edit_properties(&mut self, ids: Vec<ObjectId>) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut found: Vec<ObjectId> = Vec::new();
        for id in ids {
            if doc.get(id).is_some() && !found.contains(&id) {
                found.push(id);
            }
        }
        let kind = |id: &ObjectId| match doc.get(*id).map(|o| o.class.as_str()) {
            Some(seized_core::props::class::PAGE) => Kind::Page,
            Some(seized_core::props::class::PROJECT) => Kind::Project,
            _ => Kind::Schematic,
        };
        let first = kind(found.first().ok_or("Select entries")?);
        if found.iter().any(|id| kind(id) != first) {
            return Err(
                "Schematic objects, page data and project data cannot be edited together: \
                 change the selection"
                    .into(),
            );
        }
        let types = property_panel::object_types(doc, &found);
        let has = |k: &str| types.iter().any(|t| t.key == k);
        if has(property_panel::BUS_PORT_TYPE) && has(property_panel::PLC_POINT_TYPE) {
            self.dialog = Some(Dialog::ObjectSelection(ObjectSelectionDialog {
                types: types
                    .into_iter()
                    .filter(|t| t.key != property_panel::ALL_COMPONENTS)
                    .collect(),
                chosen: 0,
            }));
        } else if let [id] = found[..] {
            self.open_properties(id, false);
        } else if found
            .iter()
            .all(|id| doc.get(*id).is_some_and(seized_core::bundle::is))
        {
            self.open_bundle_points(&found);
        } else if first == Kind::Page {
            self.dialog = Some(self.page_properties_for(found).ok_or("Select entries")?);
        } else {
            self.dialog = Some(Dialog::BlockEdit(BlockEditDialog {
                ids: found,
                object_type: None,
                mode: Mode::Filled,
                find: String::new(),
                logic: false,
            }));
        }
        Ok(())
    }

    /// The objects Properties opens for the graphical editor's selection: a component's
    /// function for each element belonging to one, else the element itself.
    fn selection_properties(&self) -> Vec<ObjectId> {
        self.element_selection
            .ids
            .iter()
            .map(|id| self.properties_target(*id).unwrap_or(*id))
            .collect()
    }

    /// Properties of the graphical editor's selection (`edit.properties`).
    pub fn edit_selection_properties(&mut self) -> Result<(), String> {
        let ids = self.selection_properties();
        self.edit_properties(ids)
    }

    /// Properties dialog `d` with the project's data as it is now (PRJ-054: the user who
    /// held it is done); a dialog that reads the project as it draws stays itself.
    pub(crate) fn reopened(&mut self, d: Dialog) -> Dialog {
        match &d {
            Dialog::BlockEdit(_) => return d,
            Dialog::PageProperties { ids, .. } => {
                return self.page_properties_for(ids.clone()).unwrap_or(d);
            }
            Dialog::Text(t) => {
                if let crate::text_ui::TextTarget::Edit(id) = t.target {
                    self.open_text(id);
                }
            }
            Dialog::Hyperlink(h) => {
                if let Some(id) = h.id {
                    self.open_hyperlink_dialog(id);
                }
            }
            Dialog::Comment(c) => {
                if let crate::comment_ui::Target::Edit(id) = c.target
                    && let Err(e) = self.ask_edit_comment(id)
                {
                    self.status = e;
                }
            }
            _ => {
                if let Some(id) = d.edited().first() {
                    self.open_properties(*id, d.is_global());
                }
            }
        }
        self.dialog.take().unwrap_or(d)
    }

    /// The properties dialog of object `id`, by its class; `global`: Properties (global)
    /// where the class has it (DEV-047, CON-020).
    pub fn open_properties(&mut self, id: ObjectId, global: bool) {
        use seized_core::{connection, definition_point, function, interruption, potential};
        let Some(class) = self
            .session()
            .and_then(|s| s.doc.get(id))
            .map(|o| o.class.clone())
        else {
            return;
        };
        match class.as_str() {
            function::CLASS if global => self.open_component_global(id),
            function::CLASS => self.open_component(id),
            connection::CLASS if global => self.open_connection_global(id),
            connection::CLASS => self.open_connection(id),
            interruption::CLASS if global => self.open_interruption_point_global(id),
            interruption::CLASS => self.open_interruption_point(id),
            seized_core::bundle::CLASS => self.open_bundle_points(&[id]),
            potential::CLASS => self.open_potential_point(id),
            seized_core::net::CLASS => self.open_net_point(id),
            seized_core::piping::CLASS => self.open_piping_point(id),
            definition_point::CLASS => self.open_definition_point(id),
            seized_core::segment_graphics::CLASS => self.open_placed_segment(id),
            seized_core::segments::CLASS => self.open_segment(id),
            seized_core::props::class::PAGE => {
                self.dialog = self.page_properties_for(vec![id]);
            }
            _ => {
                self.dialog = Some(Dialog::BlockEdit(BlockEditDialog {
                    ids: vec![id],
                    object_type: None,
                    mode: Mode::Filled,
                    find: String::new(),
                    logic: false,
                }));
            }
        }
    }
}

/// The object selection dialog (NEWS-015); true when it closes. OK opens the properties of
/// the objects of the chosen type.
pub fn object_selection_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ObjectSelectionDialog,
) -> bool {
    ui.label(i.tr("The selection holds different kinds of objects. Edit:"));
    for (k, t) in d.types.iter().enumerate() {
        let text = format!("{} ({})", i.tr(&t.label), t.objs.len());
        ui.radio_value(&mut d.chosen, k, text);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.edit_properties(d.types[d.chosen].objs.clone()) {
                state.status = e;
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The block editing dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut BlockEditDialog,
) -> bool {
    let Some(sess) = state.session() else {
        return true;
    };
    d.ids.retain(|id| sess.doc.get(*id).is_some());
    if d.ids.is_empty() {
        return true;
    }
    if let [id] = d.ids[..]
        && sess.doc.get(id).and_then(lg::kind) == Some(lg::Kind::Handle)
    {
        ui.horizontal(|ui| {
            ui.selectable_value(&mut d.logic, false, i.tr("Properties"));
            ui.selectable_value(&mut d.logic, true, i.tr("Handle logic"));
        });
        ui.separator();
        if d.logic {
            crate::logic3d_ui::handle_logic_ui(state, ui, i, id);
            ui.separator();
            return ui.button(i.tr("Close")).clicked()
                || ui.input(|i| i.key_pressed(egui::Key::Escape));
        }
    }
    let Some(sess) = state.session() else {
        return true;
    };
    let types = property_panel::object_types(&sess.doc, &d.ids);
    let chosen = property_panel::chosen_type(&types, d.object_type.as_deref());
    if let Some(k) = property_panel::type_picker(ui, i, "block_edit_type", &types, &chosen) {
        d.object_type = Some(k);
    }
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.mode, Mode::All, i.tr("All"));
        ui.selectable_value(&mut d.mode, Mode::Filled, i.tr("Filled"));
        ui.selectable_value(&mut d.mode, Mode::Scheme, i.tr("Scheme"));
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    });
    ui.separator();
    let mut edit = None;
    crate::multi_user_ui::fields(ui, i, |ui| {
        if let Some(t) = types.iter().find(|t| t.key == chosen) {
            let ObjectType {
                key, class, objs, ..
            } = t;
            ui.strong(format!("{} ({})", i.tr(&t.label), objs.len()));
            let rows = if key == property_panel::ALL_COMPONENTS {
                property_panel::common_component_rows(state)
            } else {
                property_panel::rows_for(
                    state,
                    property_panel::GridDoc::Project,
                    class,
                    objs,
                    d.mode,
                )
            };
            let find = d.find.to_lowercase();
            egui::ScrollArea::vertical()
                .id_salt("block_edit_rows")
                .max_height(360.0)
                .vscroll(crate::multi_user_ui::scrolls(ui))
                .show(ui, |ui| {
                    edit = property_panel::property_grid(
                        state,
                        property_panel::GridDoc::Project,
                        ui,
                        ("block_edit_grid", class),
                        class,
                        objs,
                        &rows,
                        &find,
                    );
                });
        }
    });
    if let Some(e) = edit {
        let fmt = state.display_format();
        property_panel::apply_edit(state, property_panel::GridDoc::Project, e, &fmt);
    }
    if let Some(m) = &state.prop_ui.message {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
    ui.separator();
    ui.button(i.tr("Close")).clicked() || ui.input(|i| i.key_pressed(egui::Key::Escape))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::PageType;
    use seized_geom::pt;

    #[test]
    fn a_texts_format_properties_lead_with_the_layer() {
        // NEWS-008: the layer first; the text display properties of the Format group are
        // offered beside it.
        use seized_core::text as t;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let rows = property_panel::rows_for(
            &s,
            property_panel::GridDoc::Project,
            seized_core::props::class::TEXT,
            &[],
            Mode::All,
        );
        let format: Vec<&str> = rows
            .iter()
            .filter(|(d, _)| d.category == "Format")
            .map(|(d, _)| d.key.as_str())
            .collect();
        assert_eq!(format[0], seized_core::layers::LAYER_KEY);
        for k in [t::ANGLE_KEY, t::ROW_SPACING_KEY] {
            assert!(format.contains(&k), "{k}");
        }
    }

    #[test]
    fn a_selection_of_a_bus_port_and_a_plc_input_asks_which_to_edit() {
        // NEWS-015 acceptance: one PLC input and one bus port selected in the graphical
        // editor; Properties asks first, then opens the dialog of the type chosen.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let [input, port] = [(60.0, 35), (120.0, 52)].map(|(x, n)| {
            s.place_symbol(
                page,
                pt(x, 200.0),
                "IEC_Symbol",
                n,
                seized_core::symbol::VariantName::A,
            )
            .unwrap()
        });
        s.dialog = None;
        s.element_selection.on_page(page);
        s.element_selection.ids = [input, port].into_iter().collect();
        s.edit_selection_properties().unwrap();
        let Some(Dialog::ObjectSelection(d)) = &s.dialog else {
            panic!("the object selection opens");
        };
        let labels: Vec<&str> = d.types.iter().map(|t| t.label.as_str()).collect();
        assert_eq!(labels, ["PLC connection point", "Bus port"]);
        let objs = d.types[1].objs.clone();
        s.edit_properties(objs).unwrap();
        assert!(matches!(&s.dialog, Some(Dialog::Component(d)) if d.id == port));
    }

    #[test]
    fn a_navigator_selection_of_two_types_lets_the_user_choose_one() {
        // EDT-042 acceptance: a coil and a contact chosen together are block-edited, the
        // type picked in the dialog (or both as "All components"); one opens its own
        // dialog; pages and schematic objects never mix.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let ids: Vec<ObjectId> = [(100.0, 1), (200.0, 4)]
            .into_iter()
            .map(|(x, n)| {
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    "IEC_Symbol",
                    n,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        s.edit_properties(vec![ids[1]]).unwrap();
        assert!(matches!(s.dialog, Some(Dialog::Component(_))));
        s.dialog = None;
        s.edit_properties(vec![ids[0], ids[1], ids[0]]).unwrap();
        let Some(Dialog::BlockEdit(d)) = &s.dialog else {
            panic!("{:?}", s.dialog);
        };
        assert_eq!(d.ids, ids);
        let types = property_panel::object_types(&s.session().unwrap().doc, &d.ids);
        assert_eq!(types.len(), 3);
        assert_eq!(
            types.last().map(|t| t.key.as_str()),
            Some(property_panel::ALL_COMPONENTS)
        );
        assert!(
            s.edit_properties(vec![ids[0], page])
                .unwrap_err()
                .contains("cannot be edited together")
        );
    }
}
