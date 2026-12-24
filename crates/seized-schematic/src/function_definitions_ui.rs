//! The function definitions dialog (T3.1; spec FUN-012): the delivered tree with a find
//! field, and the highlighted definition's attributes and connection point data, read-only.
//! Users add, edit and delete definitions of their own there (FDEF-002, ADR-0254).

use crate::i18n::I18n;
use crate::state::AppState;
use seized_core::command::Change;
use seized_core::function_definitions::{
    Definition, Library, Node, Points, RECOMMENDATIONS, ReportRole, library,
};
use seized_core::own_definitions::{self, OwnDefinition};
use seized_core::plc::PointType;
use seized_core::point_logic::{Field, PointLogic};
use seized_store::definitions_store;
use std::rc::Rc;

/// The dialog's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DefinitionsDialog {
    /// Filters every name of the tree as typed; empty shows the whole tree.
    pub find: String,
    /// The key of the highlighted definition.
    pub selected: Option<String>,
    pub tab: InfoTab,
    /// The find field has had its initial focus.
    pub focused: bool,
    /// Opened to choose a function's definition: OK and Cancel instead of Close, and the
    /// keep-logic check box (FUN-012).
    pub choosing: bool,
    /// The function keeps its connection point logic with the new definition.
    pub keep_logic: bool,
    pub offer: Offer,
    /// An own definition being made or edited, instead of the tree.
    pub editor: Option<DefinitionEditor>,
    pub error: Option<String>,
}

/// Which definitions the dialog offers.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Offer {
    /// Choosing for a component: only definitions with at least this many connection
    /// points (or a variable count) are offered, so its symbol's points stay assigned
    /// (FUN-010).
    pub min_points: Option<usize>,
    /// Choosing a function template's definition: general definitions, which stand for a
    /// group, are not offered (PART-021).
    pub exact_only: bool,
    /// Choosing for a bus port or a normal PLC connection point: definitions of its own
    /// type only (NEWS-015).
    pub point_type: Option<PointType>,
}

impl Offer {
    fn includes(&self, def: &Definition) -> bool {
        !(self.exact_only && def.general)
            && self
                .min_points
                .is_none_or(|m| def.point_count().is_none_or(|n| n >= m))
            && self
                .point_type
                .is_none_or(|t| seized_core::plc::point_type(def) == Some(t))
    }
}

/// What a frame of the dialog ended with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Answer {
    Open,
    Closed,
    /// The definition with this key was chosen.
    Chosen(String),
}

/// The tabs on the right.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum InfoTab {
    #[default]
    Attributes,
    PointData,
}

/// The definitions on offer: the delivered ones, the open project's own and those of the
/// user library (FDEF-002), rebuilt when either changes.
#[derive(Debug, Clone, Default)]
pub struct Offered {
    /// The user library's folder and its file's time, when it was read last.
    read: Option<(std::path::PathBuf, Option<std::time::SystemTime>)>,
    user: Vec<&'static Definition>,
    /// Why the user library cannot be read.
    error: Option<String>,
    revision: Option<u64>,
    project: Vec<&'static Definition>,
    library: Option<Rc<Library>>,
}

impl Offered {
    fn in_project(&self, key: &str) -> bool {
        self.project.iter().any(|d| d.key == key)
    }

    /// The library can hold another version than the project (an undone edit): it is the
    /// same definition, edited and deleted as one.
    fn in_library(&self, key: &str) -> bool {
        self.user.iter().any(|d| own_definitions::same(&d.key, key))
    }
}

impl AppState {
    /// The function definitions to choose from.
    pub fn offered_definitions(&mut self) -> Rc<Library> {
        let file = definitions_store::path(&self.symbols_dir);
        let time = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
        let read = Some((self.symbols_dir.clone(), time));
        let revision = self.session().map(|s| s.doc.revision());
        let o = &self.definitions;
        if let Some(lib) = &o.library
            && o.read == read
            && o.revision == revision
        {
            return lib.clone();
        }
        let project = self
            .session()
            .map(|s| own_definitions::in_document(&s.doc))
            .unwrap_or_default();
        let (user, error) = if o.read == read && o.library.is_some() {
            (o.user.clone(), o.error.clone())
        } else {
            match definitions_store::load(&self.symbols_dir) {
                Ok(v) => (v, None),
                Err(e) => (Vec::new(), Some(e)),
            }
        };
        let library = match &o.library {
            Some(l) if o.project == project && o.user == user => l.clone(),
            _ => {
                let mut own = project.clone();
                // The project's version of a definition stands for the library's.
                own.extend(user.iter().filter(|d| {
                    !project
                        .iter()
                        .any(|p| own_definitions::same(&p.key, &d.key))
                }));
                Rc::new(own_definitions::extended(&own))
            }
        };
        self.definitions = Offered {
            read,
            user,
            error,
            revision,
            project,
            library: Some(library.clone()),
        };
        library
    }

