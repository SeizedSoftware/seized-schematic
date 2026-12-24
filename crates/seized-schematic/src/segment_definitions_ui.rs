//! Configure segment definitions (PRE-005, PRE-006, EDT-054, PRE-040; ADR-0277): the
//! project's segment definitions as a tree by basic kind, each with its configuration,
//! segment properties and numbering tabs, copied, deleted and exchanged as XML files.
//!
//! The dialog works on drafts of all definitions; Apply and OK store what differs in one
//! undoable step, Cancel leaves the project as it was.

use std::path::Path;

use eframe::egui;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::pct;
use seized_core::props::{PropertyDef, PropertyRegistry};
use seized_core::segments::{
    self as sg, Basic, DataTab, Definition, IdentifierMode, PropertyRow, rule_keys,
};
use seized_core::trade::Trade;
use seized_core::value::{Lang, MlText};

use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::{AppState, Dialog};
use crate::widgets::{code_choice, name_control};

/// A definition as edited: its object, none for a new one.
#[derive(Debug, Clone, PartialEq)]
pub struct Draft {
    pub id: Option<ObjectId>,
    pub definition: Definition,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DefTab {
    #[default]
    Configuration,
    Properties,
    Numbering,
}

/// The dialog's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DefinitionsDialog {
    pub drafts: Vec<Draft>,
    /// Definitions deleted since the last Apply.
    pub deleted: Vec<ObjectId>,
    /// The identifying names of the selected definitions; the last one is shown.
    pub selected: Vec<String>,
    pub tab: DefTab,
    /// New definition: its name and basic kind.
    pub new_name: String,
    pub new_basic: i64,
    pub only_deprecated: bool,
    /// The property chosen in the segment properties table.
    pub row: Option<String>,
    pub error: Option<String>,
}

impl DefinitionsDialog {
    pub fn draft(&self, name: &str) -> Option<&Draft> {
        self.drafts.iter().find(|d| d.definition.name == name)
    }

    pub fn definition_mut(&mut self, name: &str) -> Option<&mut Definition> {
        self.drafts
            .iter_mut()
            .map(|d| &mut d.definition)
            .find(|d| d.name == name)
    }

    fn sort(&mut self) {
        self.drafts
            .sort_by(|a, b| a.definition.name.cmp(&b.definition.name));
    }

    /// New: a definition named `new_name`, a copy of the one shown when `copy`, else its
    /// kind's built-in settings.
    pub fn add(&mut self, copy: bool) -> Result<(), String> {
        let name = self.new_name.trim().to_string();
        if let Some(p) = sg::name_problem(&name) {
            return Err(p.into());
        }
        if self.draft(&name).is_some() {
            return Err(format!("The segment definition {name} exists already"));
        }
        let shown = self.selected.last().and_then(|n| self.draft(n));
        let mut d = match shown.filter(|_| copy) {
            Some(d) => d.definition.clone(),
            None => Definition::builtin(Basic::from_code(self.new_basic)),
        };
        d.name = name.clone();
        d.do_not_use = false;
        self.drafts.push(Draft {
            id: None,
            definition: d,
        });
        self.sort();
        self.selected = vec![name];
        self.new_name.clear();
        Ok(())
    }
}

impl AppState {
    /// Opens Configure segment definitions (PRE-006).
    pub fn open_segment_definitions(&mut self) -> Result<(), String> {
        // PRE-006: not in multi-user operation: the project-wide lock, or a refusal.
        self.lock_project()?;
        let d = DefinitionsDialog {
            drafts: self.segment_definition_drafts(),
            ..Default::default()
        };
        self.dialog = Some(Dialog::SegmentDefinitions(d));
        Ok(())
    }

