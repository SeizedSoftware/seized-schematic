//! Generate terminals (devices) (T5.12; spec TRM-033): terminal devices of a part, one
//! terminal per terminal template, designated by a numbering pattern. Opened from the
//! terminal strips navigator (DT editable) and the strip editor (DT fixed).

use seized_core::object::ObjectId;
use seized_core::terminal_devices as td;

use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::state::AppState;

/// The dialog, open.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewTerminals {
    pub full_dt: String,
    /// From the strip editor: the strip's DT stays.
    pub dt_fixed: bool,
    pub pattern: String,
    pub number: String,
    pub variant: String,
    pub by_levels: bool,
    /// From the strip editor: the new devices go below this terminal's device (TRM-030).
    pub after: Option<ObjectId>,
    /// The part chooser, open.
    pub chooser: Option<Box<PartsEditor>>,
    pub error: Option<String>,
}

impl NewTerminals {
    pub fn for_strip(full_dt: String, dt_fixed: bool) -> Self {
        NewTerminals {
            full_dt,
            dt_fixed,
            by_levels: true,
            ..Default::default()
        }
    }
}

impl AppState {
    /// How many functions the dialog's pattern and part give (TRM-033): `None` while either
    /// is not usable.
    pub fn new_terminal_count(&self, d: &NewTerminals) -> Option<usize> {
        let names = td::designations(&d.pattern).ok()?;
        let db = self.parts.as_ref()?;
        let part = seized_core::parts::find(&db.session.doc, d.number.trim(), d.variant.trim())?;
        let levels = td::terminal_templates(&db.session.doc, part.id).len();
        if levels == 0 {
            return None;
        }
        Some(if d.by_levels {
            names.len()
        } else {
            names.len() * levels
        })
    }

    /// Generates the terminal devices of `d` unplaced, one step (TRM-033).
    pub fn generate_terminal_devices(
        &mut self,
        d: &NewTerminals,
    ) -> Result<Vec<Vec<ObjectId>>, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let syntax = self.page_structure.syntax.clone();
        let dt = seized_core::device_tag::DtSettings::from_settings(&self.settings);
        let tag = seized_core::device_tag::from_displayed(
            &d.full_dt,
            &seized_core::device_tag::Context::default(),
            &syntax,
            &dt,
        )
        .map_err(|e| e.to_string())?;
        let c = self.completion();
        let db = self.parts_database()?;
        let central = db.session.doc.clone();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut g = td::generate(
            &p.session.doc,
            &central,
            p.root,
            &tag,
            d.number.trim(),
            d.variant.trim(),
            &d.pattern,
            d.by_levels,
            &c,
        )?;
        if let Some(after) = d.after
            && let Some(s) = seized_core::terminal::strip_of(&p.session.doc, after, &c)
        {
            td::place_after(&p.session.doc, &s, after, &mut g, &c);
        }
        let label = self.i18n.tr("New terminals (devices)").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, g.changes)
            .map_err(|e| e.to_string())?;
        Ok(g.devices)
    }
}

/// The dialog's contents; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut NewTerminals) -> bool {
    egui::Grid::new("new_terminals")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Full DT"));
            ui.add_enabled(!d.dt_fixed, egui::TextEdit::singleline(&mut d.full_dt))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Numbering pattern"));
            ui.text_edit_singleline(&mut d.pattern)
                .on_hover_text(i.tr("For example 1,1+,1-,1PE,2-5PE"))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Part number"));
            ui.horizontal(|ui| {
                ui.text_edit_singleline(&mut d.number).labelled_by(l.id);
                if ui.button("…").clicked() {
                    match state.parts_database() {
                        Ok(_) => {
                            d.chooser = Some(Box::new(PartsEditor {
                                read_only: true,
                                choosing: true,
                                prop_tree: true,
                                ..Default::default()
                            }))
                        }
                        Err(e) => d.error = Some(e),
                    }
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Variant"));
            ui.text_edit_singleline(&mut d.variant).labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Number of new functions"));
            ui.label(
                state
                    .new_terminal_count(d)
                    .map_or_else(|| "-".to_string(), |n| n.to_string()),
            );
            ui.end_row();
        });
    ui.checkbox(&mut d.by_levels, i.tr("Number by levels"));
    chooser(state, ui.ctx(), i, d);
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.generate_terminal_devices(d) {
            Ok(_) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The part chooser: OK takes the chosen variant.
fn chooser(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut NewTerminals) {
    let Some(mut ed) = d.chooser.take() else {
        return;
    };
    let mut keep = true;
    egui::Window::new(i.tr("Part selection"))
        .id(egui::Id::unique("new_terminals_chooser"))
        .default_size([520.0, 520.0])
        .show(ctx, |ui| {
            crate::parts_editor::toolbar(state, ui, i, &mut ed);
            ui.separator();
            crate::parts_editor::navigation(state, ui, i, &mut ed);
            ui.separator();
            match crate::parts_editor::chooser_ok_cancel(ui, i, &mut ed) {
                Some(true) => {
                    let chosen = state.parts_chosen(&ed);
                    if let Some(p) = chosen
                        .first()
                        .and_then(|id| state.parts.as_ref()?.session.doc.get(*id))
                    {
                        let p = seized_core::parts::Part(p);
                        d.number = p.number().to_string();
                        d.variant = p.variant().to_string();
                    }
                    keep = false;
                }
                Some(false) => keep = false,
                None => {}
            }
        });
    if keep {
        d.chooser = Some(ed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Value;

    #[test]
    fn new_terminals_from_the_navigator() {
        // TRM-033 through the app: four levels and the example pattern give 20 terminals
        // in five devices of strip X1.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let lib = seized_core::function_definitions::library();
        let def = lib
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::Terminal
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let db = s.parts.as_mut().unwrap();
        let (p, c) = seized_core::parts::new_part(&db.session.doc, db.root, "T4", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for level in [4, 3, 2, 1] {
            let (t, c) = seized_core::function_template::add(&db.session.doc, p, &def).unwrap();
            db.session.commit("t", vec![c]).unwrap();
            db.session
                .commit(
                    "l",
                    vec![seized_core::command::Change::set(
                        t,
                        seized_core::function_template::LEVEL_KEY,
                        Value::Int(level),
                    )],
                )
                .unwrap();
        }
        let mut d = NewTerminals::for_strip("-X1".into(), false);
        d.pattern = "1,1+,1-,1PE,2-5PE".into();
        d.number = "T4".into();
        assert_eq!(s.new_terminal_count(&d), Some(20));
        let devices = s.generate_terminal_devices(&d).unwrap();
        assert_eq!(devices.len(), 5);
        let c = s.completion();
        let strips = seized_core::terminal::strips(&s.session().unwrap().doc, &c);
        assert_eq!(strips.len(), 1);
        assert_eq!(strips[0].terminals.len(), 20);
    }
}