    fn change_user_library(
        &mut self,
        remove: Option<&str>,
        add: Option<&str>,
    ) -> Result<(), String> {
        self.check_master_data_right()?;
        definitions_store::change(&self.symbols_dir, remove, add)?;
        // The file's time may not have moved on since it was read.
        self.definitions.library = None;
        Ok(())
    }

    fn commit_definitions(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        if !self.can_edit() {
            return Err("The project cannot be changed".into());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// Stores what the editor holds; returns the definition's key.
    pub fn save_definition(&mut self, e: &DefinitionEditor) -> Result<String, String> {
        if !e.in_project && !e.in_library {
            return Err("Choose where to store the definition".into());
        }
        self.offered_definitions();
        let new = own_definitions::register(&e.own.to_text()?)?;
        let old = e.replaces.as_deref();
        if e.in_project {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes = match old.filter(|k| self.definitions.in_project(k)) {
                Some(old) => own_definitions::replace(doc, old, &new.key)?,
                None => own_definitions::add(doc, &new.key),
            };
            self.commit_definitions("Edit function definition", changes)?;
        }
        if e.in_library {
            self.change_user_library(old, Some(&new.key))?;
        }
        Ok(new.key.clone())
    }

    /// Takes own definition `key` out of the project and the user library; refused while the
    /// project uses it.
    pub fn delete_definition(&mut self, key: &str) -> Result<(), String> {
        self.offered_definitions();
        if self.definitions.in_project(key) {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes = own_definitions::remove(doc, key)?;
            self.commit_definitions("Delete function definition", changes)?;
        }
        if self.definitions.in_library(key) {
            self.change_user_library(Some(key), None)?;
        }
        Ok(())
    }

    /// The editor for a new definition, a copy of `like` (else of a plain device), or for own
    /// definition `edit`.
    pub fn definition_editor(
        &mut self,
        like: Option<&str>,
        edit: bool,
    ) -> Option<DefinitionEditor> {
        self.offered_definitions();
        let (own, replaces) = match like.filter(|_| edit) {
            Some(key) => (OwnDefinition::of(key)?, Some(key.to_string())),
            None => {
                let d = like.and_then(|k| library().get(k)).or_else(|| {
                    library()
                        .definitions
                        .iter()
                        .find(|d| d.report == ReportRole::Device)
                })?;
                let mut own = OwnDefinition::copy_of(d);
                own.deprecated = false;
                own.general = false;
                (own, None)
            }
        };
        let stored = |f: fn(&Offered, &str) -> bool| {
            replaces.as_deref().is_some_and(|k| f(&self.definitions, k))
        };
        let (was_in_project, was_in_library) =
            (stored(Offered::in_project), stored(Offered::in_library));
        Some(DefinitionEditor {
            in_project: was_in_project || (!edit && self.can_edit()),
            in_library: was_in_library || (!edit && !self.can_edit()),
            was_in_project,
            was_in_library,
            points: own.logic.len(),
            own,
            replaces,
            logic: None,
            error: None,
        })
    }
}

/// An own definition being made or edited.
#[derive(Debug, Clone, PartialEq)]
pub struct DefinitionEditor {
    pub own: OwnDefinition,
    /// The key of the definition edited; none for a new one.
    pub replaces: Option<String>,
    pub in_project: bool,
    pub in_library: bool,
    /// Where the edited definition is already: it stays there.
    was_in_project: bool,
    was_in_library: bool,
    /// The number of points of a fixed count, kept while the count is variable.
    points: usize,
    /// The logic table is open, with its selected cells.
    logic: Option<Vec<(Field, usize)>>,
    pub error: Option<String>,
}

/// Show the dialog.
pub fn dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DefinitionsDialog,
) -> Answer {
    if let Some(mut e) = d.editor.take() {
        match editor_ui(state, ui, i, &mut e) {
            None => d.editor = Some(e),
            Some(false) => {}
            Some(true) => match state.save_definition(&e) {
                Ok(key) => d.selected = Some(key),
                Err(err) => {
                    e.error = Some(err);
                    d.editor = Some(e);
                }
            },
        }
        return Answer::Open;
    }
    let lib = state.offered_definitions();
    let lib = &*lib;
    let needle = d.find.trim().to_lowercase();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        let r = ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        if !std::mem::replace(&mut d.focused, true) {
            r.request_focus();
        }
    });
    let selected = d.selected.as_deref().and_then(|s| lib.get(s));
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(380.0);
            egui::ScrollArea::vertical()
                .id_salt("fdef_tree")
                .max_height(400.0)
                .auto_shrink([false, false])
                .show(ui, |ui| tree(ui, i, lib, &needle, d));
        });
        // No vertical separator: in a row it takes the whole available height, and an
        // auto-sized window then grows every frame.
        ui.add_space(12.0);
        ui.vertical(|ui| {
            // A fixed width: long paths wrap and wide point tables scroll, so the
            // window keeps its size while definitions are browsed.
            ui.set_width(480.0);
            match selected {
                Some(def) => info(ui, i, def, &state.definitions, &mut d.tab),
                None => {
                    ui.weak(i.tr("Select a function definition."));
                }
            }
        });
    });
    own_buttons(state, ui, i, d);
    ui.separator();
    if !d.choosing {
        return if ui.button(i.tr("Close")).clicked() {
            Answer::Closed
        } else {
            Answer::Open
        };
    }
    ui.checkbox(
        &mut d.keep_logic,
        i.tr("Keep connection point logic of the function"),
    );
    match crate::app::ok_cancel(ui, i, "OK") {
        // Only what the dialog offers: a definition just made may have too few points.
        Some(true) => match selected.filter(|def| d.offer.includes(def)) {
            Some(def) => Answer::Chosen(def.key.clone()),
            None => Answer::Open,
        },
        Some(false) => Answer::Closed,
        None => Answer::Open,
    }
}

