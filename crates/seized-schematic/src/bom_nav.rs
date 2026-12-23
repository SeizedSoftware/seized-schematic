//! The bill of materials navigator (T5.26, ADR-0068; spec PDAT-023 to PDAT-031): the
//! project's parts data read anew every frame from `seized_core::bom`, as a device-oriented
//! list or a part-oriented tree, edited centrally.

use eframe::egui;
use seized_core::bom::{self, Entry, Include, Numbering};
use seized_core::command::Change;
use seized_core::object::ObjectId;
use seized_core::part_reference as pr;
use seized_core::value::Value;

use crate::filter_ui::NavList;
use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::state::{AppState, Dialog};

/// How the navigator shows the entries (PDAT-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum View {
    /// Device-oriented: every entry.
    #[default]
    List,
    /// Part-oriented: entries with a part, under their part number.
    ByPart,
    ByManufacturer,
    BySupplier,
    /// Under their bill-of-materials group (PDAT-024).
    ByGroup,
}

impl View {
    const ALL: [View; 5] = [
        View::List,
        View::ByPart,
        View::ByManufacturer,
        View::BySupplier,
        View::ByGroup,
    ];

    fn label(self) -> &'static str {
        match self {
            View::List => "List",
            View::ByPart => "Part number",
            View::ByManufacturer => "Manufacturer",
            View::BySupplier => "Supplier",
            View::ByGroup => "Bill of materials group",
        }
    }
}

/// The command form the navigator shows under its list.
#[derive(Debug, Clone, PartialEq)]
pub enum Form {
    /// Add a part to the selected devices (PDAT-027).
    AddPart { number: String, variant: String },
    /// Add a project part (PDAT-027).
    ProjectPart {
        number: String,
        variant: String,
        quantity: i64,
    },
    /// Exchange the selected entries' part (PDAT-028).
    Exchange { number: String, variant: String },
    /// Edit the selected unplaced entries (PDAT-026): their part number, and their other
    /// properties in the grid below.
    Edit { number: String, variant: String },
    /// Set the selected entries' quantity (PDAT-023).
    Quantity(i64),
    /// Renumber item numbers of the selection, or of all without one (PDAT-031).
    Renumber(Numbering),
}

/// The bill of materials navigator's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BomNav {
    /// The selected entries, by [`key`].
    pub selected: Vec<ObjectId>,
    pub find: String,
    pub view: View,
    /// The list's sorting.
    pub mode: crate::nav_commands::ListMode,
    pub form: Option<Form>,
    /// The part chooser of the open form (FUN-036), with its compare (PART-032).
    pub chooser: Option<Box<PartsEditor>>,
    /// The tree node to open once (PDAT-023: Select in tree).
    pub reveal: Option<String>,
    pub error: Option<String>,
    /// Only devices a check message is about (NEWS-003: "check run messages available").
    pub faulty_only: bool,
}

/// Whether `file` is a workbook by its extension (SYS-008: XLSX, else CSV).
fn is_xlsx(file: &std::path::Path) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("xlsx"))
}

/// An entry's identity: its first part reference, else its device.
pub fn key(e: &Entry) -> Option<ObjectId> {
    e.references.first().copied().or(e.device)
}

