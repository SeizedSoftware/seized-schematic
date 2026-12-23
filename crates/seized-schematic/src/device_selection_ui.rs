//! Device selection in the app (T5.8; spec FUN-037, FUN-039…041): the parts whose function
//! templates suit a device, narrowed by the automatic filter, previewed function by function,
//! and chosen: the part is stored at the main function, its templates overlay the device's
//! functions and its missing functions are created.

use eframe::egui;
use seized_core::command::{Change, Edit};
use seized_core::device_selection::{self as ds, Fit, Options};
use seized_core::find::Pattern;
use seized_core::function::{self, Function};
use seized_core::function_template as ft;
use seized_core::object::ObjectId;
use seized_core::part_reference::{self as pr, Row};
use seized_core::part_structure as ps;
use seized_core::parts::{self, Part};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;

pub const ONLY_MAIN_SETTING: &str = "project.device_selection.only_main";
pub const MINIMIZE_SETTING: &str = "project.device_selection.minimize_unused";
pub const MAX_UNUSED_SETTING: &str = "project.device_selection.max_unused";
pub const ALWAYS_SHOW_SETTING: &str = "project.device_selection.always_show";
pub const OVERWRITE_SETTING: &str = "project.device_selection.overwrite";
pub const USE_DATA_SETTING: &str = "project.device_selection.use_function_data";
/// Automatic device selection (FUN-040): devices whose part still suits them are skipped,
/// typed parts completed; the dialog opens only where a choice is needed.
pub const AUTOMATIC_SETTING: &str = "project.device_selection.automatic";
/// Change symbol if function differs (FUN-040).
pub const CHANGE_SYMBOL_SETTING: &str = "project.device_selection.change_symbol";
/// The automatic filter's applied properties, remembered per kind of function (FUN-041):
/// `group<TAB>part key` lines.
pub const AUTO_FILTER_SETTING: &str = "user.parts.auto_filter";

/// One row of the automatic filter (FUN-041): a part property, the value from the function
/// (wildcards allowed) and whether it applies.
#[derive(Debug, Clone, PartialEq)]
pub struct FilterRow {
    pub part_key: String,
    pub value: String,
    pub apply: bool,
}

/// The device selection dialog (FUN-039).
#[derive(Debug, Clone, PartialEq)]
pub struct DeviceSelection {
    /// The device's main function, and the devices still to choose for after it.
    pub main: ObjectId,
    pub queue: Vec<ObjectId>,
    pub fits: Vec<Fit>,
    pub highlighted: Option<usize>,
    pub find: String,
    pub filter: Vec<FilterRow>,
    pub filter_active: bool,
    /// The accessories chosen for the highlighted part (FUN-039), and the part they were
    /// preselected for.
    pub accessories: Vec<(String, String)>,
    pub accessories_of: Option<ObjectId>,
    /// The choice goes to every device still queued, judged by the first (FUN-037).
    pub apply_all: bool,
    /// Designations that are the part's in another order stay ([`Options::keep_swapped`]).
    pub keep_swapped: bool,
    pub error: Option<String>,
}

impl AppState {
    /// The device selection options in force (FUN-040).
    pub fn device_selection_options(&self) -> Options {
        Options {
            only_main: self.settings.bool(ONLY_MAIN_SETTING),
            max_unused: self
                .settings
                .bool(MINIMIZE_SETTING)
                .then(|| self.settings.int(MAX_UNUSED_SETTING).max(0) as usize),
            use_function_data: self.settings.bool(USE_DATA_SETTING),
            keep_swapped: false,
        }
    }