/// New, Edit and Delete of a user's own definitions (FDEF-002).
fn own_buttons(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut DefinitionsDialog) {
    let own = d.selected.clone().filter(|k| own_definitions::is_own(k));
    ui.horizontal(|ui| {
        if ui
            .button(i.tr("New…"))
            .on_hover_text(i.tr("Make a definition of your own, starting from the selected one"))
            .clicked()
        {
            d.error = None;
            d.editor = state.definition_editor(d.selected.as_deref(), false);
        }
        if ui
            .add_enabled(own.is_some(), egui::Button::new(i.tr("Edit…")))
            .on_disabled_hover_text(i.tr("Delivered definitions cannot be changed"))
            .clicked()
        {
            d.error = None;
            d.editor = state.definition_editor(own.as_deref(), true);
        }
        if ui
            .add_enabled(own.is_some(), egui::Button::new(i.tr("Delete")))
            .on_disabled_hover_text(i.tr("Delivered definitions cannot be changed"))
            .clicked()
            && let Some(key) = &own
        {
            d.error = state.delete_definition(key).err();
            if d.error.is_none() {
                d.selected = None;
            }
        }
    });
    crate::backstage::show_error(ui, &d.error);
    crate::backstage::show_error(ui, &state.definitions.error);
}

/// The editor of an own definition: OK, Cancel or none yet.
fn editor_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    e: &mut DefinitionEditor,
) -> Option<bool> {
    let lib = state.definitions.library.clone();
    let disciplines = lib.as_ref().map_or(&[][..], |l| &l.disciplines[..]);
    let own = &mut e.own;
    let names = |nodes: &[Node]| -> Vec<String> { nodes.iter().map(|n| n.name.clone()).collect() };
    let find = |nodes: &'_ [Node], name: &str| nodes.iter().position(|n| n.name == name);
    egui::Grid::new("own_definition")
        .num_columns(2)
        .show(ui, |ui| {
            let mut nodes = disciplines;
            for (k, label) in ["Trade", "Area", "Category", "Definition group"]
                .iter()
                .enumerate()
            {
                let l = ui.label(i.tr(label));
                ui.horizontal(|ui| {
                    // Categories and groups can be new ones, typed.
                    let text = if k < 2 {
                        i.tr(&own.path[k]).to_string()
                    } else {
                        ui.add(egui::TextEdit::singleline(&mut own.path[k]).desired_width(300.0))
                            .labelled_by(l.id);
                        String::new()
                    };
                    let list = egui::ComboBox::from_id_salt(("own_definition", k))
                        .selected_text(text)
                        .width(if k < 2 { 300.0 } else { 24.0 })
                        .show_ui(ui, |ui| {
                            for n in names(nodes) {
                                if ui.selectable_label(own.path[k] == n, i.tr(&n)).clicked()
                                    && own.path[k] != n
                                {
                                    own.path[k] = n;
                                    // Another trade has other areas.
                                    if k == 0
                                        && let Some(d) = find(disciplines, &own.path[0])
                                        && let Some(a) = disciplines[d].children.first()
                                    {
                                        own.path[1] = a.name.clone();
                                    }
                                }
                            }
                        });
                    if k < 2 {
                        list.response.labelled_by(l.id);
                    } else {
                        list.response.on_hover_text(i.tr("Choose an existing one"));
                    }
                });
                ui.end_row();
                nodes = find(nodes, &own.path[k]).map_or(&[][..], |n| &nodes[n].children[..]);
            }
            let l = ui.label(i.tr("Name"));
            ui.add(egui::TextEdit::singleline(&mut own.path[4]).desired_width(300.0))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Report"));
            egui::ComboBox::from_id_salt("own_definition_report")
                .width(300.0)
                .selected_text(i.tr(own.report.title()))
                .show_ui(ui, |ui| {
                    for r in ReportRole::ALL {
                        ui.selectable_value(&mut own.report, r, i.tr(r.title()));
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Connection points"));
            ui.horizontal(|ui| {
                let mut n = e.points;
                let r = ui
                    .add_enabled(!own.variable, egui::DragValue::new(&mut n).range(0..=999))
                    .labelled_by(l.id);
                if r.changed() {
                    e.points = n;
                    own.set_point_count(n);
                }
                if ui
                    .checkbox(&mut own.variable, i.tr("variable (n)"))
                    .changed()
                {
                    if own.variable {
                        e.points = own.logic.len();
                        own.set_point_count(2);
                    } else {
                        own.set_point_count(e.points);
                    }
                }
                if ui
                    .add_enabled(!own.logic.is_empty(), egui::Button::new(i.tr("Logic…")))
                    .clicked()
                {
                    e.logic = Some(Vec::new());
                }
            });
            ui.end_row();
        });
    egui::Grid::new("own_definition_flags")
        .num_columns(3)
        .show(ui, |ui| {
            let flags = [
                ("Main function", &mut own.main),
                ("Safety function", &mut own.safety),
                ("With signal isolation", &mut own.signal_isolation),
                ("Net-connecting", &mut own.net_connecting),
                ("Contact image", &mut own.contact_image),
                ("General definition", &mut own.general),
                ("Deprecated", &mut own.deprecated),
            ];
            for (k, (label, v)) in flags.into_iter().enumerate() {
                ui.checkbox(v, i.tr(label));
                if k % 3 == 2 {
                    ui.end_row();
                }
            }
        });
    ui.separator();
    let count = (!own.variable).then_some(own.logic.len());
    for (title, sets) in [
        ("Connection point designations", &mut own.designations),
        ("Connection point descriptions", &mut own.descriptions),
    ] {
        sets_ui(ui, i, title, sets, count);
    }
    ui.separator();
    ui.horizontal(|ui| {
        ui.label(i.tr("Store in"));
        let open = state.has_project();
        ui.add_enabled(
            open && !e.was_in_project,
            egui::Checkbox::new(&mut e.in_project, i.tr("Project")),
        );
        ui.add_enabled(
            !e.was_in_library,
            egui::Checkbox::new(&mut e.in_library, i.tr("User library")),
        );
    });
    crate::backstage::show_error(ui, &e.error);
    if let Some(mut cells) = e.logic.take() {
        let defaults = e
            .replaces
            .as_deref()
            .and_then(|k| library().get(k))
            .map(|d| d.logic(own.logic.len()))
            .filter(|d| d.len() == own.logic.len())
            .unwrap_or_else(|| vec![PointLogic::default(); own.logic.len()]);
        let columns = own.variable.then_some(["n", "z"]);
        let fields: Vec<Field> = Field::of_definition().collect();
        if crate::component_ui::logic_window(
            ui.ctx(),
            i,
            &mut own.logic,
            &defaults,
            &mut cells,
            &fields,
            columns.as_ref().map(|c| &c[..]),
        ) {
            e.logic = Some(cells);
        }
        return None;
    }
    crate::app::ok_cancel(ui, i, "OK")
}

/// Recommendation sets, one row each: the entries separated by ";".
fn sets_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    title: &str,
    sets: &mut Vec<Vec<String>>,
    count: Option<usize>,
) {
    let mut remove = None;
    for (k, set) in sets.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            let l = ui.label(format!("{} {}", i.tr(title), k + 1));
            let mut text = set.join(";");
            if ui
                .add(egui::TextEdit::singleline(&mut text).desired_width(300.0))
                .labelled_by(l.id)
                .on_hover_text(i.tr("Separated by \";\", in connection point order"))
                .changed()
            {
                *set = text.split(';').map(|t| t.trim().to_string()).collect();
                if let Some(n) = count {
                    set.resize(n, String::new());
                }
            }
            if ui.small_button("-").on_hover_text(i.tr("Remove")).clicked() {
                remove = Some(k);
            }
        });
    }
    if let Some(k) = remove {
        sets.remove(k);
    }
    if sets.len() < RECOMMENDATIONS
        && count != Some(0)
        && ui.button(format!("+ {}", i.tr(title))).clicked()
    {
        sets.push(vec![String::new(); count.unwrap_or(1)]);
    }
}

