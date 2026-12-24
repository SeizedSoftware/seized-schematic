//! The device navigator (T3.9; spec FUN-013, FUN-014, FUN-018): the project's devices by
//! structure identifiers, each with its functions and whether they are placed. Selecting a
//! function marks the other functions of its device; a double-click on a placed one goes
//! to it on its page; the pop-up menu goes to it, opens its properties or deletes.

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use eframe::egui;
use seized_core::device_tree::{self, DeviceRow, FunctionRow};
use seized_core::object::ObjectId;
use seized_core::page::PageRef;

/// Functions dragged from the navigator (UI-022): dropped on a page, they are placed.
#[derive(Debug, Clone, PartialEq)]
pub struct DraggedFunctions(pub Vec<ObjectId>);

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceNav {
    pub find: String,
    /// The selected functions.
    pub selected: Vec<ObjectId>,
    /// Tree or list (FUN-013), with the list's preselection (FUN-014).
    pub mode: crate::nav_commands::ListMode,
}

/// One row of the list view (FUN-013): a function with its DT, label and page.
#[derive(Debug, Clone, PartialEq)]
pub struct ListRow {
    pub id: ObjectId,
    pub tag: String,
    pub label: String,
    pub page: String,
    pub placed: bool,
}

/// The list view's rows (FUN-013): every function of `tree` whose device `matches`, within
/// `preselection` when there is one, in tree order (the list sorts by its columns).
pub fn list_rows(
    tree: &[seized_core::device_tree::StructureRow],
    matches: impl Fn(&DeviceRow) -> bool,
    preselection: Option<&[ObjectId]>,
    pages: &std::collections::HashMap<ObjectId, String>,
) -> Vec<ListRow> {
    tree.iter()
        .flat_map(|s| &s.devices)
        .filter(|d| matches(d))
        .flat_map(|d| {
            d.functions.iter().map(|f| ListRow {
                id: f.id,
                tag: d.tag.clone(),
                label: f.label.clone(),
                page: f
                    .page
                    .and_then(|p| pages.get(&p).cloned())
                    .unwrap_or_default(),
                placed: f.page.is_some(),
            })
        })
        .filter(|r| preselection.is_none_or(|p| p.contains(&r.id)))
        .collect()
}

