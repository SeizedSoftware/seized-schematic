//! Identifier subclasses in the app (T4.28; spec NUM-022, NUM-032, DEV-043): the table of
//! subclass schemes, the displayed DT field's menu of its identifier's subclasses and the
//! subclass selection that generates a DT from one.

use eframe::egui;
use seized_core::device_tag;
use seized_core::numbering::Schemes;
use seized_core::subclass::{self as sc, Subclass, Table};
use seized_core::value::{MlText, Value};

use crate::component_ui::ComponentDialog;
use crate::i18n::I18n;
use crate::numbering_ui::{scheme_action, scheme_toolbar};
use crate::state::AppState;

/// The identifier subclasses dialog (NUM-032): the schemes and the chosen one's table.
#[derive(Debug, Clone, PartialEq)]
pub struct SubclassesDialog {
    pub schemes: Schemes<Table>,
    pub scheme: Option<String>,
    /// New and Copy: the name and description typed.
    pub name: String,
    pub description: String,
    /// Searches every column.
    pub find: String,
    pub error: Option<String>,
}

/// The subclass selection (DEV-043), over a component's properties dialog.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubclassPick {
    pub find: String,
    pub selected: Option<usize>,
    /// Transfer the subclass's task to the function text of a main function.
    pub transfer: bool,
}

/// The columns of the table, sortable by their header.
const COLUMNS: [&str; 4] = ["Subclass", "Purpose or task", "Product examples", "Comment"];

impl AppState {
    pub fn subclasses_dialog(&self) -> SubclassesDialog {
        let schemes = sc::schemes(&self.settings);
        let current = self.settings.text(sc::CURRENT_SETTING);
        let scheme = Some(if schemes.contains_key(current.as_str()) {
            current.to_string()
        } else {
            sc::DEFAULT_SCHEME.to_string()
        });
        SubclassesDialog {
            schemes,
            scheme,
            name: String::new(),
            description: String::new(),
            find: String::new(),
            error: None,
        }
    }

    /// Stores the schemes and makes the chosen one current (NUM-022); rows without a
    /// subclass go.
    pub fn save_subclasses(&mut self, d: &SubclassesDialog) -> Result<(), String> {
        let mut schemes = d.schemes.clone();
        for s in schemes.values_mut() {
            s.value.retain(|x| !x.subclass.trim().is_empty());
        }
        self.set_setting(
            sc::SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&schemes)),
        )?;
        let current = d
            .scheme
            .clone()
            .unwrap_or_else(|| sc::DEFAULT_SCHEME.into());
        self.set_setting(sc::CURRENT_SETTING, Value::Text(current))
    }
}

/// `m` in the display language.
fn shown(state: &AppState, m: &MlText) -> String {
    sc::text(m, &state.lang)
}

