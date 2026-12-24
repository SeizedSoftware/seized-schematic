//! The macro navigator (T6.8; spec MAC-011, MAC-010): the macros of the project as a tree
//! (type of usage > folder > macro > representation type > variant) or a list, filtered by
//! representation type and Find; Generate macros automatically and Update macros for the
//! selection, Exchange macro variant, Select associated objects, Go to, Properties and
//! Delete. In a macro project it shows every prepared macro; in a schematic project the
//! inserted macros whose boxes went in with them.

use eframe::egui;
use seized_core::format::Choice;
use seized_core::function::Representation;
use seized_core::macro_box::{self as mb, Entry, Usage};
use seized_core::object::ObjectId;

use crate::i18n::I18n;
use crate::state::AppState;

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MacroNav {
    /// Tree or list, with the list's preselection (MAC-011).
    pub mode: crate::nav_commands::ListMode,
    /// Only macros of this representation type (MAC-011's filter); none: all.
    pub representation: Option<i64>,
    pub find: String,
    /// The selected macros, by their sources (a box, or a page macro's first page).
    pub selected: Vec<ObjectId>,
    /// The selection follows the editor's and goes to the editor (MAC-011).
    pub sync: bool,
    /// The folder typed for the selected macros (MAC-011: "Macro: Directory").
    pub directory: String,
    /// The folder a window macro drawn from New takes (MAC-011): its box's name starts
    /// with it.
    pub new_dir: Option<String>,
}

/// What New in the macro navigator makes (MAC-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewMacro {
    /// A page macro on a new page.
    PageMacro,
    /// A macro box drawn on a new page.
    WindowOnNewPage,
    /// A macro box drawn on the open page.
    WindowOnCurrentPage,
    /// A 3D macro in a new layout space (P3D-044).
    LayoutSpace,
}

/// The list's columns (MAC-011).
pub const COLUMNS: [&str; 6] = [
    "Macro type",
    "Name",
    "Representation type",
    "Variant",
    "Description",
    "File name",
];

fn representation_label(i: &I18n, r: Option<i64>) -> String {
    r.and_then(Representation::from_code).map_or_else(
        || i.tr("Pages").to_string(),
        |r| i.tr(r.label()).to_string(),
    )
}

fn cell(i: &I18n, e: &Entry, c: usize) -> String {
    match c {
        0 => i.tr(e.kind.name()).to_string(),
        1 => {
            if e.name.is_empty() {
                i.tr("Without name").to_string()
            } else if e.dir.is_empty() {
                e.name.clone()
            } else {
                format!("{}/{}", e.dir, e.name)
            }
        }
        2 => representation_label(i, e.representation),
        3 => e.variant.to_string(),
        4 => e.description.clone(),
        _ => e.file.clone(),
    }
}

