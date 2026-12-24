//! Copying pages (T1.19): copy, cut and paste of navigator pages (PAGE-017), pages taken
//! from another project (PAGE-018), and the structure adaptation dialog shown before they
//! are inserted (PAGE-019).

use std::path::{Path, PathBuf};

use eframe::egui::{self, RichText};
use seized_core::identifier::Block;
use seized_core::object::ObjectId;
use seized_core::page::{PageRef, PageStructure};
use seized_core::page_copy::{
    self, CopyRow, DtRow, PageCopy, Stamp, automatic_names, copy_pages, copy_rows, dt_rows,
    existing_targets,
};
use seized_store::ProjectDb;
use seized_store::project_file::{self, OpenMode};
use seized_store::settings_store;

use crate::app::SeizedSchematicApp;
use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// Copied pages waiting to be pasted, with the page structure of their project.
#[derive(Debug, Clone, PartialEq)]
pub struct PageClipboard {
    pub copies: Vec<PageCopy>,
    pub structure: PageStructure,
    /// The source project: the files its pages store are copied from there (PAGE-011,
    /// ADR-0013).
    pub project: PathBuf,
}

/// The structure adaptation dialog (PAGE-019).
#[derive(Debug, Clone, PartialEq)]
pub struct PasteDialog {
    pub clipboard: PageClipboard,
    pub rows: Vec<CopyRow>,
    /// The DT tab: the copied components' displayed DTs as pasted (ADR-0022).
    pub dts: Vec<DtRow>,
    /// The DT tab is shown instead of the pages.
    pub dt_tab: bool,
    pub overwrite: bool,
    /// How the copies' devices are numbered, when the project asks each time (NUM-027,
    /// PAGE-017: the insertion mode).
    pub mode: Option<seized_core::numbering::CopyMode>,
    /// Pages that will be replaced, while the overwrite confirmation is shown.
    pub confirm: Option<Vec<String>>,
    pub error: Option<String>,
    /// Number (PAGE-019): the first page name and the step, while being entered.
    pub numbering: Option<(String, u64)>,
    /// Extras > Edit structures (PAGE-019): each identifier with what it becomes.
    pub structures: Option<Vec<(Block, String, String)>>,
    /// The pages come from a page macro (MAC-024: its placeholders' value sets are offered).
    pub from_macro: bool,
}

/// The source project's pages as a tree (PAGE-018): a structure level picks or drops every
/// page beneath it; the filter hides the pages it does not let through.
fn source_tree(
    ui: &mut egui::Ui,
    clip: &PageClipboard,
    picked: &mut [(String, bool)],
    filter: Option<&seized_core::filter::Filter>,
    fmt: &seized_core::value::DisplayFormat,
) {
    use crate::navigator::{Entry, build_tree};
    let index: std::collections::HashMap<ObjectId, usize> = clip
        .copies
        .iter()
        .enumerate()
        .map(|(n, c)| (c.page().id(), n))
        .collect();
    let pages: Vec<PageRef<'_>> = clip
        .copies
        .iter()
        .map(|c| c.page())
        .filter(|p| filter.is_none_or(|f| f.matches(p.0, fmt)))
        .collect();
    let tree = build_tree(&pages, false, false, &clip.structure);
    egui::ScrollArea::vertical()
        .id_salt("copy_source")
        .max_height(300.0)
        .show(ui, |ui| {
            for (at, e) in tree.iter().enumerate() {
                match e {
                    Entry::Group {
                        depth, label, end, ..
                    } => {
                        let beneath: Vec<usize> = tree[at + 1..*end]
                            .iter()
                            .filter_map(|e| match e {
                                Entry::Page { id, .. } => index.get(id).copied(),
                                Entry::Group { .. } => None,
                            })
                            .collect();
                        let all = beneath.iter().all(|n| picked[*n].1);
                        ui.horizontal(|ui| {
                            ui.add_space(*depth as f32 * 12.0);
                            if ui
                                .selectable_label(all && !beneath.is_empty(), label.as_str())
                                .clicked()
                            {
                                for n in &beneath {
                                    picked[*n].1 = !all;
                                }
                            }
                        });
                    }
                    Entry::Page { depth, id } => {
                        let Some(&n) = index.get(id) else { continue };
                        ui.horizontal(|ui| {
                            ui.add_space(*depth as f32 * 12.0);
                            let (name, on) = &mut picked[n];
                            ui.checkbox(on, name.as_str());
                        });
                    }
                }
            }
        });
}