impl AppState {
    /// What the graphical preview shows for a navigator's selection (FUN-018, UI-040): the
    /// pages of the selected placed objects with where they lie, in page order.
    pub fn object_preview(&self) -> Vec<(ObjectId, Vec<seized_geom::Point>)> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let mut pages: Vec<(ObjectId, Vec<seized_geom::Point>)> = Vec::new();
        let mut mark = |page: ObjectId, at: Option<seized_geom::Point>| {
            let i = match pages.iter().position(|(p, _)| *p == page) {
                Some(i) => i,
                None => {
                    pages.push((page, Vec::new()));
                    pages.len() - 1
                }
            };
            pages[i].1.extend(at);
        };
        for id in &self.preview_ids {
            let Some(o) = doc.get(*id) else {
                continue;
            };
            // A connection shows the pages it is drawn on.
            if o.class == seized_core::connection::CLASS {
                for p in seized_core::connection::ConnectionRef(o).pages() {
                    mark(p, None);
                }
                continue;
            }
            // A page shows itself (MAC-011: a page macro's first page).
            if o.class == seized_core::props::class::PAGE {
                mark(o.id, None);
                continue;
            }
            // PRE-014: a segment shows the pages assigned to it and those it is placed on.
            if o.class == seized_core::segments::CLASS {
                for p in seized_core::planning::pages(doc, o) {
                    mark(p, None);
                }
                for p in seized_core::segment_graphics::placements_of(doc, o.id) {
                    let at = seized_core::graphics::shape_of(p).map(|s| s.bounds().center());
                    if let Some(page) = p.parent {
                        mark(page, at);
                    }
                }
                continue;
            }
            let on_page = o
                .parent
                .and_then(|p| doc.get(p))
                .filter(|p| p.class == seized_core::props::class::PAGE);
            // An object without an insertion point (a macro box) shows its page unmarked.
            if let Some(page) = on_page {
                mark(page.id, seized_core::component::insertion_point(o));
            }
        }
        let order = seized_core::page::pages(doc, &self.page_structure);
        pages.sort_by_key(|(p, _)| order.iter().position(|r| r.0.id == *p));
        pages
    }

    /// Places functions dropped on `page` (UI-022): the unplaced ones hang on the cursor with
    /// a symbol of their definition, one per click; without such a symbol the symbol
    /// selection opens.
    pub fn drop_functions(&mut self, page: ObjectId, ids: Vec<ObjectId>) {
        // CAB-044: on a topology page they become topology functions.
        if crate::topology_ui::is_topology_page(self, page) {
            self.drop_on_topology(page, ids);
            return;
        }
        // TRM-023, TRM-040: placed terminals and pins dragged from their navigators are
        // copied: unplaced copies of them are placed.
        let placed_terminals: Vec<seized_core::object::Object> =
            self.session().map_or_else(Vec::new, |s| {
                ids.iter()
                    .filter_map(|id| s.doc.get(*id))
                    .filter(|o| {
                        (seized_core::terminal::is_terminal(o) || seized_core::plug::is_pin(o))
                            && seized_core::function::Function(o).is_placed(&s.doc)
                    })
                    .cloned()
                    .collect()
            });
        let mut ids = ids;
        if !placed_terminals.is_empty()
            && let Some(root) = self.project.as_ref().map(|p| p.root)
        {
            let (pairs, changes) = seized_core::component::unplaced_copies(
                &placed_terminals,
                root,
                &self.completion(),
            );
            let label = self.i18n.tr("Copy terminals").to_string();
            if let Some(p) = self.project.as_mut()
                && p.session.commit(&label, changes).is_ok()
            {
                ids.extend(pairs.into_iter().map(|(_, copy)| copy));
            }
        }
        let ids: Vec<ObjectId> = self.session().map_or_else(Vec::new, |s| {
            ids.into_iter()
                .filter(|id| {
                    s.doc
                        .get(*id)
                        .is_some_and(|o| !seized_core::function::Function(o).is_placed(&s.doc))
                })
                .collect()
        });
        if ids.is_empty() {
            return;
        }
        self.focus_page(page);
        let d = self.place_functions_dialog(ids);
        match d.selected.clone() {
            Some((library, number)) => {
                // DEV-061: the variant kept for the function's category, if any.
                let variant = self
                    .session()
                    .and_then(|s| seized_core::component::symbol(&s.doc, &library, number))
                    .map_or(seized_core::symbol::VariantName::A, |sym| {
                        d.existing.first().map_or_else(
                            || sym.default_variant(None),
                            |id| self.variant_for(*id, &sym),
                        )
                    });
                self.start_tool(crate::tools::Tool::PlaceSymbol {
                    library,
                    number,
                    variant,
                    ctrl_travel: 0.0,
                    first: None,
                    existing: d.existing,
                });
            }
            None => self.dialog = Some(Dialog::SymbolSelect(d)),
        }
    }

    /// Opens the page of placed function `id` with the function selected and the keyboard
    /// cursor on its insertion point (FUN-018, Go to (graphic)).
    pub fn go_to_function(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the function no longer exists")?;
        if !seized_core::function::Function(o).is_placed(doc) {
            return Err("The function is not placed".into());
        }
        let page = o.parent.ok_or("the function is not placed")?;
        let at = seized_core::component::insertion_point(o);
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        if let Some(at) = at {
            self.jump_to(page, at, false)?;
        }
        Ok(())
    }

    /// The functions the navigator marks (FUN-013): all functions of the selected ones'
    /// devices.
    pub fn device_nav_marked(&self) -> std::collections::HashSet<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Default::default();
        };
        let c = self.completion();
        self.device_nav
            .selected
            .iter()
            .flat_map(|id| seized_core::function::device_of(doc, *id, &c))
            .collect()
    }

    /// The two functions the exchange of DTs works on (DEV-045): two selected on the page,
    /// else two selected in the device navigator.
    pub fn exchange_pair(&self) -> Option<(ObjectId, ObjectId)> {
        let doc = &self.session()?.doc;
        let on_page: Vec<ObjectId> = self
            .element_selection
            .page
            .map(|p| self.selected_elements(p))
            .unwrap_or_default()
            .into_iter()
            .filter(|o| o.class == seized_core::function::CLASS)
            .map(|o| o.id)
            .collect();
        let ids = if on_page.len() == 2 {
            on_page
        } else {
            self.device_nav.selected.clone()
        };
        match ids[..] {
            [a, b] if doc.get(a).is_some() && doc.get(b).is_some() => Some((a, b)),
            _ => None,
        }
    }

    /// Exchanges the DTs of the devices of the two functions (DEV-045), one step.
    pub fn exchange_devices(&mut self) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let (a, b) = self
            .exchange_pair()
            .ok_or("Select a function of each of two devices")?;
        let c = self.completion();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = seized_core::function::exchange_devices(&p.session.doc, a, b, &c)?;
        let label = self.i18n.tr("Exchange DTs").to_string();
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// Converts the selected components into plain graphics (GED-030), one step.
    pub fn convert_to_graphic(&mut self) -> Result<(), String> {
        let page = self.element_selection.page.ok_or("Select a component")?;
        let ids: Vec<ObjectId> = self
            .selected_elements(page)
            .into_iter()
            .filter(|o| o.class == seized_core::function::CLASS)
            .map(|o| o.id)
            .collect();
        if ids.is_empty() {
            return Err("Select a component".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for id in &ids {
            changes.extend(seized_core::component::to_graphic(doc, *id)?);
        }
        let label = self.i18n.tr("Convert to graphic").to_string();
        self.commit_on_page(page, label, changes)?;
        self.element_selection.clear();
        Ok(())
    }

    /// Copies functions `ids`, placed and unplaced, with the unplaced auxiliaries of the main
    /// functions managing theirs (FUN-031, DEV-065), to the element clipboard.
    pub fn copy_functions(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let functions: Vec<seized_core::object::Object> =
            ids.iter().filter_map(|id| doc.get(*id)).cloned().collect();
        if functions.is_empty() {
            return Err("Select functions".into());
        }
        let (objects, dts) = self.copy_set(&functions);
        let n = objects.len();
        let description = self.i18n.tr("Functions").to_string();
        let elements = crate::clipboard::Elements {
            objects,
            dts,
            smart: None,
        };
        self.put_elements(description, elements, None);
        self.status = format!("{n} {}", self.i18n.tr("function(s) copied"));
        Ok(())
    }

    /// Whether the clipboard holds functions to paste into the device navigator.
    pub fn can_paste_functions(&self) -> bool {
        self.clipboards.current().is_some_and(|c| {
            c.objects
                .iter()
                .any(|o| o.class == seized_core::function::CLASS)
        })
    }

    /// Pastes the clipboard's functions into the device navigator, as one step: unplaced
    /// copies with their full DT, whether copied placed or not (FUN-031, ADR-0022).
    pub fn paste_functions(&mut self) -> Result<Vec<ObjectId>, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let objects = &self
            .clipboards
            .current()
            .ok_or("the clipboard is empty")?
            .objects;
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let (pairs, changes) =
            seized_core::component::unplaced_copies(objects, root, &self.completion());
        if changes.is_empty() {
            return Err("the clipboard holds no functions".into());
        }
        let label = self.i18n.tr("Paste functions").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        let ids: Vec<ObjectId> = pairs.into_iter().map(|(_, copy)| copy).collect();
        self.device_nav.selected = ids.clone();
        Ok(ids)
    }

    /// Deletes functions `ids`, placed and unplaced, as one step (FUN-014).
    pub fn delete_functions(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        // DEV-064: protected functions cannot be deleted in navigators.
        if ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .any(seized_core::protection::device)
        {
            return Err("Device-protected functions cannot be deleted".into());
        }
        // DEV-065: a main function managing its unplaced auxiliaries takes them along.
        let ids = seized_core::function::with_managed_auxiliaries(doc, ids, &self.completion());
        let changes: Vec<_> = ids
            .iter()
            .filter(|id| doc.get(**id).is_some())
            .map(|id| seized_core::command::Change::Remove(*id))
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Delete functions").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.device_nav.selected.clear();
        self.element_selection.ids.retain(|id| !ids.contains(id));
        Ok(())
    }
}

/// What a row asks for.
enum Ask {
    Select(ObjectId, bool),
    /// All functions of a device (its header clicked).
    SelectAll(Vec<ObjectId>),
    GoTo(ObjectId),
    /// Number the devices of these functions offline (FUN-014, NUM-033).
    Number(Vec<ObjectId>),
    /// A manual saddle jumper over these terminals, internal or external, or deleting
    /// theirs (TRM-012).
    Jumper(Vec<ObjectId>, bool, bool),
    Properties(Vec<ObjectId>),
    /// Properties in global editing (DEV-047).
    PropertiesGlobal(ObjectId),
    Delete(Vec<ObjectId>),
    Copy(Vec<ObjectId>),
    Paste,
    /// New function(s) for this full DT, preselecting this definition (FUN-014, FUN-017).
    New(String, String, bool),
    Rename(Vec<ObjectId>, String),
    /// Place unplaced functions with a symbol (FUN-029).
    Place(Vec<ObjectId>),
    /// Return placements (FUN-055).
    Unplace(Vec<ObjectId>),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
    /// A new device under these structure identifiers (NUM-026; none: the project root).
    NewDevice(Vec<(seized_core::identifier::Block, String)>),
    /// Generate part from the device of this function (FUN-046).
    GeneratePart(ObjectId),
    /// Activate (true) or deactivate device protection of the devices of these functions
    /// (DEV-066).
    DeviceProtection(Vec<ObjectId>, bool),
}

