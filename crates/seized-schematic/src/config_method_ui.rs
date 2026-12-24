//! The method editor (T11.50, ADR-0181; spec ECT-002, ECT-007): the Methods page of the
//! component editor and the command editor, listing a class's or command's methods with their
//! name, language, static flag, arguments and body in the code editor, checked when saved.

use std::collections::BTreeMap;

use eframe::egui;
use seized_core::config_method::{self as cmeth, Language, MethodDraft};
use seized_core::config_model as cm;
use seized_core::object::ObjectId;

use crate::config_workbench_ui::Ask;
use crate::state::AppState;

/// The method editor's state for one class or command.
#[derive(Debug, Clone, Default)]
pub struct MethodPage {
    pub selected: Option<ObjectId>,
    /// Edited methods not saved yet.
    pub drafts: BTreeMap<ObjectId, MethodDraft>,
    /// The name and language of the next method.
    pub new_name: String,
    pub new_language: usize,
    /// What the last check or save reported.
    pub problem: Option<String>,
}

impl AppState {
    /// Adds method `name` of `language` to class or command `owner` (ECT-007) and selects it.
    pub fn add_config_method(
        &mut self,
        owner: ObjectId,
        name: &str,
        language: Language,
    ) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = cmeth::add_method(doc, owner, name.trim(), language)?;
        self.config_commit("New method", vec![c])?;
        self.workbench()?.methods.entry(owner).or_default().selected = Some(id);
        Ok(id)
    }

    /// Saves the draft of method `id` (ECT-002), its script checked first (ECS-002): a script
    /// that does not compile, or whose functions read top-level variables, is not saved.
    pub fn save_config_method(&mut self, owner: ObjectId, id: ObjectId) -> Result<(), String> {
        let Some(d) = self
            .workbench()?
            .methods
            .get(&owner)
            .and_then(|p| p.drafts.get(&id))
            .cloned()
        else {
            return Ok(());
        };
        let result = self.check_config_method(&d).and_then(|()| {
            let doc = self.config_doc().ok_or("Choose a model file")?;
            let cs = cmeth::set_method(doc, id, &d)?;
            self.config_commit("Save method", cs)
        });
        let page = self.workbench()?.methods.entry(owner).or_default();
        match result {
            Ok(()) => {
                page.drafts.remove(&id);
                page.problem = None;
                Ok(())
            }
            Err(e) => {
                page.problem = Some(e.clone());
                Err(e)
            }
        }
    }

    /// Checks draft `d` (ECS-002): its arguments, and a script's body.
    pub fn check_config_method(&self, d: &MethodDraft) -> Result<(), String> {
        let args = cmeth::arguments_of(&d.arguments)?;
        if Language::of(&d.language) != Some(Language::Script) {
            return Ok(());
        }
        let params: Vec<String> = cmeth::IMPLICIT
            .iter()
            .map(|s| (*s).to_string())
            .chain(args.into_iter().map(|(n, _)| n))
            .collect();
        crate::config_script_ui::check_script(&d.body, &params)
    }

    /// Removes method `id`.
    pub fn remove_config_method(&mut self, owner: ObjectId, id: ObjectId) -> Result<(), String> {
        self.config_commit(
            "Remove method",
            vec![seized_core::command::Change::Remove(id)],
        )?;
        let page = self.workbench()?.methods.entry(owner).or_default();
        page.drafts.remove(&id);
        if page.selected == Some(id) {
            page.selected = None;
        }
        Ok(())
    }

    /// New command `name` in unit or library `unit` (ECT-007), opened in its editor.
    pub fn new_config_command(&mut self, unit: ObjectId, name: &str) -> Result<ObjectId, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (id, c) = cmeth::add_command(doc, unit, name.trim())?;
        self.config_commit("New command", vec![c])?;
        self.open_config_editor(id)?;
        Ok(id)
    }
}