    fn segment_definition_drafts(&self) -> Vec<Draft> {
        self.session()
            .map(|s| {
                sg::definitions(&s.doc)
                    .into_iter()
                    .map(|o| Draft {
                        id: Some(o.id),
                        definition: Definition::of(o),
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Apply: the drafts that differ from the project, one step.
    pub fn apply_segment_definitions(&mut self, d: &mut DefinitionsDialog) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let mut changes = sg::delete_definitions(doc, &d.deleted)?;
        for draft in &d.drafts {
            match draft.id {
                Some(id) => changes.extend(sg::set_definition(doc, id, &draft.definition)),
                None => changes.push(sg::new_definition(p.root, &draft.definition).1),
            }
        }
        self.segment_system_step("Segment definitions", changes)?;
        d.deleted.clear();
        d.drafts = self.segment_definition_drafts();
        Ok(())
    }

    /// Delete the selected definitions of the dialog (PRE-006: refused for used ones).
    pub fn drop_segment_definitions(&self, d: &mut DefinitionsDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids: Vec<ObjectId> = d
            .selected
            .iter()
            .filter_map(|n| d.draft(n))
            .filter_map(|x| x.id)
            .collect();
        sg::delete_definitions(doc, &ids)?;
        d.deleted.extend(ids);
        d.drafts
            .retain(|x| !d.selected.contains(&x.definition.name));
        for x in &mut d.drafts {
            x.definition.insert_in.retain(|n| !d.selected.contains(n));
        }
        d.selected.clear();
        Ok(())
    }

    /// Export: the selected definitions, all without a selection, to an XML file chosen.
    pub fn export_segment_definitions(&mut self, d: &DefinitionsDialog) -> Result<(), String> {
        let list: Vec<Definition> = d
            .drafts
            .iter()
            .map(|x| &x.definition)
            .filter(|x| d.selected.is_empty() || d.selected.contains(&x.name))
            .cloned()
            .collect();
        let Some(file) =
            self.picker
                .save_file(&self.projects_dir, "segment_definitions.xml", FileKind::Xml)
        else {
            return Ok(());
        };
        write_file(&file, &list)
    }

    /// The definitions of `file` the project lacks, one step (the ImportSegmentsTemplate
    /// action).
    pub fn import_segment_definitions_file(&mut self, file: &Path) -> Result<(), String> {
        let list = read_file(file)?;
        let p = self.project.as_ref().ok_or("no project is open")?;
        let changes = sg::import(&p.session.doc, p.root, list, true);
        self.segment_system_step("Import segment definitions", changes)
    }

    /// All the project's definitions into `file` (the ExportSegmentsTemplate action).
    pub fn export_segment_definitions_file(&self, file: &Path) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let list: Vec<Definition> = sg::definitions(doc)
            .into_iter()
            .map(Definition::of)
            .collect();
        write_file(file, &list)
    }

    /// Import: the definitions of an XML file chosen that the dialog lacks.
    pub fn import_segment_definitions(&mut self, d: &mut DefinitionsDialog) -> Result<(), String> {
        let Some(file) = self.picker.open_file(&self.projects_dir, FileKind::Xml) else {
            return Ok(());
        };
        for mut definition in read_file(&file)? {
            if d.draft(&definition.name).is_some() {
                continue;
            }
            definition.do_not_use |=
                !definition.is_builtin() && sg::name_problem(&definition.name).is_some();
            d.drafts.push(Draft {
                id: None,
                definition,
            });
        }
        d.sort();
        Ok(())
    }
}

fn write_file(file: &Path, list: &[Definition]) -> Result<(), String> {
    std::fs::write(file, seized_store::segment_xml::definitions_to_xml(list))
        .map_err(|e| format!("{}: {e}", file.display()))
}

fn read_file(file: &Path) -> Result<Vec<Definition>, String> {
    let text = std::fs::read_to_string(file).map_err(|e| format!("{}: {e}", file.display()))?;
    seized_store::segment_xml::definitions_from_xml(&text)
}

/// The dialog; true when it closes.
pub fn definitions_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DefinitionsDialog,
) -> bool {
    if state.session().is_none() {
        return true;
    }
    let mut result = Ok(());
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width(260.0);
            tree(ui, i, &state.lang, d);
        });
        ui.separator();
        ui.vertical(|ui| {
            ui.set_width(560.0);
            egui::ScrollArea::vertical()
                .id_salt("segdef_edit")
                .max_height(430.0)
                .min_scrolled_height(430.0)
                .auto_shrink(false)
                .show(ui, |ui| {
                    if let Err(e) = editor(state, ui, i, d) {
                        result = Err(e);
                    }
                });
        });
    });
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Identifying name"));
        ui.add(egui::TextEdit::singleline(&mut d.new_name).desired_width(160.0))
            .labelled_by(l.id);
        let l = ui.label(i.tr("Basic definition"));
        egui::ComboBox::from_id_salt("segdef_basic")
            .selected_text(i.tr(Basic::from_code(d.new_basic).name()))
            .show_ui(ui, |ui| {
                for b in Basic::ALL {
                    ui.selectable_value(&mut d.new_basic, b.code(), i.tr(b.name()));
                }
            })
            .response
            .labelled_by(l.id);
        if ui.button(i.tr("New")).clicked() {
            result = d.add(false);
        }
        let one = !d.selected.is_empty();
        if ui
            .add_enabled(one, egui::Button::new(i.tr("Copy")))
            .on_hover_text(i.tr("A new definition with the settings of the selected one"))
            .clicked()
        {
            result = d.add(true);
        }
        if ui
            .add_enabled(one, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            result = state.drop_segment_definitions(d);
        }
    });
    ui.horizontal(|ui| {
        if ui.button(i.tr("Import…")).clicked() {
            result = state.import_segment_definitions(d);
        }
        if ui.button(i.tr("Export…")).clicked() {
            result = state.export_segment_definitions(d);
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
    }
    let mut done = false;
    ui.separator();
    ui.horizontal(|ui| {
        let ok = ui.button(i.tr("OK")).clicked();
        if ok || ui.button(i.tr("Apply")).clicked() {
            result = state.apply_segment_definitions(d);
            done = ok && result.is_ok();
        }
        done |= ui.button(i.tr("Cancel")).clicked();
    });
    // The last error stays until something else is done.
    match result {
        Err(e) => d.error = Some(e),
        Ok(()) if ui.input(|inp| inp.pointer.any_click()) => d.error = None,
        Ok(()) => {}
    }
    done
}

/// The definitions by basic kind (PRE-006), chosen with Ctrl and Shift too.
fn tree(ui: &mut egui::Ui, i: &I18n, lang: &Lang, d: &mut DefinitionsDialog) {
    ui.checkbox(
        &mut d.only_deprecated,
        i.tr("Only display \"do not use anymore\""),
    );
    let mut order: Vec<String> = Vec::new();
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt("segdef_tree")
        .max_height(400.0)
        .min_scrolled_height(400.0)
        .auto_shrink(false)
        .show(ui, |ui| {
            for basic in Basic::ALL {
                egui::CollapsingHeader::new(i.tr(basic.name()))
                    .id_salt(("segdef_kind", basic.code()))
                    .default_open(true)
                    .show(ui, |ui| {
                        let mine = d
                            .drafts
                            .iter()
                            .map(|x| &x.definition)
                            .filter(|x| x.basic() == *basic)
                            .filter(|x| !d.only_deprecated || x.do_not_use);
                        for x in mine {
                            order.push(x.name.clone());
                            let on = d.selected.contains(&x.name);
                            ui.horizontal(|ui| {
                                crate::segment_icon::show(ui, i, x);
                                let title = i.tr(&x.title(lang)).to_string();
                                let mut text = egui::RichText::new(title);
                                if x.do_not_use {
                                    text = text.strikethrough();
                                }
                                if ui
                                    .selectable_label(on, text)
                                    .on_hover_text(&x.name)
                                    .clicked()
                                {
                                    clicked = Some(x.name.clone());
                                }
                            });
                        }
                    });
            }
        });
    if let Some(name) = clicked {
        let (ctrl, shift) = ui.input(|inp| (inp.modifiers.command, inp.modifiers.shift));
        let at = |n: &String| order.iter().position(|x| x == n);
        match d.selected.last().and_then(at).zip(at(&name)) {
            Some((a, b)) if shift => {
                for n in &order[a.min(b)..=a.max(b)] {
                    if !d.selected.contains(n) {
                        d.selected.push(n.clone());
                    }
                }
                d.selected.retain(|n| *n != name);
                d.selected.push(name);
            }
            _ if ctrl && d.selected.contains(&name) => d.selected.retain(|n| *n != name),
            _ if ctrl => d.selected.push(name),
            _ => d.selected = vec![name],
        }
    }
}

/// The tabs of the definition shown.
fn editor(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DefinitionsDialog,
) -> Result<(), String> {
    let Some(name) = d.selected.last().cloned() else {
        ui.weak(i.tr("Select a segment definition"));
        return Ok(());
    };
    let others: Vec<(String, String)> = d
        .drafts
        .iter()
        .map(|x| &x.definition)
        .map(|x| (x.name.clone(), i.tr(&x.title(&state.lang)).to_string()))
        .collect();
    let (tab, row) = (&mut d.tab, &mut d.row);
    let Some(x) = d
        .drafts
        .iter_mut()
        .map(|x| &mut x.definition)
        .find(|x| x.name == name)
    else {
        return Ok(());
    };
    // Pipe classes and substances are no segments of the tree: neither placed, numbered nor
    // given data tabs.
    let limited = matches!(x.basic(), Basic::PipeClass | Basic::Substance);
    ui.horizontal(|ui| {
        ui.strong(&x.name);
        ui.weak(i.tr(x.basic().name()));
    });
    ui.horizontal(|ui| {
        ui.selectable_value(tab, DefTab::Configuration, i.tr("Configuration"));
        ui.selectable_value(tab, DefTab::Properties, i.tr("Segment properties"));
        if !limited {
            ui.selectable_value(tab, DefTab::Numbering, i.tr("Numbering / availability"));
        }
    });
    ui.separator();
    match tab {
        DefTab::Numbering if !limited => {
            numbering_tab(ui, i, x);
            Ok(())
        }
        DefTab::Properties => {
            properties_tab(state, ui, i, x, row);
            Ok(())
        }
        _ => configuration_tab(state, ui, i, x, &others, limited),
    }
}

fn configuration_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    x: &mut Definition,
    others: &[(String, String)],
    limited: bool,
) -> Result<(), String> {
    let mut result = Ok(());
    egui::Grid::new("segdef_configuration")
        .num_columns(2)
        .show(ui, |ui| {
            for lang in shown_languages(state, &x.displayed) {
                let l = ui.label(format!("{} ({lang})", i.tr("Displayed name")));
                let mut text = x.displayed.get(&lang, &lang).unwrap_or("").to_string();
                if ui
                    .text_edit_singleline(&mut text)
                    .labelled_by(l.id)
                    .changed()
                {
                    if text.is_empty() {
                        x.displayed.0.remove(&lang);
                    } else {
                        x.displayed.set(lang, &text);
                    }
                }
                ui.end_row();
            }
            let l = ui.label(i.tr("Icon"));
            ui.horizontal(|ui| {
                if let Err(e) = crate::segment_icon::chooser(state, ui, i, x, l.id) {
                    result = Err(e);
                }
            });
            ui.end_row();
            if limited {
                return;
            }
            let l = ui.label(i.tr("Display format"));
            ui.horizontal(|ui| {
                let shown = seized_core::block_format::BlockFormat::from_text(&x.format)
                    .map(|f| crate::format_editor::summary(&f, sg::CLASS, i))
                    .unwrap_or_default();
                if ui
                    .button("…")
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("Edit the format"))
                    .clicked()
                {
                    result =
                        state.open_format_editor(crate::format_editor::Target::SegmentDefinition {
                            name: x.name.clone(),
                            format: x.format.clone(),
                        });
                }
                if shown.is_empty() {
                    ui.weak(i.tr("Designation and description"));
                } else {
                    ui.label(shown);
                    if ui.button(i.tr("Remove")).clicked() {
                        x.format.clear();
                    }
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Preceding sign"));
            ui.add(egui::TextEdit::singleline(&mut x.sign).desired_width(60.0))
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(
                &mut x.sign_at_start,
                i.tr("Preceding sign also at the beginning"),
            );
            ui.end_row();
            let l = ui.label(i.tr("Separator in symbolic addresses"));
            ui.add(egui::TextEdit::singleline(&mut x.symbolic_separator).desired_width(60.0))
                .labelled_by(l.id);
            ui.end_row();
            ui.label("");
            ui.checkbox(
                &mut x.without_separators,
                i.tr("Structure identifiers without separators in symbolic addresses"),
            );
            ui.end_row();
            // Functions made for planning objects get the trade; the other kinds have none.
            if matches!(
                x.basic(),
                Basic::PlanningObject | Basic::PipingPlanningObject | Basic::CablePlanningObject
            ) {
                let l = ui.label(i.tr("Trade"));
                let name = x
                    .config
                    .trade
                    .map(|t| i.tr(Trade::from_code(t).name()).to_string())
                    .unwrap_or_default();
                egui::ComboBox::from_id_salt("segdef_trade")
                    .selected_text(name)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut x.config.trade, None, "");
                        for t in Trade::ALL {
                            ui.selectable_value(
                                &mut x.config.trade,
                                Some(t.code()),
                                i.tr(t.name()),
                            );
                        }
                    })
                    .response
                    .labelled_by(l.id);
                ui.end_row();
            }
        });
    ui.checkbox(&mut x.do_not_use, i.tr("Do not use anymore"));
    if !limited {
        ui.separator();
        ui.strong(i.tr("Can be inserted in"));
        let project = (sg::PROJECT.to_string(), i.tr("Project").to_string());
        for (name, title) in std::iter::once(&project).chain(others) {
            let mut on = x.insert_in.contains(name);
            if ui.checkbox(&mut on, title).on_hover_text(name).changed() {
                if on {
                    x.insert_in.push(name.clone());
                } else {
                    x.insert_in.retain(|n| n != name);
                }
            }
        }
    }
    result
}