/// Whether an offered definition shows under a filter: any name on its path contains it.
fn visible(def: &Definition, needle: &str, offer: &Offer) -> bool {
    offer.includes(def)
        && (needle.is_empty() || def.path.iter().any(|n| n.to_lowercase().contains(needle)))
}

fn tree(ui: &mut egui::Ui, i: &I18n, lib: &Library, needle: &str, d: &mut DefinitionsDialog) {
    let filtering = !needle.is_empty();
    // Branches the offer empties go too (FUN-010), without opening the others.
    let offer = d.offer;
    let hiding = filtering || offer != Offer::default();
    let mut any = false;
    for disc in &lib.disciplines {
        let defs = |n: &Node| -> Vec<usize> {
            let mut out = Vec::new();
            collect(n, &mut out);
            out.retain(|x| visible(&lib.definitions[*x], needle, &offer));
            out
        };
        if hiding && defs(disc).is_empty() {
            continue;
        }
        any = true;
        // While filtering every branch is open; the filter's open state is kept apart from
        // the tree's, so clearing the field brings the tree back as it was.
        let header = |name: &str, key: &str| {
            egui::CollapsingHeader::new(name)
                .id_salt((key.to_string(), filtering))
                .default_open(filtering)
        };
        header(&disc.name, &disc.key).show(ui, |ui| {
            if disc.children.is_empty() {
                ui.weak(i.tr("Not delivered yet"));
            }
            for area in &disc.children {
                if defs(area).is_empty() {
                    continue;
                }
                let k = format!("{}/{}", disc.key, area.key);
                header(&area.name, &k).show(ui, |ui| {
                    for cat in &area.children {
                        if defs(cat).is_empty() {
                            continue;
                        }
                        let k = format!("{k}/{}", cat.key);
                        header(&cat.name, &k).show(ui, |ui| {
                            for group in &cat.children {
                                let shown = defs(group);
                                if shown.is_empty() {
                                    continue;
                                }
                                let k = format!("{k}/{}", group.key);
                                header(&group.name, &k).show(ui, |ui| {
                                    for x in shown {
                                        leaf(ui, i, &lib.definitions[x], d);
                                    }
                                });
                            }
                        });
                    }
                });
            }
        });
    }
    if !any {
        ui.weak(i.tr("No function definition matches."));
    }
}

