//! Cables in the app (T4.21, ADR-0058; spec CAB-017…023, CAB-028, CAB-029, CAB-001): the
//! cable navigator, Generate cables, Number cables with its preview, Edit cable, deleting
//! generated cables and making them manual.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::cable::{self as cb, Cable};
use seized_core::cable_auto::{self as ca, Format, Generation, NumberOptions, Numbering, Proposal};
use seized_core::command::Change;
use seized_core::numbering::{Scheme, Schemes};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::numbering_ui::{SchemeAsk, scheme_action, scheme_toolbar};
use crate::state::{AppState, Dialog};

/// The cable navigator's state (CAB-029).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct CableNav {
    pub selected: Vec<ObjectId>,
    pub mode: crate::nav_commands::ListMode,
    pub find: String,
}

/// Schemes of one kind as edited in a dialog: all of them, the one chosen, and the toolbar's
/// name and description fields.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemeEdit<T> {
    pub schemes: Schemes<T>,
    pub chosen: Option<String>,
    pub name: String,
    pub description: String,
}

impl<T: Clone + Default> SchemeEdit<T> {
    fn new(mut schemes: Schemes<T>, current: String) -> Self {
        schemes
            .entry(ca::DEFAULT_SCHEME.to_string())
            .or_insert(Scheme {
                description: String::new(),
                value: T::default(),
            });
        let chosen = Some(if schemes.contains_key(&current) {
            current
        } else {
            ca::DEFAULT_SCHEME.to_string()
        });
        SchemeEdit {
            schemes,
            chosen,
            name: String::new(),
            description: String::new(),
        }
    }

    pub(crate) fn value(&self) -> T {
        self.chosen
            .as_ref()
            .and_then(|k| self.schemes.get(k))
            .map(|s| s.value.clone())
            .unwrap_or_default()
    }

    fn value_mut(&mut self) -> Option<&mut T> {
        let k = self.chosen.clone()?;
        self.schemes.get_mut(&k).map(|s| &mut s.value)
    }
}

/// Generate cables (CAB-023): the generation scheme, then numbering.
#[derive(Debug, Clone, PartialEq)]
pub struct GenerateDialog {
    /// The connections it covers.
    pub scope: Vec<ObjectId>,
    pub generation: SchemeEdit<Generation>,
    pub numbering: SchemeEdit<Numbering>,
    pub options: NumberOptions,
    /// Numbering after generation.
    pub number: bool,
    pub preview: bool,
    /// CAB-023: automatic cable selection after generation, its scheme and "only
    /// automatically generated cables".
    pub select: bool,
    pub selection: crate::cable_parts_ui::SelectionDialog,
}

/// Number cables (CAB-022) and its preview.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberDialog {
    /// The cables' DTs it covers.
    pub cables: Vec<String>,
    pub numbering: SchemeEdit<Numbering>,
    pub options: NumberOptions,
    pub preview: bool,
    /// The proposals, editable, once shown.
    pub proposals: Option<Vec<Proposal>>,
}

/// Edit cable (CAB-028): the cable and the candidates collected for it, with the
/// association chosen for each candidate.
#[derive(Debug, Clone, PartialEq)]
pub struct EditCableDialog {
    pub dt: String,
    pub collect: bool,
    /// Candidates to add to the cable.
    pub add: BTreeSet<ObjectId>,
    /// The part number and variant typed in the Part number [1] cell (CAB-028).
    pub part: (String, String),
    /// The connections marked in the part connections table (CAB-028: move, exchange).
    pub marked: Vec<ObjectId>,
    pub error: Option<String>,
}

fn read<T: serde::de::DeserializeOwned>(state: &AppState, key: &str) -> Schemes<T> {
    seized_core::numbering::read_schemes(&state.settings.text(key))
}

/// Every cable renumbered, numbered or not, under its own identifier.
pub(crate) const RENUMBER_ALL: NumberOptions = NumberOptions {
    start: 1,
    increment: 1,
    keep_existing: false,
    keep_identifier: true,
};

impl AppState {
    fn cable_ends(&self) -> cb::Ends {
        cb::Ends::from_settings(&self.settings)
    }