/// What the "Copy pages from project" dialog wants next.
pub enum CopyFromOutcome {
    Stay,
    Close,
    /// Continue with the structure adaptation dialog.
    Paste(Box<PasteDialog>),
}

/// "Copy pages from project" (PAGE-018): the source project's tree (any open project, or a
/// project file) beside the current project's, pages picked in the source.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct CopyFromDialog {
    pub path: String,
    /// The loaded source: every page, its full name and whether it is picked.
    pub source: Option<(PageClipboard, Vec<(String, bool)>)>,
    /// Source filter: a page filter scheme (PAGE-018: same semantics as the navigator's).
    pub filter: Option<String>,
    /// Show thumbnails of the picked pages (at most [`PREVIEW_PAGES`]).
    pub preview: bool,
    pub error: Option<String>,
}

/// Most pages the copy dialog previews (PAGE-018).
const PREVIEW_PAGES: usize = 12;

impl CopyFromDialog {
    /// The dialog with the current project as the source, as it starts (PAGE-018).
    pub fn for_current(state: &AppState) -> Self {
        let mut d = Self::default();
        if let Some(p) = &state.project {
            d.path = p.path.display().to_string();
            d.load(state);
        }
        d
    }

    fn load(&mut self, state: &AppState) {
        self.source = None;
        match state.load_copy_source(&PathBuf::from(self.path.trim())) {
            Ok(clip) => {
                let names = clip
                    .copies
                    .iter()
                    .map(|c| (c.page().full_name(&clip.structure), false))
                    .collect();
                self.source = Some((clip, names));
                self.error = None;
            }
            Err(e) => self.error = Some(e),
        }
    }
}

impl AppState {
    /// Copy or cut the selected pages: with several clipboards their description is asked
    /// for first (MAC-025).
    pub fn copy_pages(&mut self, cut: bool) -> Result<(), String> {
        if self.selection().is_empty() {
            return Err("no page selected".into());
        }
        if self.describes_clips() {
            self.dialog = Some(Dialog::ClipDescription(crate::clipboard::DescribeClip {
                pages: true,
                cut,
                ..Default::default()
            }));
            return Ok(());
        }
        self.store_page_clip(cut, String::new())
    }

    /// Puts the selected pages on the page clipboard (PAGE-017), under `description` with
    /// several clipboards; with `cut` they are then deleted, as one undoable step.
    pub fn store_page_clip(&mut self, cut: bool, description: String) -> Result<(), String> {
        let ids = self.selection();
        let s = self.session().ok_or("no project is open")?;
        let copies = copy_pages(&s.doc, &ids, &self.page_structure, &self.completion());
        if copies.is_empty() {
            return Err("no page selected".into());
        }
        let n = copies.len();
        let project = self.project.as_ref().expect("has a session").path.clone();
        let clip = PageClipboard {
            copies,
            structure: self.page_structure.clone(),
            project,
        };
        self.put_pages(description, clip, ids.first().copied());
        if cut {
            self.delete_pages(&ids)?;
            self.status = format!("Cut {n} page(s)");
        } else {
            self.status = format!("Copied {n} page(s)");
        }
        Ok(())
    }

    /// Paste for pages: with several clipboards holding pages, which one (MAC-025).
    pub fn open_paste_dialog(&mut self) -> Result<(), String> {
        let n = self.page_clipboards.list().len();
        if self.settings.bool(crate::clipboard::MULTIPLE_SETTING) && n > 1 {
            self.dialog = Some(Dialog::ChooseClip(crate::clipboard::ChooseClip::new(
                true,
                n - 1,
            )));
            return Ok(());
        }
        self.paste_chosen_pages()
    }