    /// The functions of the device of main function `main`; for a terminal the terminals of
    /// its independent area (TRM-005).
    fn device_of(&self, main: ObjectId) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let c = self.completion();
        if s.doc.get(main).is_some_and(|o| {
            seized_core::terminal::is_terminal(o) || seized_core::terminal::is_strip_definition(o)
        }) {
            return seized_core::terminal_devices::part_device(&s.doc, main, &c);
        }
        function::devices(&s.doc, &c)
            .into_iter()
            .find(|d| d.functions.contains(&main))
            .map_or_else(|| vec![main], |d| d.functions)
    }

    /// The kind of function `f` the automatic filter remembers its rows for: its definition's
    /// group.
    fn filter_kind(&self, main: ObjectId) -> String {
        self.session()
            .and_then(|s| s.doc.get(main))
            .and_then(|o| Function(o).definition())
            .map(|d| d.group_key().to_string())
            .unwrap_or_default()
    }

    /// The automatic filter of main function `main` (FUN-041): a row per transferred property
    /// the function has, its value preset from the function, applied as last time for the
    /// same kind of function.
    fn automatic_filter(&self, main: ObjectId) -> Vec<FilterRow> {
        let Some(o) = self.session().and_then(|s| s.doc.get(main)) else {
            return Vec::new();
        };
        let fmt = self.display_format();
        let kind = self.filter_kind(main);
        let remembered = self.settings.text(AUTO_FILTER_SETTING);
        let applied = |pk: &str| {
            remembered
                .lines()
                .any(|l| l.split_once('\t') == Some((kind.as_str(), pk)))
        };
        pr::TRANSFER
            .iter()
            .chain(pr::CABLE_TRANSFER.iter())
            .chain(std::iter::once(&(
                pr::TECHNICAL_PART_KEY,
                pr::TECHNICAL_FUNCTION_KEY,
            )))
            .filter_map(|(pk, fk)| {
                let v = o.get(fk)?.display(&fmt);
                (!v.trim().is_empty()).then(|| FilterRow {
                    part_key: pk.to_string(),
                    value: v,
                    apply: applied(pk),
                })
            })
            .collect()
    }

    /// Opens device selection for the devices of `scope` (FUN-037): selected functions, the
    /// functions on selected pages, or, with nothing, the whole project; the first device in
    /// the dialog, the others after it. A function stands for its device's main function.
    pub fn open_device_selection(&mut self, scope: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let devices = function::devices(doc, &c);
        let mut ids: Vec<ObjectId> = Vec::new();
        for id in scope {
            match doc.get(*id) {
                Some(o) if o.class == seized_core::props::class::PAGE => ids.extend(
                    doc.children(*id)
                        .filter(|f| f.class == function::CLASS)
                        .map(|f| f.id),
                ),
                Some(_) => ids.push(*id),
                None => {}
            }
        }
        if scope.is_empty() {
            ids = devices.iter().filter_map(|d| d.main).collect();
        }
        let mut queue: Vec<ObjectId> = Vec::new();
        for id in &ids {
            let main = devices
                .iter()
                .find(|d| d.functions.contains(id))
                .and_then(|d| d.main)
                .unwrap_or(*id);
            if doc.get(main).is_some_and(|o| Function(o).takes_parts()) && !queue.contains(&main) {
                queue.push(main);
            }
        }
        if queue.is_empty() {
            return Err("Select the functions of a device with a main function".into());
        }
        if let Some(d) = self.advance(queue)? {
            self.dialog = Some(crate::state::Dialog::DeviceSelection(Box::new(d)));
        }
        Ok(())
    }

    /// The next device of a run that needs the dialog (FUN-037, FUN-040): with "display
    /// even if only one part matches" off, a device that one part suits gets it at once.
    fn advance(&mut self, mut queue: Vec<ObjectId>) -> Result<Option<DeviceSelection>, String> {
        let always = self.settings.bool(ALWAYS_SHOW_SETTING);
        while !queue.is_empty() {
            let main = queue.remove(0);
            // FUN-040: automatic device selection settles what needs no choice.
            if self.settings.bool(AUTOMATIC_SETTING) && self.select_automatically(main)? {
                continue;
            }
            let d = self.device_selection_for(main, std::mem::take(&mut queue))?;
            if !always && let [fit] = &d.fits[..] {
                let accessories = self.preselected_accessories(fit.part);
                self.select_device(main, &fit.clone(), &accessories)?;
                queue = d.queue;
                continue;
            }
            return Ok(Some(d));
        }
        Ok(None)
    }

    pub fn device_selection_for(
        &mut self,
        main: ObjectId,
        queue: Vec<ObjectId>,
    ) -> Result<DeviceSelection, String> {
        let filter = self.automatic_filter(main);
        let mut d = DeviceSelection {
            main,
            queue,
            fits: Vec::new(),
            highlighted: None,
            find: String::new(),
            filter_active: filter.iter().any(|r| r.apply),
            filter,
            accessories: Vec::new(),
            accessories_of: None,
            apply_all: false,
            keep_swapped: false,
            error: None,
        };
        self.refresh_device_selection(&mut d)?;
        Ok(d)
    }

    /// The suitable parts (FUN-037), the automatic filter applied when active (FUN-041).
    pub fn refresh_device_selection(&mut self, d: &mut DeviceSelection) -> Result<(), String> {
        let options = Options {
            keep_swapped: d.keep_swapped,
            ..self.device_selection_options()
        };
        let functions = self.device_of(d.main);
        let fmt = self.display_format();
        self.parts_database()?;
        // PART-034, FUN-042: the pre-filter and the preselection list apply here too.
        let chooser = crate::parts_editor::PartsEditor {
            choosing: true,
            ..Default::default()
        };
        let prefilter = self.parts_prefilter(&chooser);
        let preselection = self.parts_preselection();
        let project = &self.session().ok_or("no project is open")?.doc;
        let db = self.parts.as_ref().ok_or("No parts database open")?;
        let objs: Vec<&seized_core::object::Object> =
            functions.iter().filter_map(|id| project.get(*id)).collect();
        // PRE-032: a pipe class holding parts offers only those.
        let pipe_class: Option<Vec<(String, String)>> = objs
            .iter()
            .find_map(|o| seized_core::segment_template::allowed_parts(project, o));
        let rows: Vec<(String, Pattern)> = d
            .filter
            .iter()
            .filter(|r| d.filter_active && r.apply)
            .map(|r| {
                (
                    r.part_key.clone(),
                    Pattern::new(r.value.trim(), false, true),
                )
            })
            .collect();
        d.fits = ds::candidates(&db.session.doc, &objs, options)
            .into_iter()
            .filter(|f| {
                let Some(p) = db.session.doc.get(f.part) else {
                    return false;
                };
                prefilter.as_ref().is_none_or(|x| x.matches(p, &fmt))
                    && [&preselection, &pipe_class].into_iter().all(|list| {
                        list.as_ref().is_none_or(|l| {
                            l.iter()
                                .any(|(n, v)| n == Part(p).number() && v == Part(p).variant())
                        })
                    })
                    && rows
                        .iter()
                        .all(|(k, pat)| p.get(k).is_some_and(|v| pat.matches(&v.display(&fmt))))
            })
            .collect();
        d.highlighted = d.highlighted.filter(|h| *h < d.fits.len());
        if d.highlighted.is_none() && !d.fits.is_empty() {
            d.highlighted = Some(0);
        }
        Ok(())
    }

    /// Remembers which automatic filter rows apply for this kind of function (FUN-041).
    fn remember_filter(&mut self, d: &DeviceSelection) -> Result<(), String> {
        let kind = self.filter_kind(d.main);
        let mut lines: Vec<String> = self
            .settings
            .text(AUTO_FILTER_SETTING)
            .lines()
            .filter(|l| !l.starts_with(&format!("{kind}\t")))
            .map(String::from)
            .collect();
        lines.extend(
            d.filter
                .iter()
                .filter(|r| r.apply)
                .map(|r| format!("{kind}\t{}", r.part_key)),
        );
        self.set_setting(AUTO_FILTER_SETTING, Value::Text(lines.join("\n")))
    }

    /// Automatic device selection for main function `main` (FUN-040): true when settled
    /// without the dialog. A device whose first part suits it stays as it is; a part typed
    /// by number and found in the parts database gets its data and templates; a device
    /// without parts, or whose part does not suit it, needs the dialog.
    fn select_automatically(&mut self, main: ObjectId) -> Result<bool, String> {
        let options = self.device_selection_options();
        let rows = pr::rows(&self.session().ok_or("no project is open")?.doc, main);
        let Some(first) = rows.first() else {
            return Ok(false);
        };
        self.parts_database()?;
        let functions = self.device_of(main);
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let project = &self.session().ok_or("no project is open")?.doc;
        let Some(part) = parts::find(central, &first.number, &first.variant) else {
            return Ok(false);
        };
        let fs: Vec<&seized_core::object::Object> =
            functions.iter().filter_map(|f| project.get(*f)).collect();
        let Some(fit) = ds::fit(central, &fs, part, options) else {
            return Ok(false);
        };
        if pr::stored(project, &first.number, &first.variant).is_some() {
            // Suitable already: skipped.
            return Ok(true);
        }
        // Typed by number: its data and templates are added.
        self.select_device(main, &fit, &[])?;
        Ok(true)
    }

    /// Change symbol if function differs (FUN-040): each paired function of another
    /// definition than its template takes the template's definition and, when placed, the
    /// first symbol of it where the project has one. The symbol is Seized Schematic's to
    /// write (`system`): the user edits the function, not its symbol reference.
    fn changed_symbols(&self, fit: &Fit) -> Result<Edit, String> {
        if !self.settings.bool(CHANGE_SYMBOL_SETTING) {
            return Ok(Edit::default());
        }
        let project = &self.session().ok_or("no project is open")?.doc;
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let mut out = Edit::default();
        for (f, t) in &fit.pairs {
            let (Some(fo), Some(to)) = (project.get(*f), central.get(*t)) else {
                continue;
            };
            let def = to.text(ft::DEFINITION_KEY);
            if seized_core::own_definitions::same(Function(fo).definition_key(), def) {
                continue;
            }
            // The template's symbol where the project has one; otherwise the function keeps
            // its symbol, which fits since the pairing let its definition stand for the
            // template's group.
            if Function(fo).is_placed(project)
                && let Some((lib, num)) = self.symbol_showing(def)
            {
                out.system.extend(seized_core::component::swap_symbol(
                    project, *f, &lib, num, false,
                )?);
            }
            out.user.push(Change::set(
                *f,
                function::DEFINITION_KEY,
                Value::Text(def.into()),
            ));
        }
        Ok(out)
    }

    /// Device selection by action, mode selectDevice (AUTO-053, API-035): every device that
    /// takes parts loses its part reference data, then takes the part when exactly one of
    /// the parts database suits it; the others are left without. With `keep_swapped`
    /// designations that are the part's in another order stay. Returns how many devices were
    /// cleared and how many got a part.
    pub fn reselect_devices(&mut self, keep_swapped: bool) -> Result<(usize, usize), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let mains: Vec<ObjectId> = function::devices(doc, &c)
            .into_iter()
            .filter_map(|d| d.main)
            .filter(|m| doc.get(*m).is_some_and(|o| Function(o).takes_parts()))
            .collect();
        let mut clear = Vec::new();
        let mut cleared = 0;
        for m in &mains {
            if !pr::rows(doc, *m).is_empty() {
                clear.extend(pr::set_rows(doc, *m, &[])?);
                cleared += 1;
            }
        }
        if !clear.is_empty() {
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit("Device selection", clear)
                .map_err(|e| e.to_string())?;
        }
        let mut assigned = 0;
        for m in mains {
            let mut d = self.device_selection_for(m, Vec::new())?;
            if keep_swapped {
                d.keep_swapped = true;
                self.refresh_device_selection(&mut d)?;
            }
            if let [fit] = &d.fits[..] {
                let accessories = self.preselected_accessories(fit.part);
                self.select_device(m, &fit.clone(), &accessories)?;
                assigned += 1;
            }
        }
        Ok((cleared, assigned))
    }

    /// Part `part` chosen for each of `mains` it suits (FUN-037: one choice, several
    /// devices); returns the DTs of those it does not suit.
    pub fn select_for_all(
        &mut self,
        mains: &[ObjectId],
        part: ObjectId,
        accessories: &[(String, String)],
    ) -> Vec<String> {
        let options = self.device_selection_options();
        let c = self.completion();
        let mut misfits = Vec::new();
        for m in mains {
            let functions = self.device_of(*m);
            let fit = (|| {
                let central = &self.parts.as_ref()?.session.doc;
                let project = &self.session()?.doc;
                let fs: Vec<&seized_core::object::Object> =
                    functions.iter().filter_map(|f| project.get(*f)).collect();
                ds::fit(central, &fs, central.get(part)?, options)
            })();
            let ok = match fit {
                Some(fit) => self.select_device(*m, &fit, accessories).is_ok(),
                None => false,
            };
            if !ok {
                let dt = self
                    .session()
                    .and_then(|s| {
                        s.doc
                            .get(*m)
                            .map(|o| seized_core::device_tag::shown(&s.doc, o, &c))
                    })
                    .unwrap_or_default();
                misfits.push(dt);
            }
        }
        misfits
    }

    /// The accessories taken with part `part` without choosing (PART-022, FUN-039).
    pub fn preselected_accessories(&self, part: ObjectId) -> Vec<(String, String)> {
        self.parts
            .as_ref()
            .and_then(|db| {
                let doc = &db.session.doc;
                doc.get(part).map(|p| ps::preselected(&ps::offers(doc, p)))
            })
            .unwrap_or_default()
    }

    /// The rows of main function `main` after choosing the part of `fit` (FUN-040): they
    /// replace the rows, or go first when old parts are kept. An assembly broken up during
    /// selection gives its components (PART-023); the chosen `accessories` follow
    /// (FUN-039).
    pub fn rows_with_device_part(
        &self,
        main: ObjectId,
        fit: &Fit,
        current: &[Row],
        accessories: &[(String, String)],
    ) -> Option<Vec<Row>> {
        let db = self.parts.as_ref()?;
        let doc = &db.session.doc;
        let part = doc.get(fit.part)?;
        let _ = main;
        let rows = if self.settings.bool(OVERWRITE_SETTING) {
            Vec::new()
        } else {
            current.to_vec()
        };
        let chosen = ps::for_selection(doc, part)
            .into_iter()
            .chain(accessories.iter().map(|(n, v)| (n.clone(), v.clone(), 1)));
        let mut new = Vec::new();
        for (number, variant, count) in chosen {
            if rows
                .iter()
                .chain(&new)
                .any(|r: &Row| r.number == number && r.variant == variant)
            {
                continue;
            }
            let mut row = Row::new(&number, &variant);
            row.count = count;
            row.source = db.name();
            new.push(row);
        }
        new.extend(rows);
        Some(new)
    }

    /// The main functions inside device box `box_fn` (FUN-038): those on its page whose
    /// nearest device box it is.
    fn inside_box(&self, box_fn: ObjectId) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let doc = &s.doc;
        let Some(page) = doc.get(box_fn).and_then(|o| o.parent) else {
            return Vec::new();
        };
        doc.children(page)
            .filter(|o| o.id != box_fn && Function(o).is_main())
            .filter(|o| seized_core::boxes::device_box(doc, o).is_some_and(|b| b.id == box_fn))
            .map(|o| o.id)
            .collect()
    }

    /// The rows a module chosen for device box `box_fn` puts at the functions inside
    /// (FUN-038), and the positions that found no function.
    fn module_rows(
        &self,
        box_fn: ObjectId,
        part: ObjectId,
    ) -> Result<(FunctionRows, Vec<String>), String> {
        let project = &self.session().ok_or("no project is open")?.doc;
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let (Some(b), Some(module)) = (project.get(box_fn), central.get(part)) else {
            return Ok((Vec::new(), Vec::new()));
        };
        if !seized_core::boxes::is_device_box(b) || !ps::distributes(module) {
            return Ok((Vec::new(), Vec::new()));
        }
        let inside_ids = self.inside_box(box_fn);
        let inside: Vec<&seized_core::object::Object> = inside_ids
            .iter()
            .filter_map(|id| project.get(*id))
            .collect();
        let (placed, left) = ps::distribute(central, module, &inside);
        let mut out: FunctionRows = Vec::new();
        for (f, (n, v, q)) in placed {
            let k = match out.iter().position(|(x, _)| *x == f) {
                Some(k) => k,
                None => {
                    out.push((f, pr::rows(project, f)));
                    out.len() - 1
                }
            };
            let rows = &mut out[k].1;
            match rows.iter_mut().find(|r| r.number == n && r.variant == v) {
                Some(r) => r.count += q,
                None => {
                    let mut row = Row::new(&n, &v);
                    row.count = q;
                    rows.push(row);
                }
            }
        }
        Ok((out, left))
    }

    /// The changes choosing the part of `fit` makes at the device beyond its rows (FUN-037):
    /// template data, new functions and the part's data at the main function.
    pub fn device_changes(&mut self, main: ObjectId, fit: &Fit) -> Result<Edit, String> {
        let options = self.device_selection_options();
        let c = self.completion();
        self.parts_database()?;
        let central = &self
            .parts
            .as_ref()
            .ok_or("No parts database open")?
            .session
            .doc;
        let project = &self.session().ok_or("no project is open")?.doc;
        let part = central.get(fit.part).ok_or("The part is gone")?;
        let mut edit = self.changed_symbols(fit)?;
        edit.user
            .extend(ds::apply(project, central, fit, main, options, &c)?);
        let f = project.get(main).ok_or("The function is gone")?;
        let transfers = pr::transfers(central, f, part);
        edit.user.extend(pr::apply_transfers(main, &transfers, |_| {
            pr::Resolution::Overwrite
        }));
        Ok(edit)
    }

    /// Chooses the part of `fit` for the device of `main` (FUN-037): the part stored in the
    /// project and at the main function (replacing its parts, or added, FUN-040), its
    /// templates' data at the paired functions, its other templates as new functions, the
    /// part's data at the main function, all one step.
    pub fn select_device(
        &mut self,
        main: ObjectId,
        fit: &Fit,
        accessories: &[(String, String)],
    ) -> Result<(), String> {
        self.parts_database()?;
        let current = pr::rows(&self.session().ok_or("no project is open")?.doc, main);
        let rows = self
            .rows_with_device_part(main, fit, &current, accessories)
            .ok_or("The part is gone")?;
        // FUN-038: a module chosen for a device box gives the functions inside its parts.
        let (module_rows, left) = self.module_rows(main, fit.part)?;
        let wanted: Vec<(String, String)> = rows
            .iter()
            .chain(module_rows.iter().flat_map(|(_, r)| r))
            .map(|r| (r.number.clone(), r.variant.clone()))
            .collect();
        let mut changes = self.store_missing_parts(&wanted)?;
        let project = &self.session().ok_or("no project is open")?.doc;
        changes.extend(pr::set_rows(project, main, &rows)?);
        for (f, r) in &module_rows {
            changes.extend(pr::set_rows(project, *f, r)?);
        }
        let mut edit = self.device_changes(main, fit)?;
        changes.append(&mut edit.user);
        edit.user = changes;
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit_edit("Device selection", edit)
            .map_err(|e| e.to_string())?;
        if !left.is_empty() {
            self.status = format!(
                "{}: {}",
                self.i18n.tr("No function inside the box for"),
                left.join(", ")
            );
        }
        Ok(())
    }
}