/// The languages a displayed name is given in: the interface's, the project's translation
/// languages, and those it has a text in.
fn shown_languages(state: &AppState, text: &MlText) -> Vec<Lang> {
    let mut v = vec![state.lang.clone()];
    let more = state
        .translation_languages()
        .into_iter()
        .map(|l| Lang::new(&l));
    for l in more.chain(text.0.keys().cloned()) {
        if !v.contains(&l) {
            v.push(l);
        }
    }
    v
}

/// The properties a definition can offer: what people fill in at segments.
fn offered() -> impl Iterator<Item = &'static PropertyDef> {
    PropertyRegistry::shared()
        .listed(sg::CLASS)
        .filter(|p| !p.read_only)
}

/// The segment properties table (PRE-006): order, default value, protection and copying.
fn properties_tab(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    x: &mut Definition,
    chosen: &mut Option<String>,
) {
    let fmt = state.display_format();
    let rows = &mut x.config.properties;
    let at = chosen
        .as_ref()
        .and_then(|k| rows.iter().position(|r| r.key == *k));
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Add property"));
        egui::ComboBox::from_id_salt("segdef_add_property")
            .selected_text("…")
            .height(320.0)
            .show_ui(ui, |ui| {
                let have: Vec<String> = rows.iter().map(|r| r.key.clone()).collect();
                for p in offered().filter(|p| !have.contains(&p.key)) {
                    if ui
                        .selectable_label(false, i.tr(&p.name))
                        .on_hover_text(&p.key)
                        .clicked()
                    {
                        rows.push(PropertyRow::new(&p.key));
                        *chosen = Some(p.key.clone());
                    }
                }
            })
            .response
            .labelled_by(l.id);
        let mut button = |enabled: bool, label: &str| {
            ui.add_enabled(enabled, egui::Button::new(i.tr(label)))
                .clicked()
        };
        if button(at.is_some_and(|n| n > 0), "Up")
            && let Some(n) = at
        {
            rows.swap(n, n - 1);
        }
        if button(at.is_some_and(|n| n + 1 < rows.len()), "Down")
            && let Some(n) = at
        {
            rows.swap(n, n + 1);
        }
        if button(at.is_some(), "Remove")
            && let Some(n) = at
        {
            rows.remove(n);
            *chosen = None;
        }
    });
    if rows.is_empty() {
        ui.weak(i.tr("Segments of this definition show the usual properties"));
        return;
    }
    egui::Grid::new("segdef_properties")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            for h in ["Property", "Default value", "Protected", "Copy"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for r in rows.iter_mut() {
                let def = PropertyRegistry::shared().get(sg::CLASS, &r.key);
                let name = def.map_or(r.key.as_str(), |p| p.name.as_str());
                let on = chosen.as_ref() == Some(&r.key);
                let l = ui.selectable_label(on, i.tr(name)).on_hover_text(&r.key);
                if l.clicked() {
                    *chosen = Some(r.key.clone());
                }
                match def {
                    Some(p) => {
                        crate::value_field::show(
                            ui,
                            i,
                            &fmt,
                            ("segdef_default", &x.name, &r.key),
                            l.id,
                            p,
                            &mut r.default,
                        );
                    }
                    None => {
                        ui.label("");
                    }
                }
                for (on, column) in [(&mut r.protected, "Protected"), (&mut r.copy, "Copy")] {
                    let tip = format!("{}: {}", i.tr(name), i.tr(column));
                    name_control(ui.checkbox(on, ""), &tip);
                }
                ui.end_row();
            }
        });
}

