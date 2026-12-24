//! Generate PLC schematic (T6.10, ADR-0099; spec PLC-050…055): the dialog listing the PLC
//! devices of the selection with their macro file, status and pages, the start pages, the
//! macro assignment messages, and the run placing each device's macro again and again on
//! new pages until its functions are placed.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use eframe::egui;
use seized_core::function::Representation;
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::plc_generation::{self as pg, Kind, Message, Status};
use seized_core::value::Value;
use seized_geom::Point;
use seized_store::macro_file;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// One device of the dialog (PLC-054).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The device's card: its main PLC box, else its first.
    pub card: ObjectId,
    pub dt: String,
    pub function_text: String,
    /// The macro file; empty: none.
    pub file: String,
    pub status: Status,
    pub messages: Vec<Message>,
    /// The first page per representation type (in [`Kind::ALL`] order): where the device is
    /// placed already, else the calculated one.
    pub pages: [String; 4],
    /// The values of the variable columns (PLC-051), by variable name; empty ones unset.
    pub values: BTreeMap<String, String>,
    /// The wiring macro file per PLC point, by connection point designation (PLC-051).
    pub wiring: BTreeMap<String, String>,
}

/// A start page (PLC-055): its structure identifiers and its name.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StartPage {
    pub structure: Vec<(Block, String)>,
    pub name: String,
}

/// The Generate PLC schematic dialog (PLC-054).
#[derive(Debug, Clone, PartialEq)]
pub struct GenerateDialog {
    pub rows: Vec<Row>,
    pub selected: Vec<usize>,
    /// Generate single-line, multi-line, overviews (in [`Kind::ALL`] order).
    pub wanted: [bool; 4],
    /// The first page per representation type (PLC-055).
    pub start: [StartPage; 4],
    /// The start page whose full name is being edited, by its index in `start`, with the
    /// name as edited so far.
    pub editing_start: Option<(usize, StartPage)>,
    /// The messages of the selected rows are shown (PLC-055).
    pub show_messages: bool,
    /// The variable columns (PLC-051): the variable names of the macros' placeholder
    /// objects, identical names one column.
    pub variables: Vec<String>,
    /// The value set Assign value set gives the selected rows.
    pub value_set: String,
    /// The interruption macro of rack overviews (PLC-051): variant E ends a full page,
    /// variant F begins the next, each at its original position; empty for none.
    pub interruption: String,
    pub error: Option<String>,
}

/// The saved configuration of the dialog (PLC-053: Export, Import), resumed later.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Configuration {
    pub wanted: [bool; 4],
    /// The start pages' names, and their structure identifiers by block key.
    pub start: [String; 4],
    #[serde(default)]
    pub structure: [BTreeMap<String, String>; 4],
    #[serde(default)]
    pub variables: Vec<String>,
    #[serde(default)]
    pub interruption: String,
    #[serde(default)]
    pub rows: Vec<SavedRow>,
}

/// One row of a saved configuration: its device by the card's id.
#[derive(Debug, Clone, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct SavedRow {
    pub card: ObjectId,
    pub file: String,
    #[serde(default)]
    pub values: BTreeMap<String, String>,
    #[serde(default)]
    pub wiring: BTreeMap<String, String>,
}

/// The placeholder variables and value sets of macro file `file` (PLC-051), each name once
/// in first-seen order; nothing for a file that cannot be read.
fn macro_variables(file: &str) -> (Vec<String>, Vec<String>) {
    let mut vars = Vec::new();
    let mut sets = Vec::new();
    if let Ok(doc) = macro_file::read(Path::new(file)) {
        for o in doc.of_class(seized_core::placeholder::CLASS) {
            let data = seized_core::placeholder::Data::of(o);
            for v in data.variables {
                if !vars.contains(&v.name) {
                    vars.push(v.name);
                }
            }
            for s in data.sets {
                if !sets.contains(&s.name) {
                    sets.push(s.name);
                }
            }
        }
    }
    (vars, sets)
}

impl GenerateDialog {
    /// Adds the variable columns of the rows' macros not yet shown (PLC-051).
    pub fn add_variables(&mut self) {
        for r in &self.rows {
            for v in macro_variables(&r.file).0 {
                if !self.variables.contains(&v) {
                    self.variables.push(v);
                }
            }
        }
    }

    /// Clean up variables (PLC-054): the columns sorted alphanumerically, those no row's
    /// macro uses removed with their values.
    pub fn clean_up_variables(&mut self) {
        let used: Vec<String> = self
            .rows
            .iter()
            .flat_map(|r| macro_variables(&r.file).0)
            .collect();
        self.variables.retain(|v| used.contains(v));
        self.variables.sort_by(|a, b| {
            seized_core::page::NaturalKey::new(a).cmp(&seized_core::page::NaturalKey::new(b))
        });
        for r in &mut self.rows {
            r.values.retain(|k, _| used.contains(k));
        }
    }

    /// The value sets the selected rows' macros hold (Assign value set, PLC-054).
    pub fn value_sets(&self) -> Vec<String> {
        let mut out = Vec::new();
        for k in &self.selected {
            if let Some(r) = self.rows.get(*k) {
                for s in macro_variables(&r.file).1 {
                    if !out.contains(&s) {
                        out.push(s);
                    }
                }
            }
        }
        out
    }

    /// Assign value set (PLC-054): the selected rows take value set `set`'s values, as the
    /// first placeholder of their macro holding it has them, for all its variables at once.
    pub fn assign_value_set(&mut self, set: &str) -> Result<usize, String> {
        let mut n = 0;
        for k in self.selected.clone() {
            let Some(r) = self.rows.get_mut(k) else {
                continue;
            };
            let Ok(doc) = macro_file::read(Path::new(&r.file)) else {
                continue;
            };
            let found = doc
                .of_class(seized_core::placeholder::CLASS)
                .map(seized_core::placeholder::Data::of)
                .find_map(|d| d.set(set).cloned());
            if let Some(vs) = found {
                r.values.extend(vs.values);
                n += 1;
            }
        }
        if n == 0 {
            return Err(format!("No selected macro holds the value set '{set}'"));
        }
        self.add_variables();
        Ok(n)
    }

    /// The configuration to export (PLC-053).
    pub fn configuration(&self) -> Configuration {
        Configuration {
            wanted: self.wanted,
            start: self.start.each_ref().map(|p| p.name.clone()),
            structure: self.start.each_ref().map(|p| {
                p.structure
                    .iter()
                    .filter(|(_, v)| !v.trim().is_empty())
                    .map(|(b, v)| (b.key().to_string(), v.clone()))
                    .collect()
            }),
            variables: self.variables.clone(),
            interruption: self.interruption.clone(),
            rows: self
                .rows
                .iter()
                .map(|r| SavedRow {
                    card: r.card,
                    file: r.file.clone(),
                    values: r.values.clone(),
                    wiring: r.wiring.clone(),
                })
                .collect(),
        }
    }
}

impl GenerateDialog {
    fn wanted(&self) -> Vec<Kind> {
        Kind::ALL
            .iter()
            .zip(self.wanted)
            .filter(|(_, on)| *on)
            .map(|(k, _)| *k)
            .collect()
    }
}

/// What a run made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Generated {
    pub pages: Vec<ObjectId>,
    pub messages: Vec<Message>,
}

/// The variants of macro `file`: (letter, representation code), or why there are none.
fn variants(file: &str) -> Result<Vec<(char, Option<i64>)>, String> {
    if file.trim().is_empty() {
        return Err("No macro is assigned".into());
    }
    macro_file::variants(Path::new(file)).map(|v| {
        v.into_iter()
            .map(|v| (v.letter, v.representation))
            .collect()
    })
}

/// The name after page name `name`: its trailing number counted up, else `.1` appended.
fn next_name(name: &str) -> String {
    let digits = name.len() - name.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    if digits == 0 {
        return format!("{name}.1");
    }
    let (head, tail) = name.split_at(name.len() - digits);
    let n: u64 = tail.parse().unwrap_or(0) + 1;
    format!("{head}{n:0width$}", width = digits)
}