/// Rows per function: what a module puts at the functions inside its box (FUN-038).
type FunctionRows = Vec<(ObjectId, Vec<Row>)>;

/// What a frame of device selection ended with.
pub enum Answer {
    Open,
    Cancelled,
    Chosen(Fit),
}

/// The device selection dialog (FUN-039); true when it closes. OK stores the part.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DeviceSelection,
) -> bool {
    match selection_ui(state, ui, i, d) {
        Answer::Open => false,
        Answer::Cancelled => true,
        Answer::Chosen(fit) => match state.select_device(d.main, &fit, &d.accessories) {
            Ok(()) if d.apply_all => {
                // FUN-037: judged by the first device, the others take the same part where
                // it suits them; the misfits are reported.
                let queue = std::mem::take(&mut d.queue);
                let misfits = state.select_for_all(&queue, fit.part, &d.accessories);
                if !misfits.is_empty() {
                    state.status = format!(
                        "{}: {}",
                        state.i18n.tr("The part does not suit"),
                        misfits.join(", ")
                    );
                }
                true
            }
            Ok(()) => next_device(state, d),
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
    }
}

/// The body of device selection: automatic filter, main parts, the highlighted part's
/// functions and templates, OK and Cancel.
pub fn selection_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DeviceSelection,
) -> Answer {
    let fmt = state.display_format();
    let dt = state
        .session()
        .and_then(|s| s.doc.get(d.main))
        .map(|o| {
            seized_core::device_tag::shown(&state.session().unwrap().doc, o, &state.completion())
        })
        .unwrap_or_default();
    ui.strong(format!("{} {dt}", i.tr("Device")));
    // FUN-041: the automatic filter.
    let mut refresh = false;
    ui.horizontal(|ui| {
        refresh |= ui
            .checkbox(&mut d.filter_active, i.tr("Automatic filter active"))
            .changed();
    });
    if d.filter_active && !d.filter.is_empty() {
        let reg = seized_core::props::PropertyRegistry::shared();
        egui::Grid::new("device_selection_filter")
            .striped(true)
            .show(ui, |ui| {
                for r in &mut d.filter {
                    refresh |= ui.checkbox(&mut r.apply, "").changed();
                    let name = reg
                        .get(parts::CLASS, &r.part_key)
                        .map_or(r.part_key.as_str(), |x| x.name.as_str());
                    ui.label(i.tr(name));
                    let resp = ui.text_edit_singleline(&mut r.value);
                    refresh |= resp.lost_focus();
                    ui.end_row();
                }
            });
    }
    if refresh {
        d.error = state
            .remember_filter(d)
            .and_then(|()| state.refresh_device_selection(d))
            .err();
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
    });
    ui.separator();
    let Some(db) = state.parts.as_ref() else {
        return Answer::Cancelled;
    };
    let central = &db.session.doc;
    let needle = d.find.trim().to_lowercase();
    ui.columns(2, |cols| {
        // The main parts list (FUN-039).
        cols[0].strong(i.tr("Main parts"));
        egui::ScrollArea::vertical()
            .id_salt("device_selection_parts")
            .max_height(300.0)
            .show(&mut cols[0], |ui| {
                if d.fits.is_empty() {
                    ui.weak(i.tr("No part suits the device"));
                }
                for (k, fit) in d.fits.iter().enumerate() {
                    let Some(p) = central.get(fit.part) else {
                        continue;
                    };
                    let text = format!(
                        "{}  {}  {}",
                        Part(p).label(),
                        p.text("part.type_number"),
                        p.get(parts::MANUFACTURER_KEY)
                            .map(|v| v.display(&fmt))
                            .unwrap_or_default()
                    );
                    if !needle.is_empty() && !text.to_lowercase().contains(&needle) {
                        continue;
                    }
                    if ui
                        .selectable_label(d.highlighted == Some(k), text)
                        .clicked()
                    {
                        d.highlighted = Some(k);
                    }
                }
            });
        // The functions and templates of the highlighted part, the new ones in italics.
        cols[1].strong(i.tr("Functions / templates"));
        if let Some(fit) = d.highlighted.and_then(|h| d.fits.get(h)) {
            let project = state.session().map(|s| &s.doc);
            egui::Grid::new("device_selection_preview")
                .striped(true)
                .show(&mut cols[1], |ui| {
                    ui.strong(i.tr("Template"));
                    ui.strong(i.tr("Function"));
                    ui.end_row();
                    for (f, t) in &fit.pairs {
                        let label = central
                            .get(*t)
                            .map(|t| ft::label(t, &state.lang))
                            .unwrap_or_default();
                        ui.label(label);
                        let shown = project
                            .and_then(|doc| doc.get(*f).map(|o| (doc, o)))
                            .map(|(doc, o)| {
                                seized_core::device_tag::shown(doc, o, &state.completion())
                            })
                            .unwrap_or_default();
                        ui.label(shown);
                        ui.end_row();
                    }
                    for t in &fit.unused {
                        let label = central
                            .get(*t)
                            .map(|t| ft::label(t, &state.lang))
                            .unwrap_or_default();
                        ui.label(egui::RichText::new(label).italics());
                        ui.label(egui::RichText::new(i.tr("new function")).italics());
                        ui.end_row();
                    }
                    for f in &fit.unmatched {
                        ui.label("");
                        let shown = project
                            .and_then(|doc| doc.get(*f).map(|o| (doc, o)))
                            .map(|(doc, o)| {
                                seized_core::device_tag::shown(doc, o, &state.completion())
                            })
                            .unwrap_or_default();
                        ui.label(egui::RichText::new(shown).weak())
                            .on_hover_text(i.tr("No template of the part"));
                        ui.end_row();
                    }
                });
        }
    });
    accessories_ui(state, ui, i, d);
    if !d.queue.is_empty() {
        ui.checkbox(
            &mut d.apply_all,
            format!(
                "{} ({})",
                i.tr("Apply to all selected devices"),
                d.queue.len() + 1
            ),
        );
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match d.highlighted.and_then(|h| d.fits.get(h)).cloned() {
            Some(fit) => Answer::Chosen(fit),
            None => {
                d.error = Some(i.tr("Choose a part").to_string());
                Answer::Open
            }
        },
        Some(false) => Answer::Cancelled,
        None => Answer::Open,
    }
}