impl AppState {
    /// The macros the navigator shows (MAC-011): the project's, filtered by representation
    /// type and Find.
    pub fn project_macros(&self) -> Vec<Entry> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let pages: Vec<ObjectId> = seized_core::page::pages(&s.doc, &self.page_structure)
            .into_iter()
            .map(|p| p.id())
            .collect();
        let i = &self.i18n;
        let find = self.macro_nav.find.to_lowercase();
        mb::entries(&s.doc, &pages, self.is_macro_project())
            .into_iter()
            .filter(|e| {
                self.macro_nav
                    .representation
                    .is_none_or(|r| e.representation == Some(r))
            })
            .filter(|e| {
                find.is_empty()
                    || (0..COLUMNS.len()).any(|c| cell(i, e, c).to_lowercase().contains(&find))
            })
            // MAC-011: the active filter tests the macro's box (a page macro has none).
            .filter(|e| {
                !self.nav_filtered(crate::filter_ui::NavList::Macros)
                    || e.source
                        .iter()
                        .filter_map(|x| s.doc.get(*x))
                        .any(|o| mb::is(o) && self.nav_passes(crate::filter_ui::NavList::Macros, o))
            })
            .collect()
    }

    /// The sources of the selected macros that the navigator still shows.
    fn macro_selection(&self) -> Vec<ObjectId> {
        let shown: Vec<ObjectId> = self
            .project_macros()
            .into_iter()
            .flat_map(|e| e.source)
            .collect();
        self.macro_nav
            .selected
            .iter()
            .filter(|id| shown.contains(id))
            .copied()
            .collect()
    }

    /// Generate macros automatically for the selected macros (MAC-011): their boxes and
    /// pages, filtered as shown; an existing variant is kept.
    pub fn generate_selected_macros(
        &mut self,
    ) -> Result<crate::macro_generation_ui::Generated, String> {
        let mut only: Vec<ObjectId> = Vec::new();
        for e in self.project_macros() {
            if e.source.iter().any(|s| self.macro_nav.selected.contains(s)) {
                only.extend(e.source);
            }
        }
        if only.is_empty() {
            return Err("Select the macros to generate".into());
        }
        self.generate_macros(Some(&only), false, &Default::default())
    }

    /// Update macros for the selected inserted macros (MAC-010, MAC-011): each whose box is
    /// referencing or not specified; subordinate and defining boxes are skipped; failures go
    /// to the system messages. Returns how many were updated.
    pub fn update_selected_macros(&mut self) -> Result<usize, String> {
        let boxes: Vec<(ObjectId, Usage)> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            self.macro_selection()
                .into_iter()
                .filter_map(|id| doc.get(id).filter(|o| mb::is(o)))
                .filter(|o| o.get(seized_core::macros::INSTANCE_KEY).is_some())
                .map(|o| (o.id, mb::usage(o)))
                .collect()
        };
        if boxes.is_empty() {
            return Err("Select inserted macros to update".into());
        }
        let mut n = 0;
        let mut errors = Vec::new();
        for (b, usage) in boxes {
            if !matches!(usage, Usage::Referencing | Usage::NotSpecified) {
                continue;
            }
            match self.replace_placed_macro(b, None) {
                Ok(()) => n += 1,
                Err(e) => errors.push(e),
            }
        }
        if !errors.is_empty() {
            use seized_store::system_log::{Severity, modules};
            let head = format!("{}: {}", self.i18n.tr("Update macros"), errors.len());
            let parent = self.log_message(modules::APPLICATION, 1, Severity::Error, &head, None);
            for e in &errors {
                self.log_message(modules::APPLICATION, 2, Severity::Error, e, parent);
            }
        }
        Ok(n)
    }

    /// Go to (graphic): the page of the selected macro opens with its box selected.
    pub fn go_to_macro(&mut self, source: ObjectId) {
        let object = self.session().and_then(|s| s.doc.get(source));
        if object.is_some_and(|o| o.class == seized_core::layout_space::CLASS) {
            if let Err(e) = self.open_layout_space(source) {
                self.status = e;
            }
            return;
        }
        let Some((page, is_box)) = self.session().and_then(|s| {
            let o = s.doc.get(source)?;
            if mb::is(o) {
                Some((o.parent?, true))
            } else {
                Some((o.id, false))
            }
        }) else {
            return;
        };
        self.open_page(page);
        if is_box {
            self.element_selection.page = Some(page);
            self.element_selection.ids = [source].into_iter().collect();
        }
    }

    /// New in the macro navigator (MAC-011, macro projects): a page macro on a new page, or a
    /// macro box drawn on a new or the open page; the new macro takes folder `dir`, that of
    /// the node it was asked from.
    pub fn new_macro(&mut self, what: NewMacro, dir: &str) -> Result<(), String> {
        if !self.is_macro_project() {
            return Err("New macros are made in macro projects only".into());
        }
        let new_page = |s: &mut AppState| -> Result<ObjectId, String> {
            let structure = s.structure_of(s.selected_page.and_then(|id| s.session()?.doc.get(id)));
            let name = s.suggest_page_name(&structure);
            let page = s.create_page_in(
                &name,
                seized_core::PageType::SchematicMultiLine,
                "",
                &structure,
            )?;
            s.open_page(page);
            Ok(page)
        };
        match what {
            NewMacro::PageMacro => {
                let page = new_page(self)?;
                let name = mb::in_directory(self.i18n.tr("New page macro"), dir);
                let p = self.project.as_mut().ok_or("no project is open")?;
                // The page macro name is the system's (MAC-013), not a typed property.
                p.session
                    .commit_system(
                        "Page macro",
                        vec![seized_core::command::Change::set(
                            page,
                            seized_core::macros::PAGE_MACRO_NAME_KEY,
                            seized_core::value::Value::Text(name),
                        )],
                    )
                    .map_err(|e| e.to_string())
            }
            NewMacro::LayoutSpace => {
                let space = self.new_layout_space()?;
                if !dir.is_empty() {
                    let own = self.session().and_then(|s| s.doc.get(space));
                    let own = own.map_or("", |o| seized_core::macro3d::space::name(o));
                    let name = mb::in_directory(own, dir);
                    let key = seized_core::macro3d::space::NAME_KEY;
                    let name = seized_core::value::Value::Text(name);
                    let change = seized_core::command::Change::set(space, key, name);
                    self.commit_3d("3D macro", vec![change])?;
                }
                self.open_layout_space(space)?;
                self.layout_space_properties(space);
                Ok(())
            }
            NewMacro::WindowOnNewPage | NewMacro::WindowOnCurrentPage => {
                if what == NewMacro::WindowOnNewPage {
                    new_page(self)?;
                } else if self.open_pages().is_empty() {
                    return Err("Open a page to draw the macro box on".into());
                }
                self.macro_nav.new_dir = Some(dir.to_string());
                self.start_tool(crate::tools::Tool::PlaceBox {
                    kind: crate::tools::BoxKind::Macro,
                    first: None,
                    existing: None,
                });
                Ok(())
            }
        }
    }

    /// "Macro: Directory" (MAC-011): the selected macros of a macro project move into
    /// folder `dir`, their file names kept; one step. Returns how many macros.
    pub fn set_macro_directory(&mut self, dir: &str) -> Result<usize, String> {
        if !self.is_macro_project() {
            return Err("Macro names are edited in macro projects only".into());
        }
        let selected = self.macro_nav.selected.clone();
        let entries: Vec<mb::Entry> = self
            .project_macros()
            .into_iter()
            .filter(|e| e.source.iter().any(|s| selected.contains(s)))
            .collect();
        if entries.is_empty() {
            return Err("Choose the macros".into());
        }
        let changes: Vec<seized_core::command::Change> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            entries
                .iter()
                .flat_map(|e| mb::move_to_directory(doc, e, dir))
                .collect()
        };
        let label = self.i18n.tr("Macro: Directory").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        // Page macro names are the system's (MAC-013), not typed properties.
        p.session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        Ok(entries.len())
    }

    /// Synchronised selection (MAC-011), from the editor: the macro boxes selected there are
    /// the navigator's selection.
    pub fn sync_macro_selection(&mut self) {
        if !self.macro_nav.sync {
            return;
        }
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return;
        };
        let boxes: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| doc.get(*id).is_some_and(mb::is))
            .collect();
        if !boxes.is_empty() && boxes != self.macro_nav.selected {
            self.macro_nav.selected = boxes;
        }
    }

    /// Deletes the selected macros' boxes (MAC-011); their content stays.
    pub fn delete_selected_macro_boxes(&mut self) -> Result<(), String> {
        let (page, changes) = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let boxes: Vec<&seized_core::object::Object> = self
                .macro_selection()
                .into_iter()
                .filter_map(|id| doc.get(id).filter(|o| mb::is(o)))
                .collect();
            let Some(page) = boxes.first().and_then(|b| b.parent) else {
                return Err("Select macro boxes to delete".into());
            };
            (
                page,
                boxes
                    .iter()
                    .map(|b| seized_core::command::Change::Remove(b.id))
                    .collect::<Vec<_>>(),
            )
        };
        let label = self.i18n.tr("Delete macro boxes").to_string();
        self.commit_on_page(page, label, changes)?;
        self.macro_nav.selected.clear();
        Ok(())
    }
}

