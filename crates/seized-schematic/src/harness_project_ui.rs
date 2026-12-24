//! Harness projects in the desktop (T10.5, ADR-0155; spec HPRJ-001, HPRJ-006, HPRJ-007,
//! HPRJ-016, HPRJ-018, HPRJ-020, HPRJ-032, HPRJ-039): the empty-project wizard, the project
//! structure tab with its commands by node and state, the project and variant General info and
//! the library connections.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::command::Change;
use seized_core::harness_prefs as prefs;
use seized_core::harness_project::{self as hpj, Command, DocKind, Node};
use seized_core::harness_revisions as hr;
use seized_core::object::ObjectId;
use seized_core::value::Value;

use crate::state::AppState;

/// The structure tab's own state.
#[derive(Debug, Default)]
pub struct StructureTab {
    pub selected: Option<Node>,
    /// The documents open in this session (HPRJ-018: commands depend on it).
    pub open: BTreeSet<ObjectId>,
    /// A name typed for Add or Rename, and whether Add opens the new document.
    pub name: String,
    pub open_after: bool,
    pub message: Option<String>,
    /// A connection file typed for the Library connections dialog.
    pub connection: String,
    /// The Project files section (T10.32).
    pub files: crate::harness_files_ui::FilesPanel,
    /// The Project BOM IDs window (T10.33).
    pub bom: crate::harness_bom_ui::BomPanel,
    /// The selected node's Properties section (T10.33).
    pub props: crate::harness_properties_ui::PropsDraft,
    /// The selected node's Settings section (T10.77).
    pub settings: crate::harness_doc_settings_ui::Draft,
}

/// The empty-project wizard (HPRJ-007).
#[derive(Debug, Default)]
pub struct NewProject {
    pub step: usize,
    pub name: String,
    pub location: String,
    pub variants: Vec<String>,
    pub default_library: bool,
    pub library: String,
    /// HPRJ-007: a project template; with one, the wizard asks only name and location.
    pub template: String,
    /// HPRJ-088: the cable-assembly flavour, with cablespaces.
    pub cable_assembly: bool,
    pub error: Option<String>,
}

/// Now, in seconds since the epoch, for the harness documents' creation and change stamps.
pub(crate) fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

impl AppState {
    /// Whether the open project is a harness project (ADR-0155).
    pub fn is_harness_project(&self) -> bool {
        self.project.is_some()
            && self
                .settings
                .text(seized_core::macro_box::PROJECT_TYPE_SETTING)
                == hpj::HARNESS_PROJECT
    }