    /// The connections a cable command covers: those of the selected pages, else touching the
    /// selected functions, else the project's (CAB-017).
    pub fn cable_scope(&self) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let pages: BTreeSet<ObjectId> = self
            .extra_selection
            .iter()
            .copied()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| o.class == seized_core::props::class::PAGE)
            })
            .collect();
        let functions: BTreeSet<ObjectId> = self.element_selection.ids.iter().copied().collect();
        let all: Vec<_> = seized_core::connection::connections(doc).collect();
        let on_pages: Vec<ObjectId> = all
            .iter()
            .filter(|k| k.pages().iter().any(|p| pages.contains(p)))
            .map(|k| k.0.id)
            .collect();
        if !on_pages.is_empty() {
            return on_pages;
        }
        let touching: Vec<ObjectId> = all
            .iter()
            .filter(|k| {
                [k.source(), k.target()]
                    .into_iter()
                    .flatten()
                    .any(|e| functions.contains(&e.function))
            })
            .map(|k| k.0.id)
            .collect();
        if !touching.is_empty() {
            return touching;
        }
        all.iter().map(|k| k.0.id).collect()
    }

    /// The cables of the selection: in the navigator, else of selected lines and connections.
    pub fn selected_cables(&self) -> Vec<Cable> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let c = self.completion();
        let ids: Vec<ObjectId> = if self.cable_nav.selected.is_empty() {
            self.element_selection.ids.iter().copied().collect()
        } else {
            self.cable_nav.selected.clone()
        };
        let mut out: Vec<Cable> = Vec::new();
        for id in ids {
            if let Some(x) = cb::cable_of(doc, id, &c)
                && !out.iter().any(|y| y.dt == x.dt)
            {
                out.push(x);
            }
        }
        out
    }

    pub fn generate_dialog(&self) -> GenerateDialog {
        GenerateDialog {
            scope: self.cable_scope(),
            generation: SchemeEdit::new(
                read(self, ca::GENERATION_SCHEMES_SETTING),
                self.settings.text(ca::GENERATION_SETTING),
            ),
            numbering: SchemeEdit::new(
                read(self, ca::NUMBERING_SCHEMES_SETTING),
                self.settings.text(ca::NUMBERING_SETTING),
            ),
            options: NumberOptions::default(),
            number: true,
            preview: false,
            select: false,
            selection: {
                let mut d = crate::cable_parts_ui::SelectionDialog::new(Vec::new());
                d.scheme = match self
                    .settings
                    .text(seized_core::cable_parts::CURRENT_SETTING)
                {
                    n if n.is_empty() => seized_core::cable_parts::DEFAULT_SCHEME.to_string(),
                    n => n,
                };
                d.only_automatic = true;
                d
            },
        }
    }

    /// Automatic cable selection after Generate cables (CAB-023): over the cables the
    /// dialog's connections belong to.
    pub fn select_after_generation(&mut self, d: &GenerateDialog) -> Result<usize, String> {
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let dts: Vec<String> = cb::cables(doc, &c)
            .into_iter()
            .filter(|x| x.connections.iter().any(|k| d.scope.contains(k)))
            .map(|x| x.dt)
            .collect();
        if dts.is_empty() {
            return Ok(0);
        }
        let mut sel = d.selection.clone();
        sel.cables = dts;
        self.select_cable_parts(&sel)
    }

    pub fn number_cables_dialog(&self, cables: Vec<String>) -> NumberDialog {
        NumberDialog {
            cables,
            numbering: SchemeEdit::new(
                read(self, ca::NUMBERING_SCHEMES_SETTING),
                self.settings.text(ca::NUMBERING_SETTING),
            ),
            options: NumberOptions::default(),
            preview: false,
            proposals: None,
        }
    }

    fn save_schemes(&mut self, g: Option<&SchemeEdit<Generation>>, n: &SchemeEdit<Numbering>) {
        let mut writes = vec![
            (
                ca::NUMBERING_SCHEMES_SETTING,
                Value::Text(seized_core::numbering::write_schemes(&n.schemes)),
            ),
            (
                ca::NUMBERING_SETTING,
                Value::Text(n.chosen.clone().unwrap_or_default()),
            ),
        ];
        if let Some(g) = g {
            writes.push((
                ca::GENERATION_SCHEMES_SETTING,
                Value::Text(seized_core::numbering::write_schemes(&g.schemes)),
            ));
            writes.push((
                ca::GENERATION_SETTING,
                Value::Text(g.chosen.clone().unwrap_or_default()),
            ));
        }
        for (k, v) in writes {
            if let Err(e) = self.set_setting(k, v) {
                self.status = e;
            }
        }
    }

    /// Generates cables for the dialog's connections (CAB-017), then updates the connections
    /// so the cables take effect.
    pub fn generate_cables(&mut self, d: &GenerateDialog) -> Result<usize, String> {
        let c = self.completion();
        let ignore = self.settings.bool(ca::IGNORE_NESTED_SETTING);
        let s = self.session().ok_or("no project is open")?;
        let changes = ca::generate(
            &s.doc,
            &d.scope,
            &d.generation.value(),
            &c,
            &s.connections,
            ignore,
        )?;
        let changes = self.within_section(changes);
        let n = changes
            .iter()
            .filter(|ch| matches!(ch, Change::Insert(_)))
            .count();
        self.commit_connections("Generate cables", changes)?;
        self.update_connections(true)?;
        Ok(n)
    }

    /// Generate cables as the dialog's OK runs it without a preview (CAB-017, CAB-021,
    /// CAB-023): generated, their parts selected and numbered as the dialog says. Returns
    /// the objects generated.
    pub fn run_generate_cables(&mut self, d: &GenerateDialog) -> Result<usize, String> {
        let n = self.generate_cables(d)?;
        if d.select {
            self.select_after_generation(d)?;
        }
        if d.number {
            let p = self.cable_proposals(&[], &d.numbering.value(), &d.options);
            self.apply_cable_numbers(&p)?;
        }
        Ok(n)
    }

    /// The numbering proposals for cables `dts` (CAB-021, CAB-022).
    pub fn cable_proposals(
        &self,
        dts: &[String],
        n: &Numbering,
        o: &NumberOptions,
    ) -> Vec<Proposal> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let c = self.completion();
        let cables: Vec<Cable> = cb::cables(doc, &c)
            .into_iter()
            .filter(|x| dts.is_empty() || dts.contains(&x.dt))
            .collect();
        ca::propose(
            doc,
            &cables,
            n,
            o,
            &c,
            &self.page_structure,
            self.cable_ends(),
        )
    }

    /// The cables whose device tag is the source and target the cable numbering scheme in
    /// use writes: renumbering a device leaves them naming what no longer exists.
    pub(crate) fn cables_named_by_ends(&self) -> Vec<String> {
        let numbering = self.number_cables_dialog(Vec::new()).numbering.value();
        if numbering.format == Format::Structure {
            return Vec::new();
        }
        self.cable_proposals(&[], &numbering, &RENUMBER_ALL)
            .into_iter()
            .filter(|p| p.new == p.old)
            .map(|p| p.old)
            .collect()
    }

    /// Applies proposals (CAB-022): every function and point of a DT renamed alike.
    pub fn apply_cable_numbers(&mut self, proposals: &[Proposal]) -> Result<usize, String> {
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<Change> = proposals
            .iter()
            .filter(|p| p.new != p.old)
            .flat_map(|p| ca::rename(doc, &p.old, &p.device, &c))
            .collect();
        let changes = self.within_section(changes);
        let n = proposals.iter().filter(|p| p.new != p.old).count();
        self.commit_connections("Number cables", changes)?;
        self.update_connections(true)?;
        Ok(n)
    }

    /// Deletes generated cables (CAB-018) on the selected pages, or all with `project`.
    pub fn delete_automatic_cables(&mut self, project: bool) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let pages: BTreeSet<ObjectId> = self
            .cable_scope()
            .iter()
            .filter_map(|k| doc.get(*k))
            .flat_map(|k| seized_core::connection::ConnectionRef(k).pages())
            .collect();
        let changes = ca::delete_automatic(doc, (!project).then_some(&pages));
        let changes = self.within_section(changes);
        let n = changes.len();
        self.commit_connections("Delete automatically generated cables", changes)?;
        self.update_connections(true)?;
        Ok(n)
    }

    /// Makes the selected cables, else all, manual (CAB-017).
    pub fn cables_to_manual(&mut self) -> Result<usize, String> {
        let mut cables = self.selected_cables();
        let doc = &self.session().ok_or("no project is open")?.doc;
        if cables.is_empty() {
            cables = cb::cables(doc, &self.completion());
        }
        let changes = ca::to_manual(doc, &cables);
        let n = changes.len();
        self.commit_connections("Automatic to manual", changes)?;
        Ok(n)
    }

    /// Edit cable for the cable of `id` (CAB-028).
    pub fn edit_cable_dialog(&self, id: ObjectId) -> Result<EditCableDialog, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let x = cb::cable_of(doc, id, &self.completion()).ok_or("Select a cable")?;
        let part = x
            .main(doc)
            .and_then(|m| seized_core::part_reference::rows(doc, m).into_iter().next())
            .map(|r| (r.number, r.variant))
            .unwrap_or_default();
        Ok(EditCableDialog {
            dt: x.dt,
            collect: false,
            add: BTreeSet::new(),
            part,
            marked: Vec::new(),
            error: None,
        })
    }

    /// Adds the chosen candidates to the cable (CAB-028: collect cable connections): a
    /// definition point with the cable's DT on each.
    pub fn apply_edit_cable(&mut self, d: &EditCableDialog) -> Result<(), String> {
        if d.add.is_empty() {
            return Ok(());
        }
        let c = self.completion();
        let s = self.session().ok_or("no project is open")?;
        let doc = &s.doc;
        let x = cb::cables(doc, &c)
            .into_iter()
            .find(|x| x.dt == d.dt)
            .ok_or("The cable no longer exists")?;
        let main = x
            .main(doc)
            .and_then(|m| doc.get(m))
            .ok_or("The cable has no definition")?;
        let tag = seized_core::device_tag::blocks_of(main);
        let mut changes = Vec::new();
        for k in &d.add {
            let Some(k) = doc.get(*k) else { continue };
            // An unplaced connection has no line for a definition point: it holds the
            // cable's tag itself.
            if seized_core::unplaced::is_unplaced(k) {
                for (b, v) in &tag {
                    changes.push(Change::set(k.id, b.key(), Value::Text(v.clone())));
                }
                continue;
            }
            let (id, ch, point) = seized_core::definition_point::for_connection(
                doc,
                seized_core::connection::ConnectionRef(k),
                &s.connections,
            )?;
            changes.extend(ch);
            match point {
                Some(mut o) => {
                    for (b, v) in &tag {
                        o.props.insert_raw(b.key(), 0, Value::Text(v.clone()));
                    }
                    changes.push(Change::Insert(o));
                }
                None => {
                    for (b, v) in &tag {
                        changes.push(Change::set(id, b.key(), Value::Text(v.clone())));
                    }
                }
            }
        }
        self.commit_connections("Collect cable connections", changes)?;
        self.update_connections(true).map(|_| ())
    }

    /// Places unplaced cable `id` as a definition line from `a` to `b` (CAB-001).
    pub fn place_cable(
        &mut self,
        page: ObjectId,
        id: ObjectId,
        a: seized_geom::Point,
        b: seized_geom::Point,
    ) -> Result<(), String> {
        let changes = vec![
            Change::SetParent {
                id,
                parent: Some(page),
            },
            Change::set(
                id,
                seized_core::graphics::GEOMETRY_KEY,
                Value::Shape(seized_geom::Shape::Line { a, b }),
            ),
        ];
        let label = self.i18n.tr("Place cable").to_string();
        self.commit_on_page(page, label, changes)
    }
}

