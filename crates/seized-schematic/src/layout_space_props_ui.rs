//! The properties dialog of a layout space (P3D-002): its name, structure identifiers and
//! description, in a macro project the macros it is generated as, and its further properties.

use crate::i18n::I18n;
use crate::property_panel::{self, GridDoc, Mode};
use crate::state::{AppState, Dialog};
use eframe::egui;
use seized_core::command::Change;
use seized_core::identifier::Block;
use seized_core::layout_space as ls;
use seized_core::macro_box::MacroName;
use seized_core::macro3d::space;
use seized_core::object::ObjectId;
use seized_core::value::Value;

/// The macro a layout space of a macro project is generated as.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroData {
    pub name: String,
    pub description: String,
    pub variant: char,
    pub version: String,
    /// The project it was last saved from.
    pub source_project: String,
    pub source_reference: String,
    /// The further rows of the Macro definition.
    pub more_names: Vec<MacroName>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LayoutSpaceDialog {
    pub id: ObjectId,
    pub name: String,
    pub description: String,
    pub structure: Vec<(Block, String)>,
    /// The sub-dialog of the structure identifiers, with the values as they are edited.
    pub editing: Option<Vec<(Block, String)>>,
    /// Only in macro projects.
    pub macros: Option<MacroData>,
    pub error: Option<String>,
}

impl AppState {
    /// Opens the properties of layout space `id`; false when it is none.
    pub(crate) fn open_space_properties(&mut self, id: ObjectId) -> bool {
        let macro_project = self.is_macro_project();
        let o = self.session().and_then(|s| s.doc.get(id));
        let Some(o) = o.filter(|o| o.class == ls::CLASS) else {
            return false;
        };
        let text = |key: &str| o.text(key).to_string();
        let macros = macro_project.then(|| MacroData {
            name: space::name(o).to_string(),
            description: text(space::DESCRIPTION_KEY),
            variant: space::letter(o),
            version: text(space::VERSION_KEY),
            source_project: text(space::SOURCE_PROJECT_KEY),
            source_reference: text(space::SOURCE_REFERENCE_KEY),
            more_names: space::names(o).into_iter().skip(1).collect(),
        });
        self.dialog = Some(Dialog::LayoutSpace(LayoutSpaceDialog {
            id,
            name: text(ls::NAME_KEY),
            description: text(ls::DESCRIPTION_KEY),
            structure: ls::structure_blocks().map(|b| (b, text(b.key()))).collect(),
            editing: None,
            macros,
            error: None,
        }));
        true
    }

    /// Applies the dialog, one step.
    pub fn apply_layout_space(&mut self, d: &LayoutSpaceDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(d.id).ok_or("The layout space no longer exists")?;
        if d.name.trim().is_empty() {
            return Err("Enter a name".into());
        }
        let mut rows = vec![
            (ls::NAME_KEY, d.name.trim().to_string()),
            (ls::DESCRIPTION_KEY, d.description.trim().to_string()),
        ];
        rows.extend(
            d.structure
                .iter()
                .map(|(b, v)| (b.key(), v.trim().to_string())),
        );
        let mut names = Vec::new();
        if let Some(m) = &d.macros {
            rows.extend([
                (space::VARIANT_KEY, m.variant.to_string()),
                (space::VERSION_KEY, m.version.trim().to_string()),
                (
                    space::SOURCE_REFERENCE_KEY,
                    m.source_reference.trim().to_string(),
                ),
            ]);
            // The macro is named as the layout space as long as nothing else was entered.
            let same = [o.text(ls::NAME_KEY), d.name.trim(), ""].contains(&m.name.trim());
            let own = o.text(space::NAME_KEY).is_empty() && same;
            names.push(MacroName {
                name: if own { String::new() } else { m.name.clone() },
                description: m.description.clone(),
            });
            let named = |r: &&MacroName| !r.name.trim().is_empty();
            names.extend(m.more_names.iter().filter(named).cloned());
        }
        let mut changes: Vec<Change> = rows
            .into_iter()
            .map(|(key, v)| Change::SetProp {
                id: d.id,
                key: key.into(),
                slot: 0,
                value: (!v.is_empty()).then_some(Value::Text(v)),
            })
            .collect();
        if d.macros.is_some() {
            changes.extend(space::set_names(d.id, &names));
        }
        // Only what differs; a layout space without a variant is generated as A.
        changes.retain(|c| {
            let Change::SetProp { key, value, .. } = c else {
                return true;
            };
            let default = key == space::VARIANT_KEY
                && o.get(key).is_none()
                && *value == Some(Value::Text("A".into()));
            o.get(key) != value.as_ref() && !default
        });
        self.commit_sizes_3d("Layout space properties", changes)
    }
}