/// What a context menu asked for.
enum Ask {
    /// MAC-011: Assign value set to a macro's placeholders.
    AssignSet(Vec<ObjectId>),
    Placeholder(ObjectId),
    Generate,
    Update,
    Exchange(ObjectId),
    SelectObjects(ObjectId),
    GoTo(ObjectId),
    Properties(ObjectId),
    Delete,
    New(NewMacro, String),
    /// A command shared by the navigators (List with preselection, Select in tree, Edit in
    /// table, Insert into search results).
    Common(crate::nav_commands::Common),
}

fn context_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    first: ObjectId,
    dir: &str,
    placeholders: &[ObjectId],
    ask: &mut Option<Ask>,
) {
    let macro_project = state.is_macro_project();
    // MAC-011: New, in macro projects' tree, in the folder of the node asked from.
    if macro_project && !state.macro_nav.mode.list && state.can_edit() {
        ui.menu_button(i.tr("New"), |ui| {
            for (label, what) in [
                ("Page macro (new page)", NewMacro::PageMacro),
                ("Window macro on new page", NewMacro::WindowOnNewPage),
                (
                    "Window macro on current page",
                    NewMacro::WindowOnCurrentPage,
                ),
                ("3D macro (new layout space)", NewMacro::LayoutSpace),
            ] {
                if ui.button(i.tr(label)).clicked() {
                    *ask = Some(Ask::New(what, dir.to_string()));
                    ui.close();
                }
            }
        });
        ui.separator();
    }
    let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Ask| {
        if ui
            .add_enabled(enabled, egui::Button::new(i.tr(label)))
            .clicked()
        {
            *ask = Some(a);
            ui.close();
        }
    };
    let object = state.session().and_then(|s| s.doc.get(first));
    let is_box = object.is_some_and(mb::is);
    let is_space = object.is_some_and(|o| o.class == seized_core::layout_space::CLASS);
    item(
        ui,
        macro_project,
        "Generate macros automatically",
        Ask::Generate,
    );
    item(ui, state.can_edit(), "Update macros", Ask::Update);
    item(
        ui,
        state.can_edit() && !placeholders.is_empty(),
        "Assign value set…",
        Ask::AssignSet(placeholders.to_vec()),
    );
    item(
        ui,
        state.can_edit() && is_box,
        "Exchange macro variant…",
        Ask::Exchange(first),
    );
    ui.separator();
    item(
        ui,
        is_box,
        "Select associated objects",
        Ask::SelectObjects(first),
    );
    item(ui, true, "Go to (graphic)", Ask::GoTo(first));
    let mut ids = state.macro_nav.selected.clone();
    if !ids.contains(&first) {
        ids = vec![first];
    }
    let common = crate::nav_commands::menu(
        ui,
        i,
        &ids,
        crate::nav_commands::Rows::Other,
        Some(&state.macro_nav.mode),
    );
    item(ui, is_box || is_space, "Properties", Ask::Properties(first));
    ui.separator();
    item(ui, state.can_edit() && is_box, "Delete", Ask::Delete);
    if let Some(c) = common {
        *ask = Some(Ask::Common(c));
    }
}