fn collect(n: &Node, out: &mut Vec<usize>) {
    out.extend(&n.definitions);
    for c in &n.children {
        collect(c, out);
    }
}

fn leaf(ui: &mut egui::Ui, i: &I18n, def: &Definition, d: &mut DefinitionsDialog) {
    let mut text = egui::RichText::new(def.name());
    if def.deprecated {
        text = egui::RichText::new(format!("{} ({})", def.name(), i.tr("deprecated"))).weak();
    }
    if ui
        .selectable_label(d.selected.as_ref() == Some(&def.key), text)
        .clicked()
    {
        d.selected = Some(def.key.clone());
    }
}

fn info(ui: &mut egui::Ui, i: &I18n, def: &Definition, offered: &Offered, tab: &mut InfoTab) {
    ui.strong(def.name());
    if own_definitions::is_own(&def.key) {
        let places: Vec<&str> = [
            (offered.in_project(&def.key), "Project"),
            (offered.in_library(&def.key), "User library"),
        ]
        .into_iter()
        .filter(|(there, _)| *there)
        .map(|(_, name)| i.tr(name))
        .collect();
        ui.label(format!("{}: {}", i.tr("Own definition"), places.join(", ")));
    }
    ui.weak(def.path[..4].join(" › "));
    ui.horizontal(|ui| {
        ui.selectable_value(tab, InfoTab::Attributes, i.tr("Attributes"));
        ui.selectable_value(tab, InfoTab::PointData, i.tr("Connection point data"));
    });
    ui.separator();
    match tab {
        InfoTab::Attributes => attributes(ui, i, def),
        InfoTab::PointData => point_data(ui, i, def),
    }
}