/// The device protection commands for `ids` in a context menu (DEV-066).
fn protection_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    ids: impl Fn() -> Vec<ObjectId>,
    ask: &mut Option<Ask>,
) {
    for (label, on) in [
        ("Activate device protection", true),
        ("Deactivate device protection", false),
    ] {
        if ui.button(i.tr(label)).clicked() {
            *ask = Some(Ask::DeviceProtection(ids(), on));
            ui.close();
        }
    }
}

/// The Generate functions dialog (FUN-017); without a pattern it makes one function and
/// opens its properties (New).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct GenerateDialog {
    pub full_dt: String,
    pub definition: String,
    /// For a definition with a variable count.
    pub points: usize,
    pub pattern: String,
    /// New functions (a pattern) or one new function.
    pub several: bool,
    pub choosing: Option<crate::function_definitions_ui::DefinitionsDialog>,
    /// A new device (NUM-026): its structure identifiers; the DT is proposed once a definition
    /// is chosen.
    pub structure: Option<Vec<(seized_core::identifier::Block, String)>>,
    /// The functions are of the topology: routing points, paths and targets of a network
    /// (CAB-058).
    pub topology: bool,
    pub error: Option<String>,
}

/// The Rename dialog of a device (FUN-014): its full DT as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct RenameDialog {
    pub functions: Vec<ObjectId>,
    pub full_dt: String,
    pub error: Option<String>,
}

impl AppState {
    /// [`Self::create_functions`]; a single function opens its properties.
    pub fn generate_functions(&mut self, d: &GenerateDialog) -> Result<Vec<ObjectId>, String> {
        let ids = self.create_functions(d)?;
        if let [one] = ids[..] {
            self.open_component(one);
        }
        Ok(ids)
    }

    /// Creates the functions of `d` unplaced, one step.
    pub fn create_functions(&mut self, d: &GenerateDialog) -> Result<Vec<ObjectId>, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        if d.definition.is_empty() {
            return Err("Choose a function definition".into());
        }
        let syntax = self.page_structure.syntax.clone();
        let dt = seized_core::device_tag::DtSettings::from_settings(&self.settings);
        let blocks = seized_core::device_tag::from_displayed(
            &d.full_dt,
            &seized_core::device_tag::Context::default(),
            &syntax,
            &dt,
        )
        .map_err(|e| e.to_string())?;
        let designations = if d.several {
            let v = seized_core::numbering_pattern::expand(&d.pattern)?;
            if v.is_empty() {
                return Err("The numbering pattern gives no functions".into());
            }
            v
        } else {
            vec![String::new()]
        };
        let p = self.project.as_ref().ok_or("no project is open")?;
        let (ids, mut changes) = seized_core::function::generate(
            &p.session.doc,
            p.root,
            &d.definition,
            &blocks,
            Some(d.points),
            &designations,
            &self.completion(),
        )?;
        if d.topology {
            for c in &mut changes {
                if let seized_core::command::Change::Insert(o) = c {
                    seized_core::topology::make_topology(o);
                }
            }
        }
        // TRM-004: generated terminals go to the end of a sorted strip.
        changes.extend(seized_core::terminal::positions_for_new(
            &p.session.doc,
            &blocks,
            &ids,
            &self.completion(),
        ));
        let label = self.i18n.tr("New functions").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(ids)
    }

    /// Gives the functions of `d` its DT (FUN-014 Rename).
    pub fn rename_device(&mut self, d: &RenameDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let syntax = self.page_structure.syntax.clone();
        let dt = seized_core::device_tag::DtSettings::from_settings(&self.settings);
        let blocks = seized_core::device_tag::from_displayed(
            &d.full_dt,
            &seized_core::device_tag::Context::default(),
            &syntax,
            &dt,
        )
        .map_err(|e| e.to_string())?;
        let p = self.project.as_mut().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let changes = seized_core::function::rename_device(doc, &d.functions, &blocks);
        let changes = seized_core::cable::carry_connections(doc, changes);
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Rename device").to_string();
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }
}