fn run(state: &mut AppState, a: Ask) {
    let result = match a {
        Ask::New(what, dir) => state.new_macro(what, &dir),
        Ask::Common(c) => {
            fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
                let n = &mut s.macro_nav;
                (&mut n.mode, &mut n.selected)
            }
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
        Ask::AssignSet(ids) => state.ask_assign_value_set(ids),
        Ask::Placeholder(id) => {
            state.open_placeholder(id);
            Ok(())
        }
        Ask::Generate => state.generate_selected_macros().map(|g| {
            state.status = format!(
                "{} {} / {} {}",
                state.i18n.tr("Macros generated:"),
                g.written.len(),
                state.i18n.tr("kept:"),
                g.kept.len()
            );
        }),
        Ask::Update => state.update_selected_macros().map(|n| {
            state.status = format!("{} {n}", state.i18n.tr("Macros updated:"));
        }),
        Ask::Exchange(b) => {
            state.go_to_macro(b);
            state.ask_exchange_macro_variant()
        }
        Ask::SelectObjects(b) => {
            state.go_to_macro(b);
            state.select_macro_box_objects().map(|_| ())
        }
        Ask::GoTo(s) => {
            state.go_to_macro(s);
            Ok(())
        }
        Ask::Properties(b) => {
            let object = state.session().and_then(|s| s.doc.get(b));
            if object.is_some_and(mb::is) {
                state.open_macro_box(b);
            } else {
                state.layout_space_properties(b);
            }
            Ok(())
        }
        Ask::Delete => state.delete_selected_macro_boxes(),
    };
    if let Err(e) = result {
        state.status = e;
    }
}

