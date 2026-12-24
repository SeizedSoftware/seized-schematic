//! The Project BOM IDs window (T10.33; spec HPRJ-019): the pattern, initial value, last ID
//! issued and Reset, and every part of the project with its variant and editable ID.

use eframe::egui;
use seized_core::harness_bom as bom;

use crate::state::AppState;

/// The window's own state.
#[derive(Debug, Default)]
pub struct BomPanel {
    pub open: bool,
    /// The pattern and initial value being edited; filled from the project when empty.
    pub pattern: String,
    pub initial: String,
    pub message: Option<String>,
}

impl AppState {
    /// Sets the Project BOM ID pattern and initial value (HPRJ-019).
    pub fn set_harness_bom_pattern(&mut self, pattern: &str, initial: i64) -> Result<(), String> {
        let cs = bom::set_pattern(self.project_doc()?, pattern, initial)?;
        self.harness_project_commit("Project BOM ID pattern", cs)
    }

    /// Reset (HPRJ-019): the next new part gets the initial value when it is free.
    pub fn reset_harness_bom(&mut self) -> Result<(), String> {
        let c = bom::reset(self.project_doc()?)?;
        self.harness_project_commit("Reset Project BOM ID", vec![c])
    }

    /// The editor's ID cell (HPRJ-019): part `number` (`variant`) gets `id`.
    pub fn set_harness_bom_id(
        &mut self,
        number: &str,
        variant: &str,
        id: &str,
    ) -> Result<(), String> {
        let c = bom::set_id(self.project_doc()?, number, variant, id)?;
        self.harness_project_commit("Project BOM ID", vec![c])
    }
}

impl AppState {
    /// Use Project BOM ID in bill of material reports (HPRJ-019).
    pub fn set_harness_bom_in_reports(&mut self, on: bool) -> Result<(), String> {
        let changes = bom::set_in_reports(self.project_doc()?, on)?;
        self.harness_project_commit("Project BOM ID", changes)
    }
}

/// What a click asks for, done after the window let go of the document.
enum Ask {
    Pattern(String, String),
    Reset,
    InReports(bool),
    Id(String, String, String),
}

/// The Project BOM IDs window, when open.
pub fn window(state: &mut AppState, ctx: &egui::Context, i: &crate::i18n::I18n, b: &mut BomPanel) {
    if !b.open {
        return;
    }
    let Ok(doc) = state.project_doc() else {
        return;
    };
    if b.pattern.is_empty() {
        b.pattern = bom::pattern(doc);
        b.initial = bom::initial(doc).to_string();
    }
    let entries = bom::entries(doc);
    let last = bom::last(doc);
    let mut ask = None;
    let mut open = b.open;
    egui::Window::new(i.tr("Project BOM IDs"))
        .id(egui::Id::unique("harness_bom_ids"))
        .open(&mut open)
        .default_width(420.0)
        .show(ctx, |ui| {
            egui::Grid::new("harness_bom_settings").show(ui, |ui| {
                ui.label(i.tr("Pattern (# for each digit)"));
                ui.text_edit_singleline(&mut b.pattern);
                ui.end_row();
                ui.label(i.tr("Initial value"));
                ui.text_edit_singleline(&mut b.initial);
                ui.end_row();
                ui.label(i.tr("Last ID issued"));
                ui.label(&last);
                ui.end_row();
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Apply")).clicked() {
                    ask = Some(Ask::Pattern(b.pattern.clone(), b.initial.clone()));
                }
                if ui.button(i.tr("Reset")).clicked() {
                    ask = Some(Ask::Reset);
                }
            });
            let mut on = bom::in_reports(doc);
            let used = i.tr("Use Project BOM ID in bill of material reports");
            if ui.checkbox(&mut on, used).changed() {
                ask = Some(Ask::InReports(on));
            }
            ui.separator();
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("harness_bom_entries")
                        .striped(true)
                        .show(ui, |ui| {
                            ui.strong(i.tr("Part number"));
                            ui.strong(i.tr("Variant"));
                            ui.strong(i.tr("Project BOM ID"));
                            ui.end_row();
                            for e in &entries {
                                ui.label(&e.number);
                                ui.label(&e.variant);
                                let mut text = e.id.clone();
                                let key = (&e.number, &e.variant);
                                if crate::widgets::kept(ui, key, &mut text, |ui, t| {
                                    ui.text_edit_singleline(t)
                                }) {
                                    ask = Some(Ask::Id(e.number.clone(), e.variant.clone(), text));
                                }
                                ui.end_row();
                            }
                        });
                });
            if let Some(m) = &b.message {
                ui.label(m);
            }
        });
    b.open = open;
    let result = match ask {
        None => return,
        Some(Ask::Pattern(p, n)) => n
            .trim()
            .parse::<i64>()
            .map_err(|_| format!("{n} is no whole number"))
            .and_then(|n| state.set_harness_bom_pattern(&p, n)),
        Some(Ask::Reset) => state.reset_harness_bom(),
        Some(Ask::InReports(on)) => state.set_harness_bom_in_reports(on),
        Some(Ask::Id(number, variant, id)) => state.set_harness_bom_id(&number, &variant, &id),
    };
    b.message = result.err();
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::harness_bom as bom;
    use seized_core::harness_project as hpj;

    #[test]
    fn one_part_in_two_workspaces_has_one_id_that_the_editor_changes() {
        // HPRJ-019 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["Sedan".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let variant = hpj::variants(&s.session().unwrap().doc)[0].id;
        let ws1 = s
            .add_harness_document(variant, hpj::DocKind::Workspace, "Front", false)
            .unwrap();
        let ws2 = s
            .add_harness_document(variant, hpj::DocKind::Workspace, "Rear", false)
            .unwrap();
        s.set_harness_bom_pattern("P-###", 5).unwrap();
        let number = "C-1";
        crate::harness_place_ui::tests::library_connector(&mut s, number);
        let at = seized_core::harness_navigator::At::Free([0.0; 3]);
        s.place_harness_part(
            ws1,
            crate::harness_place_ui::Source::Library,
            number,
            "",
            at,
        )
        .unwrap();
        s.place_harness_part(
            ws2,
            crate::harness_place_ui::Source::Library,
            number,
            "",
            at,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(bom::entries(doc).len(), 1, "one part, one ID");
        assert_eq!(bom::id_of(doc, number, "").as_deref(), Some("P-005"));
        assert_eq!(bom::last(doc), "P-005");
        s.set_harness_bom_id(number, "", "X-1").unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(bom::id_of(doc, number, "").as_deref(), Some("X-1"));
        // Undo takes the edit back.
        s.undo(1).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(bom::id_of(doc, number, "").as_deref(), Some("P-005"));
    }
}