impl AppState {
    /// The bill of materials as the project's settings choose it (PDAT-029).
    pub fn bom_entries(&self) -> Vec<Entry> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        bom::entries(
            &s.doc,
            &self.completion(),
            &Include::from_settings(&self.settings),
        )
    }

    /// The entries the navigator shows: those passing its active filter (PDAT-023).
    pub fn bom_shown(&self) -> Vec<Entry> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let Some(filter) = self.nav_filters[&NavList::Bom].filter() else {
            return self.bom_entries();
        };
        let fmt = self.display_format();
        self.bom_entries()
            .into_iter()
            .filter(|e| filter.matches(&bom::tested(&s.doc, e), &fmt))
            .collect()
    }

    /// The part placements of the entries' parts by reference (PDAT-026).
    fn bom_placements(&self) -> std::collections::HashMap<ObjectId, Vec<ObjectId>> {
        self.panel_layout_rows()
            .into_iter()
            .filter(|r| !r.placements.is_empty())
            .map(|r| (r.reference, r.placements))
            .collect()
    }

    /// Edits the entries of `keys` (PDAT-026): the placements of those placed on a mounting
    /// panel in their dialog, several together; unplaced ones and project parts in the
    /// navigator's form, which starts with the uppermost one's part.
    pub fn bom_edit(&mut self, keys: &[ObjectId]) -> Result<(), String> {
        let entries = self.bom_selected(keys);
        let placements = self.bom_placements();
        let placed: Vec<ObjectId> = entries
            .iter()
            .flat_map(|e| &e.references)
            .filter_map(|r| placements.get(r))
            .flatten()
            .copied()
            .collect();
        match placed[..] {
            [] => {}
            [one] => {
                self.open_component(one);
                return Ok(());
            }
            _ => return self.edit_properties(placed),
        }
        let first = entries.first().ok_or("The entry is gone")?;
        self.bom_nav.form = Some(Form::Edit {
            number: first.number.clone(),
            variant: first.variant.clone(),
        });
        self.bom_nav.chooser = None;
        self.bom_nav.error = None;
        Ok(())
    }

    /// The entries of `keys`, in the bill of materials' order.
    fn bom_selected(&self, keys: &[ObjectId]) -> Vec<Entry> {
        self.bom_entries()
            .into_iter()
            .filter(|e| key(e).is_some_and(|k| keys.contains(&k)))
            .collect()
    }

    /// The devices (main functions) of the entries of `keys`, once each: not project parts
    /// or connections (PDAT-028: device commands act on the whole device).
    fn bom_devices(&self, keys: &[ObjectId]) -> Vec<ObjectId> {
        let mut out: Vec<ObjectId> = Vec::new();
        for e in self.bom_selected(keys) {
            if e.project_part || e.category == bom::Category::Connection {
                continue;
            }
            if let Some(d) = e.device.map(|d| self.device_main(d))
                && !out.contains(&d)
            {
                out.push(d);
            }
        }
        out
    }

    /// The parts (number, variant) of the entries of `keys`, all entries without any, once
    /// each.
    fn bom_parts(&self, keys: &[ObjectId]) -> Vec<(String, String)> {
        let entries = if keys.is_empty() {
            self.bom_entries()
        } else {
            self.bom_selected(keys)
        };
        let mut out: Vec<(String, String)> = Vec::new();
        for e in entries.into_iter().filter(|e| !e.number.is_empty()) {
            let p = (e.number, e.variant);
            if !out.contains(&p) {
                out.push(p);
            }
        }
        out
    }

    /// Exchange part's preselection for the entries of `keys` (PDAT-028): the replacement
    /// part number of the first one's part, when it is discontinued.
    pub fn bom_replacement(&self, keys: &[ObjectId]) -> Option<String> {
        let doc = &self.session()?.doc;
        let e = self.bom_selected(keys).into_iter().next()?;
        pr::stored(doc, &e.number, &e.variant).and_then(bom::replacement)
    }

    /// Place device (PDAT-028): the unplaced functions of one entry's device, through the
    /// Place device options.
    pub fn bom_place(&mut self, keys: &[ObjectId]) -> Result<(), String> {
        let [device] = self.bom_devices(keys)[..] else {
            return Err("Select one device to place".into());
        };
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids: Vec<ObjectId> = seized_core::function::device_of(doc, device, &c)
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| !seized_core::function::Function(o).is_placed(doc))
            })
            .collect();
        if ids.is_empty() {
            return Err("The device is placed".into());
        }
        if self.open_pages().is_empty() {
            return Err("Open a page to place functions on".into());
        }
        // CON-022: the Place device options come first.
        self.dialog = Some(Dialog::PlaceDevice(self.place_device_dialog(ids)));
        Ok(())
    }

    /// Device selection for the devices of `keys` (PDAT-028, FUN-037): on all parts of
    /// each device; project parts and connections have none.
    pub fn bom_device_selection(&mut self, keys: &[ObjectId]) -> Result<(), String> {
        let devices = self.bom_devices(keys);
        if devices.is_empty() {
            return Err("Select the devices for device selection".into());
        }
        self.open_device_selection(&devices)
    }

    /// Update device data (PDAT-028): the parts of the devices of `keys` newer in the parts
    /// database come into the project first, then every device takes its first part's data
    /// from the project's copy. Returns the number of devices changed.
    pub fn bom_update_device_data(&mut self, keys: &[ObjectId]) -> Result<usize, String> {
        let devices = self.bom_devices(keys);
        if devices.is_empty() {
            return Err("Select the devices to update".into());
        }
        let parts = self.bom_parts(keys);
        let newer: Vec<(String, String)> = self
            .parts_sync_rows()?
            .into_iter()
            .filter(|r| r.status == seized_core::parts_sync::Status::SystemNewer)
            .map(|r| (r.number, r.variant))
            .filter(|p| parts.contains(p))
            .collect();
        if !newer.is_empty() {
            self.parts_to_project(&newer)?;
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        let mut changed = 0;
        for f in devices.iter().filter_map(|d| doc.get(*d)) {
            let Some(first) = pr::rows(doc, f.id).into_iter().next() else {
                continue;
            };
            let Some(part) = pr::stored(doc, &first.number, &first.variant) else {
                continue;
            };
            let t = pr::transfers(doc, f, part);
            if !t.is_empty() {
                changed += 1;
                changes.extend(pr::apply_transfers(f.id, &t, |_| pr::Resolution::Overwrite));
            }
        }
        if !changes.is_empty() {
            self.bom_step("Update device data", changes)?;
        }
        Ok(changed)
    }

    /// Synchronize parts data (PDAT-028): the parts of the entries of `keys`, all without
    /// any, the parts database lacks go into it. Returns how many.
    pub fn bom_synchronize(&mut self, keys: &[ObjectId]) -> Result<usize, String> {
        let parts = self.bom_parts(keys);
        self.parts_to_system(&parts)
    }

    /// Exports the bill of materials to `file` (PDAT-032, SYS-008): every part with every
    /// field, as XLSX or, by any other extension, as CSV. Returns the number of parts.
    pub fn export_bom(&self, file: &std::path::Path) -> Result<usize, String> {
        let ctx = self.derived().ok_or("no project is open")?;
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let rows = seized_core::bom_exchange::export(&ctx, root);
        let parts = rows.len() - 1;
        let bytes = if is_xlsx(file) {
            seized_io::list_file::write_xlsx(&[("Bill of materials", rows)])
        } else {
            seized_core::csv::write(&rows, ';').into_bytes()
        };
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(parts)
    }

    /// Imports the edited bill of materials `file` into the project it was exported from
    /// (PDAT-032): one step; parts the project lacks are copied from the parts database
    /// first. Returns what changed with the refused rows.
    pub fn import_bom(
        &mut self,
        file: &std::path::Path,
    ) -> Result<seized_core::bom_exchange::Import, String> {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let rows = if is_xlsx(file) {
            seized_io::list_file::read_xlsx(&bytes)?
        } else {
            seized_core::csv::parse(&String::from_utf8_lossy(&bytes))
        };
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut import = seized_core::bom_exchange::import(doc, &c, root, &rows)?;
        let mut changes = self.store_missing_parts(&import.parts)?;
        changes.append(&mut import.changes);
        if !changes.is_empty() {
            self.bom_step("Import bill of materials", changes)?;
        }
        // PDAT-032: the refused rows in the system message log, under one message.
        if !import.errors.is_empty() {
            use seized_store::system_log::{Severity, modules};
            let head = format!(
                "{} {}: {}",
                self.i18n.tr("Bill of materials import"),
                file.display(),
                import.errors.len()
            );
            let parent = self.log_message(modules::IMPORT, 1, Severity::Warning, &head, None);
            for e in &import.errors {
                self.log_message(modules::IMPORT, 2, Severity::Warning, e, parent);
            }
        }
        Ok(import)
    }

    /// Insert into list of search results (PDAT-034): the devices of `keys`.
    pub fn bom_insert_into_results(&mut self, keys: &[ObjectId]) -> Result<usize, String> {
        let ids: Vec<ObjectId> = self
            .bom_selected(keys)
            .into_iter()
            .filter_map(|e| e.device)
            .collect();
        self.insert_into_results(&ids)
    }

    /// The changes copying parts `wanted` the project lacks from the parts database into
    /// it (PART-008: a project uses its own copies).
    pub fn store_missing_parts(
        &mut self,
        wanted: &[(String, String)],
    ) -> Result<Vec<Change>, String> {
        let missing: Vec<(String, String)> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            wanted
                .iter()
                .filter(|(n, v)| pr::stored(doc, n, v).is_none())
                .cloned()
                .collect()
        };
        if missing.is_empty() {
            return Ok(Vec::new());
        }
        self.parts_database()?;
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let doc = &self.session().ok_or("no project is open")?.doc;
        pr::store_parts(doc, central, &missing)
    }

    fn bom_step(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// Adds part `number` `variant` to the devices of `keys` (PDAT-027), after their parts.
    pub fn bom_add_part(
        &mut self,
        keys: &[ObjectId],
        number: &str,
        variant: &str,
    ) -> Result<(), String> {
        let devices: Vec<ObjectId> = self
            .bom_selected(keys)
            .into_iter()
            .filter(|e| !e.project_part && e.category != bom::Category::Connection)
            .filter_map(|e| e.device)
            .collect();
        if devices.is_empty() {
            return Err("Select the devices to add the part to".into());
        }
        let mut changes = self.store_missing_parts(&[(number.into(), variant.into())])?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut done: Vec<ObjectId> = Vec::new();
        for f in devices {
            if done.contains(&f) {
                continue;
            }
            done.push(f);
            let mut rows = pr::rows(doc, f);
            rows.push(pr::Row::new(number, variant));
            changes.extend(pr::set_rows(doc, f, &rows)?);
        }
        self.bom_step("Add part", changes)
    }

    /// Adds `quantity` of part `number` `variant` to the project itself (PDAT-027).
    pub fn bom_add_project_part(
        &mut self,
        number: &str,
        variant: &str,
        quantity: i64,
    ) -> Result<(), String> {
        let mut changes = self.store_missing_parts(&[(number.into(), variant.into())])?;
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        changes.push(Change::Insert(bom::new_project_part(
            root,
            number,
            variant,
            quantity.max(1),
        )));
        self.bom_step("Add project part", changes)
    }

    /// Exchanges the part of the entries of `keys` for `number` `variant` (PDAT-028).
    pub fn bom_exchange(
        &mut self,
        keys: &[ObjectId],
        number: &str,
        variant: &str,
    ) -> Result<(), String> {
        let references: Vec<ObjectId> = self
            .bom_selected(keys)
            .into_iter()
            .flat_map(|e| e.references)
            .collect();
        if references.is_empty() {
            return Err("Select parts to exchange".into());
        }
        let mut changes = self.store_missing_parts(&[(number.into(), variant.into())])?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        changes.extend(bom::exchange(doc, &references, number, variant)?);
        self.bom_step("Exchange part", changes)
    }

    /// Sets the quantity of the entries of `keys` (PDAT-023).
    pub fn bom_set_quantity(&mut self, keys: &[ObjectId], quantity: i64) -> Result<(), String> {
        let changes: Vec<Change> = self
            .bom_selected(keys)
            .into_iter()
            .flat_map(|e| e.references)
            .map(|r| Change::set(r, pr::COUNT_KEY, Value::Int(quantity.max(1))))
            .collect();
        self.bom_step("Change quantity", changes)
    }

    /// Deletes the parts of the entries of `keys` (PDAT-026): a device's reference leaves
    /// its Parts rows, a project part goes.
    pub fn bom_delete(&mut self, keys: &[ObjectId]) -> Result<(), String> {
        let references: Vec<ObjectId> = self
            .bom_selected(keys)
            .into_iter()
            .flat_map(|e| e.references)
            .collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        // PDAT-026: a part placed in a layout cannot be deleted.
        let c = self.completion();
        if references
            .iter()
            .any(|r| seized_core::panel_layout::reference_placed(doc, &c, *r))
        {
            return Err(
                "A part placed in a panel layout cannot be deleted: delete its placement first"
                    .into(),
            );
        }
        let mut changes = Vec::new();
        let mut functions: Vec<ObjectId> = Vec::new();
        for r in references.iter().filter_map(|r| doc.get(*r)) {
            match r.parent.and_then(|p| doc.get(p)) {
                Some(f) if f.class == seized_core::function::CLASS => {
                    if !functions.contains(&f.id) {
                        functions.push(f.id);
                    }
                }
                _ => changes.push(Change::Remove(r.id)),
            }
        }
        for f in functions {
            let refs = pr::references(doc, f);
            let rows: Vec<pr::Row> = pr::rows(doc, f)
                .into_iter()
                .zip(&refs)
                .filter(|(_, r)| !references.contains(&r.id))
                .map(|(row, _)| row)
                .collect();
            changes.extend(pr::set_rows(doc, f, &rows)?);
        }
        self.bom_step("Delete part", changes)
    }

    /// Renumbers the item numbers of the entries of `keys`, all without any (PDAT-031).
    pub fn bom_renumber(&mut self, keys: &[ObjectId], n: &Numbering) -> Result<(), String> {
        let entries = if keys.is_empty() {
            self.bom_entries()
        } else {
            self.bom_selected(keys)
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let numbers = bom::item_numbers(doc, &entries, n);
        self.bom_step("Renumber item numbers", bom::renumber(&entries, &numbers))
    }
}

/// The part's property `key` an entry shows, from the project's copy of its part.
fn part_text(state: &AppState, e: &Entry, key: &str) -> String {
    state
        .session()
        .and_then(|s| pr::stored(&s.doc, &e.number, &e.variant))
        .map(|p| p.text(key).to_string())
        .unwrap_or_default()
}

/// A command from an entry's context menu, for the marked entries (or the one clicked).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Action {
    /// The double click (PDAT-026): the placements of a placed entry, else its part.
    Edit,
    GoTo,
    Properties {
        global: bool,
    },
    Place,
    DeviceSelection,
    UpdateDeviceData,
    Synchronize,
    InsertIntoResults,
    SelectInTree,
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.bom_nav.selected.clone();
    show_navigator(state, ui);
    // PDAT-023, PDAT-034, UI-040: the graphical preview shows the selection's pages with the
    // devices marked, and their parts' images.
    if state.bom_nav.selected != before {
        let entries = state.bom_selected(&state.bom_nav.selected.clone());
        state.preview_ids = entries.iter().filter_map(|e| e.device).collect();
        state.part_preview = state.parts.as_ref().map_or_else(Vec::new, |db| {
            entries
                .iter()
                .filter_map(|e| seized_core::parts::find(&db.session.doc, &e.number, &e.variant))
                .map(|p| p.id)
                .collect()
        });
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Bill of materials"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("View"));
        egui::ComboBox::from_id_salt("bom_view")
            .selected_text(i.tr(state.bom_nav.view.label()))
            .show_ui(ui, |ui| {
                for v in View::ALL {
                    ui.selectable_value(&mut state.bom_nav.view, v, i.tr(v.label()));
                }
            })
            .response
            .labelled_by(l.id);
        // PDAT-029: the settings are reachable from the navigator.
        if ui.button(i.tr("Settings…")).clicked() {
            state.settings_ui.open = true;
            state.settings_ui.search = "Bill of materials".into();
        }
    });
    // PDAT-023: the filter with its quick-input rows.
    crate::filter_ui::nav_selector(state, ui, NavList::Bom);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.bom_nav.find)
            .labelled_by(l.id);
        ui.checkbox(
            &mut state.bom_nav.faulty_only,
            i.tr("Check run messages available"),
        );
    });
    let find = state.bom_nav.find.to_lowercase();
    // NEWS-003: devices a check message is about, as using a discontinued part (011002),
    // show as faulty and can be filtered.
    let faulty = state.faulty_devices();
    let faulty_only = state.bom_nav.faulty_only;
    let entries: Vec<Entry> = state
        .bom_shown()
        .into_iter()
        .filter(|e| !faulty_only || e.device.is_some_and(|d| faulty.contains(&d)))
        .filter(|e| {
            find.is_empty()
                || e.dt.to_lowercase().contains(&find)
                || e.number.to_lowercase().contains(&find)
        })
        .collect();
    let mut clicked: Option<(ObjectId, bool)> = None;
    let mut action: Option<(Action, ObjectId)> = None;
    let mut preselect: Option<Vec<ObjectId>> = None;
    let list = state.bom_nav.view == View::List;
    let fault_tip = i.tr("Check message").to_string();
    // PDAT-034: rows of marked devices carry the revision marker badge.
    let marks: std::collections::BTreeMap<ObjectId, String> = state
        .session()
        .map(|s| {
            entries
                .iter()
                .filter_map(|e| e.device)
                .filter_map(|d| crate::nav_list::revision_tip(&s.doc, &i, d).map(|t| (d, t)))
                .collect()
        })
        .unwrap_or_default();
    // An entry's selectable text with its menu.
    let label = |ui: &mut egui::Ui,
                 e: &Entry,
                 text: String,
                 selected: &[ObjectId],
                 clicked: &mut Option<(ObjectId, bool)>,
                 action: &mut Option<(Action, ObjectId)>| {
        let Some(k) = key(e) else { return };
        let r = ui.selectable_label(selected.contains(&k), text);
        if r.clicked() {
            *clicked = Some((k, ui.input(|inp| inp.modifiers.command)));
        }
        if r.double_clicked() {
            *action = Some((Action::Edit, k));
        }
        let device = e.device.is_some();
        let of_device = device && !e.project_part && e.category != bom::Category::Connection;
        r.context_menu(|ui| {
            let mut item = |ui: &mut egui::Ui, label: &str, enabled: bool, a: Action| {
                if ui
                    .add_enabled(enabled, egui::Button::new(i.tr(label)))
                    .clicked()
                {
                    *action = Some((a, k));
                    ui.close();
                }
            };
            item(ui, "Edit part…", !e.references.is_empty(), Action::Edit);
            item(ui, "Go to (graphic)", device, Action::GoTo);
            item(
                ui,
                "Properties",
                device,
                Action::Properties { global: false },
            );
            item(
                ui,
                "Properties (global)",
                device,
                Action::Properties { global: true },
            );
            ui.separator();
            item(ui, "Place device", of_device, Action::Place);
            item(ui, "Device selection…", of_device, Action::DeviceSelection);
            item(
                ui,
                "Update device data",
                of_device,
                Action::UpdateDeviceData,
            );
            item(ui, "Synchronize parts data", true, Action::Synchronize);
            ui.separator();
            item(
                ui,
                "Insert into search results",
                device,
                Action::InsertIntoResults,
            );
            if list {
                item(
                    ui,
                    "Select in tree",
                    !e.number.is_empty(),
                    Action::SelectInTree,
                );
            }
        });
    };
    // An entry in a tree.
    let row = |ui: &mut egui::Ui,
               e: &Entry,
               selected: &[ObjectId],
               clicked: &mut Option<(ObjectId, bool)>,
               action: &mut Option<(Action, ObjectId)>| {
        let dt = if e.project_part {
            i.tr("Project part").to_string()
        } else {
            e.dt.clone()
        };
        let mut text = format!("{dt}  {}", e.number);
        if !e.variant.is_empty() {
            text.push_str(&format!(" ({})", e.variant));
        }
        if e.quantity > 0 {
            text.push_str(&format!("  × {}", e.quantity));
        }
        if !e.item_number.is_empty() {
            text.push_str(&format!("  [{}]", e.item_number));
        }
        ui.horizontal(|ui| {
            if e.device.is_some_and(|d| faulty.contains(&d)) {
                crate::icons::badge(ui, crate::icons::ui::FAULT, &fault_tip);
            }
            if let Some(tip) = e.device.and_then(|d| marks.get(&d)) {
                crate::icons::badge(ui, crate::icons::ui::REVISION, tip);
            }
            label(ui, e, text, selected, clicked, action);
        });
    };
    if list {
        let selected = state.bom_nav.selected.clone();
        list_ui(state, ui, &i, &entries, |ui, e, text| {
            label(ui, e, text, &selected, &mut clicked, &mut action);
        });
    }
    let reveal = state.bom_nav.reveal.take();
    egui::ScrollArea::vertical()
        .id_salt("bom_entries")
        .max_height(360.0)
        .show(ui, |ui| {
            let selected = state.bom_nav.selected.clone();
            if list {
                return;
            }
            // The tree: entries with a part under their node, in node order.
            let node = |e: &Entry| -> String {
                match state.bom_nav.view {
                    View::ByPart => e.number.clone(),
                    View::ByManufacturer => {
                        part_text(state, e, seized_core::parts::MANUFACTURER_KEY)
                    }
                    View::BySupplier => part_text(state, e, seized_core::parts::SUPPLIER_KEY),
                    View::ByGroup => e.group.clone(),
                    View::List => String::new(),
                }
            };
            let mut nodes: Vec<(String, Vec<&Entry>)> = Vec::new();
            for e in entries.iter().filter(|e| !e.number.is_empty()) {
                let n = node(e);
                match nodes.iter_mut().find(|(x, _)| *x == n) {
                    Some((_, v)) => v.push(e),
                    None => nodes.push((n, vec![e])),
                }
            }
            nodes.sort_by(|a, b| {
                seized_core::page::NaturalKey::new(&a.0)
                    .cmp(&seized_core::page::NaturalKey::new(&b.0))
            });
            for (n, list) in nodes {
                let title = if n.is_empty() {
                    i.tr("(none)").to_string()
                } else {
                    n.clone()
                };
                let r = egui::CollapsingHeader::new(format!("{title} ({})", list.len()))
                    .id_salt(("bom_node", &n))
                    .open(reveal.as_ref().filter(|x| **x == n).map(|_| true))
                    .show(ui, |ui| {
                        for e in &list {
                            row(ui, e, &selected, &mut clicked, &mut action);
                        }
                    });
                // PDAT-023: the list, filtered to the node's entries.
                r.header_response.context_menu(|ui| {
                    if ui.button(i.tr("List with preselection")).clicked() {
                        preselect = Some(list.iter().filter_map(|e| key(e)).collect());
                        ui.close();
                    }
                });
            }
        });
    if let Some((k, add)) = clicked {
        let sel = &mut state.bom_nav.selected;
        if add {
            if let Some(p) = sel.iter().position(|x| *x == k) {
                sel.remove(p);
            } else {
                sel.push(k);
            }
        } else {
            *sel = vec![k];
        }
    }
    if let Some(keys) = preselect {
        state.bom_nav.view = View::List;
        state.bom_nav.selected = keys;
    }
    if let Some((a, k)) = action
        && let Err(e) = run(state, a, k)
    {
        state.bom_nav.error = Some(e);
    }
    commands(state, ui, &i);
    properties(state, ui, &i);
    if let Some(e) = &state.bom_nav.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
}