/// One selectable row: a click selects it (Ctrl adds), the context menu acts on the
/// selection.
fn row(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    e: &Entry,
    label: String,
    ask: &mut Option<Ask>,
    pick: &mut Option<(Vec<ObjectId>, bool)>,
) {
    let selected = e
        .source
        .iter()
        .any(|s| state.macro_nav.selected.contains(s));
    let r = ui.selectable_label(selected, label);
    if r.clicked() {
        *pick = Some((e.source.clone(), ui.input(|inp| inp.modifiers.command)));
    }
    if r.double_clicked() {
        *ask = Some(Ask::GoTo(e.source[0]));
    }
    r.context_menu(|ui| {
        if !selected {
            *pick = Some((e.source.clone(), false));
        }
        context_menu(ui, i, state, e.source[0], &e.dir, &e.placeholders, ask);
    });
}

/// The navigator panel.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    if state.project.is_none() {
        ui.weak(i.tr("No project is open."));
        return;
    }
    ui.horizontal(|ui| {
        state.macro_nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Representation type"));
        egui::ComboBox::from_id_salt("macro_nav_representation")
            .selected_text(
                state
                    .macro_nav
                    .representation
                    .and_then(Representation::from_code)
                    .map_or_else(|| i.tr("All").to_string(), |r| i.tr(r.label()).to_string()),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut state.macro_nav.representation, None, i.tr("All"));
                for r in Representation::ALL {
                    ui.selectable_value(
                        &mut state.macro_nav.representation,
                        Some(r.code()),
                        i.tr(r.label()),
                    );
                }
            })
            .response
            .labelled_by(l.id);
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.macro_nav.find)
            .labelled_by(l.id);
        ui.checkbox(&mut state.macro_nav.sync, i.tr("Synchronise selection"));
    });
    // MAC-011: filter schemes with quick input, on the macro boxes' properties.
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Macros);
    state.sync_macro_selection();
    ui.separator();
    let entries = state.project_macros();
    if entries.is_empty() {
        ui.weak(if state.is_macro_project() {
            i.tr("No macro boxes, page macros or layout spaces with items yet.")
        } else {
            i.tr("No inserted macros with their boxes.")
        });
        return;
    }
    let mut ask = None;
    let mut pick: Option<(Vec<ObjectId>, bool)> = None;
    // MAC-011: in a macro project the list edits the selected macros' folder in one go.
    if state.macro_nav.mode.list && state.is_macro_project() {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Macro: Directory"));
            ui.add(egui::TextEdit::singleline(&mut state.macro_nav.directory).desired_width(160.0))
                .labelled_by(l.id);
            if ui
                .add_enabled(
                    !state.macro_nav.selected.is_empty(),
                    egui::Button::new(i.tr("Set for selected")),
                )
                .clicked()
            {
                let dir = state.macro_nav.directory.clone();
                state.status = match state.set_macro_directory(&dir) {
                    Ok(n) => format!("{n} {}", i.tr("macro(s) moved")),
                    Err(e) => i.tr(&e).to_string(),
                };
            }
        });
    }
    // Not the navigators' shared list: in a macro project a box with several macro names is
    // several entries, so the rows are entries, not objects.
    egui::ScrollArea::both().show(ui, |ui| {
        if state.macro_nav.mode.list {
            egui::Grid::new("macro_nav_list")
                .striped(true)
                .show(ui, |ui| {
                    for c in COLUMNS {
                        ui.strong(i.tr(c));
                    }
                    ui.end_row();
                    let mode = &state.macro_nav.mode;
                    for e in entries
                        .iter()
                        .filter(|e| e.source.iter().any(|x| mode.shows(*x)))
                    {
                        row(ui, &i, state, e, cell(&i, e, 0), &mut ask, &mut pick);
                        for c in 1..COLUMNS.len() {
                            ui.label(cell(&i, e, c));
                        }
                        ui.end_row();
                    }
                });
        } else {
            tree(ui, &i, state, &entries, &mut ask, &mut pick);
        }
    });
    if let Some((ids, add)) = pick {
        // MAC-011: synchronised, a macro picked alone is shown in the editor.
        if state.macro_nav.sync
            && !add
            && let Some(first) = ids.first()
        {
            state.go_to_macro(*first);
        }
        if !add {
            state.macro_nav.selected.clear();
        }
        for id in ids {
            if !state.macro_nav.selected.contains(&id) {
                state.macro_nav.selected.push(id);
            }
        }
        // MAC-011: the graphical preview shows the selected macros' pages.
        state.preview_ids = state.macro_nav.selected.clone();
    }
    if let Some(a) = ask {
        run(state, a);
    }
}