impl AppState {
    /// The PLC devices the selection touches (PLC-054): the PLC navigator's, the device
    /// navigator's and the selected elements; with nothing selected, every PLC device of
    /// the project.
    fn plc_generation_devices(&self) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let c = self.completion();
        let mut ids: Vec<ObjectId> = self.plc_nav.selected.clone();
        ids.extend(&self.device_nav.selected);
        ids.extend(self.element_selection.ids.iter().copied());
        if ids.is_empty() {
            return self.all_plc_devices();
        }
        pg::devices(doc, &ids, &c)
    }

    /// The project's pages in their order, for [`Self::plc_generation_row`].
    pub(crate) fn page_ids(&self) -> Vec<ObjectId> {
        self.session().map_or_else(Vec::new, |s| {
            seized_core::page::pages(&s.doc, &self.page_structure)
                .iter()
                .map(|p| p.id())
                .collect()
        })
    }

    /// A row for device `card`: its DT, function text and its part's macro (PLC-050), the
    /// first of the project's `pages` it is on and the wiring macros its points have.
    fn plc_generation_row(
        &self,
        card: ObjectId,
        wanted: &[Kind],
        pages: &[ObjectId],
    ) -> Option<Row> {
        let doc = &self.session()?.doc;
        let c = self.completion();
        let o = doc.get(card)?;
        let file = self
            .device_part_macro(&[card])
            .map(|(f, _)| f.display().to_string())
            .unwrap_or_default();
        let lang = self.source_lang();
        let mut row = Row {
            card,
            dt: seized_core::device_tag::shown(doc, o, &c),
            function_text: o
                .get(seized_core::function::FUNCTION_TEXT_KEY)
                .and_then(Value::as_ml)
                .and_then(|m| m.get(&lang, &lang))
                .unwrap_or("")
                .to_string(),
            file,
            status: Status::Red,
            messages: Vec::new(),
            pages: pg::placed_pages(doc, card, pages, &c).map(|p| {
                p.and_then(|p| doc.get(p)).map_or_else(String::new, |p| {
                    seized_core::page::PageRef(p).full_name(&self.page_structure)
                })
            }),
            values: BTreeMap::new(),
            wiring: pg::placed_wiring(doc, card, &c, |name| {
                let file =
                    macro_file::path_of(&self.macros_dir, name, seized_core::macros::Kind::Window);
                (!name.trim().is_empty() && file.is_file()).then(|| file.display().to_string())
            }),
        };
        refresh(&mut row, wanted);
        Some(row)
    }

    /// Opens Generate PLC schematic for the devices of the selection (PLC-053).
    pub fn ask_generate_plc_schematic(&mut self) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let devices = self.plc_generation_devices();
        if devices.is_empty() {
            return Err("The selection holds no PLC device".into());
        }
        let d = self.plc_generation_dialog(devices);
        self.dialog = Some(Dialog::GeneratePlc(d));
        Ok(())
    }

    /// The dialog for PLC devices `devices` (PLC-050): multi-line pages wanted, each page
    /// type starting at "1", the macros' variables as columns.
    pub fn plc_generation_dialog(&self, devices: Vec<ObjectId>) -> GenerateDialog {
        let wanted = [Kind::MultiLine];
        let pages = self.page_ids();
        let rows = devices
            .into_iter()
            .filter_map(|d| self.plc_generation_row(d, &wanted, &pages))
            .collect();
        let mut d = GenerateDialog {
            rows,
            selected: Vec::new(),
            wanted: [false, true, false, false],
            start: std::array::from_fn(|_| StartPage {
                structure: self.structure_of(None),
                name: "1".into(),
            }),
            editing_start: None,
            show_messages: false,
            variables: Vec::new(),
            value_set: String::new(),
            interruption: self.settings.text(pg::INTERRUPTION_SETTING),
            error: None,
        };
        d.add_variables();
        d
    }

    /// Every PLC device of the project, by its card (PLC-054).
    pub fn all_plc_devices(&self) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let ids: Vec<ObjectId> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| seized_core::plc::is_box(o))
            .map(|o| o.id)
            .collect();
        pg::devices(doc, &ids, &self.completion())
    }

    /// The rows' statuses again, for the representation types the dialog now wants.
    pub fn refresh_plc_generation(d: &mut GenerateDialog) {
        let wanted = d.wanted();
        for r in &mut d.rows {
            refresh(r, &wanted);
        }
    }

    /// Export (PLC-053): the dialog's configuration written to `path` as TOML.
    pub fn export_plc_generation(d: &GenerateDialog, path: &Path) -> Result<(), String> {
        let text = toml::to_string(&d.configuration()).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Import (PLC-053): the configuration in `path` resumed: its options, and its rows for
    /// the devices still in the project, merged into the dialog's (a row of the same device
    /// takes the saved file and values). Returns how many saved rows were left out.
    pub fn import_plc_generation(
        &self,
        d: &mut GenerateDialog,
        path: &Path,
    ) -> Result<usize, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let c: Configuration = toml::from_str(&text).map_err(|e| e.to_string())?;
        d.wanted = c.wanted;
        for ((page, name), values) in d.start.iter_mut().zip(c.start).zip(c.structure) {
            page.name = name;
            for (block, v) in &mut page.structure {
                *v = values.get(block.key()).cloned().unwrap_or_default();
            }
        }
        d.interruption = c.interruption;
        for v in c.variables {
            if !d.variables.contains(&v) {
                d.variables.push(v);
            }
        }
        let wanted = d.wanted();
        let pages = self.page_ids();
        let mut missing = 0;
        for saved in c.rows {
            let k = match d.rows.iter().position(|r| r.card == saved.card) {
                Some(k) => k,
                None => match self.plc_generation_row(saved.card, &wanted, &pages) {
                    Some(r) => {
                        d.rows.push(r);
                        d.rows.len() - 1
                    }
                    None => {
                        missing += 1;
                        continue;
                    }
                },
            };
            let r = &mut d.rows[k];
            r.file = saved.file;
            r.values = saved.values;
            r.wiring = saved.wiring;
            refresh(r, &wanted);
        }
        d.add_variables();
        Ok(missing)
    }

    /// New (PLC-054): the devices of the current selection added to the dialog's rows.
    pub fn add_plc_generation_devices(&self, d: &mut GenerateDialog) {
        let wanted = d.wanted();
        let pages = self.page_ids();
        for card in self.plc_generation_devices() {
            if d.rows.iter().all(|r| r.card != card)
                && let Some(r) = self.plc_generation_row(card, &wanted, &pages)
            {
                d.rows.push(r);
            }
        }
    }

    /// Calculate pages (PLC-055): each row's first page per type, counted on from the
    /// start pages, a page per device as a first estimate.
    pub fn calculate_plc_pages(&self, d: &mut GenerateDialog) -> Result<(), String> {
        for (k, start) in d.start.iter().enumerate() {
            let mut name = start.name.trim().to_string();
            for r in d.rows.iter_mut() {
                if !d.wanted[k] || r.status == Status::Red || name.is_empty() {
                    r.pages[k].clear();
                    continue;
                }
                r.pages[k] =
                    seized_core::page::full_name_for(&name, &start.structure, &self.page_structure)
                        .map_err(|e| e.to_string())?;
                name = next_name(&name);
            }
        }
        Ok(())
    }

    /// Properties (global) of row `k`'s device (PLC-054). The generation dialog waits behind
    /// the properties and comes back, its table kept, when they close.
    fn edit_plc_generation_device(&mut self, d: &GenerateDialog, k: usize) {
        let Some(row) = d.rows.get(k) else {
            return;
        };
        self.open_properties(row.card, true);
        if self.dialog.is_some() {
            self.waiting_dialog = Some(Box::new(Dialog::GeneratePlc(d.clone())));
        }
    }

    /// The rows of `d` with the device tags and function texts the project has now, those of
    /// deleted devices gone.
    pub fn resume_plc_generation(&self, d: &mut GenerateDialog) {
        let wanted = d.wanted();
        let pages = self.page_ids();
        d.selected.clear();
        d.rows.retain_mut(|r| {
            let Some(now) = self.plc_generation_row(r.card, &wanted, &pages) else {
                return false;
            };
            r.dt = now.dt;
            r.function_text = now.function_text;
            refresh(r, &wanted);
            true
        });
    }

    /// Generates the schematic of the dialog's rows (PLC-050…053, ADR-0099): for each
    /// requested type, single-line first, the generated pages of these devices given up
    /// (their functions unplaced), then each green or yellow row's macro placed on new
    /// pages until its functions are placed. One undo step.
    pub fn generate_plc_schematic(&mut self, d: &GenerateDialog) -> Result<Generated, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let wanted = d.wanted();
        if wanted.is_empty() {
            return Err("Choose a representation type to generate".into());
        }
        let mark = self.session().ok_or("no project is open")?.history.mark();
        let result = self.unattended(|s| s.run_plc_generation(d, &wanted));
        let label = self.i18n.tr("Generate PLC schematic").to_string();
        if let Some(p) = self.project.as_mut() {
            p.session.history.squash_since(mark, &label);
        }
        result
    }

    fn run_plc_generation(
        &mut self,
        d: &GenerateDialog,
        wanted: &[Kind],
    ) -> Result<Generated, String> {
        let mut out = Generated::default();
        let cards: Vec<ObjectId> = d.rows.iter().map(|r| r.card).collect();
        for (k, kind) in Kind::ALL.iter().enumerate() {
            if !wanted.contains(kind) {
                continue;
            }
            self.give_up_generated_pages(&cards, *kind)?;
            let mut next = d.start[k].clone();
            next.name = next.name.trim().to_string();
            if next.name.is_empty() {
                return Err("Enter the start page".into());
            }
            let mut page: Option<ObjectId> = None;
            let mut layout = pg::Layout::new((420.0, 297.0), true);
            if *kind == Kind::Rack {
                self.generate_racks(d, &mut next, &mut out)?;
                continue;
            }
            for r in &d.rows {
                let Ok(vs) = variants(&r.file) else {
                    out.messages.extend(r.messages.clone());
                    continue;
                };
                let Some(letter) = pg::variant_for(&vs, *kind) else {
                    out.messages.extend(
                        r.messages
                            .iter()
                            .filter(|m| m.representation == Some(*kind))
                            .cloned(),
                    );
                    continue;
                };
                self.generate_plc_device(
                    r,
                    *kind,
                    Path::new(&r.file),
                    letter,
                    &mut page,
                    &mut layout,
                    &mut next,
                    &mut out,
                )?;
            }
        }
        Ok(out)
    }

    /// Rack overviews (PLC-051): rack by rack in the PLC structure's order, each rack's
    /// macros (the rack first, then its cards by position) on pages of its own, side by side
    /// while they fit. A rack whose cards are not all listed is left out with a message.
    fn generate_racks(
        &mut self,
        d: &GenerateDialog,
        next: &mut StartPage,
        out: &mut Generated,
    ) -> Result<(), String> {
        let racks: Vec<seized_core::plc::Rack> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            seized_core::plc::structure(doc, &self.completion())
                .into_iter()
                .flat_map(|s| s.racks)
                .collect()
        };
        for rack in racks {
            let rows: Vec<Option<&Row>> = rack
                .cards
                .iter()
                .map(|c| d.rows.iter().find(|r| r.card == *c))
                .collect();
            if rows.iter().all(Option::is_none) {
                continue;
            }
            if rows.iter().any(Option::is_none) {
                out.messages.push(Message {
                    object: rack.id.clone(),
                    representation: Some(Kind::Rack),
                    text: "The rack is left out: not all of its cards are listed".into(),
                });
                continue;
            }
            let mut page: Option<ObjectId> = None;
            let mut layout = pg::Layout::new((420.0, 297.0), true);
            let interruption = Some(d.interruption.trim())
                .filter(|f| !f.is_empty())
                .map(Path::new);
            for r in rows.into_iter().flatten() {
                let letter = variants(&r.file)
                    .ok()
                    .and_then(|vs| pg::variant_for(&vs, Kind::Rack));
                let Some(letter) = letter else {
                    out.messages.extend(
                        r.messages
                            .iter()
                            .filter(|m| m.representation == Some(Kind::Rack))
                            .cloned(),
                    );
                    continue;
                };
                // PLC-051: a full page of the rack ends with the interruption graphic and
                // the next begins with the continuation.
                let full = match (page, interruption) {
                    (Some(_), Some(_)) => !self.macro_fits(Path::new(&r.file), letter, &layout)?,
                    _ => false,
                };
                if full && let (Some(p), Some(f)) = (page, interruption) {
                    self.place_at_original(f, 'E', p, &rack.id, out)?;
                    page = None;
                }
                self.generate_plc_device(
                    r,
                    Kind::Rack,
                    Path::new(&r.file),
                    letter,
                    &mut page,
                    &mut layout,
                    next,
                    out,
                )?;
                if full && let (Some(p), Some(f)) = (page, interruption) {
                    self.place_at_original(f, 'F', p, &rack.id, out)?;
                }
            }
        }
        Ok(())
    }

    /// Whether variant `letter` of macro `file` still fits on the page `layout` fills.
    fn macro_fits(
        &mut self,
        file: &Path,
        letter: char,
        layout: &pg::Layout,
    ) -> Result<bool, String> {
        let insertion = self.load_insertion(file, letter)?;
        let extent = pg::extent(&insertion.objects).ok_or("The macro is empty")?;
        Ok(layout.clone().place(extent).is_some())
    }

    /// Variant `letter` of macro `file` on `page` at its original position (PLC-051: the
    /// interruption and continuation graphics); a variant the file lacks, or an empty one,
    /// places nothing, the first with a message for `object`.
    fn place_at_original(
        &mut self,
        file: &Path,
        letter: char,
        page: ObjectId,
        object: &str,
        out: &mut Generated,
    ) -> Result<(), String> {
        let insertion = match self.load_insertion(file, letter) {
            Ok(i) if !i.objects.is_empty() => i,
            Ok(_) => return Ok(()),
            Err(e) => {
                out.messages.push(Message {
                    object: object.to_string(),
                    representation: Some(Kind::Rack),
                    text: e,
                });
                return Ok(());
            }
        };
        self.inserting = Some(insertion);
        let placed = self.place_clipboard(page, Point::new(0.0, 0.0));
        self.inserting = None;
        self.dialog = None;
        placed
    }

    /// Regeneration (PLC-053): the functions of `cards` on pages generated for `rep` become
    /// unplaced, keeping their data (overview functions, drawn per card, go); what else
    /// their insertions brought goes; the pages left empty go.
    fn give_up_generated_pages(&mut self, cards: &[ObjectId], kind: Kind) -> Result<(), String> {
        let r = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            pg::regeneration(doc, cards, kind, &self.completion())
        };
        if r.functions.is_empty() {
            return Ok(());
        }
        let mut gone = r.others.clone();
        if kind.is_overview() {
            gone.extend(&r.functions);
        } else {
            self.delete_placements(&r.functions)?;
        }
        let removal = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let mut out: Vec<seized_core::command::Change> = Vec::new();
            for id in &gone {
                out.extend(seized_core::command::remove_subtree(doc, *id));
            }
            out
        };
        // The pages' wiring records of these devices go with them.
        let records: Vec<seized_core::command::Change> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            r.pages
                .iter()
                .filter_map(|p| doc.get(*p))
                .filter(|p| !p.text(pg::WIRING_KEY).is_empty())
                .map(|p| {
                    let mut kept = pg::wiring_of(p);
                    kept.retain(|w| !cards.iter().any(|d| d.to_string() == w.card));
                    pg::set_wiring(p.id, &kept)
                })
                .collect()
        };
        let mut all = removal;
        all.extend(records);
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_system("plc", all)
            .map_err(|e| e.to_string())?;
        let empty: Vec<ObjectId> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            r.pages
                .into_iter()
                .filter(|p| doc.children(*p).next().is_none())
                .collect()
        };
        if !empty.is_empty() {
            self.delete_pages(&empty)?;
        }
        Ok(())
    }

    /// A new page `next` (or the next free name after it) for `kind`, flagged generated;
    /// `next` moves on past it.
    fn new_generated_page(
        &mut self,
        next: &mut StartPage,
        kind: Kind,
        page_type: seized_core::PageType,
    ) -> Result<ObjectId, String> {
        let mut last = String::new();
        for _ in 0..10_000 {
            let made = self.create_page_in(&next.name, page_type, "", &next.structure);
            next.name = next_name(&next.name);
            match made {
                Ok(id) => {
                    let p = self.project.as_mut().ok_or("no project is open")?;
                    p.session
                        .commit(
                            "plc",
                            vec![seized_core::command::Change::set(
                                id,
                                pg::GENERATED_KEY,
                                Value::Int(kind.code()),
                            )],
                        )
                        .map_err(|e| e.to_string())?;
                    return Ok(id);
                }
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    /// Places device `r`'s macro variant `letter` for `rep` until its functions of that
    /// representation are placed (ADR-0099): a second insertion starts a new page; another
    /// device continues the page while it fits.
    #[allow(clippy::too_many_arguments)]
    fn generate_plc_device(
        &mut self,
        r: &Row,
        kind: Kind,
        file: &Path,
        letter: char,
        page: &mut Option<ObjectId>,
        layout: &mut pg::Layout,
        next: &mut StartPage,
        out: &mut Generated,
    ) -> Result<(), String> {
        let rep = kind.representation();
        let overview = kind.is_overview();
        let (targets, dt, drawn) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let c = self.completion();
            let card = doc.get(r.card).ok_or("the device is gone")?;
            let dt: Vec<(seized_core::identifier::Block, Option<Value>)> =
                seized_core::identifier::Block::ALL
                    .iter()
                    .map(|b| (*b, card.get(b.key()).cloned()))
                    .collect();
            // PLC-051: one I/O overview and one rack overview per card; one already drawn
            // stays. They are told apart by the pages they lie on.
            let drawn = seized_core::function::device_of(doc, r.card, &c)
                .iter()
                .filter_map(|f| doc.get(*f))
                .any(|f| {
                    let on_rack = f.parent.and_then(|p| doc.get(p)).and_then(pg::generated)
                        == Some(Kind::Rack);
                    let f = seized_core::function::Function(f);
                    f.representation() == Representation::Overview
                        && f.is_placed(doc)
                        && on_rack == (kind == Kind::Rack)
                });
            (pg::targets(doc, r.card, rep, &c), dt, drawn)
        };
        if (overview && drawn) || (!overview && targets.is_empty()) {
            return Ok(());
        }
        let mut insertion = self.load_insertion(file, letter)?;
        if overview {
            pg::as_overview(&mut insertion.objects, &dt);
        }
        let page_type = macro_file::load(file, letter)
            .ok()
            .and_then(|l| l.page)
            .map(|p| seized_core::page::PageRef(&p).page_type())
            .unwrap_or_else(|| kind.page_type());
        let extent = pg::extent(&insertion.objects).ok_or("The macro is empty")?;
        insertion.targets = targets;
        self.inserting = Some(insertion);
        let before: std::collections::HashSet<ObjectId> = self
            .session()
            .ok_or("no project is open")?
            .doc
            .of_class(seized_core::placeholder::CLASS)
            .map(|o| o.id)
            .collect();
        let mut first = true;
        loop {
            let left = self.inserting.as_ref().map_or(0, |i| i.targets.len());
            if left == 0 && !overview {
                break;
            }
            if !first {
                layout.new_page();
                *page = None;
            }
            let at = match (*page, (*page).and_then(|_| layout.place(extent))) {
                (Some(p), Some(at)) => (p, at),
                _ => {
                    let p = self.new_generated_page(next, kind, page_type)?;
                    out.pages.push(p);
                    let doc = &self.session().ok_or("no project is open")?.doc;
                    let pr = seized_core::page::PageRef(doc.get(p).ok_or("the page is gone")?);
                    *layout = pg::Layout::new(
                        pr.sheet_mm(doc),
                        seized_core::plot_frame::of(doc, pr.0).vertical,
                    );
                    *page = Some(p);
                    (p, layout.place(extent).unwrap_or(Point::new(0.0, 0.0)))
                }
            };
            let handle = self.inserting.as_ref().map_or(at.1, |i| i.handle);
            let offset = Point::new(at.1.x - handle.x, at.1.y - handle.y);
            // The overview keeps the device's DT; placed functions keep theirs anyway.
            let mode = overview.then(|| {
                self.paste_mode
                    .replace(seized_core::numbering::CopyMode::Keep)
            });
            let placed = self.place_clipboard(at.0, offset);
            if let Some(m) = mode {
                self.paste_mode = m;
            }
            if let Err(e) = placed {
                out.messages.push(Message {
                    object: r.dt.clone(),
                    representation: Some(kind),
                    text: e,
                });
                break;
            }
            self.dialog = None;
            first = false;
            if overview {
                break;
            }
            match self.inserting.as_ref() {
                None => break,
                Some(i) if i.targets.len() >= left => {
                    out.messages.push(Message {
                        object: r.dt.clone(),
                        representation: Some(kind),
                        text: "The macro places no further function of the device".into(),
                    });
                    break;
                }
                Some(_) => {}
            }
        }
        self.inserting = None;
        self.apply_row_values(r, &before)?;
        if !overview {
            self.place_wiring(r, kind, out)?;
        }
        Ok(())
    }

    /// PLC-051: the wiring macros of device `r`'s points placed in `rep`, each with its
    /// handle on the next grid point in the point's direction; the page records the
    /// insertion for regeneration. A wiring macro of a point not placed in `rep`, or one
    /// that cannot be read, is a message and skipped. The macro's variant A is used, for the
    /// representation it was saved for (multi-line when it names none).
    fn place_wiring(&mut self, r: &Row, kind: Kind, out: &mut Generated) -> Result<(), String> {
        let rep = kind.representation();
        for (designation, file) in &r.wiring {
            if file.trim().is_empty() {
                continue;
            }
            let fail = |text: String| Message {
                object: format!("{} {designation}", r.dt),
                representation: Some(kind),
                text,
            };
            let for_rep = macro_file::variants(Path::new(file))
                .ok()
                .and_then(|v| v.into_iter().find(|v| v.letter == 'A'))
                .map(|v| {
                    v.representation
                        .and_then(Representation::from_code)
                        .unwrap_or(Representation::MultiLine)
                });
            let Some(for_rep) = for_rep else {
                out.messages
                    .push(fail("The wiring macro has no variant A".into()));
                continue;
            };
            if for_rep != rep {
                continue;
            }
            let spot = {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let point = pg::functions(doc, r.card, &self.completion())
                    .into_iter()
                    .filter_map(|f| doc.get(f))
                    .find(|o| {
                        let f = seized_core::function::Function(o);
                        seized_core::plc::is_point(o)
                            && f.representation() == rep
                            && f.is_placed(doc)
                            && o.props
                                .get(seized_core::symbol::POINT_DESIGNATION, 1)
                                .and_then(Value::as_text)
                                .is_some_and(|d| d.trim() == designation.trim())
                    });
                point.and_then(|o| {
                    let page = o.parent?;
                    let at = pg::wiring_spots(doc, o, doc.get(page)?).pop()?;
                    Some((page, at))
                })
            };
            let Some((page, at)) = spot else {
                out.messages
                    .push(fail("The point of the wiring macro is not placed".into()));
                continue;
            };
            let insertion = match self.load_insertion(Path::new(file), 'A') {
                Ok(i) => i,
                Err(e) => {
                    out.messages.push(fail(e));
                    continue;
                }
            };
            let had: std::collections::HashSet<ObjectId> = {
                let doc = &self.session().ok_or("no project is open")?.doc;
                doc.children(page).map(|o| o.id).collect()
            };
            let offset = Point::new(at.x - insertion.handle.x, at.y - insertion.handle.y);
            self.inserting = Some(insertion);
            let placed = self.place_clipboard(page, offset);
            self.inserting = None;
            self.dialog = None;
            if let Err(e) = placed {
                out.messages.push(fail(e));
                continue;
            }
            let record = {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let instance = doc
                    .children(page)
                    .find(|o| !had.contains(&o.id))
                    .map(|o| o.text(seized_core::macros::INSTANCE_KEY).to_string())
                    .unwrap_or_default();
                let p = doc.get(page).ok_or("the page is gone")?;
                (!instance.is_empty()).then(|| {
                    let mut all = pg::wiring_of(p);
                    all.push(pg::Wiring {
                        card: r.card.to_string(),
                        instance,
                        point: designation.trim().to_string(),
                        file: file.clone(),
                    });
                    pg::set_wiring(page, &all)
                })
            };
            if let Some(change) = record {
                let p = self.project.as_mut().ok_or("no project is open")?;
                p.session
                    .commit_system("plc", vec![change])
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    }

    /// PLC-051: the row's variable values written through the placeholders its insertions
    /// brought (those not in `before`). MAC-022: a placeholder switched off for generation
    /// is left as it is; one to be removed after generation goes once its values are in.
    fn apply_row_values(
        &mut self,
        r: &Row,
        before: &std::collections::HashSet<ObjectId>,
    ) -> Result<(), String> {
        let values: HashMap<String, String> = r
            .values
            .iter()
            .filter(|(_, v)| !v.trim().is_empty())
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        let new = self.new_placeholders(before);
        self.fill_placeholders(&new, &values, "plc")
    }
}

/// The row's status and messages for the requested types.
fn refresh(r: &mut Row, wanted: &[Kind]) {
    let vs = variants(&r.file);
    let (status, messages) = match &vs {
        Ok(v) => pg::status(&r.dt, Some(v), "", wanted),
        Err(e) => pg::status(&r.dt, None, e, wanted),
    };
    r.status = status;
    r.messages = messages;
}

fn status_label(s: Status) -> (&'static str, egui::Color32) {
    match s {
        Status::Green => ("OK", egui::Color32::from_rgb(40, 160, 60)),
        Status::Yellow => ("Data missing", egui::Color32::from_rgb(200, 160, 0)),
        Status::Red => ("Error", egui::Color32::from_rgb(200, 40, 40)),
    }
}

/// The full page name of a start page (PLC-055): its structure identifiers, chosen among the
/// project's or typed, and its name.
fn start_page_window(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut GenerateDialog) {
    let Some((k, mut page)) = d.editing_start.take() else {
        return;
    };
    let mut done = None;
    egui::Window::new(i.tr("Start page"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            let syntax = state.page_structure.syntax.clone();
            if let Some(block) = crate::app::structure_editor(
                ui,
                i,
                &mut page.structure,
                &syntax,
                &mut state.picked_identifier,
            ) {
                state.identifier_picker = Some(crate::filter_ui::IdentifierPicker::new(block));
            }
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Page name"));
                ui.text_edit_singleline(&mut page.name).labelled_by(l.id);
            });
            let full = seized_core::page::full_name_for(
                &page.name,
                &page.structure,
                &state.page_structure,
            );
            match &full {
                Ok(name) => ui.weak(format!("{}: {name}", i.tr("Full page name"))),
                Err(e) => ui.colored_label(ui.visuals().error_fg_color, e.to_string()),
            };
            ui.separator();
            done = crate::app::ok_cancel(ui, i, "OK").filter(|ok| !ok || full.is_ok());
        });
    match done {
        Some(true) => d.start[k] = page,
        Some(false) => {}
        None => d.editing_start = Some((k, page)),
    }
}

/// The dialog; returns true when it closes.
pub fn generate_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut GenerateDialog,
) -> bool {
    ui.horizontal(|ui| {
        if ui.button(i.tr("New")).clicked() {
            state.add_plc_generation_devices(d);
        }
        let any = !d.selected.is_empty();
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            let keep: Vec<Row> = d
                .rows
                .iter()
                .enumerate()
                .filter(|(k, _)| !d.selected.contains(k))
                .map(|(_, r)| r.clone())
                .collect();
            d.rows = keep;
            d.selected.clear();
        }
        if ui.button(i.tr("Calculate pages")).clicked() {
            d.error = state.calculate_plc_pages(d).err();
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Show messages")))
            .clicked()
        {
            d.show_messages = true;
        }
        if ui
            .add_enabled(
                d.selected.len() == 1,
                egui::Button::new(i.tr("Properties (global)")),
            )
            .clicked()
        {
            state.edit_plc_generation_device(d, d.selected[0]);
        }
        if ui.button(i.tr("Clean up variables")).clicked() {
            d.clean_up_variables();
        }
        if ui.button(i.tr("Export")).clicked()
            && let Some(path) = state.picker.save_file(
                &state.projects_dir,
                "plc_generation.toml",
                crate::picker::FileKind::PlcGeneration,
            )
        {
            d.error = AppState::export_plc_generation(d, &path).err();
        }
        if ui.button(i.tr("Import")).clicked()
            && let Some(path) = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::PlcGeneration)
        {
            d.error = match state.import_plc_generation(d, &path) {
                Ok(0) => None,
                Ok(n) => Some(format!(
                    "{} {n}",
                    i.tr("Devices of the configuration no longer in the project:")
                )),
                Err(e) => Some(e),
            };
        }
    });
    // PLC-054: Assign value set fills all variables of the selected rows at once.
    let sets = d.value_sets();
    if !sets.is_empty() {
        ui.horizontal(|ui| {
            egui::ComboBox::from_label(i.tr("Value set"))
                .selected_text(d.value_set.clone())
                .show_ui(ui, |ui| {
                    for set in &sets {
                        ui.selectable_value(&mut d.value_set, set.clone(), set);
                    }
                });
            if ui
                .add_enabled(
                    !d.value_set.is_empty(),
                    egui::Button::new(i.tr("Assign value set")),
                )
                .clicked()
            {
                let set = d.value_set.clone();
                d.error = d.assign_value_set(&set).err();
            }
        });
    }
    let mut changed = false;
    ui.horizontal(|ui| {
        for (k, label) in [
            "Generate single-line",
            "Generate multi-line",
            "Generate overviews",
            "Generate rack overviews",
        ]
        .iter()
        .enumerate()
        {
            changed |= ui.checkbox(&mut d.wanted[k], i.tr(label)).changed();
        }
    });
    ui.horizontal(|ui| {
        for (k, label) in [
            "Start page single-line",
            "Start page multi-line",
            "Start page overview",
            "Start page rack overview",
        ]
        .iter()
        .enumerate()
        {
            let l = ui.label(i.tr(label));
            ui.add_enabled(
                d.wanted[k],
                egui::TextEdit::singleline(&mut d.start[k].name).desired_width(60.0),
            )
            .labelled_by(l.id);
            // PLC-055: the structure identifiers too.
            if ui
                .add_enabled(d.wanted[k], egui::Button::new("…"))
                .on_hover_text(format!("{}: {}", i.tr(label), i.tr("Full page name")))
                .clicked()
            {
                d.editing_start = Some((k, d.start[k].clone()));
            }
        }
    });
    // PLC-051: the rack overviews' interruption macro.
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Interruption macro"));
        ui.add_enabled(
            d.wanted[3],
            egui::TextEdit::singleline(&mut d.interruption).desired_width(260.0),
        )
        .labelled_by(l.id)
        .on_hover_text(i.tr("Variant E ends a full rack overview page, variant F begins the next"));
        if ui
            .add_enabled(d.wanted[3], egui::Button::new(i.tr("…")))
            .clicked()
            && let Some(f) = state
                .picker
                .open_file(&state.macros_dir, crate::picker::FileKind::Macro)
        {
            d.interruption = f.display().to_string();
        }
    });
    ui.separator();
    let wanted = d.wanted();
    egui::ScrollArea::both().max_height(320.0).show(ui, |ui| {
        egui::Grid::new("plc_generation")
            .striped(true)
            .show(ui, |ui| {
                for h in [
                    "Objects",
                    "Macro file",
                    "Status",
                    "Function text",
                    "Page single-line",
                    "Page multi-line",
                    "Page overview",
                    "Page rack overview",
                ] {
                    ui.strong(i.tr(h));
                }
                for v in &d.variables {
                    ui.strong(v);
                }
                ui.end_row();
                for (k, r) in d.rows.iter_mut().enumerate() {
                    let sel = d.selected.contains(&k);
                    if ui.selectable_label(sel, &r.dt).clicked() {
                        if ui.input(|inp| inp.modifiers.command) {
                            if sel {
                                d.selected.retain(|x| *x != k);
                            } else {
                                d.selected.push(k);
                            }
                        } else {
                            d.selected = vec![k];
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add(egui::TextEdit::singleline(&mut r.file).desired_width(220.0))
                            .changed()
                        {
                            changed = true;
                        }
                        if ui.button("…").clicked()
                            && let Some(f) = state
                                .picker
                                .open_file(&state.macros_dir, crate::picker::FileKind::Macro)
                        {
                            r.file = f.display().to_string();
                            changed = true;
                        }
                    });
                    if changed {
                        refresh(r, &wanted);
                    }
                    let (text, color) = status_label(r.status);
                    ui.colored_label(color, i.tr(text));
                    ui.label(&r.function_text);
                    for p in &r.pages {
                        ui.label(p);
                    }
                    for v in &d.variables {
                        let value = r.values.entry(v.clone()).or_default();
                        ui.add(egui::TextEdit::singleline(value).desired_width(60.0));
                    }
                    ui.end_row();
                }
            });
    });
    if changed {
        for r in &mut d.rows {
            refresh(r, &wanted);
        }
        d.add_variables();
    }
    // PLC-051: the wiring macros of the first selected row's points.
    if let Some(k) = d.selected.first().copied()
        && let Some(r) = d.rows.get_mut(k)
    {
        let points: Vec<String> = state
            .session()
            .map(|s| {
                let c = state.completion();
                pg::functions(&s.doc, r.card, &c)
                    .into_iter()
                    .filter_map(|f| s.doc.get(f))
                    .filter(|o| seized_core::plc::is_point(o))
                    .filter_map(|o| {
                        o.props
                            .get(seized_core::symbol::POINT_DESIGNATION, 1)
                            .and_then(Value::as_text)
                            .map(|d| d.trim().to_string())
                    })
                    .filter(|d| !d.is_empty())
                    .collect()
            })
            .unwrap_or_default();
        let mut points = points;
        points.dedup();
        if !points.is_empty() {
            ui.separator();
            ui.strong(format!("{} {}", i.tr("Wiring macros of"), r.dt));
            egui::Grid::new("plc_generation_wiring").show(ui, |ui| {
                for p in &points {
                    ui.label(p);
                    let file = r.wiring.entry(p.clone()).or_default();
                    ui.add(egui::TextEdit::singleline(file).desired_width(260.0));
                    if ui.button("…").clicked()
                        && let Some(f) = state
                            .picker
                            .open_file(&state.macros_dir, crate::picker::FileKind::Macro)
                    {
                        *file = f.display().to_string();
                    }
                    ui.end_row();
                }
            });
            r.wiring.retain(|_, f| !f.trim().is_empty());
        }
    }
    if d.show_messages {
        ui.separator();
        ui.strong(i.tr("Macro assignment messages"));
        egui::Grid::new("plc_generation_messages").show(ui, |ui| {
            for h in ["Object", "Representation type", "Message text"] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for k in &d.selected {
                let Some(r) = d.rows.get(*k) else { continue };
                for m in &r.messages {
                    ui.label(&m.object);
                    ui.label(m.representation.map_or("", |r| i.tr(r.label())));
                    ui.label(i.tr(&m.text));
                    ui.end_row();
                }
            }
        });
    }
    crate::backstage::show_error(ui, &d.error);
    if d.editing_start.is_some() {
        // Its Enter and Escape are not this dialog's.
        start_page_window(state, ui.ctx(), i, d);
        return false;
    }
    match crate::app::ok_cancel(ui, i, "Generate") {
        Some(true) => match state.generate_plc_schematic(d) {
            Ok(g) => {
                state.status = format!(
                    "{} {} / {} {}",
                    i.tr("Pages generated:"),
                    g.pages.len(),
                    i.tr("messages:"),
                    g.messages.len()
                );
                if let Some(p) = g.pages.first() {
                    state.open_page(*p);
                }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_core::command::Change;
    use seized_core::identifier::Block;
    use seized_core::object::Object;

    const DI: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_di";

    /// A PLC function of `definition`, DT `dt`, designation `d`, under `parent` (at `at`
    /// on a page, else unplaced).
    fn plc(definition: &str, dt: &str, d: &str, parent: ObjectId, at: Option<Point>) -> Object {
        let mut o = Object::new(seized_core::function::CLASS);
        o.parent = Some(parent);
        o.props.insert_raw(
            seized_core::function::DEFINITION_KEY,
            0,
            Value::Text(definition.into()),
        );
        o.props
            .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
        if !d.is_empty() {
            o.props.insert_raw(
                seized_core::symbol::POINT_DESIGNATION,
                1,
                Value::Text(d.into()),
            );
        }
        if definition == seized_core::plc::BOX_DEFINITION {
            o.props
                .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(true));
        }
        if let Some(p) = at {
            o.props.insert_raw(
                seized_core::graphics::GEOMETRY_KEY,
                0,
                Value::Shape(seized_geom::Shape::Point { at: p }),
            );
        }
        o
    }

    #[test]
    fn two_cards_generate_pages_and_a_card_without_the_variant_a_message() {
        // T6.10 AC (PLC-050): two unplaced cards with a multi-line macro generate multi-line
        // pages in one run, the macro placed again until every point is placed, a second
        // insertion on a new page (PLC-051); PLC-055 AC: a card whose macro lacks the
        // multi-line variant lists one message naming it and multi-line. One undo step.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let src = s
            .create_page("90", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(src);
        let objs = vec![
            plc(
                seized_core::plc::BOX_DEFINITION,
                "M",
                "",
                src,
                Some(Point::new(20.0, 200.0)),
            ),
            plc(DI, "M", "1", src, Some(Point::new(40.0, 200.0))),
            plc(DI, "M", "2", src, Some(Point::new(60.0, 200.0))),
        ];
        let mut ids: Vec<ObjectId> = objs.iter().map(|o| o.id).collect();
        // PLC-051: a placeholder binding the box's function text to variable Slot.
        let mut data = seized_core::placeholder::Data::default();
        data.bind(
            ids[0],
            seized_core::function::FUNCTION_TEXT_KEY,
            0,
            "Card <Slot>",
        )
        .unwrap();
        data.sets.push(seized_core::placeholder::ValueSet {
            name: "S1".into(),
            values: [("Slot".to_string(), "3".to_string())].into(),
        });
        let (ph, mut ph_change) =
            seized_core::placeholder::new(src, Point::new(10.0, 220.0), "Card", &data);
        // MAC-022: removed once generation has written its values through it.
        if let Change::Insert(o) = &mut ph_change {
            o.props.insert_raw(
                seized_core::placeholder::REMOVE_AFTER_GENERATION_KEY,
                0,
                Value::Bool(true),
            );
        }
        ids.push(ph);
        let mut changes: Vec<Change> = objs.into_iter().map(Change::Insert).collect();
        changes.push(ph_change);
        s.commit_on_page(src, "m".into(), changes).unwrap();
        let dir = tmp.path().join("macros");
        for (name, letter, rep) in [
            ("Card", 'A', Representation::MultiLine),
            ("Card", 'B', Representation::Overview),
            ("Single", 'A', Representation::SingleLine),
        ] {
            s.element_selection.page = Some(src);
            s.element_selection.ids = ids.iter().copied().collect();
            s.ask_save_macro().unwrap();
            let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
                panic!()
            };
            m.name = name.into();
            m.letter = letter;
            m.dir = dir.display().to_string();
            m.representation = rep.code();
            s.save_macro(&m, false).unwrap();
        }
        // PLC-051: a wiring macro, one line, for A1's point 1.
        let (line, c) = seized_core::graphics::new_element(
            src,
            seized_geom::Shape::Line {
                a: Point::new(0.0, 0.0),
                b: Point::new(0.0, -8.0),
            },
        );
        s.commit_on_page(src, "w".into(), vec![c]).unwrap();
        s.element_selection.page = Some(src);
        s.element_selection.ids = [line].into_iter().collect();
        s.ask_save_macro().unwrap();
        let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
            panic!()
        };
        m.name = "Wire".into();
        m.dir = dir.display().to_string();
        m.representation = Representation::MultiLine.code();
        s.save_macro(&m, false).unwrap();
        s.delete_pages(&[src]).unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut cards = Vec::new();
        let mut c = Vec::new();
        for dt in ["A1", "A2", "A3"] {
            let b = plc(seized_core::plc::BOX_DEFINITION, dt, "", root, None);
            cards.push(b.id);
            c.push(Change::Insert(b));
            for d in ["1", "2", "3", "4"] {
                c.push(Change::Insert(plc(DI, dt, d, root, None)));
            }
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("cards", c)
            .unwrap();
        let undo_before = s.session().unwrap().history.undo_labels().count();
        let pages_before =
            seized_core::page::pages(&s.session().unwrap().doc, &s.page_structure).len();
        s.element_selection.ids.clear();
        s.plc_nav.selected = cards.clone();
        reg.execute(
            &mut s,
            "data.plc_generate_schematic",
            &mut ActionContext::new(),
        )
        .unwrap();
        let Some(Dialog::GeneratePlc(mut d)) = s.dialog.take() else {
            panic!("the dialog opens")
        };
        assert_eq!(d.rows.len(), 3);
        for (r, file) in d.rows.iter_mut().zip(["Card", "Card", "Single"]) {
            r.file = dir.join(format!("{file}.sschwm")).display().to_string();
            refresh(r, &[Kind::MultiLine]);
        }
        assert_ne!(d.rows[0].status, Status::Red);
        assert_eq!(d.rows[2].status, Status::Red);
        assert_eq!(d.rows[2].messages.len(), 1);
        assert!(d.rows[2].messages[0].object.ends_with("A3"));
        assert!(d.rows[2].messages[0].text.contains("Multi-line"));
        d.start[1].name = "10".into();
        // PLC-055: the start page's structure identifiers.
        let function = |p: &mut StartPage| {
            p.structure
                .iter_mut()
                .find(|(b, _)| *b == Block::FunctionDesignation)
                .unwrap()
                .1 = "G1".into()
        };
        function(&mut d.start[1]);
        s.calculate_plc_pages(&mut d).unwrap();
        assert_eq!(d.rows[0].pages[1], "=G1/10");
        assert_eq!(d.rows[1].pages[1], "=G1/11");
        assert_eq!(d.rows[2].pages[1], "", "red rows get no page");
        // PLC-051: the macro's variable is a column; A1 gets a value, A2 none.
        d.add_variables();
        assert_eq!(d.variables, ["Slot"]);
        d.rows[0].values.insert("Slot".into(), "7".into());
        d.rows[0]
            .wiring
            .insert("1".into(), dir.join("Wire.sschwm").display().to_string());
        // PLC-050: the I/O overviews too, after the multi-line pages.
        d.wanted[2] = true;
        d.start[2].name = "50".into();
        let wanted = d.wanted();
        for r in &mut d.rows {
            refresh(r, &wanted);
        }
        let g = s.generate_plc_schematic(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let completion = s.completion();
        let overview = |doc: &seized_core::object::Document, card: ObjectId| -> Vec<ObjectId> {
            pg::functions(doc, card, &completion)
                .into_iter()
                .filter(|f| {
                    seized_core::function::Function(doc.get(*f).unwrap()).representation()
                        == Representation::Overview
                })
                .collect()
        };
        // Each card: two insertions of two points, the second on a new page; A2 starts
        // on A1's last page while it fits.
        assert_eq!(
            g.pages.len(),
            4,
            "A1: two pages; A2: on A1's second, then one more; one overview page for both"
        );
        let names: Vec<String> = g
            .pages
            .iter()
            .map(|p| {
                seized_core::page::PageRef(doc.get(*p).unwrap())
                    .name()
                    .to_string()
            })
            .collect();
        assert_eq!(names, ["10", "11", "12", "50"]);
        for (p, function) in g.pages.iter().zip(["G1", "G1", "G1", ""]) {
            let page = doc.get(*p).unwrap();
            assert_eq!(page.text(Block::FunctionDesignation.key()), function);
        }
        // PLC-050, PLC-054: a fresh dialog has the pages and the wiring macro back.
        let fresh = s.plc_generation_dialog(cards.clone());
        assert_eq!(fresh.rows[0].pages, ["", "=G1/10", "/50", ""]);
        assert_eq!(fresh.rows[0].wiring, d.rows[0].wiring);
        assert!(fresh.rows[1].wiring.is_empty());
        // PLC-051: A1's value went through the placeholder onto its own (paired) box.
        let text = |id: ObjectId| {
            doc.get(id)
                .and_then(|o| o.get(seized_core::function::FUNCTION_TEXT_KEY))
                .and_then(Value::as_ml)
                .and_then(|m| m.get_exact(&seized_core::value::Lang::new("en")))
                .unwrap_or("")
                .to_string()
        };
        assert_eq!(text(cards[0]), "Card 7");
        assert_eq!(text(cards[1]), "", "A2 without a value is left alone");
        // MAC-022 acceptance: with remove-after-generation set, no generated page keeps
        // the placeholder.
        assert!(
            g.pages
                .iter()
                .all(|p| !doc.children(*p).any(seized_core::placeholder::is)),
            "the placeholders are gone"
        );
        // PLC-051: A1's wiring macro beside its point 1, recorded on the page.
        let wired: Vec<&ObjectId> = g
            .pages
            .iter()
            .filter(|p| !doc.get(**p).unwrap().text(pg::WIRING_KEY).is_empty())
            .collect();
        assert_eq!(wired.len(), 1);
        let records = pg::wiring_of(doc.get(*wired[0]).unwrap());
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].card, cards[0].to_string());
        assert!(doc.children(*wired[0]).any(|o| {
            o.class == seized_core::props::class::GRAPHICAL_ELEMENT
                && o.text(seized_core::macros::INSTANCE_KEY) == records[0].instance
        }));
        assert!(
            g.messages.iter().all(|m| !m.object.contains("A1")),
            "{:?}",
            g.messages
        );
        // PLC-051: one I/O overview per card, with the card's DT and no main function.
        for card in &cards[..2] {
            let o = overview(doc, *card);
            assert_eq!(o.len(), 3);
            assert!(o.iter().all(|f| {
                let f = doc.get(*f).unwrap();
                f.parent == Some(g.pages[3]) && !seized_core::function::Function(f).is_main()
            }));
        }
        assert_eq!(
            pg::generated(doc.get(g.pages[3]).unwrap()),
            Some(Kind::Overview)
        );
        for card in &cards[..2] {
            let dev: Vec<ObjectId> = pg::functions(doc, *card, &s.completion())
                .into_iter()
                .filter(|f| {
                    seized_core::function::Function(doc.get(*f).unwrap()).representation()
                        == Representation::MultiLine
                })
                .collect();
            // The four points and the box, plus the box of the second insertion, which
            // joins the device (PLC-052 AC: still exactly one main function, the
            // overview's none).
            assert_eq!(dev.len(), 6);
            assert_eq!(
                dev.iter()
                    .filter(|f| seized_core::function::Function(doc.get(**f).unwrap()).is_main())
                    .count(),
                1
            );
            for f in dev {
                assert!(
                    seized_core::function::Function(doc.get(f).unwrap()).is_placed(doc),
                    "every function of the card placed"
                );
            }
        }
        assert!(
            pg::functions(doc, cards[2], &s.completion())
                .iter()
                .all(|f| !seized_core::function::Function(doc.get(*f).unwrap()).is_placed(doc)),
            "A3 is skipped"
        );
        assert!(g.messages.iter().any(|m| m.object.ends_with("A3")));
        for p in &g.pages[..3] {
            assert_eq!(pg::generated(doc.get(*p).unwrap()), Some(Kind::MultiLine));
        }
        assert_eq!(
            s.session().unwrap().history.undo_labels().count(),
            undo_before + 1,
            "one undo step"
        );
        // Regeneration gives the pages up and makes them again.
        let g2 = s.generate_plc_schematic(&d).unwrap();
        assert_eq!(g2.pages.len(), g.pages.len());
        let doc = &s.session().unwrap().doc;
        for card in &cards[..2] {
            assert_eq!(
                overview(doc, *card).len(),
                3,
                "the overview drawn anew, not twice"
            );
        }
        let n = seized_core::page::pages(&s.session().unwrap().doc, &s.page_structure).len();
        assert_eq!(n, pages_before + g.pages.len(), "no pages left behind");
        // PLC-054: Assign value set fills the selected rows' variables from the macro's set;
        // Clean up variables keeps the used columns, sorted.
        d.selected = vec![1];
        assert_eq!(d.value_sets(), ["S1"]);
        assert_eq!(d.assign_value_set("S1").unwrap(), 1);
        assert_eq!(d.rows[1].values.get("Slot").map(String::as_str), Some("3"));
        d.variables.push("Unused".into());
        d.clean_up_variables();
        assert_eq!(d.variables, ["Slot"]);
        // PLC-053: Export and Import resume the configuration.
        let file = tmp.path().join("gen.toml");
        AppState::export_plc_generation(&d, &file).unwrap();
        let mut fresh = d.clone();
        fresh.rows.clear();
        fresh.variables.clear();
        fresh.wanted = [false; 4];
        assert_eq!(s.import_plc_generation(&mut fresh, &file).unwrap(), 0);
        assert_eq!(fresh.wanted, d.wanted);
        assert_eq!(fresh.variables, ["Slot"]);
        assert_eq!(fresh.rows.len(), 3);
        assert_eq!(
            fresh.rows[1].values.get("Slot").map(String::as_str),
            Some("3")
        );
        assert_eq!(fresh.rows[0].file, d.rows[0].file);
        assert_eq!(fresh.rows[0].wiring, d.rows[0].wiring);
        // Undo takes the whole run back.
        s.undo(1).unwrap();
        let doc = &s.session().unwrap().doc;
        for card in &cards[..2] {
            for f in pg::functions(doc, *card, &s.completion()) {
                assert!(seized_core::function::Function(doc.get(f).unwrap()).is_placed(doc));
            }
        }
    }

    #[test]
    fn rack_overviews_go_rack_by_rack_and_a_partly_listed_rack_is_left_out() {
        // PLC-051: the rack first, then its cards by position, side by side while they fit
        // (150 mm macros: two on a 420 mm sheet), on pages of the rack's own; a rack with a
        // card not listed is left out with a message, the rest generated.
        use seized_core::plc;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let src = s
            .create_page("90", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(src);
        let b = plc(
            plc::BOX_DEFINITION,
            "M",
            "",
            src,
            Some(Point::new(0.0, 0.0)),
        );
        let (line, l) = seized_core::graphics::new_element(
            src,
            seized_geom::Shape::Line {
                a: Point::new(0.0, 0.0),
                b: Point::new(150.0, 0.0),
            },
        );
        let ids = [b.id, line];
        s.commit_on_page(src, "m".into(), vec![Change::Insert(b), l])
            .unwrap();
        let dir = tmp.path().join("macros");
        for (letter, rep) in [
            ('A', Representation::MultiLine),
            ('E', Representation::Overview),
        ] {
            s.element_selection.page = Some(src);
            s.element_selection.ids = ids.iter().copied().collect();
            s.ask_save_macro().unwrap();
            let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
                panic!()
            };
            m.name = "Rack".into();
            m.letter = letter;
            m.dir = dir.display().to_string();
            m.representation = rep.code();
            m.handle = Point::new(0.0, 0.0);
            s.save_macro(&m, false).unwrap();
        }
        // PLC-051: an interruption macro, variant E the interruption, F the continuation,
        // each a line where the sheet ends.
        let (mark, c) = seized_core::graphics::new_element(
            src,
            seized_geom::Shape::Line {
                a: Point::new(400.0, 10.0),
                b: Point::new(410.0, 10.0),
            },
        );
        s.commit_on_page(src, "mark".into(), vec![c]).unwrap();
        for letter in ['E', 'F'] {
            s.element_selection.page = Some(src);
            s.element_selection.ids = [mark].into_iter().collect();
            s.ask_save_macro().unwrap();
            let Some(Dialog::SaveMacro(mut m)) = s.dialog.take() else {
                panic!()
            };
            m.name = "Break".into();
            m.letter = letter;
            m.dir = dir.display().to_string();
            m.representation = Representation::Overview.code();
            m.handle = Point::new(0.0, 0.0);
            s.save_macro(&m, false).unwrap();
        }
        s.delete_pages(&[src]).unwrap();
        let root = s.project.as_ref().unwrap().root;
        let t = |v: &str| Value::Text(v.into());
        let mut boxes = Vec::new();
        let mut c = Vec::new();
        for (dt, rack, on, pos) in [
            ("R", "R1", "", ""),
            ("A2", "", "R1", "2"),
            ("A1", "", "R1", "1"),
            ("S", "R2", "", ""),
            ("B1", "", "R2", "1"),
        ] {
            let mut o = plc(plc::BOX_DEFINITION, dt, "", root, None);
            for (k, v) in [
                (plc::RACK_KEY, rack),
                (plc::ON_RACK_KEY, on),
                (plc::POSITION_KEY, pos),
                (plc::STATION_KEY, "ST"),
            ] {
                if !v.is_empty() {
                    o.props.insert_raw(k, 0, t(v));
                }
            }
            boxes.push(o.id);
            c.push(Change::Insert(o));
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("racks", c)
            .unwrap();
        // All but S, the rack of B1.
        s.plc_nav.selected = vec![boxes[0], boxes[1], boxes[2], boxes[4]];
        s.ask_generate_plc_schematic().unwrap();
        let Some(Dialog::GeneratePlc(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.wanted = [false, false, false, true];
        d.start[3].name = "70".into();
        let file = dir.join("Rack.sschwm").display().to_string();
        let wanted = d.wanted();
        for r in &mut d.rows {
            r.file = file.clone();
            refresh(r, &wanted);
        }
        assert!(d.rows.iter().all(|r| r.status != Status::Red));
        d.interruption = dir.join("Break.sschwm").display().to_string();
        let g = s.generate_plc_schematic(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(g.pages.len(), 2, "R1's three macros: two pages");
        // PLC-051 acceptance: the full page ends with the interruption, the next begins with
        // the continuation, each at its original position.
        let marks = |page: ObjectId| {
            doc.children(page)
                .filter(|o| {
                    matches!(
                        seized_core::graphics::shape_of(o),
                        Some(seized_geom::Shape::Line { a, .. }) if (a.x - 400.0).abs() < 1e-6
                    )
                })
                .count()
        };
        assert_eq!((marks(g.pages[0]), marks(g.pages[1])), (1, 1));
        let on = |page: ObjectId| -> Vec<String> {
            let mut v: Vec<(i64, String)> = doc
                .children(page)
                .filter(|o| plc::is_box(o))
                .map(|o| {
                    let at = seized_core::component::insertion_point(o).unwrap();
                    (
                        (at.x * 10.0) as i64,
                        o.text(Block::Device.key()).to_string(),
                    )
                })
                .collect();
            v.sort();
            v.into_iter().map(|(_, dt)| dt).collect()
        };
        assert_eq!(
            on(g.pages[0]),
            ["R", "A1"],
            "the rack first, then by position"
        );
        assert_eq!(on(g.pages[1]), ["A2"]);
        assert!(
            g.pages
                .iter()
                .all(|p| pg::generated(doc.get(*p).unwrap()) == Some(Kind::Rack))
        );
        assert!(
            g.messages
                .iter()
                .any(|m| m.object == "R2" && m.representation == Some(Kind::Rack)),
            "{:?}",
            g.messages
        );
        // Rack overviews do not count as I/O overviews: those are still drawn.
        d.wanted = [false, false, true, false];
        d.start[2].name = "80".into();
        let wanted = d.wanted();
        for r in &mut d.rows {
            refresh(r, &wanted);
        }
        let g2 = s.generate_plc_schematic(&d).unwrap();
        assert_eq!(g2.pages.len(), 2, "the four I/O overviews, two per page");
    }

    #[test]
    fn page_names_count_on() {
        assert_eq!(next_name("1"), "2");
        assert_eq!(next_name("09"), "10");
        assert_eq!(next_name("A9"), "A10");
        assert_eq!(next_name("A"), "A.1");
    }
}