/// The subclasses dialog; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SubclassesDialog,
) -> bool {
    let names: Vec<String> = d.schemes.keys().cloned().collect();
    if let Some(ask) = scheme_toolbar(
        ui,
        state,
        i,
        "subclass_scheme",
        &names,
        d.scheme.as_deref(),
        &mut d.name,
        &mut d.description,
        true,
        &[sc::DEFAULT_SCHEME],
    ) {
        let current = d
            .scheme
            .as_ref()
            .and_then(|k| d.schemes.get(k))
            .map(|s| s.value.clone())
            .unwrap_or_default();
        if let Err(e) = scheme_action(
            state,
            ask,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            |_| Ok(()),
        ) {
            d.error = Some(i.tr(&e).to_string());
        }
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    });
    let lang = state.lang.clone();
    let find = d.find.trim().to_lowercase();
    let Some(table) = d
        .scheme
        .as_ref()
        .and_then(|k| d.schemes.get_mut(k))
        .map(|s| &mut s.value)
    else {
        return crate::app::ok_cancel(ui, i, "Close").is_some();
    };
    let mut sort: Option<(usize, bool)> = None;
    let mut delete = None;
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("subclasses")
                .num_columns(5)
                .striped(true)
                .show(ui, |ui| {
                    for (k, h) in COLUMNS.iter().enumerate() {
                        // Click: ascending; with Shift: descending.
                        let r = ui
                            .button(i.tr(h))
                            .on_hover_text(i.tr("Sort; Shift: descending"));
                        if r.clicked() {
                            sort = Some((k, !ui.input(|inp| inp.modifiers.shift)));
                        }
                    }
                    ui.label("");
                    ui.end_row();
                    for (row, s) in table.iter_mut().enumerate() {
                        let texts = [&s.task, &s.examples, &s.comment];
                        let hit = find.is_empty()
                            || s.subclass.to_lowercase().contains(&find)
                            || texts
                                .iter()
                                .any(|m| sc::text(m, &lang).to_lowercase().contains(&find));
                        if !hit {
                            continue;
                        }
                        ui.add(egui::TextEdit::singleline(&mut s.subclass).desired_width(60.0));
                        for m in [&mut s.task, &mut s.examples, &mut s.comment] {
                            let mut t = sc::text(m, &lang);
                            if ui
                                .add(egui::TextEdit::singleline(&mut t).desired_width(160.0))
                                .changed()
                            {
                                m.set(lang.clone(), &t);
                            }
                        }
                        if ui.button(i.tr("Delete")).clicked() {
                            delete = Some(row);
                        }
                        ui.end_row();
                    }
                });
        });
    if let Some(row) = delete {
        table.remove(row);
    }
    if let Some((column, ascending)) = sort {
        let key = |s: &Subclass| match column {
            0 => s.subclass.to_lowercase(),
            1 => sc::text(&s.task, &lang).to_lowercase(),
            2 => sc::text(&s.examples, &lang).to_lowercase(),
            _ => sc::text(&s.comment, &lang).to_lowercase(),
        };
        table.sort_by_key(key);
        if !ascending {
            table.reverse();
        }
    }
    if ui.button(i.tr("New row")).clicked() {
        table.push(Subclass::default());
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.save_subclasses(d) {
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

/// The displayed DT field's subclass menu (NUM-032): the subclasses of its identifier, each
/// inserting its letters with the next free counter, and the subclass selection (DEV-043).
pub fn dt_menu(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    ctx: &device_tag::Context,
) {
    let table = sc::current(&state.settings);
    let letters = letters_of(state, d, ctx);
    let under: Vec<Subclass> = sc::of_identifier(&table, &letters)
        .into_iter()
        .cloned()
        .collect();
    ui.menu_button(i.tr("Subclass"), |ui| {
        for s in &under {
            let text = format!("{}  {}", s.subclass, shown(state, &s.task));
            if ui.button(text.trim()).clicked() {
                if let Some(dt) = crate::component_ui::new_dt(state, d, ctx, Some(&s.subclass)) {
                    d.displayed = dt;
                }
                ui.close();
            }
        }
        if under.is_empty() {
            ui.weak(i.tr("No subclasses of this identifier"));
        }
        ui.separator();
        if ui.button(i.tr("Select subclass…")).clicked() {
            d.subclass_pick = Some(SubclassPick::default());
            ui.close();
        }
    })
    .response
    .on_hover_text(i.tr("The identifier's subclasses"));
}

/// The identifier letters of `d`'s displayed DT.
fn letters_of(state: &AppState, d: &ComponentDialog, ctx: &device_tag::Context) -> String {
    let dt = seized_core::device_tag::DtSettings::from_settings(&state.settings);
    device_tag::from_displayed(&d.displayed, ctx, &state.page_structure.syntax, &dt)
        .ok()
        .and_then(|blocks| {
            blocks
                .into_iter()
                .find(|(b, _)| *b == seized_core::identifier::Block::Device)
        })
        .map(|(_, v)| device_tag::DeviceIdentifier::parse(v.trim_start_matches('?')).letters)
        .unwrap_or_default()
}

/// Applies subclass `s` to `d` (DEV-043): its letters as the identifier of a new DT, and
/// with `transfer` its task as the function text of a main function.
pub fn apply(
    state: &AppState,
    d: &mut ComponentDialog,
    ctx: &device_tag::Context,
    s: &Subclass,
    transfer: bool,
) {
    if let Some(dt) = crate::component_ui::new_dt(state, d, ctx, Some(&s.subclass)) {
        d.displayed = dt;
    }
    if transfer && d.main {
        d.function_text = shown(state, &s.task);
        d.function_text_all = Some(s.task.clone());
    }
}

/// The subclass selection window (DEV-043); `Some` when it closes, with the subclass
/// picked on OK.
pub fn pick_window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    p: &mut SubclassPick,
) -> Option<Option<Subclass>> {
    let table = sc::current(&state.settings);
    let mut answer = None;
    egui::Window::new(i.tr("Select subclass"))
        .collapsible(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Find"));
                if ui
                    .text_edit_singleline(&mut p.find)
                    .labelled_by(l.id)
                    .changed()
                {
                    p.selected = sc::find(&table, &p.find, &state.lang);
                }
            });
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    egui::Grid::new("subclass_pick")
                        .num_columns(4)
                        .striped(true)
                        .show(ui, |ui| {
                            for h in COLUMNS {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for (k, s) in table.iter().enumerate() {
                                let r = ui.selectable_label(p.selected == Some(k), &s.subclass);
                                if r.clicked() {
                                    p.selected = Some(k);
                                }
                                if r.double_clicked() {
                                    answer = Some(Some(s.clone()));
                                }
                                for m in [&s.task, &s.examples, &s.comment] {
                                    ui.label(shown(state, m));
                                }
                                ui.end_row();
                            }
                        });
                });
            if table.is_empty() {
                ui.weak(i.tr("The project's subclass scheme has no subclasses."));
            }
            ui.checkbox(
                &mut p.transfer,
                i.tr("Transfer subclass task to function text"),
            );
            match crate::app::ok_cancel(ui, i, "OK") {
                Some(true) => {
                    answer = Some(p.selected.and_then(|k| table.get(k).cloned()));
                }
                Some(false) => answer = Some(None),
                None => {}
            }
        });
    answer
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::value::Lang;

    #[test]
    fn a_subclass_gives_a_new_dt_and_its_task() {
        // DEV-043 acceptance: subclass KF chosen with the transfer on: the main function
        // gets a DT with KF and the task as its function text.
        use seized_core::symbol::VariantName;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                seized_geom::pt(40.0, 100.0),
                "IEC_Symbol",
                1,
                VariantName::A,
            )
            .unwrap();
        let task = MlText::single(Lang::new("en"), "Processing signals");
        let kf = Subclass {
            subclass: "KF".into(),
            task: task.clone(),
            ..Default::default()
        };
        s.open_component(coil);
        let Some(crate::state::Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("the component dialog");
        };
        d.main = true;
        let doc = &s.session().unwrap().doc;
        let ctx = seized_core::boxes::context(doc, doc.get(coil).unwrap(), &s.completion());
        apply(&s, &mut d, &ctx, &kf, true);
        assert!(d.displayed.contains("KF"), "{}", d.displayed);
        s.apply_component(&d).unwrap();
        let o = s.session().unwrap().doc.get(coil).unwrap();
        assert!(
            o.text(seized_core::identifier::Block::Device.key())
                .starts_with("KF")
        );
        assert_eq!(
            o.get(seized_core::function::FUNCTION_TEXT_KEY),
            Some(&Value::MlText(task))
        );
    }

    #[test]
    fn subclass_schemes_are_stored_in_the_project() {
        // NUM-022, NUM-032: a scheme's rows are kept, empty rows dropped, the chosen scheme
        // becomes the project's.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.subclasses_dialog();
        assert_eq!(d.scheme.as_deref(), Some(sc::DEFAULT_SCHEME));
        d.schemes.insert(
            "IEC".into(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: vec![
                    Subclass {
                        subclass: "KA".into(),
                        task: MlText::single(Lang::new("en"), "Auxiliary contactor"),
                        ..Default::default()
                    },
                    Subclass::default(),
                ],
            },
        );
        d.scheme = Some("IEC".into());
        s.save_subclasses(&d).unwrap();
        let table = sc::current(&s.settings);
        assert_eq!(table.len(), 1);
        assert_eq!(sc::of_identifier(&table, "K")[0].subclass, "KA");
    }
}