/// The list's columns (PDAT-023, PDAT-026), then the configured ones.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "bom_nav_list",
    class: pr::CLASS,
    titles: &[
        "DT",
        "Part number",
        "Variant",
        "Quantity",
        "Item number",
        "Placement",
        "Representation type",
        "Project part",
    ],
};

/// The list view: a table row per entry; `first` draws its first cell.
fn list_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    entries: &[Entry],
    mut first: impl FnMut(&mut egui::Ui, &Entry, String),
) {
    let by_key: std::collections::HashMap<ObjectId, &Entry> =
        entries.iter().filter_map(|e| Some((key(e)?, e))).collect();
    let keys: Vec<ObjectId> = entries.iter().filter_map(key).collect();
    let placements = state.bom_placements();
    let placed = |e: &Entry| -> Vec<ObjectId> {
        e.references
            .iter()
            .filter_map(|r| placements.get(r))
            .flatten()
            .copied()
            .collect()
    };
    let mode = state.bom_nav.mode.clone();
    let out = {
        let (Some(s), Some(ctx)) = (state.session(), state.derived()) else {
            return;
        };
        // Each placement's page and place, and how it is shown there, each once.
        let of_placements = |e: &Entry, text: &dyn Fn(&seized_core::object::Object) -> String| {
            let mut texts: Vec<String> = Vec::new();
            for o in placed(e).iter().filter_map(|id| s.doc.get(*id)) {
                let t = text(o);
                if !texts.contains(&t) {
                    texts.push(t);
                }
            }
            texts.join(", ")
        };
        ui.scope(|ui| {
            ui.set_max_height(360.0);
            LIST.show_about(
                state,
                ui,
                i,
                &mode,
                &keys,
                |k| {
                    by_key.get(&k).map_or_else(Vec::new, |e| {
                        e.references.iter().copied().chain(e.device).collect()
                    })
                },
                |k, c| {
                    let Some(e) = by_key.get(&k) else {
                        return String::new();
                    };
                    match c {
                        // A project part has no device to name.
                        0 if e.project_part => "-".to_string(),
                        0 => e.dt.clone(),
                        1 => e.number.clone(),
                        2 => e.variant.clone(),
                        3 if e.quantity > 0 => e.quantity.to_string(),
                        3 => String::new(),
                        4 => e.item_number.clone(),
                        5 => of_placements(e, &|o| {
                            seized_core::derived::value(
                                &ctx,
                                o,
                                seized_core::xref::PLACEMENT_KEY,
                                0,
                            )
                            .map(|v| v.display(&ctx.display))
                            .unwrap_or_default()
                        }),
                        6 => of_placements(e, &|o| {
                            i.tr(seized_core::function::Function(o).representation().label())
                                .to_string()
                        }),
                        _ if e.project_part => "✔".to_string(),
                        _ => String::new(),
                    }
                },
                |ui, k, text| {
                    if let Some(e) = by_key.get(&k) {
                        first(ui, e, text);
                    }
                },
            )
        })
        .inner
    };
    out.apply(state, &LIST, |s| &mut s.bom_nav.mode);
}