/// A scheme toolbar over `e`; true when a scheme was chosen anew.
fn schemes_ui<T>(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    id: &str,
    e: &mut SchemeEdit<T>,
) -> bool
where
    T: Clone + Default + serde::Serialize + serde::de::DeserializeOwned,
{
    let names: Vec<String> = e.schemes.keys().cloned().collect();
    let Some(ask) = scheme_toolbar(
        ui,
        state,
        i,
        id,
        &names,
        e.chosen.as_deref(),
        &mut e.name,
        &mut e.description,
        true,
        &[ca::DEFAULT_SCHEME],
    ) else {
        return false;
    };
    let chosen = matches!(ask, SchemeAsk::Select(_));
    let current = e.value();
    if let Err(err) = scheme_action(
        state,
        ask,
        &mut e.schemes,
        &mut e.chosen,
        &mut e.name,
        &mut e.description,
        &current,
        |_| Ok(()),
    ) {
        state.status = err;
    }
    chosen
}

fn generation_ui(ui: &mut egui::Ui, i: &I18n, g: &mut Generation) {
    ui.label(i.tr("Place properties"));
    ui.indent("place_properties", |ui| {
        ui.checkbox(&mut g.text_at_line, i.tr("At cable definition line"));
        ui.checkbox(&mut g.text_at_point, i.tr("At connection definition point"));
    });
    ui.checkbox(&mut g.only_complete, i.tr("Only complete existing cables"));
    ui.checkbox(
        &mut g.combine,
        i.tr("Combine main functions between identical targets"),
    );
}

fn numbering_ui(ui: &mut egui::Ui, i: &I18n, n: &mut Numbering) {
    crate::connection_numbering_ui::combo(
        ui,
        i,
        "cable_format",
        "Format",
        &mut n.format,
        &Format::ALL.map(|f| (f, f.label())),
    );
    if n.format == Format::Structure {
        ui.checkbox(&mut n.manual_first, i.tr("Number manual cables first"));
        ui.checkbox(
            &mut n.terminal_oriented,
            i.tr("Number terminal- / plug-oriented"),
        );
        ui.checkbox(
            &mut n.same_targets,
            i.tr("Number cables at same targets consecutively"),
        );
        crate::connection_numbering_ui::combo(
            ui,
            i,
            "cable_plugs_first",
            "Number cables at plugs first",
            &mut n.plugs_first,
            &seized_core::cable_auto::PlugsFirst::ALL.map(|p| (p, p.label())),
        );
    } else {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Separator"));
            ui.add(egui::TextEdit::singleline(&mut n.separator).desired_width(30.0))
                .labelled_by(l.id);
            ui.checkbox(&mut n.square, i.tr("Square brackets"));
        });
        ui.horizontal(|ui| {
            ui.checkbox(&mut n.source_point, i.tr("Append source connection point"));
            ui.checkbox(&mut n.target_point, i.tr("Append target connection point"));
            ui.checkbox(
                &mut n.suppress_identical,
                i.tr("Suppress identical identifiers of source and target"),
            );
        });
    }
}

fn options_ui(ui: &mut egui::Ui, i: &I18n, o: &mut NumberOptions) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Start value"));
        ui.add(egui::DragValue::new(&mut o.start).range(0..=99_999))
            .labelled_by(l.id);
        let l = ui.label(i.tr("Increment"));
        ui.add(egui::DragValue::new(&mut o.increment).range(1..=1000))
            .labelled_by(l.id);
    });
    ui.checkbox(&mut o.keep_existing, i.tr("Keep existing cable DTs"));
    ui.checkbox(&mut o.keep_identifier, i.tr("Keep identifier"));
}

/// The preview table (CAB-022): old DT, new DT (editable, changed ones highlighted), and
/// "use original DT".
fn preview_ui(ui: &mut egui::Ui, i: &I18n, proposals: &mut [Proposal]) {
    egui::ScrollArea::vertical()
        .id_salt("cable_preview")
        .max_height(300.0)
        .show(ui, |ui| {
            egui::Grid::new("cable_preview_rows")
                .num_columns(3)
                .striped(true)
                .show(ui, |ui| {
                    ui.strong(i.tr("Old DT"));
                    let h = ui.strong(i.tr("New DT"));
                    ui.strong("");
                    ui.end_row();
                    for p in proposals.iter_mut() {
                        ui.label(&p.old);
                        let changed = p.new != p.old;
                        let mut device = p.device.clone();
                        let r = ui
                            .add(
                                egui::TextEdit::singleline(&mut device)
                                    .desired_width(160.0)
                                    .text_color_opt(changed.then_some(ui.visuals().warn_fg_color)),
                            )
                            .labelled_by(h.id);
                        if r.changed() {
                            let old_device = p.new.clone();
                            p.new = old_device.replacen(&p.device, &device, 1);
                            p.device = device;
                        }
                        if ui.button(i.tr("Use original DT")).clicked() {
                            p.new = p.old.clone();
                        }
                        ui.end_row();
                    }
                });
        });
}