    /// Opens the structure adaptation dialog for the chosen clipboard's pages (PAGE-019).
    pub(crate) fn paste_chosen_pages(&mut self) -> Result<(), String> {
        let clipboard = self
            .page_clipboards
            .current()
            .cloned()
            .ok_or("there are no copied pages")?;
        self.dialog = Some(Dialog::PastePages(self.paste_dialog_for(clipboard)?));
        Ok(())
    }

    pub(crate) fn paste_dialog_for(&self, clipboard: PageClipboard) -> Result<PasteDialog, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let rows = copy_rows(
            &clipboard.copies,
            &self.page_structure,
            &self.lang,
            &self.source_lang(),
        );
        // Overwrite is preselected when target pages exist (PAGE-019).
        let overwrite = !existing_targets(doc, &rows, &self.page_structure).is_empty();
        let dts = dt_rows(&clipboard.copies, &clipboard.structure);
        Ok(PasteDialog {
            clipboard,
            rows,
            dts,
            dt_tab: false,
            overwrite,
            mode: (self.completion().online.copy_mode == seized_core::numbering::CopyMode::Prompt)
                .then_some(seized_core::numbering::CopyMode::Number),
            confirm: None,
            error: None,
            numbering: None,
            structures: None,
            from_macro: false,
        })
    }

    /// Moves pages into a structure (navigator drag and drop, UI-022) as one undoable step.
    pub fn move_pages_to(
        &mut self,
        ids: &[ObjectId],
        assign: &[(Block, String)],
    ) -> Result<(), String> {
        let user = self.editor();
        let now = self.env.now();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let edit = seized_core::page::move_pages(
            &p.session.doc,
            ids,
            assign,
            &user,
            now,
            &self.page_structure,
        )
        .map_err(|e| e.to_string())?;
        self.commit_page_structure_edit(&format!("Move {} page(s)", ids.len()), edit, ids)?;
        self.status = format!("Moved {} page(s)", ids.len());
        Ok(())
    }

    /// Copies pages into a structure (Ctrl + drag and drop, UI-022): the structure
    /// adaptation dialog opens with the target values filled in (PAGE-017). The clipboard is
    /// left alone.
    pub fn copy_pages_to(
        &mut self,
        ids: &[ObjectId],
        assign: &[(Block, String)],
    ) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let clipboard = PageClipboard {
            copies: copy_pages(
                &p.session.doc,
                ids,
                &self.page_structure,
                &self.completion(),
            ),
            structure: self.page_structure.clone(),
            project: p.path.clone(),
        };
        let mut d = self.paste_dialog_for(clipboard)?;
        for row in &mut d.rows {
            for (b, v) in row.structure.iter_mut() {
                if let Some((_, target)) = assign.iter().find(|(x, _)| x == b) {
                    *v = target.clone();
                }
            }
        }
        d.overwrite = false;
        self.dialog = Some(Dialog::PastePages(d));
        Ok(())
    }

    /// Inserts the dialog's pages as one undoable step and selects the first. Files the
    /// pages of another project store (documents, hyperlinked files, images) are copied into
    /// this project (PAGE-011).
    pub fn paste_pages(&mut self, d: &PasteDialog) -> Result<(), String> {
        let user = self.editor();
        let now = self.env.now();
        let lang = self.lang.clone();
        let vars = self.project_path_vars();
        let completion = self.completion();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut copies = d.clipboard.copies.clone();
        page_copy::apply_dt_rows(&mut copies, &d.dts);
        for c in &mut copies {
            seized_store::referenced::carry_over(
                &d.clipboard.project,
                &p.path,
                &mut c.objects,
                &vars,
            )
            .map_err(|e| e.to_string())?;
        }
        let (ids, mut changes, note) = page_copy::paste_pages(
            &p.session.doc,
            p.root,
            &copies,
            &d.rows,
            d.overwrite,
            &self.page_structure,
            Stamp {
                creator: &user,
                now,
                lang: &lang,
            },
        )
        .map_err(|e| e.to_string())?;
        changes = seized_core::segment_carry::paste(
            &p.session.doc,
            &copies,
            changes,
            &seized_core::pct::Numbering::from_settings(&self.settings),
        )?;
        // MAC-025: revision data and draft marks come along only when the user keeps them.
        if !self
            .settings
            .bool(seized_core::revision::KEEP_ON_INSERT_SETTING)
        {
            seized_core::revision::strip_inserted(&mut changes);
        }
        // MAC-015: pages inserted from a page macro name who inserted them.
        if d.from_macro {
            for c in &mut changes {
                if let seized_core::command::Change::Insert(o) = c
                    && ids.contains(&o.id)
                {
                    o.props.insert_raw(
                        seized_core::macros::PAGE_MACRO_INSERTED_BY_KEY,
                        0,
                        seized_core::value::Value::Text(user.clone()),
                    );
                }
            }
        }
        // ADR-0022: the components keep their displayed DTs (as the DT tab left them) on
        // their new pages, in the same step; identifiers their DTs bring join the
        // identifier tables (PDAT-005).
        // NUM-027: the copies' devices numbered as the project, or the dialog, says.
        let mode = match d.mode.unwrap_or(completion.online.copy_mode) {
            seized_core::numbering::CopyMode::Prompt => seized_core::numbering::CopyMode::Number,
            m => m,
        };
        let functions: Vec<ObjectId> = changes
            .iter()
            .filter_map(|c| match c {
                seized_core::command::Change::Insert(o)
                    if o.class == seized_core::function::CLASS =>
                {
                    Some(o.id)
                }
                _ => None,
            })
            .collect();
        let (root, placement) = (p.root, self.page_structure.placement);
        p.session
            .commit_edit_then(
                &format!("Paste {} page(s)", ids.len()),
                seized_core::command::Edit {
                    user: changes,
                    system: Vec::new(),
                },
                |doc| {
                    let mut derived = seized_core::adoption::refresh(doc, &note, &completion);
                    let values: Vec<(Block, String)> = derived
                        .iter()
                        .filter_map(|c| match c {
                            seized_core::command::Change::SetProp {
                                key,
                                value: Some(seized_core::value::Value::Text(v)),
                                ..
                            } if !v.is_empty() => Block::from_key(key)
                                .filter(|b| *b != Block::Device)
                                .map(|b| (b, v.clone())),
                            _ => None,
                        })
                        .collect();
                    let values: Vec<(Block, &str)> =
                        values.iter().map(|(b, v)| (*b, v.as_str())).collect();
                    derived.extend(seized_core::identifier_db::register(
                        doc, root, &values, placement,
                    ));
                    let renumbered = seized_core::numbering::renumber_copies(
                        doc,
                        &functions,
                        &derived,
                        &completion.online,
                        mode,
                    );
                    derived.extend(renumbered);
                    derived
                },
            )
            .map_err(|e| e.to_string())?;
        self.extra_selection.clear();
        if let Some(first) = ids.first() {
            self.open_page(*first);
        }
        self.status = format!("Pasted {} page(s)", ids.len());
        // MAC-024: a page macro's placeholders offer their value sets.
        if d.from_macro
            && self
                .settings
                .bool(seized_core::macro_box::VALUE_SETS_PAGE_SETTING)
        {
            let placeholders: Vec<ObjectId> = self
                .session()
                .map(|s| {
                    ids.iter()
                        .flat_map(|p| s.doc.children(*p))
                        .filter(|o| {
                            seized_core::placeholder::is(o)
                                && !seized_core::placeholder::Data::of(o).sets.is_empty()
                        })
                        .map(|o| o.id)
                        .collect()
                })
                .unwrap_or_default();
            if !placeholders.is_empty() {
                self.page_macro_value_sets_pending = true;
                return self.ask_assign_value_set(placeholders);
            }
        }
        // MAC-015: the next page macro waiting gets its dialog.
        self.next_page_macro()
    }

    /// Loads the pages of another project (or of this one) for copying (PAGE-018). The
    /// project is opened read-only, with its own page structure.
    pub fn load_copy_source(&self, path: &Path) -> Result<PageClipboard, String> {
        // Open beside the current project: its own session and structure.
        if let Some(o) = self.others.iter().find(|o| o.project.path == path) {
            let doc = &o.project.session.doc;
            let ids: Vec<ObjectId> = seized_core::page::pages(doc, &o.structure)
                .iter()
                .map(PageRef::id)
                .collect();
            // Its DTs as its own syntax shows them; its DT settings are not kept apart
            // from the current project's.
            let c = seized_core::device_tag::Completion::new(
                o.structure.syntax.clone(),
                &self.settings,
            );
            return Ok(PageClipboard {
                copies: copy_pages(doc, &ids, &o.structure, &c),
                structure: o.structure.clone(),
                project: path.to_path_buf(),
            });
        }
        if self.project.as_ref().is_some_and(|p| p.path == path) {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let ids: Vec<ObjectId> = seized_core::page::pages(doc, &self.page_structure)
                .iter()
                .map(PageRef::id)
                .collect();
            return Ok(PageClipboard {
                copies: copy_pages(doc, &ids, &self.page_structure, &self.completion()),
                structure: self.page_structure.clone(),
                project: path.to_path_buf(),
            });
        }
        let source = project_file::open(path, OpenMode::ReadOnly, self.env.as_ref())
            .map_err(|e| e.to_string())?;
        let mut settings = self.settings.clone();
        let db = ProjectDb::open(&source.db_path(), true).map_err(|e| e.to_string())?;
        settings_store::load_project_layer(&mut settings, &db);
        let structure = seized_core::page::PageStructure::from_settings(&settings)?;
        let doc = &source.session.doc;
        let ids: Vec<ObjectId> = seized_core::page::pages(doc, &structure)
            .iter()
            .map(PageRef::id)
            .collect();
        let c = seized_core::device_tag::Completion::new(structure.syntax.clone(), &settings);
        Ok(PageClipboard {
            copies: copy_pages(doc, &ids, &structure, &c),
            structure,
            project: path.to_path_buf(),
        })
    }
}