/// The tree: type of usage > folder > macro > representation type > variant.
fn tree(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    entries: &[Entry],
    ask: &mut Option<Ask>,
    pick: &mut Option<(Vec<ObjectId>, bool)>,
) {
    for usage in Usage::ALL {
        let of_usage: Vec<&Entry> = entries.iter().filter(|e| e.usage == *usage).collect();
        if of_usage.is_empty() {
            continue;
        }
        egui::CollapsingHeader::new(i.tr(usage.name()))
            .id_salt(("macro_usage", usage.code()))
            .default_open(true)
            .show(ui, |ui| {
                let mut dirs: Vec<&str> = of_usage.iter().map(|e| e.dir.as_str()).collect();
                dirs.sort_unstable();
                dirs.dedup();
                for dir in dirs {
                    let in_dir: Vec<&Entry> =
                        of_usage.iter().copied().filter(|e| e.dir == dir).collect();
                    let mut body = |ui: &mut egui::Ui| macros(ui, i, state, &in_dir, ask, pick);
                    if dir.is_empty() {
                        body(ui);
                    } else {
                        egui::CollapsingHeader::new(dir)
                            .id_salt(("macro_dir", usage.code(), dir))
                            .default_open(true)
                            .show(ui, body);
                    }
                }
            });
    }
}