/// The Methods page of class or command `owner` (ECT-002, ECT-007).
pub fn methods_page(state: &mut AppState, ui: &mut egui::Ui, owner: ObjectId) {
    let colours = state.code_colours();
    let i = state.i18n.clone();
    let mut asks: Vec<Ask> = Vec::new();
    let Some(doc) = state.config_doc() else {
        return;
    };
    let listed: Vec<(ObjectId, String, MethodDraft)> = cmeth::methods(doc, owner)
        .into_iter()
        .map(|m| (m.id, cm::name(m).to_string(), MethodDraft::of(m)))
        .collect();
    let Some(w) = state.config_workbench.as_mut() else {
        return;
    };
    let page = w.methods.entry(owner).or_default();
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(180.0);
            ui.strong(i.tr("Methods"));
            for (id, name, _) in &listed {
                let unsaved = if page.drafts.contains_key(id) {
                    " *"
                } else {
                    ""
                };
                if ui
                    .selectable_label(page.selected == Some(*id), format!("{name}{unsaved}"))
                    .clicked()
                {
                    page.selected = Some(*id);
                }
            }
            ui.separator();
            let nl = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut page.new_name)
                .labelled_by(nl.id);
            let ll = ui.label(i.tr("Language"));
            egui::ComboBox::from_id_salt(("config_method_language", owner))
                .selected_text(Language::ALL[page.new_language].key())
                .show_ui(ui, |ui| {
                    for (k, l) in Language::ALL.iter().enumerate() {
                        ui.selectable_value(&mut page.new_language, k, l.key());
                    }
                })
                .response
                .labelled_by(ll.id);
            if ui.button(i.tr("Add method")).clicked() {
                let (n, l) = (page.new_name.clone(), Language::ALL[page.new_language]);
                asks.push(Box::new(move |s: &mut AppState| {
                    s.add_config_method(owner, &n, l).map(drop)
                }));
            }
            if let Some(id) = page.selected
                && ui.button(i.tr("Remove method")).clicked()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.remove_config_method(owner, id)
                }));
            }
        });
        ui.separator();
        ui.vertical(|ui| {
            let Some(id) = page.selected else {
                ui.weak(i.tr("Choose or add a method"));
                return;
            };
            let Some(saved) = listed
                .iter()
                .find(|(m, ..)| *m == id)
                .map(|(.., d)| d.clone())
            else {
                page.selected = None;
                return;
            };
            let mut d = page
                .drafts
                .get(&id)
                .cloned()
                .unwrap_or_else(|| saved.clone());
            egui::Grid::new(("config_method", id)).show(ui, |ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut d.name).labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Language"));
                egui::ComboBox::from_id_salt(("config_method_lang", id))
                    .selected_text(d.language.clone())
                    .show_ui(ui, |ui| {
                        for lang in Language::ALL {
                            ui.selectable_value(
                                &mut d.language,
                                lang.key().to_string(),
                                lang.key(),
                            );
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut d.is_static, i.tr("Static"));
                ui.end_row();
                let l = ui.label(i.tr("Arguments"));
                ui.add(
                    crate::widgets::multiline(&mut d.arguments)
                        .desired_rows(2)
                        .hint_text("name: Type"),
                )
                .labelled_by(l.id);
                ui.end_row();
            });
            if Language::of(&d.language) == Some(Language::Native) {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Native action"));
                    ui.text_edit_singleline(&mut d.native).labelled_by(l.id);
                });
            } else {
                // ECS-001: "…" keeps a dollar sign, `…${x}…` puts in x's value.
                ui.weak(i.tr(
                    "this: the component · self: the command or class · obj, objects: the \
                     selection · \"…\" is literal, `…${x}…` interpolates",
                ));
                crate::code_editor::show(
                    ui,
                    &i,
                    egui::Id::unique(("config_method_body", id)),
                    &mut d.body,
                    "Method body",
                    crate::code_editor::Look {
                        language: crate::code_editor::Language::Rhai,
                        colours,
                        assist: None,
                    },
                );
            }
            ui.horizontal(|ui| {
                let dirty = d != saved;
                if ui
                    .add_enabled(dirty, egui::Button::new(i.tr("Save method")))
                    .clicked()
                {
                    // A problem shows on the page, not as a system error.
                    asks.push(Box::new(move |s: &mut AppState| {
                        let _ = s.save_config_method(owner, id);
                        Ok(())
                    }));
                }
                if ui.button(i.tr("Check")).clicked() {
                    let d = d.clone();
                    asks.push(Box::new(move |s: &mut AppState| {
                        let r = s.check_config_method(&d);
                        s.workbench()?.methods.entry(owner).or_default().problem =
                            Some(r.err().unwrap_or_else(|| "No problems".to_string()));
                        Ok(())
                    }));
                }
            });
            if let Some(p) = &page.problem {
                ui.colored_label(ui.visuals().warn_fg_color, p);
            }
            if d == saved {
                page.drafts.remove(&id);
            } else {
                page.drafts.insert(id, d);
            }
        });
    });
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    #[test]
    fn the_method_editor_adds_checks_and_saves() {
        // ECT-002, ECT-007: methods are added, edited and saved in the editors; a script whose
        // function reads a top-level variable is not saved (ECS-002).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let lib = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let cmd = s.new_config_command(lib, "Tools").unwrap();
        let mut h = Harness::<Checked>::builder()
            .with_size(egui::vec2(1000.0, 700.0))
            .build_ui_state(
                move |ui: &mut egui::Ui, s: &mut Checked| {
                    crate::config_workbench_ui::editor(s, ui, cmd)
                },
                s,
            );
        h.run();
        assert!(h.query_by_label("Command Tools").is_some());
        h.get_by_role_and_label(egui::Role::TextInput, "Name")
            .focus();
        h.run();
        h.get_by_role_and_label(egui::Role::TextInput, "Name")
            .type_text("bump");
        h.run();
        h.get_by_label("Add method").click();
        h.run();
        let m = {
            let doc = h.state().config_doc().unwrap();
            let all = cmeth::methods(doc, cmd);
            assert_eq!(all.len(), 1);
            all[0].id
        };
        let set_body = |h: &mut Harness<Checked>, body: &str| {
            let page = h
                .state_mut()
                .config_workbench
                .as_mut()
                .unwrap()
                .methods
                .get_mut(&cmd)
                .unwrap();
            let mut d = page.drafts.get(&m).cloned().unwrap_or_else(|| MethodDraft {
                name: "bump".into(),
                language: "script".into(),
                ..MethodDraft::default()
            });
            d.body = body.into();
            page.drafts.insert(m, d);
            h.run();
        };
        set_body(&mut h, "let v = 5;\nfn inc() { v + 1 }\ninc();");
        h.get_by_label("Save method").click();
        h.run();
        let body = |h: &Harness<Checked>| {
            h.state()
                .config_doc()
                .unwrap()
                .get(m)
                .unwrap()
                .text(cmeth::BODY_KEY)
                .to_string()
        };
        assert_eq!(body(&h), "", "not saved");
        assert!(
            h.query_by_label_contains("line 2").is_some(),
            "the problem shows"
        );
        set_body(
            &mut h,
            "fn main() { let v = 5; v += 1; print(v); }\nmain();",
        );
        h.get_by_label("Save method").click();
        h.run();
        assert!(body(&h).starts_with("fn main()"));
        assert!(
            h.query_by_role_and_label(egui::Role::MultilineTextInput, "Method body")
                .is_some()
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }
}