/// A text field as wide as an identifier with its parts needs.
fn field(text: &mut String) -> egui::TextEdit<'_> {
    egui::TextEdit::singleline(text).min_size(egui::vec2(280.0, 0.0))
}

/// Show the dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut LayoutSpaceDialog,
) -> bool {
    let syntax = state.page_structure.syntax.clone();
    egui::Grid::new("layout_space")
        .num_columns(3)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Name"));
            ui.add(field(&mut d.name)).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Structure identifiers"));
            let set = d.structure.iter().filter(|(_, v)| !v.trim().is_empty());
            let mut full = syntax.format_blocks(set.map(|(b, v)| (*b, v.trim())));
            ui.add_enabled(false, field(&mut full)).labelled_by(l.id);
            let more = ui.small_button("…");
            if more
                .accessible_name(i.tr("Structure identifiers"))
                .clicked()
            {
                d.editing = Some(d.structure.clone());
            }
            ui.end_row();
            let l = ui.label(i.tr("Description"));
            ui.add(field(&mut d.description)).labelled_by(l.id);
            ui.end_row();
        });
    if let Some(m) = &mut d.macros {
        ui.separator();
        ui.strong(i.tr("3D macro"));
        macro_ui(ui, i, m);
    }
    egui::CollapsingHeader::new(i.tr("Further properties"))
        .id_salt("layout_space_properties")
        .show(ui, |ui| further(state, ui, d.id));
    // Enter and Escape belong to the sub-dialog while it is open, also those that close it.
    let below = d.editing.is_some() || state.identifier_picker.is_some();
    structure_dialog(state, ui, i, d);
    crate::backstage::show_error(ui, &d.error);
    if below {
        return false;
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_layout_space(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

fn macro_ui(ui: &mut egui::Ui, i: &I18n, m: &mut MacroData) {
    egui::Grid::new("layout_space_macro")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Variant"));
            egui::ComboBox::from_id_salt("layout_space_variant")
                .selected_text(m.variant.to_string())
                .show_ui(ui, |ui| {
                    for c in seized_core::macros::LETTERS {
                        ui.selectable_value(&mut m.variant, c, c.to_string());
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            for (label, v) in [
                ("Version", &mut m.version),
                ("Source / reference", &mut m.source_reference),
            ] {
                let l = ui.label(i.tr(label));
                ui.add(field(v)).labelled_by(l.id);
                ui.end_row();
            }
            ui.label(i.tr("Source project"));
            ui.label(&m.source_project);
            ui.end_row();
        });
    ui.label(i.tr("Macro definition"));
    crate::macro_box_ui::names_table(ui, i, (&mut m.name, &mut m.description), &mut m.more_names);
}

/// The layout space's other properties, each applied as it is entered.
fn further(state: &mut AppState, ui: &mut egui::Ui, id: ObjectId) {
    let shown = |key: &str| {
        [ls::NAME_KEY, ls::DESCRIPTION_KEY].contains(&key)
            || key.starts_with("macro3d.")
            || ls::structure_blocks().any(|b| b.key() == key)
    };
    let mut rows = property_panel::rows_for(state, GridDoc::Project, ls::CLASS, &[id], Mode::All);
    rows.retain(|(p, _)| !shown(&p.key));
    let mut edit = None;
    egui::ScrollArea::vertical()
        .id_salt("layout_space_rows")
        .max_height(240.0)
        .show(ui, |ui| {
            edit = property_panel::property_grid(
                state,
                GridDoc::Project,
                ui,
                "layout_space_grid",
                ls::CLASS,
                &[id],
                &rows,
                "",
            );
        });
    if let Some(e) = edit {
        let fmt = state.display_format();
        property_panel::apply_edit(state, GridDoc::Project, e, &fmt);
    }
    if let Some(m) = &state.prop_ui.message {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
}

/// The sub-dialog of the structure identifiers.
fn structure_dialog(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut LayoutSpaceDialog) {
    let Some(mut values) = d.editing.take() else {
        return;
    };
    if let Some((block, value)) = state.picked_identifier.take()
        && let Some((_, v)) = values.iter_mut().find(|(b, _)| *b == block)
    {
        *v = value;
    }
    let syntax = state.page_structure.syntax.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Structure identifiers"))
        .id(egui::Id::unique("layout_space_structure"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .default_pos(ui.min_rect().min + egui::vec2(40.0, 40.0))
        .show(ui.ctx(), |ui| {
            if let Some(b) = crate::app::structure_grid(ui, i, &mut values, &syntax) {
                state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(b));
            }
            if state.identifier_picker.is_none() {
                answer = crate::app::ok_cancel(ui, i, "OK");
            }
        });
    match answer {
        Some(true) => d.structure = values,
        Some(false) => {}
        None => d.editing = Some(values),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn one_layout_space_is_generated_as_every_macro_of_its_definition() {
        // P3D-002: one prepared layout generates several macros.
        // The structure identifiers and the source are kept, the source project is the
        // program's.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.macros_dir = tmp.path().join("macros");
        s.create_project(tmp.path(), "M").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        s.layout_space_properties(space);
        let Some(Dialog::LayoutSpace(d)) = s.dialog.take() else {
            panic!("no dialog");
        };
        assert_eq!(d.macros, None, "a schematic project generates no macros");
        let kind = seized_core::macro_box::PROJECT_TYPE_SETTING;
        s.set_setting(kind, Value::Text("macro".into())).unwrap();
        s.layout_space_properties(space);
        let Some(Dialog::LayoutSpace(mut d)) = s.dialog.take() else {
            panic!("no dialog");
        };
        // Nothing entered changes nothing.
        s.apply_layout_space(&d).unwrap();
        let o = |s: &AppState| s.session().unwrap().doc.get(space).unwrap().clone();
        assert!(
            [space::NAME_KEY, space::VARIANT_KEY]
                .iter()
                .all(|k| o(&s).get(k).is_none())
        );
        d.name = "Panels".into();
        let location = d
            .structure
            .iter_mut()
            .find(|(b, _)| *b == Block::LocationDesignation);
        location.unwrap().1 = "A1".into();
        let m = d.macros.as_mut().unwrap();
        assert_eq!((m.name.as_str(), m.variant), ("1", 'A'));
        (m.name, m.variant) = ("Panels/Large".into(), 'B');
        m.source_reference = "Drawing 7".into();
        m.more_names = ["Panels/Wide", " "]
            .map(|n| MacroName {
                name: n.into(),
                description: "Also".into(),
            })
            .to_vec();
        s.apply_layout_space(&d).unwrap();
        assert_eq!(o(&s).text(Block::LocationDesignation.key()), "A1");
        let folders = Default::default();
        let out = s.generate_macros(None, false, &folders).unwrap();
        assert_eq!((out.failed.len(), out.written.len()), (0, 2));
        for file in ["Large", "Wide"] {
            let path = s.macros_dir.join("Panels").join(format!("{file}.sschlm"));
            let stored = crate::macro3d_ui::read_macro(&path, Some('B'));
            assert!(stored.is_ok(), "{file}");
        }
        // Generating leaves the definition as it is and notes the source project.
        let names: Vec<String> = space::names(&o(&s)).into_iter().map(|n| n.name).collect();
        assert_eq!(names, ["Panels/Large", "Panels/Wide"]);
        assert_eq!(o(&s).text(space::SOURCE_REFERENCE_KEY), "Drawing 7");
        assert!(!o(&s).text(space::SOURCE_PROJECT_KEY).is_empty());
    }
}
