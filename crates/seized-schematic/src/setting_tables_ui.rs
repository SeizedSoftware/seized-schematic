//! Settings that are tables of their own (T14.22; spec PRE-039, PRE-041): the identifiers of
//! PCT loops, the pre-planning depth rules and the references across additional
//! representation types (EDT-006), their rows entered in place.

use eframe::egui;
use seized_core::format::Choice;
use seized_core::pct::{self, Identifier};
use seized_core::planning_depth::{self as depth, Rule};
use seized_core::segments::{self as sg, Basic};
use seized_core::settings::TableOf;
use seized_core::value::Value;
use seized_core::xref::AdditionalReference;

use crate::i18n::I18n;
use crate::state::AppState;

/// What the open table page is in the middle of.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableEdit {
    /// The setting these rows are of; the rows typed but not yet accepted stay here.
    path: String,
    identifiers: Vec<Identifier>,
    rules: Vec<Rule>,
    references: Vec<AdditionalReference>,
    /// The stored text the rows were read from.
    stored: String,
    selected: Option<usize>,
    /// The rule whose mandatory properties are chosen, and the text they are filtered by.
    choosing: Option<(usize, String)>,
    error: Option<&'static str>,
}

/// The table of setting `path`, below which New, Copy and Delete work on the selected row.
pub fn show(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, path: &'static str, of: TableOf) {
    let stored = state.settings.text(path);
    let mut e = std::mem::take(&mut state.settings_ui.table);
    if e.path != path || e.stored != stored {
        e = TableEdit {
            path: path.to_string(),
            identifiers: pct::identifiers(&stored),
            rules: depth::rules(&stored),
            references: AdditionalReference::read(&stored),
            stored: stored.clone(),
            ..TableEdit::default()
        };
    }
    let read_only = state.project.as_ref().is_some_and(|p| p.is_read_only());
    let mut done = false;
    ui.add_enabled_ui(!read_only, |ui| {
        let rows = match of {
            TableOf::Identifiers => &mut e.identifiers.len(),
            TableOf::DepthRules => &mut e.rules.len(),
            TableOf::AdditionalReferences => &mut e.references.len(),
        };
        let chosen = e.selected.filter(|k| k < rows);
        ui.horizontal(|ui| {
            if ui.button(i.tr("New")).clicked() {
                e.selected = Some(*rows);
                match of {
                    TableOf::Identifiers => e.identifiers.push(Identifier::default()),
                    TableOf::DepthRules => e.rules.push(Rule::default()),
                    TableOf::AdditionalReferences => {
                        // Complete as it is.
                        e.references.push(AdditionalReference::default());
                        done = true;
                    }
                }
            }
            let button = |ui: &mut egui::Ui, text: &str| {
                ui.add_enabled(chosen.is_some(), egui::Button::new(i.tr(text)))
                    .clicked()
            };
            if button(ui, "Delete")
                && let Some(k) = chosen
            {
                match of {
                    TableOf::Identifiers => drop(e.identifiers.remove(k)),
                    TableOf::DepthRules => drop(e.rules.remove(k)),
                    TableOf::AdditionalReferences => drop(e.references.remove(k)),
                }
                e.selected = None;
                e.choosing = None;
                done = true;
            }
        });
        egui::ScrollArea::horizontal()
            .id_salt(("setting_table", path))
            .max_height(360.0)
            .show(ui, |ui| {
                ui.set_height(340.0);
                done |= match of {
                    TableOf::Identifiers => identifiers(state, ui, i, &mut e),
                    TableOf::DepthRules => rules(state, ui, i, &mut e),
                    TableOf::AdditionalReferences => references(state, ui, i, &mut e),
                };
            });
        if let Some(problem) = e.error {
            ui.colored_label(ui.visuals().error_fg_color, i.tr(problem));
        }
    });
    if done {
        accept(state, &mut e, path, of);
    }
    state.settings_ui.table = e;
}