/// The Generate functions dialog; true when it closes.
pub fn generate_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut GenerateDialog,
) -> bool {
    use crate::function_definitions_ui::{Answer, DefinitionsDialog, dialog_ui};
    let lib = seized_core::function_definitions::library();
    let def = lib.get(&d.definition);
    egui::Grid::new("generate_functions")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Full DT"));
            ui.text_edit_singleline(&mut d.full_dt).labelled_by(l.id);
            ui.end_row();
            ui.label(i.tr("Function definition"));
            ui.horizontal(|ui| {
                ui.label(def.map_or("-", |d| d.name()));
                if ui.button("…").clicked() {
                    d.choosing = Some(DefinitionsDialog {
                        choosing: true,
                        selected: Some(d.definition.clone()),
                        ..Default::default()
                    });
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Number of connection points"));
            match def.and_then(|d| d.point_count()) {
                Some(n) => {
                    ui.label(n.to_string()).labelled_by(l.id);
                }
                None => {
                    ui.add(egui::DragValue::new(&mut d.points).range(1..=1000))
                        .labelled_by(l.id);
                }
            }
            ui.end_row();
            if d.several {
                let l = ui.label(i.tr("Numbering pattern"));
                ui.text_edit_singleline(&mut d.pattern)
                    .labelled_by(l.id)
                    .on_hover_text(i.tr("For example 1a,1b,2a-8b"));
                ui.end_row();
                ui.label(i.tr("Number of new functions"));
                // A pattern being typed is often not one yet: the reason on hover only, so
                // the window keeps its width.
                match seized_core::numbering_pattern::expand(&d.pattern) {
                    Ok(v) => ui.label(v.len().to_string()),
                    Err(e) => ui.label("–").on_hover_text(e),
                };
                ui.end_row();
            }
        });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(mut c) = d.choosing.take() {
        let mut keep = true;
        egui::Window::new(i.tr("Function definitions"))
            .collapsible(false)
            .resizable(false)
            .order(egui::Order::Foreground)
            .show(ui.ctx(), |ui| match dialog_ui(state, ui, i, &mut c) {
                Answer::Open => {}
                Answer::Closed => keep = false,
                Answer::Chosen(key) => {
                    d.definition = key;
                    keep = false;
                }
            });
        if keep {
            d.choosing = Some(c);
        } else if let Some(structure) = &d.structure
            && let Some(s) = state.session()
        {
            // NUM-026: the next free DT for the definition chosen.
            let c = state.completion();
            let tag =
                seized_core::component::proposed_unplaced(&s.doc, structure, &d.definition, &c);
            d.full_dt = seized_core::device_tag::full(&tag, &c.syntax);
        }
        return false;
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.generate_functions(d) {
            Ok(_) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The Rename dialog; true when it closes.
pub fn rename_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RenameDialog) -> bool {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Full DT"));
        ui.text_edit_singleline(&mut d.full_dt).labelled_by(l.id);
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.rename_device(d) {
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

/// The list view's columns (FUN-013), then the configured ones.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "device_nav_list",
    class: seized_core::function::CLASS,
    titles: &["DT", "Function", "Page"],
};

/// The list view (FUN-013): a function per row with its DT, label and page.
fn list_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    rows: &[ListRow],
    ask: &mut Option<Ask>,
) {
    let by_id: std::collections::HashMap<ObjectId, &ListRow> =
        rows.iter().map(|r| (r.id, r)).collect();
    let ids: Vec<ObjectId> = rows.iter().map(|r| r.id).collect();
    let own = |id: ObjectId, c: usize| {
        let Some(row) = by_id.get(&id) else {
            return String::new();
        };
        match c {
            0 if row.tag.is_empty() => i.tr("Without DT").to_string(),
            0 => row.tag.clone(),
            1 => row.label.clone(),
            _ if row.placed => row.page.clone(),
            _ => format!("({})", i.tr("unplaced")),
        }
    };
    let selected = state.device_nav.selected.clone();
    let mode = state.device_nav.mode.clone();
    let out = LIST.show(state, ui, i, &mode, &ids, own, |ui, id, text| {
        let Some(row) = by_id.get(&id) else { return };
        let resp = ui.selectable_label(selected.contains(&row.id), text);
        if resp.clicked() {
            *ask = Some(Ask::Select(row.id, ui.input(|inp| inp.modifiers.command)));
        }
        if resp.double_clicked() && row.placed {
            *ask = Some(Ask::GoTo(row.id));
        }
        resp.context_menu(|ui| {
            let these = if selected.contains(&row.id) {
                selected.clone()
            } else {
                vec![row.id]
            };
            if ui
                .add_enabled(row.placed, egui::Button::new(i.tr("Go to (graphic)")))
                .clicked()
            {
                *ask = Some(Ask::GoTo(row.id));
                ui.close();
            }
            if ui.button(i.tr("Properties")).clicked() {
                *ask = Some(Ask::Properties(these.clone()));
                ui.close();
            }
            if ui.button(i.tr("Number DT…")).clicked() {
                *ask = Some(Ask::Number(these.clone()));
                ui.close();
            }
            if let Some(c) = crate::nav_commands::menu(
                ui,
                i,
                &these,
                crate::nav_commands::Rows::Functions,
                Some(&mode),
            ) {
                *ask = Some(Ask::Common(c));
            }
        });
    });
    out.apply(state, &LIST, |s| &mut s.device_nav.mode);
}

/// The navigator's view and selection, for the shared commands.
fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.device_nav.mode, &mut s.device_nav.selected)
}

/// The panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.device_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.device_nav.selected != before {
        state.preview_ids = state.device_nav.selected.clone();
        state.part_preview.clear();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Devices"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    // FUN-013: the filter drop-down with its quick input.
    let out = crate::filter_ui::selector(ui, &i, "functions", &mut state.function_filter);
    crate::filter_ui::apply_selector(state, crate::filter_ui::FilterTarget::Functions, out);
    let doc = &state.session().expect("checked above").doc;
    let format = device_tree::format(&state.settings.text(device_tree::FORMAT_SETTING));
    let mut tree = device_tree::tree(&state.derived().expect("checked above"), format.as_ref());
    // A device shows with the functions passing the filter, when any does.
    for structure in &mut tree {
        for d in &mut structure.devices {
            d.functions
                .retain(|f| doc.get(f.id).is_some_and(|o| state.function_visible(o)));
        }
        structure.devices.retain(|d| !d.functions.is_empty());
    }
    let page_names: std::collections::HashMap<ObjectId, String> = tree
        .iter()
        .flat_map(|r| &r.devices)
        .flat_map(|d| &d.functions)
        .filter_map(|f| f.page)
        .filter_map(|p| Some((p, PageRef(doc.get(p)?).full_name(&state.page_structure))))
        .collect();
    // FUN-013: the functions of the selected functions' devices are marked.
    let marked = state.device_nav_marked();
    let mut ask = None;
    let can_paste = state.can_paste_functions();
    // The Find field takes the row's width: the buttons go before it.
    ui.horizontal(|ui| {
        // FUN-031: pasted here, functions come unplaced.
        if ui
            .add_enabled(can_paste, egui::Button::new(i.tr("Paste")))
            .on_hover_text(i.tr("Paste the copied functions, unplaced"))
            .clicked()
        {
            ask = Some(Ask::Paste);
        }
        if ui
            .button(i.tr("Configure…"))
            .on_hover_text(i.tr("Properties shown after each function"))
            .clicked()
            && let Err(e) = state.open_format_editor(crate::format_editor::Target::DeviceTree)
        {
            state.status = e;
        }
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.device_nav.find)
            .labelled_by(l.id);
    });
    let find = state.device_nav.find.to_lowercase();
    let matches = |d: &DeviceRow| {
        find.is_empty()
            || d.tag.to_lowercase().contains(&find)
            || d.functions
                .iter()
                .any(|f| f.label.to_lowercase().contains(&find))
    };
    // FUN-013: tree or list.
    ui.horizontal(|ui| {
        state.device_nav.mode.bar(ui, &i);
        // NUM-026: New on the project root: a proposal without structure identifiers.
        if ui.button(i.tr("New device…")).clicked() {
            ask = Some(Ask::NewDevice(Vec::new()));
        }
        // FUN-023: the device list opens from the device navigator.
        if ui.button(i.tr("Device list…")).clicked() {
            state.dialog = Some(Dialog::DeviceList(Box::default()));
        }
    });
    if state.device_nav.mode.list {
        let rows = list_rows(
            &tree,
            matches,
            state.device_nav.mode.preselection.as_deref(),
            &page_names,
        );
        list_ui(state, ui, &i, &rows, &mut ask);
    } else {
        egui::ScrollArea::vertical()
            .id_salt("device_nav")
            .show(ui, |ui| {
                if tree.is_empty() {
                    ui.weak(i.tr("No devices yet."));
                }
                for structure in &tree {
                    let devices: Vec<&DeviceRow> =
                        structure.devices.iter().filter(|d| matches(d)).collect();
                    if devices.is_empty() {
                        continue;
                    }
                    let title = match &structure.name {
                        Some(n) if n.is_empty() => i.tr("Without structure identifier").to_string(),
                        Some(n) => n.clone(),
                        None => i.tr("Without DT").to_string(),
                    };
                    let level = structure.block;
                    let (folder, _) = crate::widgets::collapsing(
                        ui,
                        ("device_structure", structure.name.clone()),
                        true,
                        &title,
                        |ui| {
                            // UI-020: the structure level's icon by its deepest block.
                            if let Some(b) = level {
                                crate::icons::badge(
                                    ui,
                                    crate::icons::ui::block(b),
                                    i.tr(b.label()),
                                );
                            }
                        },
                        |ui| {
                            for d in &devices {
                                device_ui(
                                    ui,
                                    &i,
                                    d,
                                    &state.device_nav.selected,
                                    &marked,
                                    &page_names,
                                    &mut ask,
                                );
                            }
                        },
                    );
                    // DEV-066: a hierarchy level protects every device below it.
                    let below = || {
                        devices
                            .iter()
                            .flat_map(|d| d.functions.iter().map(|f| f.id))
                            .collect::<Vec<_>>()
                    };
                    // NUM-026: New on a structure level proposes a DT with its identifiers.
                    let structure: Vec<(seized_core::identifier::Block, String)> = devices
                        .first()
                        .and_then(|d| d.functions.first())
                        .and_then(|f| state.session()?.doc.get(f.id))
                        .map(|o| {
                            seized_core::device_tag::blocks_of(o)
                                .into_iter()
                                .filter(|(b, _)| *b != seized_core::identifier::Block::Device)
                                .collect()
                        })
                        .unwrap_or_default();
                    folder.context_menu(|ui| {
                        if ui.button(i.tr("New device…")).clicked() {
                            ask = Some(Ask::NewDevice(structure.clone()));
                            ui.close();
                        }
                        protection_menu(ui, &i, below, &mut ask);
                    });
                }
            });
    }
    match ask {
        Some(Ask::Select(id, add)) => {
            let sel = &mut state.device_nav.selected;
            if add {
                if let Some(k) = sel.iter().position(|x| *x == id) {
                    sel.remove(k);
                } else {
                    sel.push(id);
                }
            } else {
                *sel = vec![id];
            }
        }
        Some(Ask::SelectAll(ids)) => state.device_nav.selected = ids,
        Some(Ask::GoTo(id)) => {
            if let Err(e) = state.go_to_function(id) {
                state.status = e;
            }
        }
        Some(Ask::Common(c)) => crate::nav_commands::run(state, c, Some(view)),
        Some(Ask::Jumper(ids, internal, delete)) => {
            let result = if delete {
                state.delete_manual_saddle_jumpers(&ids, internal)
            } else {
                state.manual_saddle_jumper(&ids, internal)
            };
            if let Err(e) = result {
                state.status = e;
            }
        }
        Some(Ask::Number(ids)) => {
            // FUN-014: the devices of the selection, all their functions placed or not.
            let c = state.completion();
            let range: Vec<ObjectId> = state.session().map_or_else(Vec::new, |s| {
                let mut v: Vec<ObjectId> = ids
                    .iter()
                    .flat_map(|id| seized_core::function::device_of(&s.doc, *id, &c))
                    .collect();
                v.sort();
                v.dedup();
                v
            });
            match state.device_numbering_dialog(range) {
                Ok(d) => state.dialog = Some(Dialog::DeviceNumbering(d)),
                Err(e) => state.status = e,
            }
        }
        Some(Ask::Properties(ids)) => {
            if let Err(e) = state.edit_properties(ids) {
                state.status = e;
            }
        }
        Some(Ask::PropertiesGlobal(id)) => state.open_component_global(id),
        Some(Ask::Delete(ids)) => state.dialog = Some(Dialog::ConfirmDeleteFunctions { ids }),
        Some(Ask::Copy(ids)) => {
            if let Err(e) = state.copy_functions(&ids) {
                state.status = e;
            }
        }
        Some(Ask::Paste) => {
            if let Err(e) = state.paste_functions() {
                state.status = e;
            }
        }
        // FUN-014: New device opens part selection; mechanics parts may be chosen too.
        Some(Ask::NewDevice(structure)) => match state.new_device_dialog(structure) {
            Ok(d) => state.dialog = Some(Dialog::NewDevice(Box::new(d))),
            Err(e) => state.status = e,
        },
        Some(Ask::New(full_dt, definition, several)) => {
            state.dialog = Some(Dialog::GenerateFunctions(GenerateDialog {
                full_dt,
                definition,
                points: 1,
                several,
                ..Default::default()
            }))
        }
        Some(Ask::Place(ids)) => {
            if let Err(e) = state.place_functions(ids) {
                state.status = e;
            }
        }
        Some(Ask::GeneratePart(f)) => match state.generate_part(f) {
            Ok(n) => state.status = format!("{} {n}", state.i18n.tr("Part generated:")),
            Err(e) => state.status = e,
        },
        Some(Ask::DeviceProtection(ids, on)) => {
            if let Err(e) = state.set_device_protection(&ids, on) {
                state.status = e;
            }
        }
        Some(Ask::Unplace(ids)) => match state.delete_placements(&ids) {
            Ok(_) => {}
            Err(e) => state.status = e,
        },
        Some(Ask::Rename(functions, full_dt)) => {
            state.dialog = Some(Dialog::RenameDevice(RenameDialog {
                functions,
                full_dt,
                error: None,
            }))
        }
        None => {}
    }
}