fn macros(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    entries: &[&Entry],
    ask: &mut Option<Ask>,
    pick: &mut Option<(Vec<ObjectId>, bool)>,
) {
    let mut names: Vec<(&str, seized_core::macros::Kind)> =
        entries.iter().map(|e| (e.name.as_str(), e.kind)).collect();
    names.sort_by(|a, b| a.0.cmp(b.0));
    names.dedup();
    for (name, kind) in names {
        let of_name: Vec<&Entry> = entries
            .iter()
            .copied()
            .filter(|e| e.name == name && e.kind == kind)
            .collect();
        let title = if name.is_empty() {
            i.tr("Without name").to_string()
        } else {
            format!("{name} ({})", i.tr(kind.name()))
        };
        egui::CollapsingHeader::new(title)
            .id_salt(("macro_name", name, kind.key()))
            .default_open(true)
            .show(ui, |ui| {
                let mut reps: Vec<Option<i64>> = of_name.iter().map(|e| e.representation).collect();
                reps.sort_unstable();
                reps.dedup();
                for r in reps {
                    egui::CollapsingHeader::new(representation_label(i, r))
                        .id_salt(("macro_rep", name, kind.key(), r))
                        .default_open(true)
                        .show(ui, |ui| {
                            for e in of_name.iter().filter(|e| e.representation == r) {
                                let label = if e.description.is_empty() {
                                    format!("{} {}", i.tr("Variant"), e.variant)
                                } else {
                                    format!("{} {}  {}", i.tr("Variant"), e.variant, e.description)
                                };
                                row(ui, i, state, e, label, ask, pick);
                                placeholder_rows(ui, i, state, &e.placeholders, ask);
                            }
                        });
                }
            });
    }
}