/// The accessories of the highlighted part (FUN-039): required ones and complete lists
/// preselected, optional ones and the entries of other lists taken with a click.
fn accessories_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut DeviceSelection) {
    let Some(part) = d.highlighted.and_then(|h| d.fits.get(h)).map(|f| f.part) else {
        return;
    };
    if d.accessories_of != Some(part) {
        d.accessories = state.preselected_accessories(part);
        d.accessories_of = Some(part);
    }
    let Some(db) = state.parts.as_ref() else {
        return;
    };
    let doc = &db.session.doc;
    let Some(p) = doc.get(part) else { return };
    let offers = ps::offers(doc, p);
    if offers.is_empty() {
        return;
    }
    ui.separator();
    ui.strong(i.tr("Accessories"));
    let mut toggle =
        |ui: &mut egui::Ui, number: &str, variant: &str, label: String, fixed: bool| {
            let key = (number.to_string(), variant.to_string());
            let mut on = d.accessories.contains(&key);
            if ui
                .add_enabled(!fixed, egui::Checkbox::new(&mut on, label))
                .changed()
            {
                if on {
                    d.accessories.push(key);
                } else {
                    d.accessories.retain(|k| *k != key);
                }
            }
        };
    for o in &offers {
        match o {
            ps::Offer::Part {
                required,
                number,
                variant,
                ..
            } => {
                let tag = if *required {
                    i.tr("required")
                } else {
                    i.tr("optional")
                };
                toggle(ui, number, variant, format!("{number} ({tag})"), *required);
            }
            ps::Offer::List {
                name,
                complete,
                entries,
                ..
            } => {
                ui.label(format!("{} {name}", i.tr("Accessory list")));
                ui.indent(("acc_list", name), |ui| {
                    for (n, v) in entries {
                        toggle(ui, n, v, n.clone(), *complete);
                    }
                });
            }
        }
    }
}