/// One device with its functions.
fn device_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &DeviceRow,
    selected: &[ObjectId],
    marked: &std::collections::HashSet<ObjectId>,
    pages: &std::collections::HashMap<ObjectId, String>,
    ask: &mut Option<Ask>,
) {
    let title = if d.name.is_empty() {
        d.functions
            .first()
            .map_or(String::new(), |f| f.label.clone())
    } else {
        d.name.clone()
    };
    let (header, _) = crate::widgets::collapsing(
        ui,
        ("device", d.tag.clone(), d.functions.first().map(|f| f.id)),
        false,
        &title,
        |ui| {
            // UI-020: the device's icon, and the fault overlay for a device without or with
            // several main functions (FUN-001).
            crate::icons::badge(ui, crate::icons::ui::DEVICE, i.tr("Device"));
            if d.problem {
                crate::icons::badge(
                    ui,
                    crate::icons::ui::FAULT,
                    i.tr("Faulty: no main function or several"),
                );
            }
        },
        |ui| {
            for f in &d.functions {
                function_ui(ui, i, f, &d.tag, selected, marked, pages, ask);
            }
        },
    );
    // FUN-018: selecting a device selects all its functions (and previews their pages).
    if header.clicked() {
        *ask = Some(Ask::SelectAll(d.functions.iter().map(|f| f.id).collect()));
    }
    let definition = d
        .functions
        .first()
        .map(|f| f.definition.clone())
        .unwrap_or_default();
    // TRM-023: a strip generates its definition and further terminals.
    let lib = seized_core::function_definitions::library();
    let role_of = |key: &str| lib.get(key).map(|x| x.report);
    use seized_core::function_definitions::ReportRole;
    let terminal_def = d
        .functions
        .iter()
        .map(|f| f.definition.as_str())
        .find(|k| role_of(k) == Some(ReportRole::Terminal))
        .map(str::to_string);
    let is_strip = terminal_def.is_some()
        || d.functions
            .iter()
            .any(|f| role_of(&f.definition) == Some(ReportRole::TerminalStrip));
    header.context_menu(|ui| {
        if ui.button(i.tr("New…")).clicked() {
            *ask = Some(Ask::New(d.tag.clone(), definition.clone(), false));
            ui.close();
        }
        if is_strip {
            let has_definition = d
                .functions
                .iter()
                .any(|f| role_of(&f.definition) == Some(ReportRole::TerminalStrip));
            if ui
                .add_enabled(
                    !has_definition,
                    egui::Button::new(i.tr("Generate terminal strip definition")),
                )
                .clicked()
                && let Some(def) = lib
                    .definitions
                    .iter()
                    .find(|x| x.report == ReportRole::TerminalStrip && !x.deprecated)
            {
                *ask = Some(Ask::New(d.tag.clone(), def.key.clone(), false));
                ui.close();
            }
            if ui.button(i.tr("Generate terminals…")).clicked() {
                let def = terminal_def.clone().or_else(|| {
                    lib.definitions
                        .iter()
                        .find(|x| {
                            x.report == ReportRole::Terminal
                                && !x.deprecated
                                && x.point_count() == Some(2)
                        })
                        .map(|x| x.key.clone())
                });
                if let Some(def) = def {
                    *ask = Some(Ask::New(d.tag.clone(), def, true));
                }
                ui.close();
            }
        }
        if ui.button(i.tr("New functions…")).clicked() {
            *ask = Some(Ask::New(d.tag.clone(), definition.clone(), true));
            ui.close();
        }
        if ui
            .add_enabled(!d.tag.is_empty(), egui::Button::new(i.tr("Rename…")))
            .clicked()
        {
            *ask = Some(Ask::Rename(
                d.functions.iter().map(|f| f.id).collect(),
                d.tag.clone(),
            ));
            ui.close();
        }
        if ui.button(i.tr("Delete")).clicked() {
            *ask = Some(Ask::Delete(d.functions.iter().map(|f| f.id).collect()));
            ui.close();
        }
        ui.separator();
        protection_menu(ui, i, || d.functions.iter().map(|f| f.id).collect(), ask);
    });
}