/// MAC-011: a variant's placeholder objects beneath it; double-click opens one.
fn placeholder_rows(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    ids: &[ObjectId],
    ask: &mut Option<Ask>,
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    for &p in ids {
        let name = doc
            .get(p)
            .map(|o| o.text(seized_core::placeholder::NAME_KEY).to_string())
            .unwrap_or_default();
        ui.indent(("macro_placeholder", p), |ui| {
            let label = format!("{} {name}", i.tr("Placeholder"));
            if ui.selectable_label(false, label).double_clicked() {
                *ask = Some(Ask::Placeholder(p));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use crate::state::Dialog;
    use seized_core::action::ActionContext;
    use seized_core::value::Value;
    use seized_geom::{Point, Shape};

    #[test]
    fn variants_show_as_nodes_and_the_filter_limits_generation() {
        // MAC-011 AC: in a macro project a macro with variants A and B shows two variant
        // entries; a filter on representation type limits the entries and the generation of
        // the selection. MAC-010: Update macros on the selection in a schematic project.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        let single = Representation::SingleLine.code();
        for (k, (letter, rep)) in [('A', Representation::MultiLine.code()), ('B', single)]
            .into_iter()
            .enumerate()
        {
            let x = 20.0 + 80.0 * k as f64;
            s.insert_box(
                page,
                crate::tools::BoxKind::Macro,
                Shape::Rectangle {
                    corner: Point::new(x, 150.0),
                    width: 60.0,
                    height: 60.0,
                    angle: 0.0,
                },
            )
            .unwrap();
            let Some(Dialog::MacroBox(mut d)) = s.dialog.take() else {
                panic!()
            };
            d.name = "Starter".into();
            d.variant = letter;
            d.representation = rep;
            s.apply_macro_box(&d).unwrap();
            s.place_symbol(
                page,
                Point::new(x + 20.0, 190.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        }
        reg.execute(&mut s, "data.macro_navigator", &mut ActionContext::new())
            .unwrap();
        assert!(crate::dock::contains(&s.dock, crate::dock::Tab::Macros));
        let entries = s.project_macros();
        assert_eq!(entries.len(), 2);
        let mut letters: Vec<char> = entries.iter().map(|e| e.variant).collect();
        letters.sort();
        assert_eq!(letters, ['A', 'B']);
        // MAC-011: a filter on the macro boxes' properties limits the entries.
        {
            use seized_core::filter::{Criterion, Filter, Operator, Row};
            s.nav_filters
                .get_mut(&crate::filter_ui::NavList::Macros)
                .unwrap()
                .active = Some((
                "B only".into(),
                Filter {
                    rows: vec![Row::Criterion(Criterion::new(
                        mb::VARIANT_KEY,
                        Operator::Equal,
                        "B",
                    ))],
                },
            ));
            let filtered = s.project_macros();
            assert_eq!(filtered.len(), 1);
            assert_eq!(filtered[0].variant, 'B');
            s.nav_filters
                .get_mut(&crate::filter_ui::NavList::Macros)
                .unwrap()
                .active = None;
        }
        // MAC-011: New in the tree: a box drawn on the open page starts in the folder of the
        // node asked from; a page macro on a new page is listed in its folder.
        s.new_macro(NewMacro::WindowOnCurrentPage, "motors")
            .unwrap();
        s.insert_box(
            page,
            crate::tools::BoxKind::Macro,
            Shape::Rectangle {
                corner: Point::new(200.0, 150.0),
                width: 40.0,
                height: 40.0,
                angle: 0.0,
            },
        )
        .unwrap();
        let Some(Dialog::MacroBox(nd)) = s.dialog.take() else {
            panic!("the new box's dialog")
        };
        assert_eq!(nd.name, "motors/");
        s.new_macro(NewMacro::PageMacro, "pages").unwrap();
        assert!(
            s.project_macros()
                .iter()
                .any(|e| e.kind == seized_core::macros::Kind::Page && e.dir == "pages")
        );
        s.open_page(page);
        // MAC-011: "Macro: Directory" moves the selected macro into another folder.
        let b_box = entries.iter().find(|e| e.variant == 'B').unwrap().source[0];
        s.macro_nav.selected = vec![b_box];
        assert_eq!(s.set_macro_directory("drives/ac").unwrap(), 1);
        let moved = s.project_macros();
        let dir_of = |v: char| moved.iter().find(|e| e.variant == v).unwrap().dir.clone();
        assert_eq!(
            (dir_of('A'), dir_of('B')),
            (String::new(), "drives/ac".to_string())
        );
        assert_eq!(s.set_macro_directory("").unwrap(), 1);
        s.macro_nav.selected.clear();
        // MAC-011: synchronised, a box selected in the editor is the navigator's selection.
        let first_box = entries[0].source[0];
        s.element_selection.page = Some(page);
        s.element_selection.ids = [first_box].into_iter().collect();
        s.sync_macro_selection();
        assert!(s.macro_nav.selected.is_empty(), "not synchronised");
        s.macro_nav.sync = true;
        s.sync_macro_selection();
        assert_eq!(s.macro_nav.selected, [first_box]);
        // MAC-011: the graphical preview shows a selected macro's page.
        s.preview_ids = vec![first_box];
        assert_eq!(s.object_preview().first().map(|(p, _)| *p), Some(page));
        s.preview_ids.clear();
        s.macro_nav.sync = false;
        s.macro_nav.selected = entries.iter().flat_map(|e| e.source.clone()).collect();
        s.macro_nav.representation = Some(single);
        assert_eq!(s.project_macros().len(), 1);
        let g = s.generate_selected_macros().unwrap();
        assert_eq!(g.written.len(), 1);
        let variants = seized_store::macro_file::variants(&g.written[0]).unwrap();
        assert_eq!(variants.len(), 1);
        assert_eq!(variants[0].letter, 'B');
        // Into a schematic project with its box: listed and updated from the selection.
        s.macro_nav.representation = None;
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::SCHEMATIC_PROJECT.into()),
        )
        .unwrap();
        assert!(s.project_macros().is_empty(), "nothing inserted yet");
        s.set_setting(mb::INSERT_BOXES_SETTING, Value::Bool(true))
            .unwrap();
        let other = s
            .create_page("20", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(other);
        s.insert_macro(&g.written[0], 'B').unwrap();
        s.pick_point(other, Point::new(50.0, 100.0), false).unwrap();
        s.inserting = None;
        s.tools.cancel();
        let entries = s.project_macros();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].usage, Usage::Referencing);
        s.macro_nav.selected = entries[0].source.clone();
        assert_eq!(s.update_selected_macros().unwrap(), 1);
    }
}