/// The part references of the marked entries edited together (PDAT-026: unplaced items and
/// project parts); the part number changes through Exchange part.
fn properties(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let refs: Vec<ObjectId> = state
        .bom_selected(&state.bom_nav.selected.clone())
        .into_iter()
        .flat_map(|e| e.references)
        .collect();
    if refs.is_empty() {
        return;
    }
    let editing = matches!(state.bom_nav.form, Some(Form::Edit { .. }));
    egui::CollapsingHeader::new(i.tr("Part properties"))
        .id_salt("bom_properties")
        .open(editing.then_some(true))
        .show(ui, |ui| {
            use crate::property_panel::{self as pp, GridDoc};
            let rows = pp::rows_for(state, GridDoc::Project, pr::CLASS, &refs, pp::Mode::All);
            let edit = pp::property_grid(
                state,
                GridDoc::Project,
                ui,
                "bom_part_reference",
                pr::CLASS,
                &refs,
                &rows,
                "",
            );
            if let Some(e) = edit {
                let fmt = state.display_format();
                pp::apply_edit(state, GridDoc::Project, e, &fmt);
            }
            if let Some(m) = state.prop_ui.message.take() {
                state.bom_nav.error = Some(m);
            }
        });
}

/// Runs context-menu command `a` on the marked entries when `k` is one of them, else on
/// `k` alone.
fn run(state: &mut AppState, a: Action, k: ObjectId) -> Result<(), String> {
    let keys = if state.bom_nav.selected.contains(&k) {
        state.bom_nav.selected.clone()
    } else {
        state.bom_nav.selected = vec![k];
        vec![k]
    };
    let device = || {
        state
            .bom_selected(&[k])
            .into_iter()
            .find_map(|e| e.device)
            .ok_or_else(|| "The entry has no device".to_string())
    };
    match a {
        Action::Edit => state.bom_edit(&keys),
        Action::GoTo => {
            // PDAT-034: the preview shows the device's page with the device marked.
            let d = device()?;
            state.preview_ids = vec![d];
            state.part_preview.clear();
            state.go_to_object(d)
        }
        Action::Properties { global } => {
            // PDAT-026: a placed part's properties are its placement's.
            let placements = state.bom_placements();
            let placed = state
                .bom_selected(&keys)
                .iter()
                .flat_map(|e| &e.references)
                .any(|r| placements.contains_key(r));
            if placed && !global {
                return state.bom_edit(&keys);
            }
            let d = device()?;
            state.open_properties(d, global);
            Ok(())
        }
        Action::Place => state.bom_place(&keys),
        Action::DeviceSelection => state.bom_device_selection(&keys),
        Action::UpdateDeviceData => {
            let n = state.bom_update_device_data(&keys)?;
            state.status = format!("{} {n}", state.i18n.tr("Devices updated:"));
            Ok(())
        }
        Action::Synchronize => {
            let n = state.bom_synchronize(&keys)?;
            state.status = format!(
                "{} {n}",
                state.i18n.tr("Parts added to the parts database:")
            );
            Ok(())
        }
        Action::InsertIntoResults => state.bom_insert_into_results(&keys).map(|_| ()),
        Action::SelectInTree => {
            let e = state
                .bom_selected(&[k])
                .into_iter()
                .next()
                .ok_or("The entry is gone")?;
            state.bom_nav.view = View::ByPart;
            state.bom_nav.reveal = Some(e.number);
            Ok(())
        }
    }
}