/// Numbering / availability (PRE-006, PRE-040): the counter, how the identifiers follow
/// the designation, and the tabs of the segment dialog.
fn numbering_tab(ui: &mut egui::Ui, i: &I18n, x: &mut Definition) {
    ui.strong(i.tr("Numbering of the designation"));
    let c = &mut x.config.counting;
    egui::Grid::new("segdef_counting")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Start value"));
            ui.add(egui::DragValue::new(&mut c.start).max_decimals(4))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Increment"));
            ui.add(egui::DragValue::new(&mut c.increment).max_decimals(4))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Minimum number of digits"));
            ui.add(egui::DragValue::new(&mut c.min_digits).range(1..=20))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Filler"));
            let mut text = c.filler.to_string();
            if ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(30.0))
                .labelled_by(l.id)
                .changed()
                && let Some(ch) = text.chars().rev().find(|ch| *ch != c.filler)
            {
                c.filler = ch;
            }
            ui.end_row();
        });
    if matches!(x.basic(), Basic::PctLoop | Basic::PctLoopFunction) {
        ui.separator();
        ui.strong(i.tr("Order of the designation's components"));
        let mut order: Vec<String> = x.config.pct_order.clone();
        order.extend(
            pct::ORDER
                .iter()
                .filter(|k| !x.config.pct_order.iter().any(|o| o == *k))
                .map(|k| k.to_string()),
        );
        let mut swap = None;
        let last = order.len().saturating_sub(1);
        for (n, k) in order.iter().enumerate() {
            let name = PropertyRegistry::shared()
                .get(sg::CLASS, k)
                .map_or(k.as_str(), |p| p.name.as_str());
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(n > 0, egui::Button::new("⏶").small())
                    .on_hover_text(i.tr("Move up"))
                    .clicked()
                {
                    swap = Some((n, n - 1));
                }
                if ui
                    .add_enabled(n < last, egui::Button::new("⏷").small())
                    .on_hover_text(i.tr("Move down"))
                    .clicked()
                {
                    swap = Some((n, n + 1));
                }
                ui.label(i.tr(name));
            });
        }
        if let Some((a, b)) = swap {
            order.swap(a, b);
            x.config.pct_order = if order == pct::ORDER {
                Vec::new()
            } else {
                order
            };
        }
        ui.checkbox(
            &mut x.no_blank_before_number,
            i.tr("No blank before the number"),
        );
    }
    ui.separator();
    ui.strong(i.tr("Structure identifiers"));
    egui::Grid::new("segdef_rules")
        .num_columns(3)
        .striped(true)
        .show(ui, |ui| {
            for h in ["Property", "Numbering", "Protected"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for key in rule_keys() {
                let mut rule = x.config.rule(key);
                let name = PropertyRegistry::shared()
                    .get(sg::CLASS, key)
                    .map_or(key, |p| p.name.as_str());
                let l = ui.label(i.tr(name));
                code_choice(ui, i, key, IdentifierMode::ALL, &mut rule.mode).labelled_by(l.id);
                let tip = format!("{}: {}", i.tr(name), i.tr("Protected"));
                name_control(ui.checkbox(&mut rule.protected, ""), &tip);
                ui.end_row();
                x.config.set_rule(rule);
            }
        });
    ui.separator();
    ui.strong(i.tr("Available data"));
    let basic = x.basic();
    for tab in DataTab::ALL.iter().filter(|t| t.applies_to(basic)) {
        let mut on = !x.config.hidden_tabs.contains(&tab.code());
        if ui.checkbox(&mut on, i.tr(tab.name())).changed() {
            x.config.hidden_tabs.retain(|c| *c != tab.code());
            if !on {
                x.config.hidden_tabs.push(tab.code());
            }
        }
    }
}