    /// Commits `changes` to the open project in one undo step labelled `what`.
    pub(crate) fn harness_project_commit(
        &mut self,
        what: &str,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        // ADR-0307: also for the mouse and the dialogs, which run no command.
        self.need_module(seized_core::features::HARNESS)?;
        let p = self.project.as_mut().ok_or("No project is open")?;
        let changes = seized_core::harness_follow::settled(&p.session.doc, changes);
        p.session
            .commit(what, changes)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// Commits `changes` as the application's own in one undo step labelled `what`: for
    /// commands that rewrite read-only properties, such as a placed part's part number
    /// (HPRJ-063).
    pub(crate) fn harness_project_commit_system(
        &mut self,
        what: &str,
        changes: Vec<Change>,
    ) -> Result<(), String> {
        // ADR-0307: also for the mouse and the dialogs, which run no command.
        self.need_module(seized_core::features::HARNESS)?;
        let p = self.project.as_mut().ok_or("No project is open")?;
        let changes = seized_core::harness_follow::settled(&p.session.doc, changes);
        p.session
            .commit_system(what, changes)
            .map(drop)
            .map_err(|e| e.to_string())
    }

    /// The open project's document.
    pub(crate) fn project_doc(&self) -> Result<&seized_core::object::Document, String> {
        self.session()
            .map(|s| &s.doc)
            .ok_or_else(|| "No project is open".to_string())
    }

    /// Creates harness project `name` in folder `<location>/<name>` with `variants`, the
    /// default library attached when given (HPRJ-007). Returns the project folder.
    pub fn create_harness_project(
        &mut self,
        location: &Path,
        name: &str,
        variants: &[String],
        library: Option<&str>,
        flavour: hpj::Flavour,
    ) -> Result<PathBuf, String> {
        let n = name.trim();
        if n.is_empty() {
            return Err("The project needs a name".into());
        }
        if variants.iter().all(|v| v.trim().is_empty()) {
            return Err("A project needs at least one variant".into());
        }
        let folder = location.join(n);
        if folder.exists() {
            return Err(format!("{} exists already", folder.display()));
        }
        std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
        // HPRJ-002: the folder carries a note against editing it by hand.
        seized_store::harness_files::write_warning(&folder)
            .map_err(|e| format!("{}: {e}", folder.display()))?;
        self.create_project(&folder, n)?;
        self.set_setting(
            seized_core::macro_box::PROJECT_TYPE_SETTING,
            Value::Text(hpj::HARNESS_PROJECT.into()),
        )?;
        let creator = self.editor();
        let names: Vec<String> = variants
            .iter()
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        let mut changes = hpj::new_project(
            self.project_doc()?,
            &names,
            library,
            flavour,
            &creator,
            now(),
        )?;
        self.new_documents_take_defaults(&mut changes);
        self.harness_project_commit("New harness project", changes)?;
        self.harness_structure.get_or_insert_with(|| StructureTab {
            open_after: true,
            ..StructureTab::default()
        });
        Ok(folder)
    }

    /// Adds a document of `kind` named `name` (a free name when empty) to `parent` (HPRJ-032,
    /// HPRJ-039); opened when `open_after`.
    pub fn add_harness_document(
        &mut self,
        parent: ObjectId,
        kind: DocKind,
        name: &str,
        open_after: bool,
    ) -> Result<ObjectId, String> {
        let doc = self.project_doc()?;
        let name = if name.trim().is_empty() {
            hpj::next_name(doc, parent, kind)
        } else {
            name.trim().to_string()
        };
        let (id, c) = hpj::add_document(doc, parent, kind, &name, &self.editor(), now())?;
        let mut changes = vec![c];
        self.new_documents_take_defaults(&mut changes);
        self.harness_project_commit("Add document", changes)?;
        if open_after && let Some(t) = &mut self.harness_structure {
            t.open.insert(id);
        }
        Ok(id)
    }

    /// The documents `changes` make take what the settings say (HLIB-067, HDOC-069).
    fn new_documents_take_defaults(&self, changes: &mut [Change]) {
        for c in changes {
            if let Change::Insert(o) = c
                && o.class == hpj::DOCUMENT_CLASS
            {
                seized_core::harness_project_prefs::fill_new(&self.settings, o);
            }
        }
    }

    /// Adds variant `name` with its workspace and workdesk.
    pub fn add_harness_variant(&mut self, name: &str) -> Result<ObjectId, String> {
        let (id, mut changes) = hpj::add_variant(self.project_doc()?, name, &self.editor(), now())?;
        self.new_documents_take_defaults(&mut changes);
        self.harness_project_commit("Add variant", changes)?;
        Ok(id)
    }

    /// Sets a variant's or document's text `key` (name, creator, description; HPRJ-020).
    pub fn set_harness_node_text(
        &mut self,
        id: ObjectId,
        key: &str,
        text: &str,
    ) -> Result<(), String> {
        if key == hpj::NAME_KEY && text.trim().is_empty() {
            return Err("A name is needed".into());
        }
        self.harness_project_commit(
            "Edit",
            vec![
                Change::set(id, key, Value::Text(text.trim().into())),
                Change::set(id, hpj::MODIFIED_KEY, Value::DateTime(now())),
            ],
        )
    }

    /// Runs structure-tab command `c` on node `n` (HPRJ-018). The commands of later tasks
    /// say which task brings them.
    pub fn run_harness_command(&mut self, n: &Node, c: Command) -> Result<(), String> {
        let open = |s: &Self, id: &ObjectId| {
            s.harness_structure
                .as_ref()
                .is_some_and(|t| t.open.contains(id))
        };
        let allowed = hpj::commands(
            self.project_doc()?,
            n,
            matches!(n, Node::Document(id) if open(self, id)),
        );
        if !allowed.contains(&c) {
            return Err(format!("{} is not offered here", c.label()));
        }
        let name = self
            .harness_structure
            .as_ref()
            .map(|t| t.name.clone())
            .unwrap_or_default();
        let open_after = self
            .harness_structure
            .as_ref()
            .is_some_and(|t| t.open_after);
        match (n, c) {
            (Node::Project, Command::Add) => self.add_harness_variant(&name).map(drop),
            (Node::Variant(v), Command::Add)
            | (Node::Group(v, DocKind::Workspace), Command::Add) => self
                .add_harness_document(*v, DocKind::Workspace, &name, open_after)
                .map(drop),
            // HDOC-008: a nailboard is made by its wizard, from the Nailboards node with
            // nothing preselected.
            (Node::Group(p, k @ (DocKind::Nailboard | DocKind::CableDrawing)), Command::Add) => {
                self.harness_new_nailboard = Some(self.nailboard_wizard_in(*k, *p)?);
                Ok(())
            }
            // HDOC-055: a report is made by its wizard.
            (Node::Group(p, DocKind::Report), Command::Add) => {
                self.harness_new_report = Some(self.report_wizard_in(*p)?);
                Ok(())
            }
            // HDOC-059: the name field holds the file to attach.
            (Node::Group(p, DocKind::Attached), Command::Add) => self
                .attach_harness_file(*p, Path::new(name.trim()))
                .map(drop),
            (Node::Group(p, k), Command::Add) => self
                .add_harness_document(*p, *k, &name, open_after)
                .map(drop),
            (Node::Variant(id) | Node::Document(id), Command::Rename) => {
                self.set_harness_node_text(*id, hpj::NAME_KEY, &name)
            }
            // ADR-0168: a drawing's page goes with it.
            (Node::Variant(id) | Node::Document(id) | Node::Revision(id), Command::Delete) => {
                let changes = hpj::delete_node(self.project_doc()?, *id);
                self.harness_project_commit("Delete", changes)
            }
            // HPRJ-013: every out-of-date drawing and report below the node.
            (n, Command::Update) => {
                for id in hpj::out_of_date(self.project_doc()?, n) {
                    let doc = self.project_doc()?;
                    if doc.get(id).and_then(hpj::kind) == Some(DocKind::Report) {
                        self.update_harness_report(id)?;
                    } else {
                        self.update_nailboard(id)?;
                    }
                }
                Ok(())
            }
            (Node::Document(id), Command::CreateRevision) => {
                let (_, changes) = hr::create(self.project_doc()?, *id, &self.editor(), now())?;
                self.harness_project_commit("Create revision", changes)
            }
            (Node::Document(id), Command::Promote) => {
                let (copy, changes) = hr::promote(self.project_doc()?, *id)?;
                self.harness_project_commit("Promote", changes)?;
                if open_after {
                    self.run_harness_command(&Node::Document(copy), Command::Open)?;
                }
                Ok(())
            }
            // HPRJ-049: the name field holds the file.
            (Node::Document(id), Command::Export) => {
                let f = seized_core::harness_doc_files::export(self.project_doc()?, *id)?;
                std::fs::write(name.trim(), seized_core::harness_doc_files::to_file(&f))
                    .map_err(|e| e.to_string())
            }
            // HPRJ-051: the name field holds the HTML file.
            (Node::Document(id), Command::HtmlExport) => {
                self.export_harness_html(*id, Path::new(name.trim()))
            }
            (Node::Group(v, _), Command::Import) => {
                let text = std::fs::read_to_string(name.trim()).map_err(|e| e.to_string())?;
                let f = seized_core::harness_doc_files::from_file(&text)?;
                let (_, changes) =
                    seized_core::harness_doc_files::import(self.project_doc()?, *v, &f)?;
                self.harness_project_commit("Import document", changes)
            }
            (Node::Document(id), Command::Compare) => self.start_board_comparison(*id),
            (Node::Document(id), Command::Open) => {
                // Workspaces and workdesks open in the 3D view (ADR-0156); the others' editors
                // come with their tasks.
                let kind = self.project_doc()?.get(*id).and_then(hpj::kind);
                match kind {
                    Some(k) if k.is_3d() => {
                        self.open_harness_document(*id)?;
                    }
                    Some(DocKind::Nailboard | DocKind::CableDrawing) => self.open_nailboard(*id)?,
                    Some(DocKind::Report) => self.open_report(*id),
                    // HDOC-059: the project's copy, in its own application.
                    Some(DocKind::Attached) => {
                        crate::session::open_with_system(&self.attached_harness_file(*id)?)?;
                    }
                    _ => return Err("This document has no editor".into()),
                }
                if let Some(t) = &mut self.harness_structure {
                    t.open.insert(*id);
                }
                Ok(())
            }
            (Node::Document(id) | Node::Variant(id), Command::Copy) => {
                let doc = self.project_doc()?;
                let o = doc.get(*id).ok_or("No such node")?;
                let copy_name = format!("{} (copy)", o.text(hpj::NAME_KEY));
                let (_, changes) = hpj::copy_subtree(doc, *id, &copy_name);
                self.harness_project_commit("Copy", changes)
            }
            (_, other) => Err(format!("{} is not done yet", other.label())),
        }
    }

    /// Attaches library connection `connection` to the project (HPRJ-016: Add).
    pub fn attach_harness_library(&mut self, connection: &Path) -> Result<(), String> {
        seized_store::harness_library::read_connection(connection)?;
        let c = connection.display().to_string();
        let changes = hpj::attach_library(self.project_doc()?, &c)?;
        self.harness_project_commit("Library connections", changes)
    }

    /// Detaches library connection `connection` (HPRJ-016: Remove).
    pub fn detach_harness_library(&mut self, connection: &str) -> Result<(), String> {
        let changes = hpj::detach_library(self.project_doc()?, connection)?;
        self.harness_project_commit("Library connections", changes)
    }

    /// Makes `connection` the active library (HPRJ-016).
    pub fn set_active_harness_library(&mut self, connection: &str) -> Result<(), String> {
        let root = self
            .project_doc()?
            .of_class(seized_core::props::class::PROJECT)
            .find(|o| o.parent.is_none())
            .map(|o| o.id)
            .ok_or("No project")?;
        self.harness_project_commit(
            "Active library",
            vec![Change::set(
                root,
                hpj::ACTIVE_LIBRARY_KEY,
                Value::Text(connection.into()),
            )],
        )
    }
}

fn node_label(doc: &seized_core::object::Document, n: &Node, i: &crate::i18n::I18n) -> String {
    match n {
        Node::Project => i.tr("Project").to_string(),
        Node::Variant(id) | Node::Revision(id) => doc
            .get(*id)
            .map(|o| o.text(hpj::NAME_KEY).to_string())
            .unwrap_or_default(),
        // HPRJ-014: a revised document says it is read-only.
        Node::Document(id) => {
            let name = doc
                .get(*id)
                .map(|o| o.text(hpj::NAME_KEY).to_string())
                .unwrap_or_default();
            if hr::in_revision(doc, *id) {
                format!("{name} {}", i.tr("[read-only]"))
            } else {
                name
            }
        }
        Node::Group(_, k) => i.tr(k.label().1).to_string(),
    }
}

/// The structure tab, the General info and the new-project wizard.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    wizard(state, ctx);
    if !state.is_harness_project() {
        return;
    }
    let Some(mut t) = state.harness_structure.take() else {
        return;
    };
    let i = state.i18n.clone();
    // HPRJ-017: the selected node's preview image, decoded before the window borrows the
    // project.
    let props_node = match &t.selected {
        Some(Node::Variant(id) | Node::Document(id)) => Some(*id),
        Some(Node::Project) => state.project_doc().ok().and_then(|d| {
            d.of_class(seized_core::props::class::PROJECT)
                .find(|o| o.parent.is_none())
                .map(|o| o.id)
        }),
        _ => None,
    };
    let texture = props_node.and_then(|id| state.harness_node_preview_texture(ctx, id));
    let mut props_asks: Vec<crate::harness_library_ui::Ask> = Vec::new();
    let mut ask: Option<(Node, Command)> = None;
    let mut edits: Vec<(ObjectId, &'static str, String)> = Vec::new();
    let mut lib_ask: Option<(u8, String)> = None;
    let title = format!("{} – {}", i.tr("Project structure"), state.project_name());
    let mut open = true;
    egui::Window::new(title)
        .id(egui::Id::unique("harness_structure"))
        .open(&mut open)
        .default_width(560.0)
        .show(ctx, |ui| {
            let Ok(doc) = state.project_doc() else { return };
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                let mut row = |ui: &mut egui::Ui, n: Node, depth: f32| {
                    ui.horizontal(|ui| {
                        ui.add_space(depth * 14.0);
                        let mut label = node_label(doc, &n, &i);
                        if let Node::Document(id) = n
                            && t.open.contains(&id)
                        {
                            label = format!("{label} {}", i.tr("(open)"));
                        }
                        if ui
                            .selectable_label(t.selected.as_ref() == Some(&n), label)
                            .clicked()
                        {
                            t.selected = Some(n.clone());
                            t.name.clear();
                        }
                    });
                };
                row(ui, Node::Project, 0.0);
                for v in hpj::variants(doc) {
                    row(ui, Node::Variant(v.id), 1.0);
                    for k in hpj::Flavour::of(doc).groups().iter().copied() {
                        row(ui, Node::Group(v.id, k), 2.0);
                        for d in hpj::documents(doc, v.id, k) {
                            row(ui, Node::Document(d.id), 3.0);
                            for r in hr::revisions(doc, d.id) {
                                row(ui, Node::Revision(r.id), 4.0);
                                for rd in hr::documents(doc, r.id) {
                                    row(ui, Node::Document(rd.id), 5.0);
                                }
                            }
                        }
                    }
                }
                let root = doc
                    .of_class(seized_core::props::class::PROJECT)
                    .find(|o| o.parent.is_none())
                    .map(|o| o.id);
                if let Some(r) = root {
                    row(ui, Node::Group(r, DocKind::Attached), 1.0);
                    for d in hpj::documents(doc, r, DocKind::Attached) {
                        row(ui, Node::Document(d.id), 2.0);
                    }
                }
                let ui = &mut cols[1];
                let Some(n) = t.selected.clone() else {
                    ui.label(i.tr("Select a node."));
                    return;
                };
                let is_open = matches!(n, Node::Document(id) if t.open.contains(&id));
                ui.horizontal(|ui| {
                    ui.label(i.tr("Name"));
                    ui.text_edit_singleline(&mut t.name);
                });
                ui.checkbox(&mut t.open_after, i.tr("Open after creation"));
                ui.horizontal_wrapped(|ui| {
                    for c in hpj::commands(doc, &n, is_open) {
                        if ui.button(i.tr(c.label())).clicked() {
                            ask = Some((n.clone(), c));
                        }
                    }
                });
                if is_open
                    && let Node::Document(id) = n
                    && ui.button(i.tr("Close")).clicked()
                {
                    t.open.remove(&id);
                }
                ui.separator();
                // General info (HPRJ-016, HPRJ-020): read-only stamps, editable creator and
                // description.
                ui.strong(i.tr("General info"));
                let fmt = state.display_format();
                let info_id = match n {
                    Node::Variant(id) | Node::Document(id) => Some(id),
                    _ => None,
                };
                if let Some(id) = info_id
                    && let Some(o) = doc.get(id)
                {
                    egui::Grid::new("harness_info").show(ui, |ui| {
                        for (label, key) in [
                            ("Created", hpj::CREATED_KEY),
                            ("Last change", hpj::MODIFIED_KEY),
                        ] {
                            ui.label(i.tr(label));
                            ui.label(o.get(key).map(|v| v.display(&fmt)).unwrap_or_default());
                            ui.end_row();
                        }
                        for (label, key) in [
                            ("Creator", hpj::CREATOR_KEY),
                            ("Description", hpj::DESCRIPTION_KEY),
                        ] {
                            ui.label(i.tr(label));
                            let mut text = o.text(key).to_string();
                            if crate::widgets::kept(ui, (id, key), &mut text, |ui, t| {
                                // A field in a grid keeps the width it has when empty.
                                let line = egui::TextEdit::singleline(t);
                                ui.add(line.min_size(egui::vec2(180.0, 0.0)))
                            }) {
                                edits.push((id, key, text));
                            }
                            ui.end_row();
                        }
                    });
                }
                // T10.77: project and 3D document settings.
                crate::harness_doc_settings_ui::section(
                    ui,
                    &i,
                    doc,
                    &n,
                    &mut t.settings,
                    &mut props_asks,
                    false,
                );
                // HPRJ-017: documents' properties are edited in their own panels.
                if let Some(id) = props_node {
                    ui.separator();
                    crate::harness_properties_ui::section(
                        state,
                        ui,
                        &i,
                        id,
                        texture,
                        !matches!(n, Node::Document(_)),
                        &mut t.props,
                        &mut props_asks,
                    );
                    ui.separator();
                }
                if n == Node::Project {
                    let libs = hpj::libraries(doc);
                    let active = hpj::active_library(doc).unwrap_or_default();
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Active library"));
                        egui::ComboBox::from_id_salt("harness_active_library")
                            .selected_text(lib_name(&active))
                            .show_ui(ui, |ui| {
                                for l in &libs {
                                    if ui.selectable_label(*l == active, lib_name(l)).clicked() {
                                        lib_ask = Some((2, l.clone()));
                                    }
                                }
                            });
                    });
                    // HPRJ-019: the Project BOM IDs editor.
                    if ui.button(i.tr("Project BOM IDs")).clicked() {
                        t.bom.open = true;
                    }
                    ui.label(i.tr("Library connections"));
                    for l in &libs {
                        ui.horizontal(|ui| {
                            ui.label(lib_name(l));
                            if ui.small_button(i.tr("Remove")).clicked() {
                                lib_ask = Some((1, l.clone()));
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.text_edit_singleline(&mut t.connection);
                        if ui.button(i.tr("Add")).clicked() {
                            lib_ask = Some((0, t.connection.clone()));
                        }
                        if ui.button(i.tr("Connect…")).clicked() {
                            // A new library is made in the library window (ADR-0153).
                            lib_ask = Some((3, String::new()));
                        }
                    });
                }
            });
            if let Some(m) = &t.message {
                ui.label(m.as_str());
            }
        });
    // T10.32: the project folder's commands, beside the structure.
    if open {
        let mut files = std::mem::take(&mut t.files);
        egui::Window::new(i.tr("Project files"))
            .id(egui::Id::unique("harness_project_files"))
            .default_width(380.0)
            .show(ctx, |ui| {
                crate::harness_files_ui::panel(state, ui, &i, &mut files)
            });
        t.files = files;
        crate::harness_bom_ui::window(state, ctx, &i, &mut t.bom);
    }
    state.harness_structure = Some(t);
    let mut result: Result<(), String> = Ok(());
    if let Some((n, c)) = ask {
        result = state.run_harness_command(&n, c);
        if result.is_ok()
            && c == Command::Delete
            && let Some(t) = &mut state.harness_structure
        {
            t.selected = None;
        }
    }
    for a in props_asks {
        if let Err(e) = a(state) {
            result = Err(e);
        }
    }
    for (id, key, text) in edits {
        if let Err(e) = state.set_harness_node_text(id, key, &text) {
            result = Err(e);
        }
    }
    if let Some((what, c)) = lib_ask {
        result = match what {
            0 => {
                let folder = state.harness_dir(prefs::CONNECTIONS_DIR_SETTING);
                state.attach_harness_library(&folder.join(c.trim()))
            }
            1 => state.detach_harness_library(&c),
            2 => state.set_active_harness_library(&c),
            _ => {
                state
                    .harness_window
                    .get_or_insert_with(crate::harness_library_ui::LibraryWindow::default);
                state.harness_dialog = Some(crate::harness_library_ui::Dialog::New {
                    folder: state
                        .harness_dir(prefs::LIBRARIES_DIR_SETTING)
                        .display()
                        .to_string(),
                    name: String::new(),
                    password: String::new(),
                    repeat: String::new(),
                    error: None,
                });
                Ok(())
            }
        };
    }
    if let Some(t) = &mut state.harness_structure {
        t.message = result.err();
    }
    if !open {
        state.harness_structure = None;
    }
}