/// One function: placed (with its page) or unplaced.
#[allow(clippy::too_many_arguments)]
fn function_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    f: &FunctionRow,
    tag: &str,
    selected: &[ObjectId],
    marked: &std::collections::HashSet<ObjectId>,
    pages: &std::collections::HashMap<ObjectId, String>,
    ask: &mut Option<Ask>,
) {
    let text = match f.page {
        Some(p) => format!(
            "{}  {}",
            f.label,
            pages.get(&p).cloned().unwrap_or_default()
        ),
        None => format!("{}  ({})", f.label, i.tr("unplaced")),
    };
    // UI-020: the representation's icon, then one overlay icon per mark, each with its
    // own tooltip.
    use crate::icons::{badge, ui as icon};
    let r = f.representation;
    let marks = [
        (true, icon::representation(r), r.label()),
        (f.main, icon::MAIN_FUNCTION, "Main function"),
        (f.page.is_none(), icon::UNPLACED, "Unplaced"),
        // DEV-051: safety functions are marked.
        (f.safety, icon::SAFETY, "Safety function"),
        // RPT-007: a function a check message is about.
        (f.faulty, icon::FAULT, "Check message"),
        // DEV-063: protected functions are marked.
        (
            f.device_protected,
            icon::DEVICE_PROTECTION,
            "Device protection",
        ),
        (
            f.change_protected,
            icon::CHANGE_PROTECTION,
            "Change protection",
        ),
    ];
    let mut rich = egui::RichText::new(text);
    if marked.contains(&f.id) {
        rich = rich.strong();
    }
    let r = ui
        .horizontal(|ui| {
            for (on, key, tip) in marks {
                if on {
                    badge(ui, key, i.tr(tip));
                }
            }
            ui.selectable_label(selected.contains(&f.id), rich)
                .interact(egui::Sense::drag())
        })
        .inner;
    // UI-022: unplaced functions dragged onto a page are placed there; dragging a selected
    // one drags the selection.
    if r.drag_started() && f.page.is_none() {
        let ids = if selected.contains(&f.id) {
            selected.to_vec()
        } else {
            vec![f.id]
        };
        r.dnd_set_drag_payload(DraggedFunctions(ids));
    }
    if r.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
    }
    if r.clicked() {
        let add = ui.input(|inp| inp.modifiers.command);
        *ask = Some(Ask::Select(f.id, add));
    }
    if r.double_clicked() && f.page.is_some() {
        *ask = Some(Ask::GoTo(f.id));
    }
    r.context_menu(|ui| {
        if ui
            .add_enabled(f.page.is_some(), egui::Button::new(i.tr("Go to (graphic)")))
            .clicked()
        {
            *ask = Some(Ask::GoTo(f.id));
            ui.close();
        }
        for (label, which) in crate::nav_commands::GO_TO {
            if ui.button(i.tr(label)).clicked() {
                *ask = Some(Ask::Common(crate::nav_commands::Common::GoToList(
                    f.id, which,
                )));
                ui.close();
            }
        }
        if ui.button(i.tr("Insert into search results")).clicked() {
            let ids = if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            };
            *ask = Some(Ask::Common(crate::nav_commands::Common::InsertIntoResults(
                ids,
            )));
            ui.close();
        }
        if ui.button(i.tr("Edit in table")).clicked() {
            let ids = if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            };
            *ask = Some(Ask::Common(crate::nav_commands::Common::EditInTable(ids)));
            ui.close();
        }
        if ui.button(i.tr("Number DT…")).clicked() {
            let ids = if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            };
            *ask = Some(Ask::Number(ids));
            ui.close();
        }
        // TRM-012: manual saddle jumpers over the selected terminals.
        let terminal = seized_core::function_definitions::library()
            .get(&f.definition)
            .is_some_and(|d| d.report == seized_core::function_definitions::ReportRole::Terminal);
        if terminal {
            ui.menu_button(i.tr("Manual saddle jumpers"), |ui| {
                let ids = if selected.contains(&f.id) {
                    selected.to_vec()
                } else {
                    vec![f.id]
                };
                for (label, internal, delete) in [
                    ("Create (internal)", true, false),
                    ("Create (external)", false, false),
                    ("Delete (internal)", true, true),
                    ("Delete (external)", false, true),
                ] {
                    if ui.button(i.tr(label)).clicked() {
                        *ask = Some(Ask::Jumper(ids.clone(), internal, delete));
                        ui.close();
                    }
                }
            });
        }
        if ui
            .button(i.tr("List with preselection"))
            .on_hover_text(i.tr("Show the selected functions in the list"))
            .clicked()
        {
            let ids = if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            };
            *ask = Some(Ask::Common(crate::nav_commands::Common::ListPreselect(ids)));
            ui.close();
        }
        if ui.button(i.tr("Properties")).clicked() {
            *ask = Some(Ask::Properties(if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            }));
            ui.close();
        }
        if ui.button(i.tr("Properties (global)")).clicked() {
            *ask = Some(Ask::PropertiesGlobal(f.id));
            ui.close();
        }
        if ui.button(i.tr("New…")).clicked() {
            *ask = Some(Ask::New(tag.to_string(), f.definition.clone(), false));
            ui.close();
        }
        // The selection when it holds this function, else this one; the handler keeps
        // the ones the command applies to.
        let these = || -> Vec<ObjectId> {
            if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            }
        };
        if f.page.is_none() && ui.button(i.tr("Place…")).clicked() {
            *ask = Some(Ask::Place(these()));
            ui.close();
        }
        if ui.button(i.tr("Assign")).clicked() {
            *ask = Some(Ask::Common(crate::nav_commands::Common::Assign(these())));
            ui.close();
        }
        if ui.button(i.tr("Generate part")).clicked() {
            *ask = Some(Ask::GeneratePart(f.id));
            ui.close();
        }
        if f.page.is_some() && ui.button(i.tr("Delete placement")).clicked() {
            *ask = Some(Ask::Unplace(these()));
            ui.close();
        }
        if ui.button(i.tr("Copy")).clicked() {
            let ids = if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            };
            *ask = Some(Ask::Copy(ids));
            ui.close();
        }
        if ui.button(i.tr("Delete")).clicked() {
            let ids = if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            };
            *ask = Some(Ask::Delete(ids));
            ui.close();
        }
        ui.separator();
        let these = || {
            if selected.contains(&f.id) {
                selected.to_vec()
            } else {
                vec![f.id]
            }
        };
        protection_menu(ui, i, these, ask);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_geom::pt;

    #[test]
    fn the_list_shows_functions_sorted_and_preselected() {
        // FUN-013: the list view, sortable; FUN-014: List with preselection.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut ids = Vec::new();
        for (x, dt) in [(100.0, "K2"), (200.0, "K10"), (300.0, "K1")] {
            let id = s
                .place_symbol(
                    page,
                    pt(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap();
            s.set_property(
                &[id],
                seized_core::identifier::Block::Device.key(),
                0,
                Some(seized_core::value::Value::Text(dt.into())),
            )
            .unwrap();
            ids.push(id);
        }
        let tree = device_tree::tree(&s.derived().unwrap(), None);
        let pages = std::collections::HashMap::new();
        let tags = |rows: &[ListRow]| rows.iter().map(|r| r.tag.clone()).collect::<Vec<_>>();
        let rows = list_rows(&tree, |_| true, None, &pages);
        let cells: Vec<Vec<String>> = rows.iter().map(|r| vec![r.tag.clone()]).collect();
        let by = |sort| {
            crate::nav_list::order(&cells, sort)
                .into_iter()
                .map(|k| rows[k].tag.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            by(Some((0, false))),
            ["-K1", "-K2", "-K10"],
            "natural order"
        );
        assert_eq!(by(Some((0, true))), ["-K10", "-K2", "-K1"]);
        let pre = list_rows(&tree, |_| true, Some(&ids[..1]), &pages);
        assert_eq!(tags(&pre), ["-K2"]);
        assert!(pre[0].placed);
    }
}

/// The Place device options (CON-022) before placing functions from the navigator, and the
/// Insert device options (Backspace while inserting a part's device, FUN-027): the
/// functions are placed individually, optionally in another representation type. Part
/// macros and the macro selection join it with macros (Phase 6).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PlaceDeviceDialog {
    pub ids: Vec<ObjectId>,
    /// None keeps each function's representation type.
    pub representation: Option<seized_core::function::Representation>,
    /// Inserting this part's device (number, variant): the Insert device options.
    pub insert: Option<(String, String)>,
    /// Insert device: the symbol selection opens after OK (CON-022); off, each function
    /// takes the symbol of its definition.
    pub symbol_selection: bool,
    /// The macro the functions are placed through (FUN-028, FUN-029): the device's part
    /// macro preselected, another chosen by its path; None or with `individual` the
    /// functions are placed one by one with symbols.
    pub macro_file: Option<(std::path::PathBuf, Option<char>)>,
    /// The macros of the device's parts that can place some of the functions, the best first.
    pub macros: Vec<crate::macro_ui::MacroCandidate>,
    /// "Individual functions" although a macro is at hand (FUN-029).
    pub individual: bool,
}

impl AppState {
    /// Place from a navigator (PLC-012, CAB-071): a box among the unplaced ones of `ids` is
    /// drawn as a rectangle, the others are placed with symbols through the Place device
    /// options (CON-022).
    pub fn place_functions(&mut self, ids: Vec<ObjectId>) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let unplaced: Vec<ObjectId> = ids
            .into_iter()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| !seized_core::function::Function(o).is_placed(doc))
            })
            .collect();
        if unplaced.is_empty() {
            return Err("Select unplaced functions".into());
        }
        // FUN-015: a mechanical device goes into the open layout space, all of it together.
        let mechanical = |id: &&ObjectId| {
            let o = doc.get(**id);
            o.is_some_and(seized_core::devices3d::is_mechanical)
        };
        if self.view3d.layout_space.is_some() && unplaced.iter().any(|id| mechanical(&id)) {
            let ids: Vec<ObjectId> = unplaced.iter().filter(mechanical).copied().collect();
            self.mounting_nav.selected = self.devices_of(&ids);
            return self.start_tool3d(crate::tools3d_ui::Command::Devices);
        }
        if self.open_pages().is_empty() {
            return Err("Open a page to place functions on".into());
        }
        let drawn = unplaced
            .iter()
            .find_map(|id| Some((*id, crate::tools::BoxKind::of(doc.get(*id)?)?)));
        if let Some((id, kind)) = drawn {
            self.start_tool(crate::tools::Tool::PlaceBox {
                kind,
                first: None,
                existing: Some(id),
            });
        } else {
            self.dialog = Some(Dialog::PlaceDevice(self.place_device_dialog(unplaced)));
        }
        Ok(())
    }

    /// The Place device options for unplaced functions `ids` (CON-022, FUN-029): with the
    /// macro of their device's part preselected (MAC-012).
    pub fn place_device_dialog(&self, ids: Vec<ObjectId>) -> PlaceDeviceDialog {
        let macros = self.part_macro_candidates(&ids);
        PlaceDeviceDialog {
            macro_file: macros.first().map(|m| (m.file.clone(), Some(m.letter))),
            macros,
            ids,
            ..Default::default()
        }
    }

    /// The Insert device options (Backspace, CON-022, FUN-029) for the part being inserted:
    /// with its macro to choose, when it has one.
    pub fn insert_device_options(&self) -> Option<PlaceDeviceDialog> {
        let through_macro = self.inserting.as_ref().and_then(|i| i.part.clone());
        let part = self
            .inserting_device
            .clone()
            .or_else(|| through_macro.clone())?;
        let ids = match &self.tools.active {
            crate::tools::Tool::PlaceSymbol { existing, .. } => existing.clone(),
            _ => Vec::new(),
        };
        Some(PlaceDeviceDialog {
            macro_file: self
                .part_macro(&part.0, &part.1)
                .filter(|(file, _)| file.is_file()),
            individual: through_macro.is_none(),
            ids,
            insert: Some(part),
            ..Default::default()
        })
    }

    /// OK in the Place device options: the functions take the chosen representation type
    /// (one step), then they are placed through the macro (FUN-028) or the symbol selection
    /// opens to place them.
    pub fn place_device(&mut self, d: &PlaceDeviceDialog) -> Result<(), String> {
        if let Some(r) = d.representation {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes: Vec<seized_core::command::Change> = d
                .ids
                .iter()
                .filter(|id| {
                    doc.get(**id)
                        .is_some_and(|o| seized_core::function::Function(o).representation() != r)
                })
                .map(|id| {
                    seized_core::command::Change::set(
                        *id,
                        seized_core::function::REPRESENTATION_KEY,
                        seized_core::value::Value::Int(r.code()),
                    )
                })
                .collect();
            if !changes.is_empty() {
                let label = self.i18n.tr("Representation type").to_string();
                let p = self.project.as_mut().ok_or("no project is open")?;
                p.session
                    .commit(&label, changes)
                    .map_err(|e| e.to_string())?;
            }
        }
        if !d.individual
            && let Some((file, letter)) = &d.macro_file
        {
            // FUN-029: a device being inserted has no functions while its macro is in hand;
            // the functions of one inserted one by one are placed through the macro.
            return match &d.insert {
                Some((number, variant)) if d.ids.is_empty() => {
                    self.insert_part_macro(file, *letter, number, variant)
                }
                _ => self.place_by_macro(d.ids.clone(), file, *letter),
            };
        }
        // FUN-029: the part's macro was in hand: its functions one by one instead.
        let generated;
        let d = match &d.insert {
            Some((number, variant)) if d.ids.is_empty() => {
                self.inserting = None;
                self.insert_device_functions(number, variant)?;
                let crate::tools::Tool::PlaceSymbol { existing, .. } = &self.tools.active else {
                    return Ok(());
                };
                generated = PlaceDeviceDialog {
                    ids: existing.clone(),
                    representation: None,
                    ..d.clone()
                };
                if let Some(r) = d.representation {
                    return self.place_device(&PlaceDeviceDialog {
                        representation: Some(r),
                        ..generated
                    });
                }
                &generated
            }
            _ => d,
        };
        // FUN-027: inserting a device, the functions go on the cursor with their own
        // symbols unless the symbol selection was asked for; the insertion goes on.
        if d.insert.is_some() && !d.symbol_selection {
            self.place_device_functions(d.ids.clone())?;
            self.inserting_device = d.insert.clone();
            self.inserting_functions = d.individual;
            return Ok(());
        }
        let dialog = self.place_functions_dialog(d.ids.clone());
        self.dialog = Some(Dialog::SymbolSelect(dialog));
        self.inserting_device = d.insert.clone();
        self.inserting_functions = d.individual;
        Ok(())
    }
}