fn attributes(ui: &mut egui::Ui, i: &I18n, def: &Definition) {
    let flags = [
        ("Main function", def.main),
        ("Safety function", def.safety),
        ("With signal isolation", def.signal_isolation),
        ("Net-connecting", def.net_connecting),
        ("General definition", def.general),
        ("Deprecated", def.deprecated),
    ];
    for (label, mut v) in flags {
        ui.add_enabled(false, egui::Checkbox::new(&mut v, i.tr(label)));
    }
    egui::Grid::new("fdef_attributes")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label(i.tr("Description"));
            ui.add(egui::Label::new(def.path.join(" › ")).wrap());
            ui.end_row();
            ui.label(i.tr("Report"));
            ui.label(i.tr(def.report.title()));
            ui.end_row();
            ui.label(i.tr("Connection points"));
            ui.label(match def.point_count() {
                Some(n) => n.to_string(),
                None => i.tr("variable (n)").to_string(),
            });
            ui.end_row();
            let extra = def.report.extra_properties();
            if !extra.is_empty() {
                ui.label(i.tr("Additional properties"));
                let reg = seized_core::props::PropertyRegistry::shared();
                ui.label(
                    extra
                        .iter()
                        .map(|k| {
                            let name = reg
                                .get(seized_core::function::CLASS, k)
                                .map_or(*k, |d| d.name.as_str());
                            i.tr(name).to_string()
                        })
                        .collect::<Vec<_>>()
                        .join(", "),
                );
                ui.end_row();
            }
        });
}

/// One column per connection point, one row per logic field (FUN-007 without the symbol
/// mapping and source/target), then the designation and description sets.
fn point_data(ui: &mut egui::Ui, i: &I18n, def: &Definition) {
    let columns: Vec<(String, &PointLogic)> = match &def.points {
        Points::Fixed(p) => p
            .iter()
            .enumerate()
            .map(|(k, l)| ((k + 1).to_string(), l))
            .collect(),
        // The common points and the last one (FUN-004).
        Points::Variable { common, last } => vec![("n".into(), common), ("z".into(), last)],
    };
    if columns.is_empty() {
        ui.weak(i.tr("This function definition has no connection points."));
        return;
    }
    egui::ScrollArea::both()
        .id_salt("fdef_points")
        .max_height(400.0)
        .show(ui, |ui| {
            egui::Grid::new("fdef_points_grid")
                .num_columns(columns.len() + 1)
                .striped(true)
                .show(ui, |ui| {
                    ui.label("");
                    for (title, _) in &columns {
                        ui.strong(title);
                    }
                    ui.end_row();
                    for f in Field::of_definition() {
                        ui.label(i.tr(f.title()));
                        for (_, l) in &columns {
                            ui.label(i.tr(&l.text(f)));
                        }
                        ui.end_row();
                    }
                    let sets = [
                        ("Designation", &def.designations),
                        ("Description", &def.descriptions),
                    ];
                    for (title, sets) in sets {
                        for (k, set) in sets.iter().enumerate() {
                            ui.label(format!("{} {}", i.tr(title), k + 1));
                            for v in set {
                                ui.label(v);
                            }
                            ui.end_row();
                        }
                    }
                });
        });
}