/// The DT tab (PAGE-019): each copied component's page and displayed DT, read-only, and the
/// displayed DT it is pasted with, editable and highlighted where it differs.
fn dt_tab(ui: &mut egui::Ui, i: &I18n, rows: &mut [DtRow], changed: egui::Color32) {
    if rows.is_empty() {
        ui.weak(i.tr("The pages hold no components with a DT."));
        return;
    }
    // Vertical only: the window widens to the table instead of hiding its right columns.
    egui::ScrollArea::vertical()
        .id_salt("paste_dts")
        .max_height(360.0)
        .show(ui, |ui| {
            egui::Grid::new("paste_dts").striped(true).show(ui, |ui| {
                ui.weak(i.tr("Page"));
                ui.weak(i.tr("Displayed DT"));
                ui.label("⏵");
                let target_h = ui.strong(i.tr("Displayed DT (target)")).id;
                ui.end_row();
                for r in rows.iter_mut() {
                    ui.label(&r.page_name);
                    ui.label(&r.source);
                    ui.label("⏵");
                    let differs = r.target.trim() != r.source;
                    let mut edit = egui::TextEdit::singleline(&mut r.target).desired_width(140.0);
                    if differs {
                        edit = edit.background_color(changed);
                    }
                    ui.add(edit).labelled_by(target_h);
                    ui.end_row();
                }
            });
        });
}