/// Generate cables; true when it closes.
pub fn generate_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut GenerateDialog,
) -> bool {
    ui.label(format!("{} {}", d.scope.len(), i.tr("connections")));
    ui.separator();
    ui.strong(i.tr("Cable generation"));
    schemes_ui(state, ui, i, "cable_generation_scheme", &mut d.generation);
    if let Some(g) = d.generation.value_mut() {
        generation_ui(ui, i, g);
    }
    ui.separator();
    ui.checkbox(&mut d.number, i.tr("Cable numbering"));
    ui.add_enabled_ui(d.number, |ui| {
        schemes_ui(state, ui, i, "cable_numbering_scheme", &mut d.numbering);
        if let Some(n) = d.numbering.value_mut() {
            numbering_ui(ui, i, n);
        }
        options_ui(ui, i, &mut d.options);
        ui.checkbox(&mut d.preview, i.tr("Preview of result"));
    });
    ui.separator();
    ui.checkbox(&mut d.select, i.tr("Automatic cable selection"));
    ui.add_enabled_ui(d.select, |ui| {
        let names: Vec<String> = state.cable_selection_schemes().keys().cloned().collect();
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Scheme"));
            egui::ComboBox::from_id_salt("generate_selection_scheme")
                .selected_text(d.selection.scheme.clone())
                .show_ui(ui, |ui| {
                    for n in &names {
                        ui.selectable_value(&mut d.selection.scheme, n.clone(), n);
                    }
                })
                .response
                .labelled_by(l.id);
        });
        ui.checkbox(
            &mut d.selection.only_automatic,
            i.tr("Only automatically generated cables"),
        );
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            state.save_schemes(Some(&d.generation), &d.numbering);
            if d.number && d.preview {
                // Numbered after the preview is accepted.
                match state.generate_cables(d) {
                    Ok(_) => {
                        let mut n = state.number_cables_dialog(Vec::new());
                        n.numbering = d.numbering.clone();
                        n.options = d.options.clone();
                        let p = state.cable_proposals(&[], &n.numbering.value(), &n.options);
                        n.proposals = Some(p);
                        state.dialog = Some(Dialog::NumberCables(n));
                    }
                    Err(e) => state.status = i.tr(&e).to_string(),
                }
                return false;
            }
            match state.run_generate_cables(d) {
                Ok(n) => {
                    state.status = format!("{} {n}", i.tr("Objects generated:"));
                    true
                }
                Err(e) => {
                    state.status = i.tr(&e).to_string();
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// Number cables and its preview; true when it closes.
pub fn number_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut NumberDialog) -> bool {
    if let Some(p) = &mut d.proposals {
        ui.strong(i.tr("Preview of cable numbering"));
        preview_ui(ui, i, p);
        return match crate::app::ok_cancel(ui, i, "Apply") {
            Some(true) => match state.apply_cable_numbers(p) {
                Ok(n) => {
                    state.status = format!("{} {n}", i.tr("Cables numbered:"));
                    true
                }
                Err(e) => {
                    state.status = i.tr(&e).to_string();
                    false
                }
            },
            Some(false) => true,
            None => false,
        };
    }
    ui.label(if d.cables.is_empty() {
        i.tr("All cables of the project").to_string()
    } else {
        d.cables.join(", ")
    });
    schemes_ui(state, ui, i, "number_cables_scheme", &mut d.numbering);
    if let Some(n) = d.numbering.value_mut() {
        numbering_ui(ui, i, n);
    }
    options_ui(ui, i, &mut d.options);
    ui.checkbox(&mut d.preview, i.tr("Preview of result"));
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            state.save_schemes(None, &d.numbering);
            let p = state.cable_proposals(&d.cables, &d.numbering.value(), &d.options);
            if d.preview {
                d.proposals = Some(p);
                return false;
            }
            match state.apply_cable_numbers(&p) {
                Ok(n) => {
                    state.status = format!("{} {n}", i.tr("Cables numbered:"));
                    true
                }
                Err(e) => {
                    state.status = i.tr(&e).to_string();
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// Edit cable; true when it closes.
pub fn edit_cable_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut EditCableDialog,
) -> bool {
    let c = state.completion();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let Some(x) = cb::cables(doc, &c).into_iter().find(|x| x.dt == d.dt) else {
        ui.weak(i.tr("The cable no longer exists"));
        return crate::app::ok_cancel(ui, i, "OK").is_some();
    };
    let main = x.main(doc).and_then(|m| doc.get(m));
    let text = |k: &str| main.map(|m| m.text(k).to_string()).unwrap_or_default();
    let ends = cb::source_target(doc, &x, &c, &state.page_structure, state.cable_ends());
    // FLU-004: a cable of a plant overview ends at structure boxes.
    let structures = cb::structure_ends(doc, &x, &c.syntax);
    let name = |f: ObjectId| {
        doc.get(f)
            .map(|o| seized_core::device_tag::shown(doc, o, &c))
            .unwrap_or_default()
    };
    ui.heading(&d.dt);
    egui::Grid::new("cable_info").num_columns(2).show(ui, |ui| {
        for (label, v) in [
            ("Type", text(cb::TYPE_KEY)),
            ("Number of connections", text(cb::CONNECTIONS_KEY)),
            ("Length", text(cb::LENGTH_KEY)),
            (
                "Source",
                ends.map(|(s, _)| name(s))
                    .or_else(|| structures.as_ref().map(|(s, _)| s.clone()))
                    .unwrap_or_default(),
            ),
            (
                "Target",
                ends.map(|(_, t)| name(t))
                    .or_else(|| structures.as_ref().map(|(_, t)| t.clone()))
                    .unwrap_or_default(),
            ),
        ] {
            ui.label(i.tr(label));
            ui.label(v);
            ui.end_row();
        }
    });
    ui.separator();
    let rows = ca::rows(
        doc,
        &x,
        &c,
        &state.page_structure,
        state.cable_ends(),
        d.collect,
    );
    egui::ScrollArea::vertical()
        .id_salt("cable_rows")
        .max_height(300.0)
        .show(ui, |ui| {
            egui::Grid::new("cable_connections")
                .num_columns(6)
                .striped(true)
                .show(ui, |ui| {
                    let mut assoc = egui::Id::NULL;
                    for h in [
                        "Connection color / number",
                        "Pair index",
                        "Shield",
                        "Source",
                        "Target",
                        "Association",
                    ] {
                        let r = ui.strong(i.tr(h));
                        if h == "Association" {
                            assoc = r.id;
                        }
                    }
                    ui.end_row();
                    for r in &rows {
                        for v in [&r.color, &r.pair, &r.shield, &r.source, &r.target] {
                            ui.label(v.as_str());
                        }
                        if r.candidate {
                            let mut on = d.add.contains(&r.connection);
                            if ui
                                .checkbox(&mut on, i.tr("Cable"))
                                .labelled_by(assoc)
                                .changed()
                            {
                                if on {
                                    d.add.insert(r.connection);
                                } else {
                                    d.add.remove(&r.connection);
                                }
                            }
                        } else {
                            ui.label(i.tr("Cable"));
                        }
                        ui.end_row();
                    }
                });
        });
    if ui.button(i.tr("Collect cable connections")).clicked() {
        d.collect = true;
    }
    part_connections(state, ui, i, d);
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_edit_cable(d) {
            Ok(()) => true,
            Err(e) => {
                state.status = i.tr(&e).to_string();
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The cable's part and how its connections overlay the part's templates (CAB-028):
/// Part number [1] with Set part, the connections with their templates and the free
/// templates, move to a free template, exchange two, assign automatically.
fn part_connections(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut EditCableDialog) {
    ui.separator();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Part number"));
        ui.add(egui::TextEdit::singleline(&mut d.part.0).desired_width(120.0))
            .labelled_by(l.id);
        let l = ui.label(i.tr("Variant"));
        ui.add(egui::TextEdit::singleline(&mut d.part.1).desired_width(40.0))
            .labelled_by(l.id);
        if ui.button(i.tr("Set part")).clicked() {
            let (n, v) = (d.part.0.trim().to_string(), d.part.1.trim().to_string());
            d.error = state.set_cable_part(&d.dt, &n, &v).err();
        }
    });
    let Some((pairs, free)) = state.cable_template_rows(&d.dt) else {
        return;
    };
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let color = |id: ObjectId, key: &str| {
        doc.get(id)
            .map(|o| o.text(key).to_string())
            .unwrap_or_default()
    };
    let mut move_to = None;
    egui::Grid::new("cable_part_connections")
        .striped(true)
        .show(ui, |ui| {
            for h in ["Status", "Connection color / number", "Function template"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, t) in &pairs {
                let on = d.marked.contains(k);
                let status = if t.is_some() {
                    i.tr("Overlays a function template")
                } else {
                    i.tr("No function template")
                };
                if ui.selectable_label(on, status).clicked() {
                    if on {
                        d.marked.retain(|x| x != k);
                    } else {
                        d.marked.push(*k);
                    }
                }
                ui.label(color(*k, seized_core::connection_data::COLOR_KEY));
                ui.label(
                    t.map(|t| color(t, seized_core::cable_parts::COLOR_KEY))
                        .unwrap_or_default(),
                );
                ui.end_row();
            }
            for t in &free {
                ui.weak(i.tr("Free function template"));
                if ui
                    .add_enabled(d.marked.len() == 1, egui::Button::new(i.tr("Move here")))
                    .clicked()
                {
                    move_to = Some((d.marked[0], *t));
                }
                ui.label(color(*t, seized_core::cable_parts::COLOR_KEY));
                ui.end_row();
            }
        });
    if let Some((k, t)) = move_to {
        d.error = state.move_cable_connection(&d.dt, k, t).err();
        d.marked.clear();
    }
    ui.horizontal(|ui| {
        if ui
            .add_enabled(d.marked.len() == 2, egui::Button::new(i.tr("Exchange")))
            .clicked()
        {
            d.error = state
                .exchange_cable_connections(d.marked[0], d.marked[1])
                .err();
            d.marked.clear();
        }
        ui.menu_button(i.tr("Assign cable connections"), |ui| {
            for (label, how) in [
                (
                    "Reassign all",
                    seized_core::cable_parts::Assign::ReassignAll,
                ),
                (
                    "Keep existing properties",
                    seized_core::cable_parts::Assign::KeepExisting,
                ),
            ] {
                if ui.button(i.tr(label)).clicked() {
                    d.error = state.assign_cable_connections(&d.dt, how).err();
                    ui.close();
                }
            }
        });
    });
}

/// What the navigator asks for.
enum Ask {
    Select(ObjectId, bool),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
    Edit(ObjectId),
    Number(Vec<String>),
    Collect(ObjectId),
    New,
    Place(ObjectId),
    GoTo(ObjectId),
    Properties(Vec<ObjectId>),
    /// EDT-059: the function and its representations at once.
    PropertiesGlobal(ObjectId),
    Delete(Vec<ObjectId>),
    /// CAB-011: spare terminals and connections for the cable's missing cores.
    Connect(String),
    /// CAB-031: Add up cable lengths over the project.
    Lengths,
    /// CAB-024: automatic selection over these cables' DTs.
    AutoSelect(Vec<String>),
    /// CAB-027: the part's conductors onto the cable of this DT.
    Assign(String, seized_core::cable_parts::Assign),
}

/// The cable navigator (CAB-029): cables with their definition lines, shields and
/// connections, as a tree or a list.
/// The list view: a cable's DT, source, target, number of connections and the connections
/// it has (CAB-029), then the configured columns.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "cable_nav_list",
    class: seized_core::function::CLASS,
    titles: &[
        "DT",
        "Source",
        "Target",
        "Number of connections",
        "Connections",
    ],
};

/// The navigator's view and selection, for the shared commands.
fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.cable_nav.mode, &mut s.cable_nav.selected)
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.cable_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.cable_nav.selected != before {
        state.preview_ids = state.cable_nav.selected.clone();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Cables"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    let mut new_asked = false;
    ui.horizontal(|ui| {
        state.cable_nav.mode.bar(ui, &i);
        new_asked = ui.button(i.tr("New…")).clicked();
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.cable_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Cables);
    let c = state.completion();
    let ends_by = state.cable_ends();
    let st = state.page_structure.clone();
    let doc = &state.session().expect("checked above").doc;
    let find = state.cable_nav.find.to_lowercase();
    let cables: Vec<Cable> = cb::cables(doc, &c)
        .into_iter()
        // FLU-032: conduits and lines show in the device navigator, not here.
        .filter(|x| {
            !x.main(doc)
                .and_then(|m| doc.get(m))
                .is_some_and(cb::is_conduit)
        })
        .filter(|x| find.is_empty() || x.dt.to_lowercase().contains(&find))
        .filter_map(|mut x| {
            // A cable shows with its functions and shields passing the filter, when any does.
            let passes = |id: &ObjectId| {
                doc.get(*id)
                    .is_some_and(|o| state.nav_passes(crate::filter_ui::NavList::Cables, o))
            };
            x.functions.retain(passes);
            x.shields.retain(passes);
            let any = !x.functions.is_empty() || !x.shields.is_empty();
            (any || !state.nav_filtered(crate::filter_ui::NavList::Cables)).then_some(x)
        })
        .collect();
    let nav = &state.cable_nav;
    let mut ask: Option<Ask> = if new_asked { Some(Ask::New) } else { None };
    let name = |f: ObjectId| {
        doc.get(f)
            .map(|o| seized_core::device_tag::shown(doc, o, &c))
            .unwrap_or_default()
    };
    let row = |ui: &mut egui::Ui, o: &Object, text: String, ask: &mut Option<Ask>, dt: &str| {
        let on = nav.selected.contains(&o.id);
        let placed = o.parent.is_some_and(|p| {
            doc.get(p)
                .is_some_and(|p| p.class == seized_core::props::class::PAGE)
        });
        let r = ui.selectable_label(on, if placed { text } else { format!("({text})") });
        if r.clicked() {
            *ask = Some(Ask::Select(o.id, ui.input(|inp| inp.modifiers.command)));
        }
        if r.double_clicked() && placed {
            *ask = Some(Ask::GoTo(o.id));
        }
        let these = if on { nav.selected.clone() } else { vec![o.id] };
        let line = cb::is_cable(o) || cb::is_shield(o);
        r.context_menu(|ui| {
            if ui.button(i.tr("Edit cable…")).clicked() {
                *ask = Some(Ask::Edit(o.id));
                ui.close();
            }
            if ui.button(i.tr("Number cable DT…")).clicked() {
                *ask = Some(Ask::Number(vec![dt.to_string()]));
                ui.close();
            }
            if ui.button(i.tr("Collect cable connections")).clicked() {
                *ask = Some(Ask::Collect(o.id));
                ui.close();
            }
            // CAB-024, CAB-027: the cable part.
            if ui.button(i.tr("Connect cable connections")).clicked() {
                *ask = Some(Ask::Connect(dt.to_string()));
                ui.close();
            }
            if ui.button(i.tr("Add up cable lengths…")).clicked() {
                *ask = Some(Ask::Lengths);
                ui.close();
            }
            if ui.button(i.tr("Automatic cable selection…")).clicked() {
                *ask = Some(Ask::AutoSelect(vec![dt.to_string()]));
                ui.close();
            }
            ui.menu_button(i.tr("Assign cable connections"), |ui| {
                for (label, how) in [
                    (
                        "Reassign all",
                        seized_core::cable_parts::Assign::ReassignAll,
                    ),
                    (
                        "Keep existing properties",
                        seized_core::cable_parts::Assign::KeepExisting,
                    ),
                ] {
                    if ui.button(i.tr(label)).clicked() {
                        *ask = Some(Ask::Assign(dt.to_string(), how));
                        ui.close();
                    }
                }
            });
            if line
                && ui
                    .add_enabled(!placed, egui::Button::new(i.tr("Place")))
                    .clicked()
            {
                *ask = Some(Ask::Place(o.id));
                ui.close();
            }
            if placed && ui.button(i.tr("Go to (graphic)")).clicked() {
                *ask = Some(Ask::GoTo(o.id));
                ui.close();
            }
            if ui.button(i.tr("Properties")).clicked() {
                *ask = Some(Ask::Properties(these.clone()));
                ui.close();
            }
            if ui.button(i.tr("Properties (global)")).clicked() {
                *ask = Some(Ask::PropertiesGlobal(o.id));
                ui.close();
            }
            if let Some(c) = crate::nav_commands::menu(
                ui,
                &i,
                &these,
                crate::nav_commands::Rows::Functions,
                Some(&nav.mode),
            ) {
                *ask = Some(Ask::Common(c));
            }
            if line && ui.button(i.tr("Delete")).clicked() {
                *ask = Some(Ask::Delete(these.clone()));
                ui.close();
            }
        });
    };
    let mut list_out = None;
    if nav.mode.list {
        // One row per cable: its main function, standing for the cable.
        let by_main: std::collections::HashMap<ObjectId, &Cable> = cables
            .iter()
            .filter(|x| {
                x.functions
                    .iter()
                    .chain(&x.shields)
                    .any(|f| nav.mode.shows(*f))
            })
            .filter_map(|x| Some((x.main(doc)?, x)))
            .collect();
        let ids: Vec<ObjectId> = cables
            .iter()
            .filter_map(|x| x.main(doc))
            .filter(|m| by_main.contains_key(m))
            .collect();
        let own = |id: ObjectId, col: usize| {
            let (Some(x), Some(m)) = (by_main.get(&id), doc.get(id)) else {
                return String::new();
            };
            match col {
                0 => x.dt.clone(),
                1 | 2 => cb::source_target(doc, x, &c, &st, ends_by)
                    .map(|(s, t)| name(if col == 1 { s } else { t }))
                    // FLU-004: between structure boxes of a plant overview.
                    .or_else(|| {
                        cb::structure_ends(doc, x, &c.syntax)
                            .map(|(s, t)| if col == 1 { s } else { t })
                    })
                    .unwrap_or_default(),
                3 => m.text(cb::CONNECTIONS_KEY).to_string(),
                _ => x.connections.len().to_string(),
            }
        };
        list_out = Some(
            LIST.show(state, ui, &i, &nav.mode, &ids, own, |ui, id, text| {
                if let (Some(o), Some(x)) = (doc.get(id), by_main.get(&id)) {
                    row(ui, o, text, &mut ask, &x.dt);
                }
            }),
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("cable_nav")
            .show(ui, |ui| {
                for x in &cables {
                    egui::CollapsingHeader::new(&x.dt)
                        .id_salt(("cable", &x.dt))
                        .default_open(false)
                        .show(ui, |ui| {
                            for f in x.functions.iter().chain(&x.shields) {
                                if let Some(o) = doc.get(*f) {
                                    let kind = if cb::is_shield(o) {
                                        format!("{} {}", i.tr("Shield"), cb::shield_name(o))
                                    } else {
                                        i.tr("Cable definition line").to_string()
                                    };
                                    row(ui, o, kind, &mut ask, &x.dt);
                                }
                            }
                            for k in &x.connections {
                                if let Some(o) = doc.get(*k) {
                                    let r = seized_core::connection::ConnectionRef(o);
                                    let text = format!(
                                        "{} - {}",
                                        r.source().map(|e| name(e.function)).unwrap_or_default(),
                                        r.target().map(|e| name(e.function)).unwrap_or_default()
                                    );
                                    row(ui, o, text, &mut ask, &x.dt);
                                }
                            }
                        });
                }
                if cables.is_empty() {
                    ui.weak(i.tr("No cables"));
                }
            });
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.cable_nav.mode);
    }
    match ask {
        Some(Ask::Select(id, add)) => {
            let nav = &mut state.cable_nav;
            if !add {
                nav.selected.clear();
            }
            if let Some(k) = nav.selected.iter().position(|x| *x == id) {
                nav.selected.remove(k);
            } else {
                nav.selected.push(id);
            }
        }
        Some(Ask::Edit(id)) => match state.edit_cable_dialog(id) {
            Ok(d) => state.dialog = Some(Dialog::EditCable(d)),
            Err(e) => state.status = e,
        },
        Some(Ask::Connect(dt)) => match state.connect_cable_connections(&dt) {
            Ok(m) => {
                state.status = format!(
                    "{} {}, {} {}",
                    m.connections,
                    state.i18n.tr("connection(s) generated"),
                    m.terminals,
                    state.i18n.tr("terminal(s) generated")
                )
            }
            Err(e) => state.status = e,
        },
        Some(Ask::Lengths) => match state.cable_length_rows() {
            Ok(rows) => {
                state.dialog = Some(crate::state::Dialog::CableLengths(
                    crate::cable_parts_ui::LengthsDialog { rows, error: None },
                ));
            }
            Err(e) => state.status = e,
        },
        Some(Ask::AutoSelect(dts)) => {
            state.dialog = Some(crate::state::Dialog::CableSelection(
                crate::cable_parts_ui::SelectionDialog::new(dts),
            ));
        }
        Some(Ask::Assign(dt, how)) => match state.assign_cable_connections(&dt, how) {
            Ok(_) => state.status = state.i18n.tr("Cable connections assigned").to_string(),
            Err(e) => state.status = e,
        },
        Some(Ask::Collect(id)) => match state.edit_cable_dialog(id) {
            Ok(mut d) => {
                d.collect = true;
                state.dialog = Some(Dialog::EditCable(d));
            }
            Err(e) => state.status = e,
        },
        Some(Ask::Number(dts)) => {
            state.dialog = Some(Dialog::NumberCables(state.number_cables_dialog(dts)));
        }
        Some(Ask::New) => {
            // CAB-001: an unplaced cable, its data in its properties.
            if let Some(def) = cb::definition_key(false) {
                state.dialog = Some(Dialog::GenerateFunctions(
                    crate::device_nav::GenerateDialog {
                        full_dt: "-W?".into(),
                        definition: def,
                        points: 0,
                        several: false,
                        ..Default::default()
                    },
                ));
            }
        }
        Some(Ask::Place(id)) => {
            if state.open_pages().is_empty() {
                state.status = state
                    .i18n
                    .tr("Open a page to place functions on")
                    .to_string();
            } else {
                state.start_tool(crate::tools::Tool::CableLine {
                    kind: crate::tools::LineKind::Cable,
                    start: None,
                    existing: Some(id),
                });
            }
        }
        Some(Ask::GoTo(id)) => {
            if let Err(e) = state.go_to_function(id) {
                state.status = e;
            }
        }
        Some(Ask::Common(c)) => crate::nav_commands::run(state, c, Some(view)),
        Some(Ask::Properties(ids)) => {
            if let Err(e) = state.edit_properties(ids) {
                state.status = e;
            }
        }
        Some(Ask::PropertiesGlobal(id)) => state.open_component_global(id),
        Some(Ask::Delete(ids)) => state.dialog = Some(Dialog::ConfirmDeleteFunctions { ids }),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::identifier::Block;
    use seized_core::symbol::VariantName;
    use seized_geom::{Point, pt};

    /// Terminals of X1 at x = 40, 80, 120 wired down to coils all named K1; the first two
    /// terminals' points are cable connection points.
    fn setup(s: &mut AppState, dir: &std::path::Path) -> ObjectId {
        s.create_project(dir, "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        let mut changes = Vec::new();
        for (k, x) in [40.0, 80.0, 120.0].into_iter().enumerate() {
            let coil = s
                .place_symbol(page, pt(x, 160.0), "IEC_Symbol", 1, VariantName::A)
                .unwrap();
            let t = s
                .place_symbol(
                    page,
                    pt(x, 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    VariantName::A,
                )
                .unwrap();
            changes.push(Change::set(
                coil,
                Block::Device.key(),
                Value::Text("K1".into()),
            ));
            if k < 2 {
                let key =
                    seized_core::function::override_key(seized_core::point_logic::Field::Cable);
                for slot in 1..=2 {
                    changes.push(Change::SetProp {
                        id: t,
                        key: key.into(),
                        slot,
                        value: Some(Value::Bool(true)),
                    });
                }
            }
        }
        s.commit_connections("setup", changes).unwrap();
        s.update_connections(true).unwrap();
        page
    }

    fn lines(s: &AppState) -> Vec<ObjectId> {
        s.session()
            .unwrap()
            .doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| cb::line_of(o).is_some())
            .map(|o| o.id)
            .collect()
    }

    fn cables(s: &AppState) -> Vec<Cable> {
        cb::cables(&s.session().unwrap().doc, &s.completion())
    }

    #[test]
    fn the_generate_action_numbers_cables_from_a_start_by_a_step() {
        // AUTO-037 acceptance: generate /TYPE:CABLES /KEEPOLDNAMES:0 /STARTVALUE:5
        // /STEPVALUE:2 numbers the cables 5, 7, 9, …: the first here.
        use seized_core::action::{ActionContext, Channel};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        setup(&mut s, tmp.path());
        let mut c = ActionContext::from([
            ("TYPE", "CABLES"),
            ("KEEPOLDNAMES", "0"),
            ("STARTVALUE", "5"),
            ("STEPVALUE", "2"),
        ]);
        s.run_action(Some(Channel::CommandLine), "generate", &mut c)
            .unwrap();
        let all = cables(&s);
        assert_eq!(all.len(), 1);
        assert!(all[0].dt.ends_with('5'), "{}", all[0].dt);
        // The proposals of a second and third cable would follow at 7 and 9.
        let d = s.generate_dialog();
        let mut o = d.options.clone();
        o.start = 5;
        o.increment = 2;
        o.keep_existing = false;
        o.keep_identifier = false;
        let p = s.cable_proposals(&[], &d.numbering.value(), &o);
        assert!(
            !p.is_empty() && p.iter().all(|x| x.new.ends_with('5')),
            "{p:?}"
        );
        let mut c = ActionContext::from([("TYPE", "CABLES"), ("STARTVALUE", "0")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "generate", &mut c)
                .is_err()
        );
        let mut c = ActionContext::from([("TYPE", "CABLES"), ("NUMBERINGSCHEME", "Nobody")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "generate", &mut c)
                .is_err()
        );
        let mut c = ActionContext::from([("TYPE", "CONNECTIONS"), ("REBUILDALLCONNECTIONS", "1")]);
        s.run_action(Some(Channel::CommandLine), "generate", &mut c)
            .unwrap();
    }

    #[test]
    fn generating_again_replaces_and_manual_ones_survive() {
        // CAB-017 acceptance: a re-run replaces the generated lines; after "automatic to
        // manual" they survive it. CAB-018: deleting generated cables leaves none.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        setup(&mut s, tmp.path());
        let mut d = s.generate_dialog();
        d.number = false;
        s.generate_cables(&d).unwrap();
        let first = lines(&s);
        assert_eq!(first.len(), 1, "one cable between X1 and K1");
        assert_eq!(cables(&s)[0].connections.len(), 2);
        let d = s.generate_dialog();
        s.generate_cables(&d).unwrap();
        let second = lines(&s);
        assert_eq!(second.len(), 1);
        assert_ne!(first, second, "replaced");
        s.delete_automatic_cables(true).unwrap();
        assert!(cables(&s).is_empty());
        let d = s.generate_dialog();
        s.generate_cables(&d).unwrap();
        s.cables_to_manual().unwrap();
        let kept = lines(&s);
        let d = s.generate_dialog();
        s.generate_cables(&d).unwrap();
        assert_eq!(lines(&s), kept);
        assert_eq!(cables(&s)[0].connections.len(), 2);
    }

    #[test]
    fn generating_selects_parts_for_generated_cables_only() {
        // CAB-023 acceptance: with "only automatically generated" the generated cable gets
        // its part; once manual, a re-run leaves its part unchanged.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        setup(&mut s, tmp.path());
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let wire = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.report == seized_core::function_definitions::ReportRole::Connection
                    && !d.general
                    && !d.deprecated
            })
            .unwrap()
            .key
            .clone();
        let db = s.parts.as_mut().unwrap();
        for (number, cores) in [("C2", 2), ("C3", 3)] {
            let (p, c) =
                seized_core::parts::new_part(&db.session.doc, db.root, number, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            let set = |k: &str, v: &str| Change::set(p, k, Value::Text(v.into()));
            db.session
                .commit(
                    "g",
                    vec![
                        set(
                            seized_core::parts::GENERIC_GROUP_KEY,
                            "electrical_engineering",
                        ),
                        set(
                            seized_core::parts::GROUP_KEY,
                            seized_core::cable_parts::GROUP,
                        ),
                    ],
                )
                .unwrap();
            for _ in 0..cores {
                let (_, c) =
                    seized_core::function_template::add(&db.session.doc, p, &wire).unwrap();
                db.session.commit("t", vec![c]).unwrap();
            }
        }
        let mut d = s.generate_dialog();
        d.number = false;
        d.select = true;
        s.generate_cables(&d).unwrap();
        assert_eq!(s.select_after_generation(&d).unwrap(), 1);
        let part = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            let x = cables(s).remove(0);
            seized_core::part_reference::rows(doc, x.main(doc).unwrap())
                .first()
                .map(|r| r.number.clone())
        };
        assert_eq!(
            part(&s).as_deref(),
            Some("C2"),
            "two connections, the 2-core part"
        );
        s.cables_to_manual().unwrap();
        let dt = cables(&s)[0].dt.clone();
        s.set_cable_part(&dt, "C3", "").unwrap();
        assert_eq!(s.select_after_generation(&d).unwrap(), 0);
        assert_eq!(
            part(&s).as_deref(),
            Some("C3"),
            "the manual cable keeps its part"
        );
    }

    #[test]
    fn the_scheme_places_properties_at_the_line_and_points() {
        // CAB-020 "place properties": off at the line, it shows no property text; on at
        // the definition points, they are placed visible.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = setup(&mut s, tmp.path());
        let mut d = s.generate_dialog();
        d.number = false;
        let g = d.generation.value_mut().unwrap();
        g.text_at_line = false;
        g.text_at_point = true;
        s.generate_cables(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let line = doc.get(lines(&s)[0]).unwrap();
        assert_eq!(cb::label_place(line), None);
        let generated: Vec<_> = seized_core::definition_point::on_page(doc, page)
            .filter(|o| o.get(ca::AUTO_KEY).is_some() && o.text(cb::DEFINED_BY_KEY).is_empty())
            .collect();
        assert!(!generated.is_empty());
        assert!(
            generated
                .iter()
                .all(|o| o.get(seized_core::format::VISIBILITY_KEY).is_none())
        );
        // The defaults: the line shows its DT, the points are invisible.
        let d = s.generate_dialog();
        s.generate_cables(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(cb::label_place(doc.get(lines(&s)[0]).unwrap()).is_some());
        assert!(
            seized_core::definition_point::on_page(doc, page)
                .filter(|o| o.get(ca::AUTO_KEY).is_some() && o.text(cb::DEFINED_BY_KEY).is_empty())
                .all(|o| o.get(seized_core::format::VISIBILITY_KEY).is_some())
        );
    }

    #[test]
    fn numbering_by_source_and_target_with_subcables() {
        // CAB-021: "by source and target" with "/" gives W(-X1/-K1).1.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        setup(&mut s, tmp.path());
        let d = s.generate_dialog();
        s.generate_cables(&d).unwrap();
        let n = Numbering {
            format: Format::SourceTarget,
            ..Default::default()
        };
        let o = NumberOptions {
            keep_existing: false,
            ..Default::default()
        };
        let p = s.cable_proposals(&[], &n, &o);
        assert_eq!(p.len(), 1);
        assert!(p[0].device.starts_with("W(-X1/"), "{:?}", p[0]);
        assert!(p[0].device.ends_with(").1"), "{:?}", p[0]);
        // CAB-021: with "suppress identical identifiers" the target leaves out the
        // structure identifiers equal to the source's.
        let ends: Vec<ObjectId> = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| ["X1", "K1"].contains(&o.text(Block::Device.key())))
            .map(|o| o.id)
            .collect();
        for e in &ends {
            s.set_property(
                &[*e],
                Block::LocationDesignation.key(),
                0,
                Some(seized_core::value::Value::Text("S1".into())),
            )
            .unwrap();
        }
        let both = s.cable_proposals(&[], &n, &o);
        assert!(both[0].device.contains("+S1-X1/+S1-K1"), "{:?}", both[0]);
        let n = Numbering {
            suppress_identical: true,
            ..n
        };
        let suppressed = s.cable_proposals(&[], &n, &o);
        assert!(
            suppressed[0].device.contains("+S1-X1/-K1"),
            "{:?}",
            suppressed[0]
        );
        s.apply_cable_numbers(&p).unwrap();
        assert_eq!(cables(&s)[0].connections.len(), 2, "the connections follow");
        // AUTO-039: with NUMERATECABLES such a cable follows its devices' new tags.
        let mut edit = s.number_cables_dialog(Vec::new()).numbering;
        edit.value_mut().unwrap().format = Format::SourceTarget;
        s.save_schemes(None, &edit);
        let named = s.cable_proposals(
            &[],
            &s.number_cables_dialog(Vec::new()).numbering.value(),
            &o,
        );
        s.apply_cable_numbers(&named).unwrap();
        let before = cables(&s)[0].dt.clone();
        let mut c = seized_core::action::ActionContext::from([
            ("TYPE", "DEVICES"),
            ("STARTVALUE", "50"),
            ("NUMERATECABLES", "1"),
        ]);
        s.run_action(
            Some(seized_core::action::Channel::CommandLine),
            "Renumber",
            &mut c,
        )
        .unwrap();
        let after = cables(&s)[0].dt.clone();
        assert_ne!(after, before);
        assert!(after.contains("K5"), "{after}");
    }

    /// Cable lines at x = 300, 330, … named `names`, left to right.
    fn named_lines(s: &mut AppState, page: ObjectId, names: &[&str]) {
        for (k, n) in names.iter().enumerate() {
            let x = 300.0 + 30.0 * k as f64;
            s.insert_cable_line(
                page,
                crate::tools::LineKind::Cable,
                Point::new(x, 100.0),
                Point::new(x + 10.0, 100.0),
            )
            .unwrap();
            s.dialog = None;
            let id = *lines(s)
                .iter()
                .find(|l| {
                    s.session()
                        .unwrap()
                        .doc
                        .get(**l)
                        .and_then(cb::line_of)
                        .is_some_and(|(a, _)| (a.x - x).abs() < 1e-6)
                })
                .unwrap();
            s.commit_connections(
                "dt",
                vec![Change::set(
                    id,
                    Block::Device.key(),
                    Value::Text((*n).into()),
                )],
            )
            .unwrap();
        }
    }

    fn devices(p: &[Proposal]) -> Vec<String> {
        p.iter().map(|x| x.device.clone()).collect()
    }

    #[test]
    fn keep_existing_and_keep_identifier() {
        // CAB-022 acceptance: W2 ?W W3 W5 keeping existing DTs gives W2 W1 W3 W5, not
        // keeping them W1 W2 W3 W4; WB2 WB3 WD3 ?WD3 WD5 keeping identifiers gives WB1 WB2
        // WD1 WD2 WD3, not keeping them W1…W5.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = setup(&mut s, tmp.path());
        named_lines(&mut s, page, &["W2", "?W", "W3", "W5"]);
        let n = Numbering {
            terminal_oriented: false,
            ..Default::default()
        };
        let keep = NumberOptions::default();
        assert_eq!(
            devices(&s.cable_proposals(&[], &n, &keep)),
            ["W2", "W1", "W3", "W5"]
        );
        let all = NumberOptions {
            keep_existing: false,
            ..Default::default()
        };
        assert_eq!(
            devices(&s.cable_proposals(&[], &n, &all)),
            ["W1", "W2", "W3", "W4"]
        );
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = setup(&mut s, tmp.path());
        named_lines(&mut s, page, &["WB2", "WB3", "WD3", "?WD3", "WD5"]);
        assert_eq!(
            devices(&s.cable_proposals(&[], &n, &all)),
            ["WB1", "WB2", "WD1", "WD2", "WD3"]
        );
        let replace = NumberOptions {
            keep_existing: false,
            keep_identifier: false,
            ..Default::default()
        };
        assert_eq!(
            devices(&s.cable_proposals(&[], &n, &replace)),
            ["W1", "W2", "W3", "W4", "W5"]
        );
    }

    #[test]
    fn collecting_connections_between_the_same_devices() {
        // CAB-028: the third wire between X1 and K1 is offered and joins on OK.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        setup(&mut s, tmp.path());
        let mut d = s.generate_dialog();
        d.number = false;
        s.generate_cables(&d).unwrap();
        let x = &cables(&s)[0];
        let rows = ca::rows(
            &s.session().unwrap().doc,
            x,
            &s.completion(),
            &s.page_structure,
            s.cable_ends(),
            true,
        );
        let candidates: Vec<_> = rows.iter().filter(|r| r.candidate).collect();
        assert_eq!(candidates.len(), 1);
        let mut e = s.edit_cable_dialog(x.functions[0]).unwrap();
        e.add.insert(candidates[0].connection);
        s.apply_edit_cable(&e).unwrap();
        assert_eq!(cables(&s)[0].connections.len(), 3);
    }

    #[test]
    fn an_unplaced_cable_is_placed_as_a_line() {
        // CAB-001: a cable predefined without graphics is placed later and keeps its DT.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = setup(&mut s, tmp.path());
        let doc = &s.session().unwrap().doc;
        let root = s.project.as_ref().unwrap().root;
        let (id, ch) = seized_core::function::create(
            doc,
            root,
            &cb::definition_key(false).unwrap(),
            &[(Block::Device, "W7".into())],
            &s.completion(),
        )
        .unwrap();
        s.commit_connections("new", ch).unwrap();
        s.commit_connections(
            "type",
            vec![Change::set(id, cb::TYPE_KEY, Value::Text("NYY-J".into()))],
        )
        .unwrap();
        assert!(lines(&s).is_empty());
        s.place_cable(page, id, Point::new(30.0, 180.0), Point::new(130.0, 180.0))
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(id).unwrap();
        assert!(cb::line_of(o).is_some());
        assert_eq!(o.text(Block::Device.key()), "W7");
        assert_eq!(o.text(cb::TYPE_KEY), "NYY-J");
    }
}