/// The Place device options; true when it closes (OK hands over to the symbol selection).
pub fn place_device_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut PlaceDeviceDialog,
) -> bool {
    use seized_core::function::Representation;
    if d.macro_file.is_some() {
        // FUN-029: the part's macro, or the functions one by one.
        ui.radio_value(&mut d.individual, false, i.tr("Functional placement"));
        if let Some((file, letter)) = &mut d.macro_file {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Macro"));
                let mut text = file.display().to_string();
                if ui
                    .text_edit_singleline(&mut text)
                    .labelled_by(l.id)
                    .changed()
                {
                    *file = std::path::PathBuf::from(text);
                    *letter = None;
                }
                // FUN-028: the macros of the device's parts, the best first.
                if d.macros.len() > 1 {
                    egui::ComboBox::from_id_salt("place_device_macros")
                        .selected_text(letter.map(String::from).unwrap_or_default())
                        .show_ui(ui, |ui| {
                            for m in &d.macros {
                                let name = m.file.file_stem().map(|n| n.to_string_lossy());
                                let text = format!(
                                    "{} {} ({} {})",
                                    name.unwrap_or_default(),
                                    m.letter,
                                    m.covered,
                                    i.tr("functions")
                                );
                                let on = *file == m.file && *letter == Some(m.letter);
                                if ui.selectable_label(on, text).clicked() {
                                    *file = m.file.clone();
                                    *letter = Some(m.letter);
                                }
                            }
                        });
                }
            });
        }
        ui.radio_value(&mut d.individual, true, i.tr("Individual functions"));
    } else {
        let _ = ui.radio(true, i.tr("Individual functions"));
    }
    if d.insert.is_some() {
        // CON-022: the symbol choice, insert dialog only.
        ui.checkbox(&mut d.symbol_selection, i.tr("Symbol selection"));
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Representation type"));
        let name = d.representation.map_or_else(
            || i.tr("As defined").to_string(),
            |r| i.tr(r.label()).to_string(),
        );
        egui::ComboBox::from_id_salt("place_device_representation")
            .selected_text(name)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.representation, None, i.tr("As defined"));
                for r in Representation::of_functions() {
                    ui.selectable_value(&mut d.representation, Some(r), i.tr(r.label()));
                }
            })
            .response
            .labelled_by(l.id);
    });
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            if let Err(e) = state.place_device(d) {
                state.status = e;
            }
            // `place_device` opened the symbol selection in this dialog's place.
            false
        }
        Some(false) => true,
        None => false,
    }
}
