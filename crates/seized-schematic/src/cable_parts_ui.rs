//! Cable parts in the app (T5.13, ADR-0074; spec CAB-024, CAB-025, CAB-027): automatic
//! cable selection over the project or the selected cables, and assigning a cable part's
//! conductors to the cable's connections.

use seized_core::cable::{self as cb, Cable};
use seized_core::cable_parts::{self as cp, Assign, SelectionScheme};
use seized_core::command::Change;
use seized_core::object::Document;
use seized_core::part_reference as pr;
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

/// The Automatic cable selection dialog (CAB-024).
#[derive(Debug, Clone, PartialEq)]
pub struct SelectionDialog {
    /// The cables chosen (their DTs); empty: the whole project.
    pub cables: Vec<String>,
    pub scheme: String,
    /// Only automatically generated cables, not named ones.
    pub only_automatic: bool,
    /// The scheme being edited (CAB-025), loaded from `scheme`.
    pub edited: Option<SelectionScheme>,
    /// The name Save as takes.
    pub save_as: String,
    pub error: Option<String>,
}

impl SelectionDialog {
    pub fn new(cables: Vec<String>) -> Self {
        SelectionDialog {
            cables,
            scheme: cp::DEFAULT_SCHEME.into(),
            only_automatic: false,
            edited: None,
            save_as: String::new(),
            error: None,
        }
    }
}

/// Whether the main function of `cable` holds a part of the cable product group already,
/// as its first such row: the row automatic selection replaces (CAB-024: only the main part).
fn main_part_row(project: &Document, central: &Document, rows: &[pr::Row]) -> Option<usize> {
    rows.iter().position(|r| {
        pr::stored(project, &r.number, &r.variant)
            .or_else(|| seized_core::parts::find(central, &r.number, &r.variant))
            .is_some_and(|p| p.text(seized_core::parts::GROUP_KEY) == cp::GROUP)
    })
}

impl AppState {
    /// The automatic selection schemes (CAB-025).
    pub fn cable_selection_schemes(&self) -> seized_core::numbering::Schemes<SelectionScheme> {
        cp::schemes(&self.settings.text(cp::SCHEMES_SETTING))
    }