/// The next device of the run (FUN-037: once per main function); true when none is left.
fn next_device(state: &mut AppState, d: &mut DeviceSelection) -> bool {
    match state.advance(std::mem::take(&mut d.queue)) {
        Ok(Some(next)) => {
            *d = next;
            false
        }
        Ok(None) => true,
        Err(e) => {
            state.status = e;
            true
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn automatic_selection_one_choice_for_all_and_changed_definitions() {
        // FUN-040: automatic device selection skips a device whose part suits it and
        // completes a typed part; "change symbol if function differs" gives the function the
        // template's definition. FUN-037: one choice goes to every selected device it suits.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coils: Vec<ObjectId> = (0..3)
            .map(|k| {
                s.place_symbol(
                    page,
                    seized_geom::Point::new(100.0 + 60.0 * k as f64, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        let coil_def = s
            .session()
            .unwrap()
            .doc
            .get(coils[0])
            .unwrap()
            .text(function::DEFINITION_KEY)
            .to_string();
        let lib = seized_core::function_definitions::library();
        // An exact definition of the coil's group other than the function's own.
        let group = lib.get(&coil_def).unwrap().group_key().to_string();
        let exact = lib
            .definitions
            .iter()
            .find(|d| !d.general && !d.deprecated && d.group_key() == group && d.key != coil_def)
            .map(|d| d.key.clone());
        let db = s.parts.as_mut().unwrap();
        let (p, c) = parts::new_part(&db.session.doc, db.root, "COIL", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let template_def = exact.clone().unwrap_or_else(|| coil_def.clone());
        let (_, c) = ft::add(&db.session.doc, p, &template_def).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        s.set_setting(CHANGE_SYMBOL_SETTING, Value::Bool(true))
            .unwrap();
        // FUN-037: chosen for the first, given to all three.
        let sel = s
            .device_selection_for(coils[0], coils[1..].to_vec())
            .unwrap();
        let fit = sel.fits.first().cloned().expect("the coil part suits");
        s.select_device(coils[0], &fit, &[]).unwrap();
        let misfits = s.select_for_all(&coils[1..], p, &[]);
        assert!(misfits.is_empty(), "{misfits:?}");
        let doc = &s.session().unwrap().doc;
        for c in &coils {
            assert_eq!(pr::rows(doc, *c)[0].number, "COIL");
            if exact.is_some() {
                assert_eq!(
                    doc.get(*c).unwrap().text(function::DEFINITION_KEY),
                    template_def,
                    "the template's definition"
                );
            }
        }
        // FUN-040: automatic selection: suitable devices need no dialog.
        s.set_setting(AUTOMATIC_SETTING, Value::Bool(true)).unwrap();
        assert!(s.advance(coils.clone()).unwrap().is_none());
        // A typed part number found in the database is completed without the dialog.
        let k4 = s
            .place_symbol(
                page,
                seized_geom::Point::new(400.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let c = pr::set_rows(doc, k4, &[Row::new("COIL", "")]).unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("typed", c)
            .unwrap();
        assert!(s.advance(vec![k4]).unwrap().is_none());
        // A device without parts still needs the dialog.
        let k5 = s
            .place_symbol(
                page,
                seized_geom::Point::new(460.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        assert!(s.advance(vec![k5]).unwrap().is_some());
    }

    #[test]
    fn a_pipe_class_with_two_parts_offers_just_those() {
        // PRE-032 acceptance: of three suitable parts, the two of the function's pipe
        // class are offered.
        use seized_core::segment_template as st;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let coil = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let def = s
            .session()
            .unwrap()
            .doc
            .get(coil)
            .unwrap()
            .text(function::DEFINITION_KEY)
            .to_string();
        // Templates need an exact definition of the coil's group.
        let lib = seized_core::function_definitions::library();
        let group = lib.get(&def).unwrap().group_key().to_string();
        let def = lib
            .definitions
            .iter()
            .find(|d| !d.general && !d.deprecated && d.group_key() == group)
            .map(|d| d.key.clone())
            .unwrap();
        let db = s.parts.as_mut().unwrap();
        for n in ["V.1", "V.2", "V.3"] {
            let (p, c) = parts::new_part(&db.session.doc, db.root, n, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            let (_, c) = ft::add(&db.session.doc, p, &def).unwrap();
            db.session.commit("t", vec![c]).unwrap();
        }
        let all = s.device_selection_for(coil, Vec::new()).unwrap().fits.len();
        assert_eq!(all, 3);
        let root = s.project.as_ref().unwrap().root;
        let doc = &s.session().unwrap().doc;
        let (_, mut ch) = st::create(
            doc,
            root,
            &st::Template {
                name: "PN16".into(),
                description: String::new(),
                kind: st::Kind::PipeClass,
                definition: String::new(),
                values: Default::default(),
                parts: vec![("V.1".into(), String::new()), ("V.3".into(), String::new())],
                children: Vec::new(),
            },
        )
        .unwrap();
        ch.push(seized_core::command::Change::set(
            coil,
            st::PIPE_CLASS_KEY,
            Value::Text("PN16".into()),
        ));
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("class", ch)
            .unwrap();
        let fits = s.device_selection_for(coil, Vec::new()).unwrap().fits;
        let db = &s.parts.as_ref().unwrap().session.doc;
        let numbers: Vec<&str> = fits
            .iter()
            .map(|f| Part(db.get(f.part).unwrap()).number())
            .collect();
        assert_eq!(numbers, ["V.1", "V.3"]);
    }

    #[test]
    fn a_module_chosen_for_a_device_box_distributes_its_positions() {
        // FUN-038 acceptance: assigning a module to a device box distributes its parts to
        // the main functions inside; PART-024: the box carries the module part.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let c = s.completion();
        let (b, changes) = seized_core::boxes::new_device_box(
            &s.session().unwrap().doc,
            page,
            seized_core::boxes::DEVICE_BOX_KEY,
            seized_geom::Shape::Rectangle {
                corner: seized_geom::Point::new(50.0, 50.0),
                width: 300.0,
                height: 300.0,
                angle: 0.0,
            },
            &c,
        )
        .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("box", changes)
            .unwrap();
        s.set_property(&[b], function::MAIN_KEY, 0, Some(Value::Bool(true)))
            .unwrap();
        let k = s
            .place_symbol(
                page,
                seized_geom::Point::new(150.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.set_property(&[k], "dt_id", 0, Some(Value::Text("1".into())))
            .unwrap();
        assert_eq!(s.inside_box(b), [k]);
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let mut made = Vec::new();
        for n in ["MOD", "SUB"] {
            let (p, c) = parts::new_part(&db.session.doc, root, n, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            made.push(p);
        }
        db.session
            .commit(
                "module",
                vec![Change::set(
                    made[0],
                    parts::RECORD_TYPE_KEY,
                    Value::Int(seized_core::format::Choice::code(parts::RecordType::Module)),
                )],
            )
            .unwrap();
        let (_, c) = ps::POSITIONS.add(
            &db.session.doc,
            made[0],
            &[
                (ps::POS_PART_KEY, Value::Text("SUB".into())),
                (ps::POS_DT_ID_KEY, Value::Text("1".into())),
                (ps::POS_QUANTITY_KEY, Value::Int(2)),
            ],
        );
        db.session.commit("pos", vec![c]).unwrap();
        let fit = Fit {
            part: made[0],
            pairs: Vec::new(),
            unused: Vec::new(),
            unmatched: Vec::new(),
            swapped: Vec::new(),
        };
        s.select_device(b, &fit, &[]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(pr::rows(doc, b)[0].number, "MOD");
        let at_k = pr::rows(doc, k);
        assert_eq!((at_k[0].number.as_str(), at_k[0].count), ("SUB", 2));
        assert!(pr::stored(doc, "SUB", "").is_some());
    }

    #[test]
    fn device_selection_creates_the_contactors_functions_and_stores_its_part() {
        // T5.8 AC: selecting a contactor part creates its coil and contacts; the part is
        // stored at the main function. FUN-041 acceptance: filtering the coil voltage "24*"
        // lists only matching coils.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k1 = s
            .place_symbol(
                page,
                seized_geom::Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let coil_def = s
            .session()
            .unwrap()
            .doc
            .get(k1)
            .unwrap()
            .text(function::DEFINITION_KEY)
            .to_string();
        let lib = seized_core::function_definitions::library();
        let exact_coil = if lib.get(&coil_def).is_some_and(|d| d.general) {
            lib.definitions
                .iter()
                .find(|d| !d.general && d.group_key() == lib.get(&coil_def).unwrap().group_key())
                .unwrap()
                .key
                .clone()
        } else {
            coil_def.clone()
        };
        let no = lib
            .definitions
            .iter()
            .find(|d| !d.general && !d.deprecated && d.key.contains("/no_contact/no_contact_2"))
            .unwrap()
            .key
            .clone();
        let volt = |t: &str| {
            Value::Quantity(
                seized_core::units::Quantity::parse(
                    seized_core::units::UnitGroup::Voltage,
                    t,
                    None,
                )
                .unwrap(),
            )
        };
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        for (n, v) in [("K24", "24 V"), ("K230", "230 V")] {
            let (p, c) = parts::new_part(&db.session.doc, root, n, "").unwrap();
            db.session.commit("p", vec![c]).unwrap();
            db.session
                .commit("v", vec![Change::set(p, "part.coil_voltage", volt(v))])
                .unwrap();
            for def in [&exact_coil, &no, &no] {
                let (_, c) = ft::add(&db.session.doc, p, def).unwrap();
                db.session.commit("t", vec![c]).unwrap();
            }
        }
        s.set_setting(OVERWRITE_SETTING, Value::Bool(true)).unwrap();
        s.set_setting(USE_DATA_SETTING, Value::Bool(true)).unwrap();
        s.open_device_selection(&[k1]).unwrap();
        let Some(crate::state::Dialog::DeviceSelection(mut d)) = s.dialog.take() else {
            panic!("the dialog")
        };
        assert_eq!(d.fits.len(), 2);
        // The automatic filter: the function's voltage, 24 V.
        s.set_property(&[k1], "coil_voltage", 0, Some(volt("24 V")))
            .unwrap();
        let mut d2 = s.device_selection_for(k1, Vec::new()).unwrap();
        let row = d2
            .filter
            .iter_mut()
            .find(|r| r.part_key == "part.coil_voltage")
            .expect("a voltage row");
        row.value = "24*".into();
        row.apply = true;
        d2.filter_active = true;
        s.refresh_device_selection(&mut d2).unwrap();
        assert_eq!(d2.fits.len(), 1);
        let chosen = d2.fits[0].clone();
        assert_eq!(
            Part(
                s.parts
                    .as_ref()
                    .unwrap()
                    .session
                    .doc
                    .get(chosen.part)
                    .unwrap()
            )
            .number(),
            "K24"
        );
        // Remembered for coils.
        s.remember_filter(&d2).unwrap();
        assert!(s.automatic_filter(k1).iter().any(|r| r.apply));
        d.highlighted = None;
        // PART-022, FUN-039: a required accessory of the part comes along.
        let db = s.parts.as_mut().unwrap();
        let (cap, c) = parts::new_part(&db.session.doc, root, "CAP", "").unwrap();
        db.session.commit("cap", vec![c]).unwrap();
        db.session
            .commit(
                "accessory",
                vec![Change::set(cap, ps::IS_ACCESSORY_KEY, Value::Bool(true))],
            )
            .unwrap();
        let (_, c) = ps::ACCESSORIES.add(
            &db.session.doc,
            chosen.part,
            &[
                (ps::ACC_PART_KEY, Value::Text("CAP".into())),
                (ps::ACC_REQUIRED_KEY, Value::Bool(true)),
            ],
        );
        db.session.commit("row", vec![c]).unwrap();
        let accessories = s.preselected_accessories(chosen.part);
        assert_eq!(accessories, [("CAP".to_string(), String::new())]);
        s.select_device(k1, &chosen, &accessories).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(pr::rows(doc, k1)[0].number, "K24");
        assert_eq!(pr::rows(doc, k1)[1].number, "CAP");
        assert!(pr::stored(doc, "CAP", "").is_some());
        let contacts = doc
            .of_class(function::CLASS)
            .filter(|o| o.text(function::DEFINITION_KEY) == no)
            .count();
        assert_eq!(contacts, 2, "the contacts are created");
        assert!(pr::stored(doc, "K24", "").is_some());
        // FUN-051: from a second coil's Parts tab, the choice goes to the rows and the
        // function dialog's OK applies it with them.
        let k2 = s
            .place_symbol(
                page,
                seized_geom::Point::new(200.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.open_component(k2);
        let Some(crate::state::Dialog::Component(mut cd)) = s.dialog.take() else {
            panic!("the function's dialog")
        };
        let mut tab = cd.parts.take().expect("a Parts tab");
        let sel = s.device_selection_for(k2, Vec::new()).unwrap();
        let fit = sel.fits[0].clone();
        tab.rows = s.rows_with_device_part(k2, &fit, &tab.rows, &[]).unwrap();
        tab.changed = true;
        tab.fit = Some(fit);
        cd.parts = Some(tab);
        assert!(s.apply_component(&cd).unwrap());
        let doc = &s.session().unwrap().doc;
        assert_eq!(pr::rows(doc, k2).len(), 1);
        let contacts = doc
            .of_class(function::CLASS)
            .filter(|o| o.text(function::DEFINITION_KEY) == no)
            .count();
        assert_eq!(contacts, 4, "K2's contacts too");
    }
}