pub(crate) fn lib_name(connection: &str) -> String {
    Path::new(connection)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default()
}

fn wizard(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_new_project.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut done = false;
    egui::Window::new(i.tr("New harness project"))
        .open(&mut open)
        .show(ctx, |ui| {
            ui.label(format!("{} {} / 3", i.tr("Step"), w.step.max(1)));
            match w.step {
                0 | 1 => {
                    egui::Grid::new("harness_new_project").show(ui, |ui| {
                        ui.label(i.tr("Name"));
                        ui.text_edit_singleline(&mut w.name);
                        ui.end_row();
                        ui.label(i.tr("Location"));
                        ui.text_edit_singleline(&mut w.location);
                        ui.end_row();
                        ui.label(i.tr("Project folder"));
                        ui.label(
                            Path::new(&w.location)
                                .join(w.name.trim())
                                .display()
                                .to_string(),
                        );
                        ui.end_row();
                    });
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Project template (optional)"));
                        ui.text_edit_singleline(&mut w.template);
                    });
                    if w.template.trim().is_empty() {
                        if ui.button(i.tr("Next")).clicked() {
                            w.step = 2;
                        }
                    } else if ui.button(i.tr("Finish")).clicked() {
                        // HPRJ-007: from a template only name and location are asked.
                        match state.new_harness_project_from_template(
                            Path::new(w.location.trim()),
                            &w.name,
                            Path::new(w.template.trim()),
                        ) {
                            Ok(_) => done = true,
                            Err(e) => w.error = Some(e),
                        }
                    }
                    if let Some(e) = &w.error {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                }
                2 => {
                    let mut n = w.variants.len();
                    ui.horizontal(|ui| {
                        ui.label(i.tr("Number of variants"));
                        ui.add(egui::DragValue::new(&mut n).range(1..=50));
                    });
                    while w.variants.len() < n {
                        w.variants.push(format!("Variant {}", w.variants.len() + 1));
                    }
                    w.variants.truncate(n);
                    for v in &mut w.variants {
                        ui.text_edit_singleline(v);
                    }
                    ui.checkbox(
                        &mut w.cable_assembly,
                        i.tr("Cable assembly (machine cabling in cablespaces)"),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Back")).clicked() {
                            w.step = 1;
                        }
                        if ui.button(i.tr("Next")).clicked() {
                            w.step = 3;
                        }
                    });
                }
                _ => {
                    ui.checkbox(&mut w.default_library, i.tr("Set default project library"));
                    ui.add_enabled_ui(w.default_library, |ui| {
                        egui::ComboBox::from_id_salt("harness_new_project_library")
                            .selected_text(lib_name(&w.library))
                            .show_ui(ui, |ui| {
                                for (path, c) in seized_store::harness_library::connections(
                                    &state.harness_connections_dir(),
                                ) {
                                    ui.selectable_value(
                                        &mut w.library,
                                        path.display().to_string(),
                                        c.name,
                                    );
                                }
                            });
                    });
                    if let Some(e) = &w.error {
                        ui.colored_label(ui.visuals().error_fg_color, e.as_str());
                    }
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("Back")).clicked() {
                            w.step = 2;
                        }
                        // HPRJ-007: Finish once a library is chosen or the box is cleared.
                        let ready = !w.default_library || !w.library.is_empty();
                        if ui
                            .add_enabled(ready, egui::Button::new(i.tr("Finish")))
                            .clicked()
                        {
                            let lib = w.default_library.then(|| w.library.clone());
                            match state.create_harness_project(
                                Path::new(w.location.trim()),
                                &w.name,
                                &w.variants,
                                lib.as_deref(),
                                if w.cable_assembly {
                                    hpj::Flavour::CableAssembly
                                } else {
                                    hpj::Flavour::Harness
                                },
                            ) {
                                Ok(_) => done = true,
                                Err(e) => w.error = Some(e),
                            }
                        }
                    });
                }
            }
        });
    if open && !done {
        state.harness_new_project = Some(w);
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Param};
    const NEW: &[Param] = &[
        Param::required("Location", "The folder the project folder is created in"),
        Param::required("Name", "The project's name and folder"),
        Param::optional(
            "Variants",
            "The variants' names, separated by ;",
            "Variant 1",
        ),
        Param::optional("Library", "The connection file of the default library", ""),
    ];
    r.register(
        ActionDef::new(
            "harness.project_new",
            "New harness project",
            "Create a harness project with its variants, each with a workspace and a workdesk",
        )
        .params(NEW),
        |s: &mut AppState, ctx| {
            let variants: Vec<String> = ctx
                .get("Variants")
                .unwrap_or("Variant 1")
                .split(';')
                .map(|v| v.trim().to_string())
                .collect();
            let lib = ctx.get("Library").map(str::trim).filter(|l| !l.is_empty());
            s.create_harness_project(
                Path::new(ctx.get("Location").unwrap_or("")),
                ctx.get("Name").unwrap_or(""),
                &variants,
                lib,
                seized_core::harness_project::Flavour::Harness,
            )
            .map(drop)
            .map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            "harness.project_wizard",
            "New harness project…",
            "Open the wizard creating a harness project",
        ),
        |s: &mut AppState, _| {
            s.harness_new_project = Some(NewProject {
                step: 1,
                location: s.projects_dir.display().to_string(),
                variants: vec!["Variant 1".into()],
                default_library: true,
                ..NewProject::default()
            });
            Ok(())
        },
    );
    r.register(
        ActionDef::new(
            "harness.project_structure",
            "Project structure",
            "Show the harness project's structure tab",
        ),
        |s: &mut AppState, _| {
            if !s.is_harness_project() {
                return Err(ActionError::Failed("Open a harness project first".into()));
            }
            s.show_harness_structure();
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_cable_assembly_project_opens_its_cablespace_in_the_3d_view() {
        // HPRJ-088.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("work"),
            "Machine",
            &["A".to_string()],
            None,
            hpj::Flavour::CableAssembly,
        )
        .unwrap();
        let doc = s.project_doc().unwrap();
        let v = hpj::variants(doc)[0].id;
        assert!(hpj::documents(doc, v, DocKind::Workdesk).is_empty());
        let space = hpj::documents(doc, v, DocKind::Cablespace)[0].id;
        s.run_harness_command(&Node::Document(space), Command::Open)
            .unwrap();
        assert_eq!(s.open_harness_document_id(), Some(space));
        // Drawing works there as in a workspace.
        s.start_harness_path(seized_core::harness_paths::PathKind::Bundle)
            .unwrap();
        for p in [[0.0; 3], [100.0, 0.0, 0.0]] {
            s.harness_path_point(p).unwrap();
        }
        s.finish_harness_path(None).unwrap();
    }

    #[test]
    fn a_project_with_three_variants_and_a_default_library() {
        // HPRJ-007 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        let names: Vec<String> = ["A", "B", "C"].iter().map(|v| v.to_string()).collect();
        let loc = tmp.path().join("work");
        let folder = s
            .create_harness_project(
                &loc,
                "Car",
                &names,
                Some(&lib.display().to_string()),
                seized_core::harness_project::Flavour::Harness,
            )
            .unwrap();
        assert_eq!(folder, loc.join("Car"));
        assert!(folder.is_dir());
        assert!(s.is_harness_project());
        let doc = s.project_doc().unwrap();
        let vs = hpj::variants(doc);
        assert_eq!(vs.len(), 3);
        for v in &vs {
            assert_eq!(hpj::documents(doc, v.id, DocKind::Workspace).len(), 1);
            assert_eq!(hpj::documents(doc, v.id, DocKind::Workdesk).len(), 1);
        }
        assert_eq!(hpj::active_library(doc), Some(lib.display().to_string()));
        // An existing folder is refused.
        assert!(
            s.create_harness_project(
                &loc,
                "Car",
                &names,
                None,
                seized_core::harness_project::Flavour::Harness
            )
            .is_err()
        );
    }

    #[test]
    fn documents_variants_libraries_and_commands() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            tmp.path(),
            "P",
            &["V".to_string()],
            None,
            seized_core::harness_project::Flavour::Harness,
        )
        .unwrap();
        let v = hpj::variants(s.project_doc().unwrap())[0].id;
        // HPRJ-032 AC: two workspaces added to a variant both appear.
        s.add_harness_document(v, DocKind::Workspace, "", true)
            .unwrap();
        s.add_harness_document(v, DocKind::Workspace, "Left door", false)
            .unwrap();
        assert_eq!(
            hpj::documents(s.project_doc().unwrap(), v, DocKind::Workspace).len(),
            3
        );
        // HPRJ-018: an open document is not deleted; a closed one is.
        let ws = hpj::documents(s.project_doc().unwrap(), v, DocKind::Workspace)[1].id;
        assert!(
            s.run_harness_command(&Node::Document(ws), Command::Delete)
                .is_err()
        );
        s.harness_structure.as_mut().unwrap().open.remove(&ws);
        s.run_harness_command(&Node::Document(ws), Command::Delete)
            .unwrap();
        assert_eq!(
            hpj::documents(s.project_doc().unwrap(), v, DocKind::Workspace).len(),
            2
        );
        // HPRJ-020 AC: a variant's description survives reopening.
        s.set_harness_node_text(v, hpj::DESCRIPTION_KEY, "Left-hand drive")
            .unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::Default)
            .unwrap();
        let doc = s.project_doc().unwrap();
        assert_eq!(
            doc.get(v).unwrap().text(hpj::DESCRIPTION_KEY),
            "Left-hand drive"
        );
        assert!(s.is_harness_project());
        // HPRJ-016 AC: two attached libraries, both offered, the first active.
        let a = s.create_harness_library(tmp.path(), "One", "").unwrap();
        let b = s.create_harness_library(tmp.path(), "Two", "").unwrap();
        s.attach_harness_library(&a).unwrap();
        s.attach_harness_library(&b).unwrap();
        let doc = s.project_doc().unwrap();
        assert_eq!(hpj::libraries(doc).len(), 2);
        assert_eq!(hpj::active_library(doc), Some(a.display().to_string()));
        assert!(
            s.attach_harness_library(&tmp.path().join("none.toml"))
                .is_err()
        );
        // Copy a variant: its documents come along.
        s.run_harness_command(&Node::Variant(v), Command::Copy)
            .unwrap();
        let doc = s.project_doc().unwrap();
        let copy = hpj::variants(doc)[1].id;
        assert_eq!(hpj::documents(doc, copy, DocKind::Workspace).len(), 2);
        // A command of a later task says so.
        let err = s
            .run_harness_command(&Node::Variant(v), Command::Add)
            .and_then(|()| s.run_harness_command(&Node::Document(ws), Command::Promote));
        assert!(err.is_err());
    }
}