/// The navigator's commands and the form of the chosen one.
fn commands(state: &mut AppState, ui: &mut egui::Ui, i: &I18n) {
    let none = state.bom_nav.selected.is_empty();
    let replacement = state
        .bom_replacement(&state.bom_nav.selected.clone())
        .unwrap_or_default();
    ui.horizontal_wrapped(|ui| {
        let mut open = |ui: &mut egui::Ui, label: &str, enabled: bool, form: Form| {
            if ui
                .add_enabled(enabled, egui::Button::new(i.tr(label)))
                .clicked()
            {
                state.bom_nav.form = Some(form);
                state.bom_nav.chooser = None;
                state.bom_nav.error = None;
            }
        };
        open(
            ui,
            "Add part…",
            !none,
            Form::AddPart {
                number: String::new(),
                variant: String::new(),
            },
        );
        open(
            ui,
            "Add project part…",
            true,
            Form::ProjectPart {
                number: String::new(),
                variant: String::new(),
                quantity: 1,
            },
        );
        // PDAT-028: a discontinued part's replacement is preselected.
        open(
            ui,
            "Exchange part…",
            !none,
            Form::Exchange {
                number: replacement,
                variant: String::new(),
            },
        );
        open(ui, "Quantity…", !none, Form::Quantity(1));
        open(
            ui,
            "Renumber item numbers…",
            true,
            Form::Renumber(Numbering::default()),
        );
    });
    ui.horizontal_wrapped(|ui| {
        if ui
            .add_enabled(!none, egui::Button::new(i.tr("Delete part")))
            .clicked()
        {
            let keys = state.bom_nav.selected.clone();
            match state.bom_delete(&keys) {
                Ok(()) => state.bom_nav.selected.clear(),
                Err(e) => state.bom_nav.error = Some(e),
            }
        }
        // PDAT-032: the whole bill of materials out and back in.
        if ui.button(i.tr("Export…")).clicked()
            && let Some(f) = state.picker.save_file(
                &state.projects_dir,
                "bill_of_materials.xlsx",
                crate::picker::FileKind::BillOfMaterials,
            )
        {
            match state.export_bom(&f) {
                Ok(n) => state.status = format!("{} {n}", i.tr("Parts exported:")),
                Err(e) => state.bom_nav.error = Some(e),
            }
        }
        if ui.button(i.tr("Import…")).clicked()
            && let Some(f) = state.picker.open_file(
                &state.projects_dir,
                crate::picker::FileKind::BillOfMaterials,
            )
        {
            match state.import_bom(&f) {
                Ok(r) => {
                    state.status = format!(
                        "{} {}, {} {}",
                        i.tr("Parts updated:"),
                        r.updated,
                        i.tr("added:"),
                        r.added
                    );
                    state.bom_nav.error = (!r.errors.is_empty()).then(|| r.errors.join("\n"));
                }
                Err(e) => state.bom_nav.error = Some(e),
            }
        }
    });
    let Some(mut form) = state.bom_nav.form.take() else {
        return;
    };
    ui.separator();
    let keys = state.bom_nav.selected.clone();
    let mut choose = false;
    let mut part_fields = |ui: &mut egui::Ui, number: &mut String, variant: &mut String| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Part number"));
            ui.text_edit_singleline(number).labelled_by(l.id);
            let l = ui.label(i.tr("Variant"));
            ui.add(egui::TextEdit::singleline(variant).desired_width(40.0))
                .labelled_by(l.id);
            // FUN-036: the part chooser, whose toolbar compares parts (PART-032).
            if ui.button(i.tr("Choose…")).clicked() {
                choose = true;
            }
        });
    };
    let mut done: Option<Result<(), String>> = None;
    let mut cancel = false;
    match &mut form {
        Form::AddPart { number, variant } => {
            part_fields(ui, number, variant);
            if ui.button(i.tr("Add part")).clicked() {
                done = Some(state.bom_add_part(&keys, number.trim(), variant.trim()));
            }
        }
        Form::ProjectPart {
            number,
            variant,
            quantity,
        } => {
            part_fields(ui, number, variant);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Quantity"));
                ui.add(egui::DragValue::new(quantity).range(1..=99_999))
                    .labelled_by(l.id);
            });
            if ui.button(i.tr("Add project part")).clicked() {
                done = Some(state.bom_add_project_part(number.trim(), variant.trim(), *quantity));
            }
        }
        Form::Exchange { number, variant } => {
            part_fields(ui, number, variant);
            if ui.button(i.tr("Exchange part")).clicked() {
                done = Some(state.bom_exchange(&keys, number.trim(), variant.trim()));
            }
        }
        Form::Edit { number, variant } => {
            ui.strong(i.tr("Edit part"));
            part_fields(ui, number, variant);
            if ui.button(i.tr("Apply")).clicked() {
                done = Some(state.bom_exchange(&keys, number.trim(), variant.trim()));
            }
        }
        Form::Quantity(q) => {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Quantity"));
                ui.add(egui::DragValue::new(q).range(1..=99_999))
                    .labelled_by(l.id);
            });
            if ui.button(i.tr("Change quantity")).clicked() {
                done = Some(state.bom_set_quantity(&keys, *q));
            }
        }
        Form::Renumber(n) => {
            egui::Grid::new("bom_renumber")
                .num_columns(2)
                .show(ui, |ui| {
                    for (label, v) in [
                        ("Start value", &mut n.start),
                        ("Increment", &mut n.increment),
                    ] {
                        let l = ui.label(i.tr(label));
                        ui.add(egui::DragValue::new(v).range(0..=999_999))
                            .labelled_by(l.id);
                        ui.end_row();
                    }
                    let l = ui.label(i.tr("Field width"));
                    ui.add(egui::DragValue::new(&mut n.width).range(0..=12))
                        .labelled_by(l.id);
                    ui.end_row();
                    let l = ui.label(i.tr("New numbering at changed property"));
                    ui.text_edit_singleline(&mut n.restart_on)
                        .on_hover_text(i.tr("A property key, e.g. page_name; empty: never"))
                        .labelled_by(l.id);
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(
                        &mut n.same_for_identical,
                        i.tr("Same number for identical devices"),
                    );
                    ui.end_row();
                });
            let scope = if keys.is_empty() {
                "Renumber all"
            } else {
                "Renumber selected"
            };
            if ui.button(i.tr(scope)).clicked() {
                done = Some(state.bom_renumber(&keys, n));
            }
        }
    }
    if choose {
        match state.parts_database() {
            Ok(_) => state.bom_nav.chooser = Some(Box::new(PartsEditor::chooser())),
            Err(e) => state.bom_nav.error = Some(e),
        }
    }
    let chosen = chooser(state, ui.ctx(), i);
    if let Some((number, variant)) = chosen {
        match &mut form {
            Form::AddPart {
                number: n,
                variant: v,
            }
            | Form::ProjectPart {
                number: n,
                variant: v,
                ..
            }
            | Form::Exchange {
                number: n,
                variant: v,
            }
            | Form::Edit {
                number: n,
                variant: v,
            } => {
                *n = number;
                *v = variant;
            }
            Form::Quantity(_) | Form::Renumber(_) => {}
        }
    }
    if ui.button(i.tr("Cancel")).clicked() {
        cancel = true;
    }
    match done {
        Some(Ok(())) => {
            state.bom_nav.error = None;
            state.bom_nav.chooser = None;
        }
        Some(Err(e)) => {
            state.bom_nav.error = Some(e);
            state.bom_nav.form = Some(form);
        }
        None if !cancel => state.bom_nav.form = Some(form),
        None => state.bom_nav.chooser = None,
    }
}

