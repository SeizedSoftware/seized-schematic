//! The integration hub's additional settings (spec HDOC-071, HWS-043): which property tag
//! scheme shows, what is taken from the source, and the project's schemes with a template for
//! each kind of item.

use eframe::egui;
use seized_core::harness_hub::Item;
use seized_core::harness_hub_tags as ht;
use seized_core::harness_hub_views as hv;
use seized_core::harness_prefs::DISPLAY_DIR_SETTING;
use seized_core::harness_project_prefs as pp;
use seized_core::harness_tags::{Group, Scheme, Template, parse_schemes, schemes_text};
use seized_core::object::{Document, ObjectId};
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::harness_tags_ui as tu;
use crate::i18n::I18n;
use crate::state::AppState;

/// What the hub window keeps of its tags.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tags {
    /// The scheme shown: the project's default until one is chosen; empty: none.
    shown: Option<String>,
    managing: bool,
    /// The scheme being edited, by its name before.
    edited: Option<(String, Scheme)>,
    /// The kind of item whose template is shown, and that template.
    group: Option<Group>,
    draft: tu::Draft,
    file: String,
}

impl AppState {
    fn hub_schemes(&self) -> Vec<Scheme> {
        parse_schemes(&self.settings.text(pp::SCHEMES_SETTING)).unwrap_or_default()
    }

    /// Stores the project's property tag schemes and which of them is the default.
    pub fn set_hub_schemes(&mut self, schemes: &[Scheme], default: &str) -> Result<(), String> {
        let text = schemes_text(schemes)?;
        self.set_setting(pp::SCHEMES_SETTING, Value::Text(text))?;
        self.set_setting(pp::DEFAULT_SCHEME_SETTING, Value::Text(default.into()))
    }

    /// Writes the schemes, and the open document's filters, to `path`.
    pub fn export_hub_schemes(&self, path: &std::path::Path) -> Result<(), String> {
        let filters = self
            .open_harness_document_id()
            .and_then(|d| Some(hv::filters(self.project_doc().ok()?, d)))
            .unwrap_or_default();
        let all = ht::Exported {
            schemes: self.hub_schemes(),
            filters,
        };
        let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Takes the schemes and filters of `path`; those of the same name are replaced.
    pub fn import_hub_schemes(&mut self, path: &std::path::Path) -> Result<(), String> {
        let at = |e: String| format!("{}: {e}", path.display());
        let text = std::fs::read_to_string(path).map_err(|e| at(e.to_string()))?;
        let new: ht::Exported = serde_json::from_str(&text).map_err(|e| at(e.to_string()))?;
        let mut schemes = self.hub_schemes();
        ht::merge(&mut schemes, new.schemes, |s| &s.name);
        let default = self.settings.text(pp::DEFAULT_SCHEME_SETTING);
        self.set_hub_schemes(&schemes, &default)?;
        if !new.filters.is_empty() {
            let document = self.required_harness_document()?;
            let doc = self.project_doc()?;
            let mut filters = hv::filters(doc, document);
            let active = hv::active(doc, document).map_or(String::new(), |f| f.name);
            ht::merge(&mut filters, new.filters, |f| &f.name);
            self.set_hub_filters(&filters, &active)?;
        }
        Ok(())
    }
}

/// The scheme whose tags show.
pub fn scheme(state: &AppState, w: &Tags) -> Option<Scheme> {
    let name = w
        .shown
        .clone()
        .unwrap_or_else(|| state.settings.text(pp::DEFAULT_SCHEME_SETTING));
    state.hub_schemes().into_iter().find(|s| s.name == name)
}

/// The tags of item `it`, with a click that copies one, and the pins under it.
pub fn item_tags(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    (doc, document): (&Document, ObjectId),
    scheme: Option<&Scheme>,
    it: &Item,
) {
    let Some(s) = scheme else { return };
    let shown = ht::tags(doc, document, s, it, &state.display_format());
    for t in &shown {
        let text = egui::RichText::new(&t.text).small();
        let text = match t.color {
            Some([r, g, b]) => text.color(egui::Color32::from_rgb(r, g, b)),
            None => text,
        };
        let r = ui
            .add(egui::Label::new(text).sense(egui::Sense::click()))
            .on_hover_text(i.tr("Click to copy"));
        if r.clicked() {
            ui.ctx().copy_text(t.text.clone());
        }
    }
}

/// The pins under item `it` (HDOC-071: show only pins with accessories).
pub fn item_pins(
    state: &AppState,
    ui: &mut egui::Ui,
    (doc, document): (&Document, ObjectId),
    it: &Item,
    depth: usize,
) {
    let only = state.settings.bool(pp::ACCESSORY_PINS_SETTING);
    for p in ht::pins(doc, document, it, only) {
        ui.horizontal(|ui| {
            ui.add_space(14.0 * (depth + 1) as f32);
            ui.weak(format!(":{} {}", p.name, p.accessories.join(", ")));
        });
    }
}

/// The Additional settings of the hub window.
pub fn settings(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut Tags,
    ask: &mut Option<Ask>,
) {
    let schemes = state.hub_schemes();
    let default = state.settings.text(pp::DEFAULT_SCHEME_SETTING);
    egui::CollapsingHeader::new(i.tr("Additional settings"))
        .id_salt("hub_additional_settings")
        .show(ui, |ui| {
            for path in [
                pp::UNCONNECTED_PINS_SETTING,
                pp::ACCESSORY_PINS_SETTING,
                pp::GROUPED_PIN_SETTING,
            ] {
                let Some(d) = state.settings.registry.get(path) else {
                    continue;
                };
                let mut on = state.settings.bool(path);
                if ui
                    .checkbox(&mut on, i.tr(d.label))
                    .on_hover_text(i.tr(d.description))
                    .changed()
                {
                    *ask = Some(Box::new(move |s: &mut AppState| {
                        s.set_setting(path, Value::Bool(on))
                    }));
                }
            }
            ui.horizontal_wrapped(|ui| {
                if !schemes.is_empty() {
                    ui.label(i.tr("Scheme"));
                }
                let now = w.shown.clone().unwrap_or_else(|| default.clone());
                for s in &schemes {
                    let r = ui
                        .selectable_label(now == s.name, &s.name)
                        .on_hover_text(&s.description);
                    if r.clicked() {
                        // Chosen again, it goes off (HWS-043).
                        w.shown = Some(if now == s.name {
                            String::new()
                        } else {
                            s.name.clone()
                        });
                    }
                }
                ui.toggle_value(&mut w.managing, i.tr("Property tag schemes"));
            });
            if w.managing {
                ui.group(|ui| manage(state, ui, i, w, &schemes, &default, ask));
            }
        });
}

/// The first name of `base` and `base 2`, `base 3` … no scheme has.
fn free_name(schemes: &[Scheme], base: &str) -> String {
    std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|n| schemes.iter().all(|s| s.name != *n))
        .expect("a free name")
}