/// Stores the rows, the ones without an identifier or name left out; they stay on the page.
fn accept(state: &mut AppState, e: &mut TableEdit, path: &'static str, of: TableOf) {
    let text = match of {
        TableOf::Identifiers => {
            let given: Vec<Identifier> = e
                .identifiers
                .iter()
                .filter(|r| !r.identifier.trim().is_empty())
                .cloned()
                .collect();
            e.error = pct::identifiers_problem(&given, path == pct::PROCESSING_SETTING);
            pct::identifiers_text(&given)
        }
        TableOf::DepthRules => {
            let given: Vec<Rule> = e
                .rules
                .iter()
                .filter(|r| !r.name.trim().is_empty())
                .cloned()
                .collect();
            e.error = None;
            match depth::to_text(&given) {
                Ok(t) => t,
                Err(m) => {
                    state.settings_ui.message = Some(m);
                    return;
                }
            }
        }
        TableOf::AdditionalReferences => AdditionalReference::write(&e.references),
    };
    if e.error.is_some() || text == e.stored {
        return;
    }
    match state.set_setting(path, Value::Text(text.clone())) {
        Ok(()) => e.stored = text,
        Err(m) => state.settings_ui.message = Some(m),
    }
}

/// A text cell; whether it was left with another text.
fn cell(ui: &mut egui::Ui, text: &mut String, name: &str) -> (bool, bool) {
    let r = ui.add(egui::TextEdit::singleline(text).desired_width(f32::INFINITY));
    let r = crate::widgets::name_control(r, name);
    (r.lost_focus(), r.gained_focus())
}

/// The table `id` with the program's common table behaviour (UI-031).
fn table(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    titles: &[&str],
    (rows, selected): (usize, Option<usize>),
    cell: impl FnMut(&mut egui::Ui, usize, usize),
) {
    let titles: Vec<String> = titles.iter().map(|t| i.tr(t).to_string()).collect();
    let mut memory = state.table_memory(id);
    let out = crate::table::show(
        ui,
        i,
        id,
        &titles,
        None,
        &mut memory,
        rows,
        selected,
        crate::table::Features::default(),
        cell,
    );
    if out.memory_changed {
        state.set_table_memory(id, memory);
    }
}

fn identifiers(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, e: &mut TableEdit) -> bool {
    let mut done = false;
    let (rows, selected) = (&mut e.identifiers, &mut e.selected);
    let titles = ["Row", "Identifier", "Description"];
    let shown = (rows.len(), *selected);
    table(
        state,
        ui,
        i,
        "pct_identifiers",
        &titles,
        shown,
        |ui, r, c| {
            let name = format!("{} {}", i.tr(titles[c]), r + 1);
            let (left, entered) = match c {
                0 => {
                    let on = *selected == Some(r);
                    let clicked = ui.selectable_label(on, (r + 1).to_string()).clicked();
                    (false, clicked)
                }
                1 => cell(ui, &mut rows[r].identifier, &name),
                _ => cell(ui, &mut rows[r].description, &name),
            };
            done |= left;
            if entered {
                *selected = Some(r);
            }
        },
    );
    done
}

/// The rows of [`TableOf::AdditionalReferences`]: which type refers to which.
fn references(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, e: &mut TableEdit) -> bool {
    use seized_core::function::Representation;
    let mut done = false;
    let titles = ["Row", "Functions of type", "Refer to their counterpart"];
    let (rows, selected) = (&mut e.references, &mut e.selected);
    let shown = (rows.len(), *selected);
    let every: Vec<Representation> = AdditionalReference::ORDINARY
        .into_iter()
        .chain(Representation::ADDITIONAL)
        .collect();
    table(
        state,
        ui,
        i,
        "additional_references",
        &titles,
        shown,
        |ui, r, c| {
            if c == 0 {
                let on = *selected == Some(r);
                if ui.selectable_label(on, (r + 1).to_string()).clicked() {
                    *selected = Some(r);
                }
                return;
            }
            let row = &mut rows[r];
            let offered = if c == 1 {
                every.as_slice()
            } else {
                AdditionalReference::offered(row.from)
            };
            let v = if c == 1 { &mut row.from } else { &mut row.to };
            let response = egui::ComboBox::from_id_salt(("additional_reference", r, c))
                .selected_text(i.tr(v.label()))
                .width(220.0)
                .show_ui(ui, |ui| {
                    for x in offered {
                        done |= ui.selectable_value(v, *x, i.tr(x.label())).clicked();
                    }
                })
                .response;
            crate::widgets::name_control(response, &format!("{} {}", i.tr(titles[c]), r + 1));
            let offered = AdditionalReference::offered(row.from);
            if !offered.contains(&row.to) {
                row.to = offered[0];
            }
        },
    );
    done
}