/// The open form's part chooser (FUN-036); OK gives the chosen part (the first, when
/// several are marked).
fn chooser(state: &mut AppState, ctx: &egui::Context, i: &I18n) -> Option<(String, String)> {
    let mut slot = state.bom_nav.chooser.take();
    let chosen = crate::parts_editor::choose_part(state, ctx, i, "bom_chooser", &mut slot);
    state.bom_nav.chooser = slot;
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn the_navigator_edits_the_bill_of_materials() {
        // PDAT-027: add a part to a device and project parts (stored from the parts
        // database); PDAT-028: exchange; PDAT-023: quantity; PDAT-031: renumber;
        // PDAT-026: delete.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        for number in ["0815", "0915", "BOX"] {
            let (_, c) =
                seized_core::parts::new_part(&db.session.doc, db.root, number, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
        }
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let k = s.device_main(k);
        let entries = |s: &AppState| -> Vec<(String, i64, String)> {
            s.bom_entries()
                .iter()
                .filter(|e| e.category != bom::Category::DeviceWithoutPart)
                .map(|e| (e.number.clone(), e.quantity, e.item_number.clone()))
                .collect()
        };
        s.bom_add_part(&[k], "0815", "").unwrap();
        assert_eq!(entries(&s), [("0815".into(), 1, String::new())]);
        assert!(
            pr::stored(&s.session().unwrap().doc, "0815", "").is_some(),
            "copied from the parts database"
        );
        s.bom_add_project_part("BOX", "", 4).unwrap();
        assert_eq!(entries(&s).len(), 2);
        assert!(
            s.bom_entries()
                .iter()
                .any(|e| e.project_part && e.number == "BOX")
        );
        let first = key(&s.bom_entries()[0]).unwrap();
        s.bom_set_quantity(&[first], 3).unwrap();
        s.bom_exchange(&[first], "0915", "").unwrap();
        assert_eq!(entries(&s)[0], ("0915".into(), 3, String::new()));
        s.bom_renumber(
            &[],
            &Numbering {
                start: 10,
                increment: 10,
                ..Numbering::default()
            },
        )
        .unwrap();
        let numbers: Vec<String> = entries(&s).into_iter().map(|e| e.2).collect();
        assert_eq!(numbers, ["10", "20"]);
        let first = key(&s.bom_entries()[0]).unwrap();
        s.bom_delete(&[first]).unwrap();
        assert!(pr::rows(&s.session().unwrap().doc, k).is_empty());
    }

    #[test]
    fn the_navigator_commands_act_on_devices_and_parts() {
        // PDAT-028: a discontinued part's replacement preselected and flagged by the check
        // run; update device data; synchronize parts data; place device; PDAT-023: the
        // filter; PDAT-034: insert into search results.
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let mut ids = Vec::new();
        for number in ["0815", "0915"] {
            let (id, c) =
                seized_core::parts::new_part(&db.session.doc, db.root, number, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            ids.push(id);
        }
        db.session
            .commit(
                "discontinued",
                vec![
                    Change::set(
                        ids[0],
                        seized_core::parts::DISCONTINUED_KEY,
                        Value::Bool(true),
                    ),
                    Change::set(
                        ids[0],
                        seized_core::parts::REPLACEMENT_KEY,
                        Value::Text("0915".into()),
                    ),
                ],
            )
            .unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let k = s.device_main(k);
        s.bom_add_part(&[k], "0815", "").unwrap();
        let entry = |s: &AppState| {
            s.bom_entries()
                .into_iter()
                .find(|e| e.number == "0815")
                .and_then(|e| key(&e))
                .unwrap()
        };
        let e = entry(&s);
        assert_eq!(s.bom_replacement(&[e]).as_deref(), Some("0915"));
        {
            let doc = &s.session().unwrap().doc;
            let c = s.completion();
            let ctx = seized_core::check::CheckContext {
                doc,
                completion: &c,
                settings: &s.settings,
                pages: None,
                objects: None,
            };
            let rule = seized_core::check::rule(11002).unwrap();
            assert_eq!(
                rule.check(&ctx).len(),
                1,
                "the discontinued part is flagged"
            );
        }
        // Update device data: the project's copy gives the device its data.
        let stored = pr::stored(&s.session().unwrap().doc, "0815", "")
            .unwrap()
            .id;
        s.bom_step(
            "v",
            vec![Change::set(
                stored,
                "part.version",
                Value::Text("V2".into()),
            )],
        )
        .unwrap();
        assert_eq!(s.bom_update_device_data(&[e]).unwrap(), 1);
        assert_eq!(
            s.session().unwrap().doc.get(k).unwrap().text("version"),
            "V2"
        );
        assert_eq!(s.bom_update_device_data(&[e]).unwrap(), 0);
        // Synchronize: the part the database lost goes back into it.
        let db = s.parts.as_mut().unwrap();
        db.session
            .commit("gone", vec![Change::Remove(ids[0])])
            .unwrap();
        assert_eq!(s.bom_synchronize(&[]).unwrap(), 1);
        assert_eq!(s.bom_synchronize(&[]).unwrap(), 0);
        // The device is placed already.
        assert_eq!(s.bom_place(&[e]).unwrap_err(), "The device is placed");
        // PDAT-034 acceptance: Go to opens the device's page with the device selected there,
        // and the preview marks it.
        s.selected_page = None;
        run(&mut s, Action::GoTo, e).unwrap();
        assert_eq!(s.selected_page, Some(page));
        assert!(s.element_selection.ids.iter().eq([&k]));
        let preview = s.object_preview();
        assert_eq!(preview.len(), 1);
        assert_eq!((preview[0].0, preview[0].1.len()), (page, 1));
        assert_eq!(s.bom_insert_into_results(&[e]).unwrap(), 1);
        // The filter.
        let all = s.bom_shown().len();
        s.nav_filters.get_mut(&NavList::Bom).unwrap().active = Some((
            "x".into(),
            Filter {
                rows: vec![Row::Criterion(Criterion::new(
                    pr::NUMBER_KEY,
                    Operator::Equal,
                    "0915",
                ))],
            },
        ));
        assert!(s.bom_shown().is_empty());
        assert!(all > 0);
        s.nav_filters.get_mut(&NavList::Bom).unwrap().active = Some((
            "x".into(),
            Filter {
                rows: vec![Row::Criterion(Criterion::new(
                    pr::NUMBER_KEY,
                    Operator::Equal,
                    "0815",
                ))],
            },
        ));
        assert_eq!(s.bom_shown().len(), 1);
    }

    #[test]
    fn the_bill_of_materials_goes_out_and_back_as_xlsx_and_csv() {
        // PDAT-032, SYS-008 acceptance: exported to XLSX and CSV, a quantity edited, read
        // back without an office suite.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (_, c) = seized_core::parts::new_part(&db.session.doc, db.root, "0815", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        s.bom_add_project_part("0815", "", 2).unwrap();
        let quantity = |s: &AppState| {
            s.bom_entries()
                .iter()
                .find(|e| e.number == "0815")
                .unwrap()
                .quantity
        };
        for (name, q) in [("bom.xlsx", 3), ("bom.csv", 4)] {
            let file = tmp.path().join(name);
            assert_eq!(s.export_bom(&file).unwrap(), 1);
            let bytes = std::fs::read(&file).unwrap();
            let mut rows = if name.ends_with("xlsx") {
                seized_io::list_file::read_xlsx(&bytes).unwrap()
            } else {
                seized_core::csv::parse(&String::from_utf8(bytes).unwrap())
            };
            let col = rows[0].iter().position(|h| h == pr::COUNT_KEY).unwrap();
            rows[1][col] = q.to_string();
            let edited = if name.ends_with("xlsx") {
                seized_io::list_file::write_xlsx(&[("Bill of materials", rows)])
            } else {
                seized_core::csv::write(&rows, ';').into_bytes()
            };
            std::fs::write(&file, edited).unwrap();
            let r = s.import_bom(&file).unwrap();
            assert_eq!(r.updated, 1, "{:?}", r.errors);
            assert_eq!(quantity(&s), q);
        }
    }
}