fn manage(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    w: &mut Tags,
    schemes: &[Scheme],
    default: &str,
    ask: &mut Option<Ask>,
) {
    let mut open = None;
    ui.horizontal_wrapped(|ui| {
        for s in schemes {
            let on = w.edited.as_ref().is_some_and(|(n, _)| *n == s.name);
            let star = if s.name == default { " ★" } else { "" };
            if ui
                .selectable_label(on, format!("{}{star}", s.name))
                .clicked()
            {
                open = Some((s.name.clone(), s.clone()));
            }
        }
        if ui.button(i.tr("New")).clicked() {
            let s = Scheme {
                name: free_name(schemes, i.tr("Scheme")),
                ..Default::default()
            };
            open = Some((String::new(), s));
        }
    });
    if let Some(e) = open {
        w.edited = Some(e);
        w.group = None;
        w.draft = tu::Draft::default();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("File")).id;
        ui.add(crate::widgets::text_field(&mut w.file, 160.0))
            .labelled_by(l);
        let typed = w.file.trim().to_string();
        let some = !typed.is_empty();
        let dir = state.harness_dir(DISPLAY_DIR_SETTING);
        let path = dir.join(typed);
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Export")))
            .on_hover_text(i.tr("The schemes and the open document's filters"))
            .clicked()
        {
            let path = path.clone();
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.export_hub_schemes(&path)
            }));
        }
        if ui
            .add_enabled(some, egui::Button::new(i.tr("Import")))
            .on_hover_text(i.tr("Schemes and filters of the same name are replaced"))
            .clicked()
        {
            *ask = Some(Box::new(move |s: &mut AppState| {
                s.import_hub_schemes(&path)
            }));
        }
    });
    let Some((before, s)) = &mut w.edited else {
        return;
    };
    ui.separator();
    egui::Grid::new("hub_scheme").show(ui, |ui| {
        for (label, text) in [("Name", &mut s.name), ("Description", &mut s.description)] {
            let l = ui.label(i.tr(label)).id;
            ui.add(crate::widgets::text_field(text, 220.0))
                .labelled_by(l);
            ui.end_row();
        }
        let l = ui
            .label(i.tr("Longest text"))
            .on_hover_text(i.tr("Characters of a tag; 0: all"))
            .id;
        ui.add(egui::DragValue::new(&mut s.max_length).range(0..=500))
            .labelled_by(l);
        ui.end_row();
    });
    ui.horizontal_wrapped(|ui| {
        for g in Group::ALL {
            if ui
                .selectable_label(w.group == Some(g), i.tr(g.label()))
                .clicked()
            {
                w.group = Some(g);
                w.draft = tu::Draft::new(s.templates.get(&g).cloned().unwrap_or_default());
            }
        }
    });
    if let Some(g) = w.group {
        tu::pieces(ui, i, g.opener(), true, &mut w.draft);
        if w.draft.template == Template::default() {
            s.templates.remove(&g);
        } else {
            s.templates.insert(g, w.draft.template.clone());
        }
    } else {
        ui.weak(i.tr("Choose the kind of item the tags are for"));
    }
    let stored = !before.is_empty();
    let store = |schemes: Vec<Scheme>, default: String| -> Option<Ask> {
        Some(Box::new(move |s: &mut AppState| {
            s.set_hub_schemes(&schemes, &default)
        }))
    };
    let mut close = false;
    let mut renamed = None;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!w.draft.busy(), egui::Button::new(i.tr("Save")))
            .clicked()
        {
            let mut all = schemes.to_vec();
            match all.iter_mut().find(|o| stored && o.name == *before) {
                Some(o) => *o = s.clone(),
                None => all.push(s.clone()),
            }
            // The first scheme is the default until another is chosen; a renamed one stays it.
            let d = if all.len() == 1 || default == before {
                s.name.clone()
            } else {
                default.to_string()
            };
            *ask = store(all, d);
            // Refused for a name that is taken, it stays the scheme it was.
            let taken = |o: &Scheme| o.name == s.name && o.name != *before;
            renamed = (!schemes.iter().any(taken)).then(|| s.name.clone());
        }
        if ui
            .add_enabled(stored, egui::Button::new(i.tr("Duplicate")))
            .clicked()
        {
            let mut copy = s.clone();
            copy.name = free_name(schemes, &s.name);
            let mut all = schemes.to_vec();
            all.push(copy);
            *ask = store(all, default.to_string());
        }
        if ui
            .add_enabled(
                stored && before != default,
                egui::Button::new(i.tr("Set as default")),
            )
            .clicked()
        {
            *ask = store(schemes.to_vec(), before.clone());
        }
        if ui
            .add_enabled(stored, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            let all: Vec<Scheme> = schemes
                .iter()
                .filter(|o| o.name != *before)
                .cloned()
                .collect();
            let d = if before == default { "" } else { default };
            *ask = store(all, d.to_string());
            close = true;
        }
    });
    if let Some(n) = renamed {
        *before = n;
    }
    if close {
        w.edited = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use seized_core::harness_exchange as hx;
    use seized_core::harness_hub::Filter;

    #[test]
    fn a_scheme_made_in_the_hub_tags_its_items_and_travels_in_a_file() {
        // HDOC-071.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let file = hx::File {
            source: "Machine".into(),
            functions: vec![hx::FileFunction {
                dt: "=A-X1".into(),
                points: vec!["1".into(), "2".into()],
                ..Default::default()
            }],
            ..Default::default()
        };
        let path = tmp.path().join("h1.json");
        std::fs::write(&path, file.write()).unwrap();
        s.new_harness_project_from_schematic(&tmp.path().join("work"), "Car", &path)
            .unwrap();
        let doc = s.project_doc().unwrap();
        let v = seized_core::harness_project::variants(doc)[0].id;
        let ws = seized_core::harness_project::documents(
            doc,
            v,
            seized_core::harness_project::DocKind::Workspace,
        )[0]
        .id;
        s.open_harness_document(ws).unwrap();
        let all = Filter {
            all: true,
            unassigned: true,
            ..Filter::default()
        };
        s.set_setting(pp::UNCONNECTED_PINS_SETTING, Value::Bool(false))
            .unwrap();
        s.load_harness_hub(&path, all.clone()).unwrap();
        assert!(
            s.harness_hub.as_ref().unwrap().file.functions[0]
                .points
                .is_empty()
        );
        s.set_setting(pp::UNCONNECTED_PINS_SETTING, Value::Bool(true))
            .unwrap();
        s.load_harness_hub(&path, all).unwrap();
        s.harness_hub_window = Some(Default::default());

        let mut h = Harness::builder()
            .with_size([1000.0, 1000.0])
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut Checked| crate::harness_hub_ui::window(s, ui.ctx()),
                s,
            );
        let press = |h: &mut Harness<'_, Checked>, label: &str| {
            h.get_by_label(label).click();
            h.run_steps(8);
        };
        h.run_steps(4);
        press(&mut h, "Additional settings");
        h.run_steps(30);
        press(&mut h, "Show only pins with accessories");
        assert!(h.query_by_label(":1 ").is_some(), "the pins are listed");
        press(&mut h, "Property tag schemes");
        press(&mut h, "New");
        press(&mut h, "Any supported part");
        press(&mut h, "Add property");
        h.get_by_label("Text").focus();
        h.run_steps(2);
        h.get_by_label("Text").type_text("part");
        h.run_steps(2);
        press(&mut h, "Constant");
        press(&mut h, "Apply");
        press(&mut h, "Save");
        // The first scheme is the default, so its tag shows at once.
        assert!(h.query_by_label("part").is_some());
        let s = h.state_mut();
        assert_eq!(s.settings.text(pp::DEFAULT_SCHEME_SETTING), "Scheme");
        let out = tmp.path().join("schemes.json");
        s.export_hub_schemes(&out).unwrap();
        s.set_hub_schemes(&[], "").unwrap();
        s.import_hub_schemes(&out).unwrap();
        assert_eq!(s.hub_schemes()[0].name, "Scheme");
        let twice = [s.hub_schemes(), s.hub_schemes()].concat();
        assert!(s.set_hub_schemes(&twice, "").is_err());
    }
}