fn rules(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, e: &mut TableEdit) -> bool {
    let mut done = false;
    let lang = state.lang.clone();
    // All segments, the basic kinds, the project's own definitions.
    let mut definitions: Vec<(String, String)> =
        vec![(String::new(), i.tr("All segments").to_string())];
    definitions.extend(
        Basic::ALL
            .iter()
            .map(|b| (b.name().to_string(), i.tr(b.name()).to_string())),
    );
    let mut properties: Vec<(String, String)> = Vec::new();
    if let Some(s) = state.session() {
        definitions.extend(
            sg::definitions(&s.doc)
                .into_iter()
                .map(seized_core::segment_definition::Definition::of)
                .filter(|d| !d.is_builtin())
                .map(|d| (d.name.clone(), d.title(&lang))),
        );
        properties = s
            .registry
            .listed(sg::CLASS)
            .map(|d| (d.key.clone(), i.tr(&d.name).to_string()))
            .collect();
        properties.sort_by(|a, b| a.1.cmp(&b.1));
    }
    let name_of = |key: &String| {
        properties
            .iter()
            .find(|(k, _)| k == key)
            .map_or(key.clone(), |(_, n)| n.clone())
    };
    let titles = ["Row", "Name", "Segment definition", "Mandatory properties"];
    let (rows, selected, choosing) = (&mut e.rules, &mut e.selected, &mut e.choosing);
    let shown = (rows.len(), *selected);
    table(state, ui, i, "depth_rules", &titles, shown, |ui, r, c| {
        let name = format!("{} {}", i.tr(titles[c]), r + 1);
        match c {
            0 => {
                if ui
                    .selectable_label(*selected == Some(r), (r + 1).to_string())
                    .clicked()
                {
                    *selected = Some(r);
                }
            }
            1 => {
                let (left, entered) = cell(ui, &mut rows[r].name, &name);
                done |= left;
                if entered {
                    *selected = Some(r);
                }
            }
            2 => {
                let d = &mut rows[r].definition;
                let text = definitions
                    .iter()
                    .find(|(k, _)| k == d)
                    .map_or(d.clone(), |(_, n)| n.clone());
                let response = egui::ComboBox::from_id_salt(("depth_definition", r))
                    .selected_text(text)
                    .show_ui(ui, |ui| {
                        for (k, n) in &definitions {
                            done |= ui.selectable_value(d, k.clone(), n).clicked();
                        }
                    })
                    .response;
                crate::widgets::name_control(response, &name);
            }
            _ => {
                ui.horizontal(|ui| {
                    let b = ui.small_button("…");
                    if crate::widgets::name_control(b, &name).clicked() {
                        *choosing = Some((r, String::new()));
                        *selected = Some(r);
                    }
                    let names: Vec<String> = rows[r].properties.iter().map(name_of).collect();
                    ui.label(names.join(", "));
                });
            }
        }
    });
    if let Some((r, mut find)) = e.choosing.take()
        && let Some(rule) = e.rules.get_mut(r)
    {
        let mut open = true;
        egui::Window::new(i.tr("Mandatory properties"))
            .id(egui::Id::unique("depth_properties"))
            .collapsible(false)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| {
                ui.horizontal(|ui| {
                    let l = ui.label(i.tr("Find:"));
                    ui.text_edit_singleline(&mut find).labelled_by(l.id);
                });
                let full = rule.properties.len() >= depth::MAX_PROPERTIES;
                let sought = find.to_lowercase();
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .max_height(320.0)
                    .show(ui, |ui| {
                        for (k, n) in &properties {
                            if !n.to_lowercase().contains(&sought) {
                                continue;
                            }
                            let mut on = rule.properties.contains(k);
                            let enabled = on || !full;
                            if ui
                                .add_enabled(enabled, egui::Checkbox::new(&mut on, n))
                                .on_disabled_hover_text(i.tr("At most ten properties"))
                                .changed()
                            {
                                if on {
                                    rule.properties.push(k.clone());
                                } else {
                                    rule.properties.retain(|x| x != k);
                                }
                                done = true;
                            }
                        }
                    });
                if ui.button(i.tr("Close")).clicked() {
                    open = false;
                }
            });
        e.choosing = open.then_some((r, find));
    }
    done
}