impl SeizedSchematicApp {
    /// The structure adaptation dialog (PAGE-019): source columns read-only, target columns
    /// editable and highlighted where they differ. `Some(true)` closes after pasting.
    pub(crate) fn paste_dialog(
        &mut self,
        ui: &mut egui::Ui,
        i: &I18n,
        d: &mut PasteDialog,
    ) -> Option<bool> {
        let source_st = d.clipboard.structure.clone();
        let target_st = self.state.page_structure.clone();
        let changed = ui.visuals().warn_fg_color.gamma_multiply(0.25);
        ui.horizontal(|ui| {
            ui.selectable_value(&mut d.dt_tab, false, i.tr("Pages"));
            ui.selectable_value(&mut d.dt_tab, true, i.tr("DT"));
        });
        if d.dt_tab {
            dt_tab(ui, i, &mut d.dts, changed);
        } else {
            // Vertical only: the window widens to the table, so the target columns, right of
            // the source ones, are not scrolled out of view.
            egui::ScrollArea::vertical()
                .max_height(360.0)
                .show(ui, |ui| {
                    egui::Grid::new("paste_rows").striped(true).show(ui, |ui| {
                        for (b, _) in &source_st.shown {
                            ui.weak(source_st.syntax.sign(*b));
                        }
                        ui.weak(i.tr("Page name"));
                        ui.weak(i.tr("Description"));
                        ui.label("⏵");
                        let mut headers = Vec::new();
                        for (b, _) in d
                            .rows
                            .first()
                            .map(|r| r.structure.clone())
                            .unwrap_or_default()
                        {
                            headers.push(
                                ui.strong(format!(
                                    "{} ({})",
                                    i.tr(b.label()),
                                    target_st.syntax.sign(b)
                                ))
                                .id,
                            );
                        }
                        let name_h = ui.strong(i.tr("Page name")).id;
                        let desc_h = ui.strong(i.tr("Description")).id;
                        ui.end_row();
                        for row in d.rows.iter_mut() {
                            for (b, _) in &source_st.shown {
                                let v = row
                                    .source_structure
                                    .iter()
                                    .find(|(x, _)| x == b)
                                    .map_or("", |(_, v)| v.as_str());
                                ui.label(v);
                            }
                            ui.label(&row.source_name);
                            ui.label(&row.source_description);
                            ui.label("⏵");
                            for (k, (b, v)) in row.structure.iter_mut().enumerate() {
                                let source = row
                                    .source_structure
                                    .iter()
                                    .find(|(x, _)| x == b)
                                    .map_or("", |(_, v)| v.as_str());
                                let differs = v.as_str() != source;
                                let mut edit = egui::TextEdit::singleline(v).desired_width(70.0);
                                if differs {
                                    edit = edit.background_color(changed);
                                }
                                let r = ui.add(edit);
                                if let Some(h) = headers.get(k) {
                                    r.labelled_by(*h);
                                }
                            }
                            let differs = row.name != row.source_name;
                            let mut edit =
                                egui::TextEdit::singleline(&mut row.name).desired_width(60.0);
                            if differs {
                                edit = edit.background_color(changed);
                            }
                            ui.add(edit).labelled_by(name_h);
                            let differs = row.description != row.source_description;
                            let mut edit = egui::TextEdit::singleline(&mut row.description)
                                .desired_width(160.0);
                            if differs {
                                edit = edit.background_color(changed);
                            }
                            ui.add(edit).labelled_by(desc_h);
                            ui.end_row();
                        }
                    });
                });
        }
        ui.horizontal(|ui| {
            if ui
                .button(i.tr("Automatic page name"))
                .on_hover_text(
                    i.tr("Number the pages after the highest page of their target structure"),
                )
                .clicked()
                && let Some(s) = self.state.session()
            {
                automatic_names(&s.doc, &mut d.rows, &target_st);
            }
            if ui
                .button(i.tr("Reset"))
                .on_hover_text(i.tr("Restore the source values"))
                .clicked()
            {
                if d.dt_tab {
                    d.dts = dt_rows(&d.clipboard.copies, &source_st);
                } else {
                    d.rows = copy_rows(
                        &d.clipboard.copies,
                        &target_st,
                        &self.state.lang,
                        &self.state.source_lang(),
                    );
                }
            }
            // PAGE-019: Number, and Extras > Edit structures for many pages at once.
            if !d.dt_tab {
                if ui
                    .button(i.tr("Number…"))
                    .on_hover_text(i.tr("Name the pages from a start by a step"))
                    .clicked()
                {
                    let first = d.rows.first().map(|r| r.name.clone()).unwrap_or_default();
                    d.numbering = Some((first, 1));
                }
                if ui
                    .button(i.tr("Edit structures…"))
                    .on_hover_text(i.tr("Change an identifier in every page that has it"))
                    .clicked()
                {
                    d.structures = Some(
                        seized_core::page_copy::row_identifiers(&d.rows)
                            .into_iter()
                            .map(|(b, v)| (b, v.clone(), v))
                            .collect(),
                    );
                }
            }
            ui.checkbox(&mut d.overwrite, i.tr("Overwrite"))
                .on_hover_text(i.tr("Replace target pages of the same name"));
        });
        if let Some(mode) = &mut d.mode {
            use seized_core::numbering::CopyMode;
            ui.horizontal(|ui| {
                ui.label(i.tr("Device tags of the copies"));
                for (m, label) in [
                    (CopyMode::Keep, "Do not modify"),
                    (CopyMode::Number, "Number"),
                    (CopyMode::Flag, "Number with flag \"?\""),
                ] {
                    ui.radio_value(mode, m, i.tr(label));
                }
            });
        }
        let mut close_numbering = false;
        if let Some((start, step)) = d.numbering.as_mut() {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Start"));
                ui.add(egui::TextEdit::singleline(start).desired_width(70.0))
                    .labelled_by(l.id);
                let l = ui.label(i.tr("Step"));
                ui.add(egui::DragValue::new(step).range(1..=1000))
                    .labelled_by(l.id);
                if ui.button(i.tr("Apply")).clicked() {
                    seized_core::page_copy::number_rows(&mut d.rows, start, *step);
                    close_numbering = true;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    close_numbering = true;
                }
            });
        }
        if close_numbering {
            d.numbering = None;
        }
        let mut close_structures = false;
        if let Some(list) = d.structures.as_mut() {
            egui::Grid::new("paste_edit_structures")
                .num_columns(3)
                .show(ui, |ui| {
                    for (b, from, to) in list.iter_mut() {
                        ui.label(i.tr(b.label()));
                        ui.label(from.as_str());
                        ui.add(egui::TextEdit::singleline(to).desired_width(90.0));
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                if ui.button(i.tr("Apply")).clicked() {
                    for (b, from, to) in list.iter() {
                        if from != to {
                            seized_core::page_copy::replace_identifier(&mut d.rows, *b, from, to);
                        }
                    }
                    close_structures = true;
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    close_structures = true;
                }
            });
        }
        if close_structures {
            d.structures = None;
        }
        crate::backstage::show_error(ui, &d.error);
        if let Some(pages) = &d.confirm {
            ui.separator();
            ui.label(format!(
                "{} {}",
                i.tr("These pages will be replaced:"),
                pages.join(", ")
            ));
            match crate::app::ok_cancel(ui, i, "Overwrite") {
                Some(true) => {
                    d.confirm = None;
                    return self.finish_paste(d);
                }
                Some(false) => d.confirm = None,
                None => {}
            }
            return None;
        }
        match crate::app::ok_cancel(ui, i, "OK") {
            Some(true) => {
                let existing = self
                    .state
                    .session()
                    .map(|s| existing_targets(&s.doc, &d.rows, &target_st))
                    .unwrap_or_default();
                if d.overwrite && !existing.is_empty() {
                    d.confirm = Some(existing);
                    None
                } else {
                    self.finish_paste(d)
                }
            }
            Some(false) => Some(true),
            None => None,
        }
    }

    fn finish_paste(&mut self, d: &mut PasteDialog) -> Option<bool> {
        match self.state.paste_pages(d) {
            Ok(()) => Some(true),
            Err(e) => {
                d.error = Some(e);
                None
            }
        }
    }

    /// "Copy pages from project" (PAGE-018): load a project, tick pages, continue to the
    /// structure adaptation dialog.
    pub(crate) fn copy_from_dialog(
        &mut self,
        ui: &mut egui::Ui,
        i: &I18n,
        d: &mut CopyFromDialog,
    ) -> CopyFromOutcome {
        let mut load = false;
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Source project"));
            // Any open project, or a project file.
            egui::ComboBox::from_id_salt("copy_from_open")
                .selected_text(
                    Path::new(d.path.trim())
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                )
                .show_ui(ui, |ui| {
                    let open: Vec<PathBuf> =
                        self.state.open_projects().map(|p| p.path.clone()).collect();
                    for p in open {
                        let name = p
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                        if ui.selectable_label(false, name).clicked() {
                            d.path = p.display().to_string();
                            load = true;
                        }
                    }
                })
                .response
                .labelled_by(l.id);
            let l = ui.label(i.tr("File"));
            ui.text_edit_singleline(&mut d.path).labelled_by(l.id);
            if ui.button(i.tr("Browse…")).clicked()
                && let Some(p) = self.state.picker.pick_project(&self.state.projects_dir)
            {
                d.path = p.display().to_string();
                load = true;
            }
            load |= ui.button(i.tr("Load")).clicked();
        });
        if load {
            d.load(&self.state);
        }
        // Source filter (PAGE-018), from the page filters.
        let filter = d.filter.as_ref().and_then(|n| {
            self.state
                .page_filter
                .schemes
                .get(n)
                .and_then(|s| seized_core::filter::Filter::from_values(&s.values).ok())
        });
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Filter"));
            let off = i.tr("- Not activated -").to_string();
            egui::ComboBox::from_id_salt("copy_from_filter")
                .selected_text(d.filter.clone().unwrap_or(off.clone()))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut d.filter, None, off);
                    for s in self.state.page_filter.schemes.iter() {
                        ui.selectable_value(&mut d.filter, Some(s.name.clone()), &s.name);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.checkbox(&mut d.preview, i.tr("Preview"));
        });
        crate::backstage::show_error(ui, &d.error);
        let fmt = self.state.display_format();
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(300.0);
                ui.label(RichText::new(i.tr("Source")).strong());
                if let Some((clip, picked)) = &mut d.source {
                    source_tree(ui, clip, picked, filter.as_ref(), &fmt);
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(220.0);
                let name = self
                    .state
                    .project
                    .as_ref()
                    .map(seized_store::project_file::project_name)
                    .unwrap_or_default();
                ui.label(RichText::new(format!("{}: {name}", i.tr("Target"))).strong());
                egui::ScrollArea::vertical()
                    .id_salt("copy_target")
                    .max_height(300.0)
                    .show(ui, |ui| {
                        let st = &self.state.page_structure;
                        if let Some(s) = self.state.session() {
                            for p in seized_core::page::pages(&s.doc, st) {
                                ui.label(p.full_name(st));
                            }
                        }
                    });
            });
        });
        // The first picked page's properties, and the preview (PAGE-018).
        if let Some((clip, picked)) = &d.source {
            let first = picked.iter().position(|(_, p)| *p);
            if let Some(n) = first {
                let page = clip.copies[n].page();
                ui.separator();
                egui::Grid::new("copy_from_props")
                    .striped(true)
                    .show(ui, |ui| {
                        for (key, _, value) in page.0.props.iter().filter(|(_, s, _)| *s == 0) {
                            ui.label(crate::property_panel::class_label(key));
                            ui.label(value.display(&fmt));
                            ui.end_row();
                        }
                    });
            }
            if d.preview {
                ui.horizontal_wrapped(|ui| {
                    for (name, _) in picked.iter().filter(|(_, p)| *p).take(PREVIEW_PAGES) {
                        ui.vertical(|ui| {
                            let (rect, _) = ui
                                .allocate_exact_size(egui::vec2(96.0, 68.0), egui::Sense::hover());
                            crate::panels::thumbnail(ui, rect);
                            ui.label(RichText::new(name).small());
                        });
                    }
                });
            }
        }
        let picked: Vec<usize> = d
            .source
            .as_ref()
            .map(|(_, pages)| {
                pages
                    .iter()
                    .enumerate()
                    .filter(|(_, (_, p))| *p)
                    .map(|(n, _)| n)
                    .collect()
            })
            .unwrap_or_default();
        match crate::app::ok_cancel(ui, i, "Copy") {
            Some(true) if !picked.is_empty() => {
                let (clip, _) = d.source.as_ref().expect("pages were picked");
                let clipboard = PageClipboard {
                    copies: picked.iter().map(|n| clip.copies[*n].clone()).collect(),
                    structure: clip.structure.clone(),
                    project: clip.project.clone(),
                };
                match self.state.paste_dialog_for(clipboard) {
                    Ok(paste) => CopyFromOutcome::Paste(Box::new(paste)),
                    Err(e) => {
                        d.error = Some(e);
                        CopyFromOutcome::Stay
                    }
                }
            }
            Some(true) => {
                d.error = Some(i.tr("Tick the pages to copy.").to_string());
                CopyFromOutcome::Stay
            }
            Some(false) => CopyFromOutcome::Close,
            None => CopyFromOutcome::Stay,
        }
    }
}