/// What definition `key` is called; the key itself when the library does not know it.
pub(crate) fn name(i: &I18n, key: &str) -> String {
    seized_core::function_definitions::library()
        .get(key)
        .map_or_else(|| key.to_string(), |d| i.tr(&d.name()).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::function_definitions::library;
    use seized_core::plc::{PointType, point_type};

    #[test]
    fn the_point_filter_hides_definitions_with_fewer_points() {
        // FUN-010 acceptance: for a 6-point symbol, 2-point definitions are not offered;
        // definitions with a variable number of points are.
        let lib = library();
        let of = |min_points| Offer {
            min_points,
            ..Offer::default()
        };
        let count = |m| {
            let offer = of(m);
            lib.definitions
                .iter()
                .filter(|d| visible(d, "", &offer))
                .count()
        };
        assert_eq!(count(None), lib.definitions.len());
        assert!(count(Some(6)) < count(None));
        for d in &lib.definitions {
            let shown = visible(d, "", &of(Some(6)));
            match d.point_count() {
                Some(n) => assert_eq!(shown, n >= 6, "{}", d.key),
                None => assert!(shown, "{}", d.key),
            }
        }
    }

    #[test]
    fn choosing_a_template_offers_exact_definitions_only() {
        // PART-021: a function template needs an exact definition.
        let lib = library();
        assert!(lib.definitions.iter().any(|d| d.general));
        let offer = Offer {
            exact_only: true,
            ..Offer::default()
        };
        for d in &lib.definitions {
            assert_eq!(visible(d, "", &offer), !d.general, "{}", d.key);
        }
    }

    #[test]
    fn bus_ports_and_plc_points_are_offered_their_own_definitions() {
        // NEWS-015: an input becomes an output, never a network / bus cable point.
        for t in [PointType::Point, PointType::BusPort] {
            let offer = Offer {
                point_type: Some(t),
                ..Offer::default()
            };
            let shown: Vec<_> = library()
                .definitions
                .iter()
                .filter(|d| visible(d, "", &offer))
                .collect();
            assert!(shown.len() > 1);
            assert!(shown.iter().all(|d| point_type(d) == Some(t)));
        }
    }

    fn own(s: &mut AppState, name: &str) -> DefinitionEditor {
        let like = &library().definitions[200].key;
        let mut e = s.definition_editor(Some(like), false).unwrap();
        e.own.path[2] = "Company devices".into();
        e.own.path[4] = name.into();
        e
    }

    #[test]
    fn own_definitions_are_stored_edited_and_deleted_where_the_user_says() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let dir = tmp.path().join("symbols").display().to_string();
        s.set_setting("user.symbols_dir", seized_core::value::Value::Text(dir))
            .unwrap();
        s.apply_settings();
        let mut e = own(&mut s, "Company relay");
        assert!(e.in_project && !e.in_library);
        e.in_library = true;
        let key = s.save_definition(&e).unwrap();
        assert!(s.offered_definitions().get(&key).is_some());
        assert!(s.definitions.in_project(&key) && s.definitions.in_library(&key));
        // An edit changes both.
        let mut e = s.definition_editor(Some(&key), true).unwrap();
        assert!(e.in_project && e.in_library);
        e.own.path[4] = "Company relay 2".into();
        let new = s.save_definition(&e).unwrap();
        let lib = s.offered_definitions();
        let ours: Vec<&str> = lib
            .definitions
            .iter()
            .filter(|d| d.path[2] == "Company devices")
            .map(|d| d.name())
            .collect();
        assert_eq!(ours, ["Company relay 2"]);
        assert!(s.definitions.in_project(&new) && s.definitions.in_library(&new));
        // Undone, the project has the version before, the library the edited one: one
        // definition still, deleted as one.
        s.project.as_mut().unwrap().session.undo().unwrap();
        let lib = s.offered_definitions();
        assert!(lib.get(&key).is_some());
        assert!(s.definitions.in_project(&key) && s.definitions.in_library(&key));
        s.delete_definition(&key).unwrap();
        s.offered_definitions();
        assert!(!s.definitions.in_project(&key) && !s.definitions.in_library(&key));
        // Without a project the library's are still there.
        let mut e = own(&mut s, "Company relay 3");
        e.in_library = true;
        let new = s.save_definition(&e).unwrap();
        s.close_project();
        s.offered_definitions();
        assert!(!s.definitions.in_project(&new) && s.definitions.in_library(&new));
        s.delete_definition(&new).unwrap();
        s.offered_definitions();
        assert!(!s.definitions.in_library(&new));
        // Nowhere is no place.
        let mut e = own(&mut s, "Nowhere");
        e.in_library = false;
        assert!(s.save_definition(&e).is_err());
    }
}