    /// Stores scheme `name` (CAB-025), created when new.
    pub fn save_cable_selection_scheme(
        &mut self,
        name: &str,
        value: SelectionScheme,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a scheme name".into());
        }
        let mut all = self.cable_selection_schemes();
        all.insert(
            name.to_string(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value,
            },
        );
        self.set_setting(
            cp::SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&all)),
        )
    }

    /// Automatic cable selection (CAB-024): each cable of `d` (not "manual selection only",
    /// with only_automatic not named ones) gets the part the scheme selects as its main
    /// part; the part's cable type and number of connections go to the main function.
    /// Returns how many cables got a part.
    pub fn select_cable_parts(&mut self, d: &SelectionDialog) -> Result<usize, String> {
        let scheme = self
            .cable_selection_schemes()
            .get(&d.scheme)
            .map(|s| s.value.clone())
            .ok_or_else(|| format!("There is no scheme {}", d.scheme))?;
        let c = self.completion();
        let central = self.parts_database()?.session.doc.clone();
        let parts = cp::cable_parts(&central);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes: Vec<Change> = Vec::new();
        let mut wanted: Vec<(String, String)> = Vec::new();
        let mut n = 0;
        for cable in cb::cables(doc, &c) {
            if !d.cables.is_empty() && !d.cables.contains(&cable.dt) {
                continue;
            }
            let Some(main) = cable.main(doc).and_then(|m| doc.get(m)) else {
                continue;
            };
            if matches!(main.get(cp::MANUAL_ONLY_KEY), Some(Value::Bool(true))) {
                continue;
            }
            if d.only_automatic
                && !matches!(
                    main.get(seized_core::cable_auto::AUTO_KEY),
                    Some(Value::Bool(true))
                )
            {
                continue;
            }
            let need = cp::need_of(doc, &cable, &scheme);
            let Some(part) = cp::select(&parts, &need, &scheme).and_then(|p| central.get(p)) else {
                continue;
            };
            let p = seized_core::parts::Part(part);
            let (number, variant) = (p.number().to_string(), p.variant().to_string());
            let mut rows = pr::rows(doc, main.id);
            let row = pr::Row::new(&number, &variant);
            match main_part_row(doc, &central, &rows) {
                Some(k) => rows[k] = row,
                None => rows.insert(0, row),
            }
            changes.extend(pr::set_rows(doc, main.id, &rows)?);
            let facts = cp::Facts::of(&central, part);
            for (key, value) in [
                (cb::TYPE_KEY, Value::Text(facts.cable_type.clone())),
                (
                    cb::CONNECTIONS_KEY,
                    Value::Text(facts.conductors.to_string()),
                ),
            ] {
                let filled = !main.text(key).is_empty();
                if (filled || scheme.transfer_all) && main.get(key) != Some(&value) {
                    changes.push(Change::set(main.id, key, value));
                }
            }
            if !wanted.contains(&(number.clone(), variant.clone())) {
                wanted.push((number, variant));
            }
            n += 1;
        }
        changes.extend(self.store_missing_parts(&wanted)?);
        if !changes.is_empty() {
            self.set_setting(cp::CURRENT_SETTING, Value::Text(d.scheme.clone()))?;
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit("Automatic cable selection", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(n)
    }

    /// The standard cable on the cable of newly drawn line `line` (CAB-013): its conductors'
    /// data onto the connections the cable got, empty values only; the part stored in the
    /// project, not given to the cable. Nothing without a standard cable or connections.
    pub fn apply_standard_cable(
        &mut self,
        line: seized_core::object::ObjectId,
    ) -> Result<(), String> {
        let number = self.settings.text(cp::STANDARD_SETTING).trim().to_string();
        if number.is_empty() {
            return Ok(());
        }
        let variant = self
            .settings
            .text(cp::STANDARD_VARIANT_SETTING)
            .trim()
            .to_string();
        let c = self.completion();
        let st = self.page_structure.clone();
        let plug = self.settings.bool(cb::PLUG_SEQUENCE_SETTING);
        // The crossed connections join the cable on the connection update: run it now when
        // updates are automatic, else the standard cable waits for none (CON-036).
        if self
            .settings
            .bool(seized_core::connection::AUTO_UPDATE_SETTING)
        {
            self.update_connections(false)?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let Some(cable) = cb::cable_of(doc, line, &c) else {
            return Ok(());
        };
        if cable.connections.is_empty() {
            return Ok(());
        }
        let stored = self.store_missing_parts(&[(number.clone(), variant.clone())])?;
        if !stored.is_empty() {
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit("Standard cable", stored)
                .map_err(|e| e.to_string())?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        // A cable joined (CAB-013): its own part's free conductors, else the standard's.
        let own = cable
            .main(doc)
            .and_then(|m| pr::rows(doc, m).into_iter().next())
            .and_then(|r| pr::stored(doc, &r.number, &r.variant));
        let part = match own {
            Some(p) => p,
            None => pr::stored(doc, &number, &variant).ok_or("The standard cable is not stored")?,
        };
        let templates = cp::conductors(doc, part.id);
        let order = cb::sorted_connections(doc, &cable, &c, &st, plug);
        let paired = cp::pairs(doc, &order, &templates);
        let free: Vec<&seized_core::object::Object> = templates
            .iter()
            .copied()
            .filter(|t| !paired.iter().any(|(_, x)| *x == Some(t.id)))
            .collect();
        let open: Vec<seized_core::object::ObjectId> = paired
            .iter()
            .filter(|(_, t)| t.is_none())
            .map(|(k, _)| *k)
            .collect();
        let changes = if own.is_some() {
            cp::standard_cable(doc, &open, &free)
        } else {
            cp::standard_cable(doc, &order, &templates)
        };
        self.commit_connections("Standard cable", changes)
    }

    /// Connect cable connections (CAB-011) on the cable of DT `dt`: spare terminals and
    /// unplaced connections for its part's conductors no connection overlays.
    pub fn connect_cable_connections(&mut self, dt: &str) -> Result<cp::Missing, String> {
        let cable = self.cable_named(dt).ok_or("The cable no longer exists")?;
        let c = self.completion();
        let st = self.page_structure.clone();
        let plug = self.settings.bool(cb::PLUG_SEQUENCE_SETTING);
        let s = self.session().ok_or("no project is open")?;
        let doc = &s.doc;
        let main = cable.main(doc).ok_or("The cable has no main function")?;
        let row = pr::rows(doc, main)
            .into_iter()
            .next()
            .ok_or("The cable has no part")?;
        let part = pr::stored(doc, &row.number, &row.variant)
            .ok_or("The cable's part is not stored in the project")?;
        let templates = cp::conductors(doc, part.id);
        let order = cb::sorted_connections(doc, &cable, &c, &st, plug);
        let (changes, made) =
            cp::connect_missing(doc, &cable, &order, &templates, &s.connections, &c)?;
        self.commit_connections("Connect cable connections", changes)?;
        Ok(made)
    }

    /// Gives the cable of DT `dt` part `number` (`variant`) as its main cable part (CAB-028
    /// part number cell, CAB-030 Type "…"): its first cable part replaced, type and number of
    /// connections overwritten without asking, the part stored. A conduit or line takes the
    /// part's technical data (FLU-033).
    pub fn set_cable_part(&mut self, dt: &str, number: &str, variant: &str) -> Result<(), String> {
        let cable = self.cable_named(dt).ok_or("The cable no longer exists")?;
        let central = self.parts_database()?.session.doc.clone();
        let part = seized_core::parts::find(&central, number, variant)
            .ok_or_else(|| format!("No part {number} in the parts database"))?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let main = cable.main(doc).ok_or("The cable has no main function")?;
        let mut rows = pr::rows(doc, main);
        let row = pr::Row::new(number, variant);
        let conduit = doc.get(main).is_some_and(cb::is_conduit);
        // A conduit's or line's parts are of no cable group: its first is the main one.
        let replaced = if conduit {
            (!rows.is_empty()).then_some(0)
        } else {
            main_part_row(doc, &central, &rows)
        };
        match replaced {
            Some(k) => rows[k] = row,
            None => rows.insert(0, row),
        }
        let mut changes = self.store_missing_parts(&[(number.into(), variant.into())])?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        changes.extend(pr::set_rows(doc, main, &rows)?);
        let line = doc.get(main).ok_or("The cable has no main function")?;
        if conduit {
            changes.extend(seized_core::fluid_parts::conduit_data(&central, line, part));
        } else {
            let facts = cp::Facts::of(&central, part);
            changes.push(Change::set(
                main,
                cb::TYPE_KEY,
                Value::Text(facts.cable_type),
            ));
            changes.push(Change::set(
                main,
                cb::CONNECTIONS_KEY,
                Value::Text(facts.conductors.to_string()),
            ));
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit("Part selection", changes)
            .map_err(|e| e.to_string())
    }

    /// The cable's connections in CAB-010 order with the template each overlays, and the
    /// free templates (CAB-028): `None` without a stored part.
    #[allow(clippy::type_complexity)]
    pub fn cable_template_rows(
        &self,
        dt: &str,
    ) -> Option<(
        Vec<(
            seized_core::object::ObjectId,
            Option<seized_core::object::ObjectId>,
        )>,
        Vec<seized_core::object::ObjectId>,
    )> {
        let cable = self.cable_named(dt)?;
        let c = self.completion();
        let doc = &self.session()?.doc;
        let main = cable.main(doc)?;
        let row = pr::rows(doc, main).into_iter().next()?;
        let part = pr::stored(doc, &row.number, &row.variant)?;
        let templates = cp::conductors(doc, part.id);
        let order = cb::sorted_connections(
            doc,
            &cable,
            &c,
            &self.page_structure,
            self.settings.bool(cb::PLUG_SEQUENCE_SETTING),
        );
        let pairs = cp::pairs(doc, &order, &templates);
        let free = templates
            .iter()
            .map(|t| t.id)
            .filter(|t| !pairs.iter().any(|(_, x)| *x == Some(*t)))
            .collect();
        Some((pairs, free))
    }

    /// Moves connection `k` of the cable of `dt` to free template `t` (CAB-026, CAB-028).
    pub fn move_cable_connection(
        &mut self,
        dt: &str,
        k: seized_core::object::ObjectId,
        t: seized_core::object::ObjectId,
    ) -> Result<(), String> {
        let (pairs, _) = self
            .cable_template_rows(dt)
            .ok_or("The cable has no part")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let order: Vec<_> = pairs.iter().map(|(c, _)| *c).collect();
        let part = doc
            .get(t)
            .and_then(|o| o.parent)
            .ok_or("No such function template")?;
        let templates = cp::conductors(doc, part);
        let changes = cp::move_to(doc, &order, &templates, k, t)?;
        self.commit_connections("Move cable connection", changes)
    }

    /// Exchanges connections `a` and `b` (CAB-026, CAB-028).
    pub fn exchange_cable_connections(
        &mut self,
        a: seized_core::object::ObjectId,
        b: seized_core::object::ObjectId,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = cp::exchange(doc, a, b)?;
        self.commit_connections("Exchange cable connections", changes)
    }

    /// The cable of DT `dt`.
    fn cable_named(&self, dt: &str) -> Option<Cable> {
        let doc = &self.session()?.doc;
        cb::cables(doc, &self.completion())
            .into_iter()
            .find(|x| x.dt == dt)
    }

    /// Assign cable connections (CAB-027): the conductors of the cable's main part (the
    /// project's copy) onto its connections in CAB-010 order; the connection update carries
    /// the data from the definition points onto the connections.
    pub fn assign_cable_connections(&mut self, dt: &str, how: Assign) -> Result<usize, String> {
        let cable = self.cable_named(dt).ok_or("The cable no longer exists")?;
        let c = self.completion();
        let st = self.page_structure.clone();
        let plug = self.settings.bool(cb::PLUG_SEQUENCE_SETTING);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let main = cable.main(doc).ok_or("The cable has no main function")?;
        let row = pr::rows(doc, main)
            .into_iter()
            .next()
            .ok_or("The cable has no part")?;
        let part = pr::stored(doc, &row.number, &row.variant)
            .ok_or("The cable's part is not stored in the project")?;
        let templates = cp::conductors(doc, part.id);
        if templates.is_empty() {
            return Err("The cable's part has no conductors".into());
        }
        let order = cb::sorted_connections(doc, &cable, &c, &st, plug);
        let changes = cp::assign(doc, &order, &templates, how);
        let n = changes.len();
        self.commit_connections("Assign cable connections", changes)?;
        Ok(n)
    }
}

/// The dialog's contents; true when it closes.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SelectionDialog,
) -> bool {
    let names: Vec<String> = state.cable_selection_schemes().keys().cloned().collect();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        egui::ComboBox::from_id_salt("cable_selection_scheme")
            .selected_text(d.scheme.clone())
            .show_ui(ui, |ui| {
                for n in &names {
                    ui.selectable_value(&mut d.scheme, n.clone(), n);
                }
            })
            .response
            .labelled_by(l.id);
    });
    if d.edited.is_none() {
        d.edited = state
            .cable_selection_schemes()
            .get(&d.scheme)
            .map(|s| s.value.clone());
    }
    let before = d.scheme.clone();
    if let Some(e) = &mut d.edited {
        scheme_ui(ui, i, e);
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Save as scheme"));
        ui.text_edit_singleline(&mut d.save_as).labelled_by(l.id);
        if ui.button(i.tr("Save")).clicked()
            && let Some(e) = d.edited.clone()
        {
            let name = if d.save_as.trim().is_empty() {
                d.scheme.clone()
            } else {
                d.save_as.trim().to_string()
            };
            match state.save_cable_selection_scheme(&name, e) {
                Ok(()) => d.scheme = name,
                Err(e) => d.error = Some(e),
            }
        }
    });
    if d.scheme != before {
        d.edited = None;
    }
    ui.separator();
    ui.checkbox(
        &mut d.only_automatic,
        i.tr("Only automatically generated cables"),
    );
    ui.label(if d.cables.is_empty() {
        i.tr("Whole project").to_string()
    } else {
        format!("{} {}", d.cables.len(), i.tr("selected cable(s)"))
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match d
            .edited
            .clone()
            .map_or(Ok(()), |e| {
                state.save_cable_selection_scheme(&d.scheme.clone(), e)
            })
            .and_then(|()| state.select_cable_parts(d))
        {
            Ok(n) => {
                state.status = format!("{n} {}", i.tr("cable(s) given a part"));
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Inserting a cable part as a device (CAB-012): its steps and the next one.
#[derive(Debug, Clone, PartialEq)]
pub struct CableInsertion {
    pub part: (String, String),
    pub steps: Vec<cp::InsertStep>,
    pub next: usize,
    /// The cable definition line placed first: its DT goes to shields and connections.
    pub cable: Option<seized_core::object::ObjectId>,
}

impl AppState {
    /// Starts inserting cable part `number` (`variant`) as a device (CAB-012): the part
    /// stored in the project, then the cable definition, each cable connection and its
    /// shields offered one after another.
    pub fn insert_cable_part(&mut self, number: &str, variant: &str) -> Result<(), String> {
        let changes = self.store_missing_parts(&[(number.into(), variant.into())])?;
        if !changes.is_empty() {
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit("Insert device", changes)
                .map_err(|e| e.to_string())?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let part = pr::stored(doc, number, variant).ok_or("The part is not stored")?;
        let steps = cp::insert_steps(doc, part.id);
        self.inserting_cable = Some(CableInsertion {
            part: (number.into(), variant.into()),
            steps,
            next: 0,
            cable: None,
        });
        self.start_cable_step();
        Ok(())
    }

    /// The tool of the insertion's next step.
    fn start_cable_step(&mut self) {
        let Some(ins) = &self.inserting_cable else {
            return;
        };
        let Some(step) = ins.steps.get(ins.next).cloned() else {
            self.inserting_cable = None;
            self.tools.cancel();
            return;
        };
        let (tool, what) = match &step {
            cp::InsertStep::Definition => (
                crate::tools::Tool::CableLine {
                    kind: crate::tools::LineKind::Cable,
                    start: None,
                    existing: None,
                },
                self.i18n.tr("Cable definition").to_string(),
            ),
            cp::InsertStep::Shield(name) => (
                crate::tools::Tool::CableLine {
                    kind: crate::tools::LineKind::Shield,
                    start: None,
                    existing: None,
                },
                format!("{} {name}", self.i18n.tr("Shield")),
            ),
            cp::InsertStep::Connection(t) => {
                let color = self
                    .session()
                    .and_then(|s| s.doc.get(*t))
                    .map(|o| o.text(cp::COLOR_KEY).to_string())
                    .unwrap_or_default();
                (
                    crate::tools::Tool::PlaceDefinitionPoint { variant: None },
                    format!("{} {color}", self.i18n.tr("Cable connection")),
                )
            }
        };
        self.starting_cable_step = true;
        self.start_tool(tool);
        self.starting_cable_step = false;
        self.status = what;
    }

    /// The data of the definition point the current step places (CAB-012); none outside
    /// a cable insertion.
    pub(crate) fn cable_point_data(&self) -> Vec<(&'static str, Value)> {
        let Some(ins) = &self.inserting_cable else {
            return Vec::new();
        };
        let Some(cp::InsertStep::Connection(t)) = ins.steps.get(ins.next) else {
            return Vec::new();
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let tag = ins
            .cable
            .and_then(|c| doc.get(c))
            .map(seized_core::device_tag::blocks_of)
            .unwrap_or_default();
        doc.get(*t)
            .map(|t| cp::point_data(t, &tag))
            .unwrap_or_default()
    }

    /// A line of the insertion placed (CAB-012): the cable definition takes the part, a
    /// shield the cable's DT and its name.
    pub(crate) fn cable_line_placed(
        &mut self,
        line: seized_core::object::ObjectId,
    ) -> Result<(), String> {
        let Some(ins) = self.inserting_cable.clone() else {
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        match ins.steps.get(ins.next) {
            Some(cp::InsertStep::Definition) => {
                changes.extend(pr::set_rows(
                    doc,
                    line,
                    &[pr::Row::new(&ins.part.0, &ins.part.1)],
                )?);
                if let Some(c) = self.inserting_cable.as_mut() {
                    c.cable = Some(line);
                }
            }
            Some(cp::InsertStep::Shield(name)) => {
                if let Some(cable) = ins.cable.and_then(|c| doc.get(c)) {
                    for (b, v) in seized_core::device_tag::blocks_of(cable) {
                        changes.push(Change::set(line, b.key(), Value::Text(v)));
                    }
                }
                changes.push(Change::SetProp {
                    id: line,
                    key: seized_core::symbol::POINT_DESIGNATION.into(),
                    slot: 1,
                    value: Some(Value::Text(name.clone())),
                });
            }
            _ => {}
        }
        self.commit_connections("Insert device", changes)?;
        self.cable_step_done()
    }

    /// The step done: the next one's tool, or the insertion ends.
    pub(crate) fn cable_step_done(&mut self) -> Result<(), String> {
        if let Some(ins) = self.inserting_cable.as_mut() {
            ins.next += 1;
        }
        self.start_cable_step();
        Ok(())
    }
}

/// Add up cable lengths (CAB-031): a row per complete cable type, the part and required
/// quantity editable.
#[derive(Debug, Clone, PartialEq)]
pub struct LengthsDialog {
    pub rows: Vec<cp::LengthRow>,
    pub error: Option<String>,
}

impl AppState {
    /// The summation's rows over the project (CAB-031).
    pub fn cable_length_rows(&self) -> Result<Vec<cp::LengthRow>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok(cp::length_rows(
            doc,
            &self.completion(),
            seized_core::cable::project_length_unit(&self.settings),
        ))
    }

    /// The part of row `row` changed (CAB-031 popup Part selection): its length and the
    /// required quantity follow. The part must be stored in the project or the database.
    pub fn set_length_row_part(
        &mut self,
        row: &mut cp::LengthRow,
        number: &str,
        variant: &str,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let length = match pr::stored(doc, number, variant) {
            Some(p) => cp::part_length(p),
            None => {
                let db = self.parts_database()?;
                let p = seized_core::parts::find(&db.session.doc, number, variant)
                    .ok_or_else(|| format!("No part {number}"))?;
                cp::part_length(p)
            }
        };
        row.part = Some((number.to_string(), variant.to_string()));
        row.part_length = length;
        row.required = cp::required(row.calculated, length);
        Ok(())
    }

    /// OK (CAB-031): the cable project parts written anew, the parts they name stored.
    pub fn apply_cable_lengths(&mut self, rows: &[cp::LengthRow]) -> Result<(), String> {
        let wanted: Vec<(String, String)> = rows.iter().filter_map(|r| r.part.clone()).collect();
        let mut changes = self.store_missing_parts(&wanted)?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        changes.extend(cp::apply_lengths(&p.session.doc, p.root, rows));
        p.session
            .commit("Add up cable lengths", changes)
            .map_err(|e| e.to_string())
    }
}

/// The Add up cable lengths dialog; true when it closes.
pub fn lengths_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut LengthsDialog,
) -> bool {
    let mut remove = None;
    let mut part_change = None;
    // CAB-031: lengths are added up in metres and shown in the project's unit (CAB-019).
    let unit = seized_core::cable::project_length_unit(&state.settings);
    let per_metre = unit.mm().map_or(1.0, |mm| 1000.0 / mm);
    let shown = |m: f64| {
        use seized_core::format::Choice as _;
        format!("{:.1} {}", m * per_metre, unit.name())
    };
    egui::ScrollArea::vertical()
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("cable_lengths")
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Complete cable type",
                        "Calculated length",
                        "Longest single length",
                        "Part number",
                        "Variant",
                        "Part length",
                        "Required quantity",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, r) in d.rows.iter_mut().enumerate() {
                        ui.label(&r.complete_type);
                        ui.label(shown(r.calculated));
                        ui.label(shown(r.longest));
                        let (mut n, mut v) = r.part.clone().unwrap_or_default();
                        let a = ui.add(egui::TextEdit::singleline(&mut n).desired_width(100.0));
                        let b = ui.add(egui::TextEdit::singleline(&mut v).desired_width(40.0));
                        if (a.lost_focus() || b.lost_focus())
                            && r.part.as_ref() != Some(&(n.clone(), v.clone()))
                            && !n.trim().is_empty()
                        {
                            part_change = Some((k, n.trim().to_string(), v.trim().to_string()));
                        }
                        ui.label(r.part_length.map_or_else(|| "-".to_string(), shown));
                        ui.add(egui::DragValue::new(&mut r.required));
                        if ui.small_button(i.tr("Delete")).clicked() {
                            remove = Some(k);
                        }
                        ui.end_row();
                    }
                });
        });
    if let Some((k, n, v)) = part_change {
        let mut row = d.rows[k].clone();
        match state.set_length_row_part(&mut row, &n, &v) {
            Ok(()) => d.rows[k] = row,
            Err(e) => d.error = Some(e),
        }
    }
    // Delete (CAB-031): the row's cables get no project part from this run.
    if let Some(k) = remove {
        d.rows.remove(k);
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_cable_lengths(&d.rows) {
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

/// The scheme's preselection list and rules (CAB-025).
fn scheme_ui(ui: &mut egui::Ui, i: &I18n, e: &mut SelectionScheme) {
    ui.strong(i.tr("Cable preselection"));
    let mut remove = None;
    let mut up = None;
    egui::Grid::new("cable_preselection")
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "Manufacturer",
                "PE conductors",
                "Number of connections",
                "Voltage",
                "Type",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, row) in e.rows.iter_mut().enumerate() {
                ui.add(egui::TextEdit::singleline(&mut row.manufacturer).desired_width(90.0));
                let mut pe = row.pe.map_or(String::new(), |p| p.to_string());
                if ui
                    .add(egui::TextEdit::singleline(&mut pe).desired_width(30.0))
                    .changed()
                {
                    row.pe = pe.trim().parse().ok().filter(|p| *p <= 2);
                }
                let mut counts = row
                    .connections
                    .iter()
                    .map(u32::to_string)
                    .collect::<Vec<_>>()
                    .join(",");
                if ui
                    .add(egui::TextEdit::singleline(&mut counts).desired_width(80.0))
                    .changed()
                {
                    row.connections = counts
                        .split(',')
                        .filter_map(|c| c.trim().parse().ok())
                        .collect();
                }
                let mut volts = row.voltage.map_or(String::new(), |v| v.to_string());
                if ui
                    .add(egui::TextEdit::singleline(&mut volts).desired_width(50.0))
                    .changed()
                {
                    row.voltage = volts.trim().replace(',', ".").parse().ok();
                }
                ui.add(egui::TextEdit::singleline(&mut row.cable_type).desired_width(90.0));
                if ui.small_button("⏶").clicked() && k > 0 {
                    up = Some(k);
                }
                if ui.small_button(i.tr("Delete")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = up {
        e.rows.swap(k, k - 1);
    }
    if let Some(k) = remove {
        e.rows.remove(k);
    }
    if ui.button(i.tr("New")).clicked() {
        e.rows.push(Default::default());
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Minimum number of spare cable connections"));
        ui.add(egui::DragValue::new(&mut e.spare_from))
            .labelled_by(l.id);
        let l = ui.label(i.tr("Spare cable connections"));
        ui.add(egui::DragValue::new(&mut e.spare)).labelled_by(l.id);
    });
    ui.checkbox(&mut e.adjust, i.tr("Adjust default number of connections"));
    ui.checkbox(
        &mut e.transfer_all,
        i.tr("Transfer all values to components"),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn automatic_selection_gives_the_cable_its_part() {
        // CAB-024 through the app: a cable needing 3 connections takes the 3-core part, its
        // type goes to the main function with "transfer all values", and the part is stored.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let lib = seized_core::function_definitions::library();
        let wire = lib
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
        for (number, cores) in [("NYY-5", 5), ("NYY-3", 3)] {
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
                        set(seized_core::parts::GROUP_KEY, cp::GROUP),
                        set("part.type_number", number),
                    ],
                )
                .unwrap();
            for _ in 0..cores {
                let (_, c) =
                    seized_core::function_template::add(&db.session.doc, p, &wire).unwrap();
                db.session.commit("t", vec![c]).unwrap();
            }
        }
        let c = s.completion();
        let p = s.project.as_mut().unwrap();
        let key = cb::definition_key(false).unwrap();
        let tag = vec![(seized_core::identifier::Block::Device, "W1".to_string())];
        let (main, mut ch) =
            seized_core::function::create(&p.session.doc, p.root, &key, &tag, &c).unwrap();
        if let Some(Change::Insert(o)) = ch.first_mut() {
            o.props
                .insert_raw(cb::CONNECTIONS_KEY, 0, Value::Text("3".into()));
        }
        p.session.commit("cable", ch).unwrap();
        let mut schemes = s.cable_selection_schemes();
        schemes
            .get_mut(cp::DEFAULT_SCHEME)
            .unwrap()
            .value
            .transfer_all = true;
        s.set_setting(
            cp::SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&schemes)),
        )
        .unwrap();
        let n = s
            .select_cable_parts(&SelectionDialog::new(Vec::new()))
            .unwrap();
        assert_eq!(n, 1);
        let doc = &s.session().unwrap().doc;
        assert_eq!(pr::rows(doc, main)[0].number, "NYY-3");
        assert_eq!(doc.get(main).unwrap().text(cb::TYPE_KEY), "NYY-3");
        assert!(pr::stored(doc, "NYY-3", "").is_some());
        // CAB-028: setting the 5-core part by hand; without connections its five
        // templates are free.
        s.set_cable_part("-W1", "NYY-5", "").unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(pr::rows(doc, main)[0].number, "NYY-5");
        assert_eq!(pr::rows(doc, main).len(), 1, "the cable part replaced");
        assert_eq!(doc.get(main).unwrap().text(cb::CONNECTIONS_KEY), "5");
        let (pairs, free) = s.cable_template_rows("-W1").unwrap();
        assert!(pairs.is_empty());
        assert_eq!(free.len(), 5);
        // Assigning needs connections: none here, nothing written.
        assert_eq!(
            s.assign_cable_connections("-W1", Assign::KeepExisting).ok(),
            Some(0)
        );
    }
}
