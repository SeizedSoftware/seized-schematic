//! Structure identifier management (T1.14; spec PDAT-003 to PDAT-010, PDAT-012).
//!
//! The editor works on a draft of one block's table: designations and descriptions are
//! edited in place, rows are added, moved and deleted, and find/replace rewrites a column.
//! Nothing reaches the project until Apply (or OK) is confirmed; the update renames values
//! on pages, merges duplicates and reorders pages, and cannot be undone (PDAT-012).

use eframe::egui::{self, RichText};
use seized_core::identifier::Block;
use seized_core::identifier_db::{
    self, Column, DraftRow, RowStatus, Usage, apply_draft, draft, rename_subs, replace_all,
    row_status, usage,
};

use crate::state::AppState;

/// One row of the editor: the draft, the designation it had when loaded, and its usage once
/// checked ("?" until then, PDAT-010).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub draft: DraftRow,
    pub original: String,
    pub usage: Option<Usage>,
}

/// What Apply or OK asks to confirm.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confirm {
    Apply,
    Ok,
}

/// State of the management window.
#[derive(Debug, Clone, PartialEq)]
pub struct Editor {
    pub block: Block,
    pub rows: Vec<Row>,
    pub selected: Option<usize>,
    pub find: String,
    pub replace: String,
    pub match_case: bool,
    pub column: Column,
    pub message: Option<String>,
    pub confirm: Option<Confirm>,
    /// A renamed main identifier with sub-identifiers: (old, new), waiting for the answer
    /// whether the subs follow (PDAT-007).
    pub sub_rename: Option<(String, String)>,
    /// The stored identifier whose protection dialog was asked for (DEV-062).
    pub protect: Option<seized_core::object::ObjectId>,
    /// The tree tab instead of the list (PDAT-003).
    pub tree: bool,
    /// Tree nodes closed, by designation.
    pub collapsed: std::collections::HashSet<String>,
    /// The New identifier dialog of the tree tab, with the designation typed (PDAT-004).
    pub new_identifier: Option<String>,
    /// "Paste copied rows" asked for the clipboard; its text arrives as a paste event.
    pub awaiting_paste: bool,
    /// Insert into search results asked for this stored designation (PDAT-003).
    pub insert_results: Option<String>,
    /// Who manages the identifiers already (PRJ-054): only descriptions can be edited here
    /// then, each by one user at a time.
    pub managed_by: Option<String>,
    /// Row and designation when its field took focus.
    editing: Option<(usize, String)>,
    /// The table as loaded, to tell whether there is anything to apply.
    loaded: Vec<DraftRow>,
}

impl Editor {
    fn drafts(&self) -> Vec<DraftRow> {
        self.rows.iter().map(|r| r.draft.clone()).collect()
    }

    fn set_drafts(&mut self, drafts: Vec<DraftRow>) {
        for (r, d) in self.rows.iter_mut().zip(drafts) {
            r.draft = d;
        }
    }

    fn load(&mut self, block: Block, rows: Vec<Row>) {
        self.block = block;
        self.loaded = rows.iter().map(|r| r.draft.clone()).collect();
        self.rows = rows;
        self.selected = None;
    }

    /// Whether the table differs from the project's.
    pub fn is_dirty(&self) -> bool {
        self.drafts() != self.loaded
    }

    /// The rows as a spreadsheet takes them (PDAT-003): designation and structure
    /// description separated by a tab, one row a line; line breaks in a description become
    /// spaces.
    pub fn rows_text(&self) -> String {
        self.rows
            .iter()
            .map(|r| {
                format!(
                    "{}\t{}",
                    r.draft.value,
                    r.draft.description.replace(['\r', '\n'], " ")
                )
            })
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Paste copied rows (PDAT-003): rows copied from a spreadsheet, designation and
    /// description by tab, go in above the selected row (at the end without one) as new
    /// identifiers. Returns how many.
    pub fn paste_rows(&mut self, text: &str) -> usize {
        let new: Vec<Row> = text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| {
                let mut cells = l.split('\t');
                let value = cells.next().unwrap_or("").trim().to_string();
                let description = cells.next().unwrap_or("").trim().to_string();
                Row {
                    draft: DraftRow {
                        id: None,
                        value,
                        description,
                    },
                    original: String::new(),
                    usage: Some(Usage::Unused),
                }
            })
            .collect();
        let n = new.len();
        let at = self
            .selected
            .unwrap_or(self.rows.len())
            .min(self.rows.len());
        self.rows.splice(at..at, new);
        n
    }

    /// Sorts the rows by designation in natural order (PDAT-012: Extras > Sort), the
    /// selected row staying selected; a draft until applied.
    pub fn sort(&mut self, descending: bool) {
        use seized_core::page::NaturalKey;
        let selected = self.selected.and_then(|k| self.rows.get(k)).cloned();
        self.rows.sort_by(|a, b| {
            let o = NaturalKey::new(&a.draft.value).cmp(&NaturalKey::new(&b.draft.value));
            if descending { o.reverse() } else { o }
        });
        self.selected = selected.and_then(|r| self.rows.iter().position(|x| *x == r));
    }

    /// New in the tree tab (PDAT-004): identifier `designation` one level below the selected
    /// one (at the top without a selection), after the selected one's branch. Returns its
    /// row.
    pub fn add_child(&mut self, designation: &str, separator: &str) -> Result<usize, String> {
        let designation = designation.trim();
        if designation.is_empty() {
            return Err("Enter a designation".into());
        }
        let parent = self
            .selected
            .and_then(|k| self.rows.get(k))
            .map(|r| r.draft.value.clone())
            .filter(|v| !v.is_empty());
        let value = match &parent {
            Some(p) => format!("{p}{separator}{designation}"),
            None => designation.to_string(),
        };
        if self.rows.iter().any(|r| r.draft.value == value) {
            return Err(format!("{value} exists already"));
        }
        // After the parent's branch: the last row that is the parent or below it.
        let at = match &parent {
            Some(p) => {
                let prefix = format!("{p}{separator}");
                self.rows
                    .iter()
                    .rposition(|r| r.draft.value == *p || r.draft.value.starts_with(&prefix))
                    .map_or(self.rows.len(), |k| k + 1)
            }
            None => self.rows.len(),
        };
        self.rows.insert(
            at,
            Row {
                draft: DraftRow {
                    id: None,
                    value,
                    description: String::new(),
                },
                original: String::new(),
                usage: Some(Usage::Unused),
            },
        );
        self.selected = Some(at);
        Ok(at)
    }
}

impl AppState {
    /// Opens the management window on the first block of the page structure. One user at a
    /// time manages the structure identifiers; further users edit their descriptions
    /// (PRJ-054).
    pub fn open_identifier_editor(&mut self) -> Result<(), String> {
        let managed_by = self.identifier_manager()?;
        let block = self
            .page_structure
            .shown
            .first()
            .map(|(b, _)| *b)
            .ok_or("the page structure uses no identifier blocks")?;
        let rows = self.identifier_rows(block)?;
        let mut ed = Editor {
            block,
            rows: Vec::new(),
            selected: None,
            find: String::new(),
            replace: String::new(),
            match_case: false,
            column: Column::Designation,
            message: None,
            confirm: None,
            sub_rename: None,
            protect: None,
            tree: false,
            collapsed: Default::default(),
            new_identifier: None,
            awaiting_paste: false,
            insert_results: None,
            managed_by,
            editing: None,
            loaded: Vec::new(),
        };
        ed.load(block, rows);
        self.identifier_editor = Some(ed);
        Ok(())
    }

    /// Takes over what the others changed and, once nobody manages the identifiers any
    /// more, the management (PRJ-054).
    fn refresh_identifier_editor(&mut self, ed: &mut Editor) -> Result<(), String> {
        self.refresh_shared();
        ed.managed_by = self.identifier_manager()?;
        let rows = self.identifier_rows(ed.block)?;
        ed.load(ed.block, rows);
        Ok(())
    }

    fn identifier_rows(&self, block: Block) -> Result<Vec<Row>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        Ok(draft(doc, block, &self.lang, &self.source_lang())
            .into_iter()
            .map(|d| Row {
                original: d.value.clone(),
                draft: d,
                usage: None,
            })
            .collect())
    }

    /// Fills the usage column (PDAT-010). Counts follow the loaded designations; new rows
    /// are unused.
    fn check_identifier_usage(&self, ed: &mut Editor) {
        let Some(s) = self.session() else {
            return;
        };
        let sep = self.page_structure.syntax.separator(ed.block).to_string();
        let values: Vec<&str> = ed
            .rows
            .iter()
            .map(|r| {
                if r.draft.id.is_some() {
                    r.original.as_str()
                } else {
                    ""
                }
            })
            .collect();
        let u = usage(&s.doc, ed.block, &values, &sep);
        for (r, u) in ed.rows.iter_mut().zip(u) {
            r.usage = Some(if r.draft.id.is_none() {
                Usage::Unused
            } else {
                u
            });
        }
    }

    /// Renames identifier `old` of `block` to `new` from a navigator node (PDAT-007,
    /// PDAT-012): its sub-identifiers with it when `subs`, pages and device tags rewritten, as
    /// the identifier editor's OK does (a permanent update).
    pub fn rename_identifier(
        &mut self,
        block: Block,
        old: &str,
        new: &str,
        subs: bool,
    ) -> Result<(), String> {
        let new = new.trim();
        if new.is_empty() || new == old {
            return Err("Enter a new name".into());
        }
        let (lang, source) = (self.lang.clone(), self.source_lang());
        let p = self.project.as_mut().ok_or("no project is open")?;
        let mut rows = draft(&p.session.doc, block, &lang, &source);
        let row = rows
            .iter_mut()
            .find(|r| r.value == old)
            .ok_or("The identifier is not in the project's identifier list")?;
        row.value = new.to_string();
        if subs {
            let sep = self.page_structure.syntax.separator(block).to_string();
            rename_subs(&mut rows, old, new, &sep);
        }
        let changes = apply_draft(
            &p.session.doc,
            p.root,
            block,
            &rows,
            &lang,
            &self.page_structure,
        )?;
        p.session
            .commit_permanent(changes)
            .map_err(|e| e.to_string())?;
        self.status = format!("{} {old} > {new}", self.i18n.tr("Renamed"));
        Ok(())
    }

    /// Insert into list of search results (PDAT-003): the pages and functions using
    /// identifier `value` of `block`. Returns how many went in.
    pub fn insert_identifier_users(&mut self, block: Block, value: &str) -> Result<usize, String> {
        let users = self
            .session()
            .map(|s| identifier_db::users_of(&s.doc, block, value))
            .unwrap_or_default();
        self.insert_into_results(&users)
    }

    /// Whether identifier `value` of `block` has sub-identifiers (PDAT-007).
    pub fn has_sub_identifiers(&self, block: Block, value: &str) -> bool {
        let sep = self.page_structure.syntax.separator(block);
        let prefix = format!("{value}{sep}");
        !sep.is_empty()
            && self.session().is_some_and(|s| {
                identifier_db::identifiers(&s.doc, block)
                    .iter()
                    .any(|i| i.identifier().starts_with(&prefix))
            })
    }

    /// Gives the project the editor's table (PDAT-012) and reloads it; while another user
    /// manages the identifiers only the descriptions, as a step that can be undone.
    fn apply_identifier_editor(&mut self, ed: &mut Editor) -> Result<(), String> {
        let lang = self.lang.clone();
        if ed.managed_by.is_some() {
            let label = self.i18n.tr("Structure description").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            // The rows left alone are not written: their users may be at them.
            let changed: Vec<DraftRow> = ed
                .drafts()
                .into_iter()
                .filter(|d| !ed.loaded.contains(d))
                .collect();
            let changes = identifier_db::describe_all(&p.session.doc, &changed, &lang);
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
            let rows = self.identifier_rows(ed.block)?;
            ed.load(ed.block, rows);
            return Ok(());
        }
        let p = self.project.as_mut().ok_or("no project is open")?;
        let rows = ed.drafts();
        let changes = apply_draft(
            &p.session.doc,
            p.root,
            ed.block,
            &rows,
            &lang,
            &self.page_structure,
        )?;
        p.session
            .commit_permanent(changes)
            .map_err(|e| e.to_string())?;
        let rows = self.identifier_rows(ed.block)?;
        ed.load(ed.block, rows);
        self.status = format!("Updated {}", ed.block.label());
        Ok(())
    }
}

pub fn show(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut ed) = state.identifier_editor.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Structure identifier management"))
        .open(&mut open)
        .default_size([760.0, 460.0])
        .show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // Blocks of the project structure (PDAT-003).
                ui.vertical(|ui| {
                    ui.set_min_width(170.0);
                    let locked = ed.is_dirty();
                    for (block, _) in state.page_structure.shown.clone() {
                        let r = ui
                            .add_enabled(
                                !locked || block == ed.block,
                                egui::Button::selectable(ed.block == block, i.tr(block.label())),
                            )
                            .on_disabled_hover_text(i.tr("Apply or cancel the changes first."));
                        if r.clicked() && block != ed.block {
                            match state.identifier_rows(block) {
                                Ok(rows) => {
                                    ed.load(block, rows);
                                    ed.message = None;
                                }
                                Err(e) => ed.message = Some(e),
                            }
                        }
                    }
                });
                ui.separator();
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut ed.tree, true, i.tr("Tree"));
                        ui.selectable_value(&mut ed.tree, false, i.tr("List"));
                    });
                    if let Some(who) = ed.managed_by.clone() {
                        ui.horizontal(|ui| {
                            ui.colored_label(
                                ui.visuals().warn_fg_color,
                                format!("{} {who}", i.tr("Only descriptions can be edited: the identifiers are managed by")),
                            );
                            if ui
                                .add_enabled(!ed.is_dirty(), egui::Button::new(i.tr("Refresh")))
                                .on_disabled_hover_text(i.tr("Apply or cancel the changes first."))
                                .clicked()
                                && let Err(e) = state.refresh_identifier_editor(&mut ed)
                            {
                                ed.message = Some(e);
                            }
                        });
                    }
                    ui.add_enabled_ui(ed.managed_by.is_none(), |ui| {
                        toolbar(state, ui, &i, &mut ed);
                    });
                    if let Some(id) = ed.protect.take()
                        && let Err(e) = state.open_protection(vec![id])
                    {
                        ed.message = Some(e);
                    }
                    if let Some(value) = ed.insert_results.take() {
                        ed.message = Some(match state.insert_identifier_users(ed.block, &value) {
                            Ok(n) => format!("{n} {}", i.tr("object(s) inserted")),
                            Err(e) => e,
                        });
                    }
                    if ed.tree {
                        ui.separator();
                        tree(state, ui, &i, &mut ed);
                    } else {
                        ui.add_enabled_ui(ed.managed_by.is_none(), |ui| {
                            find_replace(state, ui, &i, &mut ed);
                        });
                        ui.separator();
                        table(state, ui, &i, &mut ed);
                    }
                    if let Some(m) = &ed.message {
                        ui.colored_label(ui.visuals().warn_fg_color, m);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        if ui.button(i.tr("OK")).clicked() {
                            ed.confirm = Some(Confirm::Ok);
                        }
                        if ui
                            .add_enabled(ed.is_dirty(), egui::Button::new(i.tr("Apply")))
                            .clicked()
                        {
                            ed.confirm = Some(Confirm::Apply);
                        }
                        if ui.button(i.tr("Cancel")).clicked() {
                            close = true;
                        }
                    });
                });
            });
        });
    // OK without changes just closes.
    if ed.confirm == Some(Confirm::Ok) && !ed.is_dirty() {
        ed.confirm = None;
        close = true;
    }
    if let Some(what) = ed.confirm {
        // Descriptions rename nothing: there is nothing to confirm.
        let mut answer = ed.managed_by.is_some().then_some(true);
        if answer.is_none() {
            egui::Modal::new(egui::Id::unique("identifier_confirm")).show(ctx, |ui| {
                ui.label(i.tr(
                    "Updating renames identifiers on all pages and can change the page order. \
                 It cannot be undone. Update the project?",
                ));
                answer = crate::app::ok_cancel(ui, &i, "Update");
            });
        }
        match answer {
            Some(true) => {
                ed.confirm = None;
                match state.apply_identifier_editor(&mut ed) {
                    Ok(()) => {
                        ed.message = None;
                        close |= what == Confirm::Ok;
                    }
                    Err(e) => ed.message = Some(e),
                }
            }
            Some(false) => ed.confirm = None,
            None => {}
        }
    }
    if ed.awaiting_paste
        && let Some(text) = ctx.input(|inp| {
            inp.events.iter().find_map(|e| match e {
                egui::Event::Paste(t) => Some(t.clone()),
                _ => None,
            })
        })
    {
        ed.awaiting_paste = false;
        let n = ed.paste_rows(&text);
        ed.message = Some(format!("{n} {}", i.tr("rows pasted")));
    }
    // PDAT-004: the tree tab's New identifier dialog.
    if let Some(mut designation) = ed.new_identifier.take() {
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("new_identifier")).show(ctx, |ui| {
            ui.heading(i.tr("New identifier"));
            let l = ui.label(i.tr("Designation"));
            let r = ui.text_edit_singleline(&mut designation).labelled_by(l.id);
            crate::widgets::text_menu(&r, &mut designation, &i);
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
        match answer {
            Some(true) => {
                let sep = state.page_structure.syntax.separator(ed.block).to_string();
                if let Err(e) = ed.add_child(&designation, &sep) {
                    ed.message = Some(i.tr(&e).to_string());
                }
            }
            Some(false) => {}
            None => ed.new_identifier = Some(designation),
        }
    }
    if let Some((old, new)) = ed.sub_rename.clone() {
        let mut answer = None;
        egui::Modal::new(egui::Id::unique("identifier_subs")).show(ctx, |ui| {
            ui.label(format!(
                "{} {old} ⏵ {new}?",
                i.tr("Rename the sub-identifiers too:")
            ));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Yes")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("No")).clicked() {
                    answer = Some(false);
                }
            });
        });
        if let Some(yes) = answer {
            if yes {
                let sep = state.page_structure.syntax.separator(ed.block).to_string();
                let mut drafts = ed.drafts();
                rename_subs(&mut drafts, &old, &new, &sep);
                ed.set_drafts(drafts);
            }
            ed.sub_rename = None;
        }
    }
    if open && !close {
        state.identifier_editor = Some(ed);
    }
}

fn toolbar(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, ed: &mut Editor) {
    ui.horizontal(|ui| {
        // New: in the tree a child of the selected identifier (its dialog), in the list an
        // empty row above the selected one (PDAT-004).
        if ed.tree {
            if ui.button(i.tr("New…")).clicked() {
                ed.new_identifier = Some(String::new());
            }
        } else if ui.button(i.tr("New")).clicked() {
            let at = ed.selected.unwrap_or(ed.rows.len());
            ed.rows.insert(
                at,
                Row {
                    draft: DraftRow {
                        id: None,
                        value: String::new(),
                        description: String::new(),
                    },
                    original: String::new(),
                    usage: Some(Usage::Unused),
                },
            );
            ed.selected = Some(at);
        }
        let sel = ed.selected.filter(|s| *s < ed.rows.len());
        if ui
            .add_enabled(
                sel.is_some_and(|s| s > 0),
                egui::Button::new(i.tr("Move up")),
            )
            .clicked()
            && let Some(s) = sel
        {
            ed.rows.swap(s, s - 1);
            ed.selected = Some(s - 1);
        }
        if ui
            .add_enabled(
                sel.is_some_and(|s| s + 1 < ed.rows.len()),
                egui::Button::new(i.tr("Move down")),
            )
            .clicked()
            && let Some(s) = sel
        {
            ed.rows.swap(s, s + 1);
            ed.selected = Some(s + 1);
        }
        // Delete removes unused rows only (PDAT-010); Apply refuses used ones anyway.
        if ui
            .add_enabled(sel.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(s) = sel
        {
            state.check_identifier_usage(ed);
            match ed.rows[s].usage {
                Some(Usage::Used(n)) => {
                    ed.message = Some(format!(
                        "{} {} ({n})",
                        ed.rows[s].original,
                        i.tr("is used and cannot be deleted")
                    ));
                }
                _ => {
                    ed.rows.remove(s);
                    ed.selected = None;
                }
            }
        }
        if ui.button(i.tr("Check usage")).clicked() {
            state.check_identifier_usage(ed);
        }
        // PDAT-003: the list to and from a spreadsheet, as tab-separated text.
        if !ed.tree {
            if ui
                .button(i.tr("Copy rows"))
                .on_hover_text(i.tr("Copy the table for a spreadsheet"))
                .clicked()
            {
                ui.ctx().copy_text(ed.rows_text());
            }
            if ui
                .button(i.tr("Paste copied rows"))
                .on_hover_text(i.tr("Insert rows copied from a spreadsheet above the selected row"))
                .clicked()
            {
                ed.awaiting_paste = true;
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
        }
        // PDAT-012: the sort submenu; the order stays a draft until applied.
        if !ed.tree {
            ui.menu_button(i.tr("Sort"), |ui| {
                for (label, descending) in [("Ascending", false), ("Descending", true)] {
                    if ui.button(i.tr(label)).clicked() {
                        ed.sort(descending);
                        ui.close();
                    }
                }
            });
        }
        if ui
            .button(i.tr("Clean up all"))
            .on_hover_text(i.tr("Remove every unused identifier of this block"))
            .clicked()
        {
            state.check_identifier_usage(ed);
            ed.rows.retain(|r| matches!(r.usage, Some(Usage::Used(_))));
            ed.selected = None;
        }
        // PDAT-003: the pages and functions using the selected identifier into the search
        // results.
        if ui
            .add_enabled(
                sel.is_some(),
                egui::Button::new(i.tr("Insert into search results")),
            )
            .clicked()
            && let Some(s) = sel
        {
            ed.insert_results = Some(ed.rows[s].original.clone());
        }
        // DEV-062: identifiers can be protected, or their protection lifted.
        let stored = sel.and_then(|s| ed.rows[s].draft.id);
        if ui
            .add_enabled(stored.is_some(), egui::Button::new(i.tr("Protection…")))
            .on_hover_text(i.tr("Change protection of the selected identifier"))
            .clicked()
        {
            ed.protect = stored;
        }
    });
}

/// Find and replace in one column (PDAT-009): Find next goes downward from the selected
/// row; Replace changes the selected row when it holds the text and finds the next one. A
/// designation that breaks the syntax check opens its dialog.
fn find_replace(state: &mut AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, ed: &mut Editor) {
    ui.horizontal_wrapped(|ui| {
        let l = ui.label(i.tr("Find what"));
        ui.add(egui::TextEdit::singleline(&mut ed.find).desired_width(110.0))
            .labelled_by(l.id);
        let l = ui.label(i.tr("Replace with"));
        ui.add(egui::TextEdit::singleline(&mut ed.replace).desired_width(110.0))
            .labelled_by(l.id);
        ui.checkbox(&mut ed.match_case, i.tr("Match case"));
        let l = ui.label(i.tr("in"));
        egui::ComboBox::from_id_salt("replace_column")
            .selected_text(i.tr(column_label(ed.column)))
            .show_ui(ui, |ui| {
                for c in [Column::Designation, Column::Description] {
                    ui.selectable_value(&mut ed.column, c, i.tr(column_label(c)));
                }
            })
            .response
            .labelled_by(l.id);
        let find_next = |ed: &mut Editor| {
            let drafts = ed.drafts();
            ed.selected =
                identifier_db::find_next(&drafts, ed.column, &ed.find, ed.match_case, ed.selected);
            if ed.selected.is_none() {
                ed.message = Some(i.tr("Not found below the selected row").to_string());
            }
        };
        if ui.button(i.tr("Find next")).clicked() {
            find_next(ed);
        }
        let mut changed = Vec::new();
        if ui.button(i.tr("Replace")).clicked() {
            match ed.selected {
                Some(n)
                    if identifier_db::replace_in(
                        &mut ed.rows[n].draft,
                        ed.column,
                        &ed.find,
                        &ed.replace,
                        ed.match_case,
                    ) =>
                {
                    changed.push(n);
                    find_next(ed);
                }
                _ => find_next(ed),
            }
        }
        if ui.button(i.tr("Replace all")).clicked() {
            let mut drafts = ed.drafts();
            changed = replace_all(&mut drafts, ed.column, &ed.find, &ed.replace, ed.match_case);
            ed.set_drafts(drafts);
            ed.message = Some(format!("{} {}", changed.len(), i.tr("row(s) changed")));
        }
        if ed.column == Column::Designation && !changed.is_empty() {
            let blocks: Vec<(Block, String)> = changed
                .iter()
                .map(|n| (ed.block, ed.rows[*n].draft.value.clone()))
                .collect();
            // The dialog opens for an illegal character; the replacement stays to correct.
            state.syntax_gate(&blocks, false);
        }
    });
}

/// Prefills Find what with the selected cell (PDAT-009) when it is empty.
fn prefill_find(ed: &mut Editor) {
    if ed.find.is_empty()
        && let Some(r) = ed.selected.and_then(|n| ed.rows.get(n))
    {
        ed.find = ed.column.cell(&r.draft).to_string();
    }
}

fn column_label(c: Column) -> &'static str {
    match c {
        Column::Designation => "Designation",
        Column::Description => "Structure description",
    }
}

/// The tree tab (PDAT-003): the empty identifier first, then the identifiers nested by the
/// block's separator; a node selects its row.
fn tree(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, ed: &mut Editor) {
    let sep = state.page_structure.syntax.separator(ed.block).to_string();
    let values: Vec<String> = ed
        .rows
        .iter()
        .map(|r| r.draft.value.clone())
        .filter(|v| !v.is_empty())
        .collect();
    let selected = ed
        .selected
        .and_then(|k| ed.rows.get(k))
        .map(|r| r.draft.value.clone());
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            // The empty identifier: read-only, it selects the whole tree.
            if ui
                .selectable_label(selected.is_none(), i.tr("<Empty identifier>"))
                .clicked()
            {
                ed.selected = None;
            }
            for r in crate::filter_ui::identifier_tree(&values, &sep, &ed.collapsed) {
                ui.horizontal(|ui| {
                    ui.add_space((r.depth + 1) as f32 * ui.spacing().indent);
                    if r.has_children {
                        let open = !ed.collapsed.contains(&r.value);
                        let size = egui::Vec2::splat(ui.spacing().icon_width);
                        let (_, icon) = ui.allocate_exact_size(size, egui::Sense::click());
                        egui::collapsing_header::paint_default_icon(
                            ui,
                            if open { 1.0 } else { 0.0 },
                            &icon,
                        );
                        if icon.clicked() && !ed.collapsed.remove(&r.value) {
                            ed.collapsed.insert(r.value.clone());
                        }
                    } else {
                        ui.add_space(ui.spacing().icon_width);
                    }
                    let row = ed.rows.iter().position(|x| x.draft.value == r.value);
                    let desc = row
                        .map(|k| ed.rows[k].draft.description.clone())
                        .unwrap_or_default();
                    let text = if desc.is_empty() {
                        r.label.clone()
                    } else {
                        format!("{}  {desc}", r.label)
                    };
                    if ui
                        .selectable_label(selected.as_deref() == Some(&r.value), text)
                        .clicked()
                    {
                        ed.selected = row;
                    }
                });
            }
        });
}

fn table(state: &mut AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, ed: &mut Editor) {
    let syntax = state.page_structure.syntax.clone();
    let status = row_status(&ed.drafts(), ed.block, &syntax);
    let managing = ed.managed_by.is_none();
    let sep = syntax.separator(ed.block).to_string();
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            egui::Grid::new("identifier_table")
                .num_columns(6)
                .striped(true)
                .show(ui, |ui| {
                    let mut description_header = None;
                    for t in [
                        "Row",
                        "Designation",
                        "Structure description",
                        "Original designation",
                        "Usage",
                        "Status",
                    ] {
                        let h = ui.label(RichText::new(i.tr(t)).strong());
                        if t == "Structure description" {
                            description_header = Some(h.id);
                        }
                    }
                    ui.end_row();
                    let n_rows = ed.rows.len();
                    let mut moved = None;
                    for (n, row_status) in status.iter().enumerate() {
                        // The row number selects the row and drags it to another place
                        // (the order is the identifiers' order, PDAT-006).
                        let row_label = ui
                            .selectable_label(ed.selected == Some(n), (n + 1).to_string())
                            .interact(egui::Sense::drag())
                            .on_hover_text(i.tr("Drag to move the row"));
                        if row_label.clicked() {
                            ed.selected = Some(n);
                            prefill_find(ed);
                        }
                        row_label.dnd_set_drag_payload(DraggedRow(n));
                        if let Some(from) = crate::widgets::dropped::<DraggedRow>(&row_label)
                            && from.0 != n
                            && managing
                        {
                            moved = Some((from.0, n));
                        }
                        let r = ui
                            .add_enabled(
                                managing,
                                egui::TextEdit::singleline(&mut ed.rows[n].draft.value)
                                    .desired_width(140.0),
                            )
                            .labelled_by(row_label.id);
                        if r.gained_focus() {
                            ed.editing = Some((n, ed.rows[n].draft.value.clone()));
                            ed.selected = Some(n);
                            ed.column = Column::Designation;
                            prefill_find(ed);
                        }
                        if r.lost_focus()
                            && let Some((at, before)) = ed.editing.take()
                            && at == n
                            && before != ed.rows[n].draft.value
                        {
                            // A main identifier with sub-identifiers asks whether they follow.
                            let prefix = format!("{before}{sep}");
                            if !before.is_empty()
                                && ed.rows.iter().any(|o| o.draft.value.starts_with(&prefix))
                            {
                                ed.sub_rename =
                                    Some((before, ed.rows[n].draft.value.trim().to_string()));
                            }
                        }
                        // PRJ-054: one user per identifier at a time.
                        let free = ed.rows[n]
                            .draft
                            .id
                            .is_none_or(|id| !state.held_by_others(&[id]));
                        let d = ui
                            .add_enabled(
                                free,
                                egui::TextEdit::singleline(&mut ed.rows[n].draft.description)
                                    .desired_width(200.0),
                            )
                            .labelled_by(description_header.unwrap_or(row_label.id));
                        if d.gained_focus() {
                            if let Some(id) = ed.rows[n].draft.id
                                && let Err(e) = state.lock_objects(&[id])
                            {
                                d.surrender_focus();
                                ed.message = Some(e);
                            }
                            ed.selected = Some(n);
                            ed.column = Column::Description;
                            prefill_find(ed);
                        }
                        ui.label(&ed.rows[n].original);
                        ui.label(ed.rows[n].usage.map_or("?".into(), Usage::text));
                        match row_status {
                            None => ui.label(""),
                            Some(RowStatus::Error(e)) => {
                                let c = ui.visuals().error_fg_color;
                                crate::icons::marker(ui, crate::icons::ui::ERROR, e.as_str(), c)
                            }
                            Some(RowStatus::MergedInto(at)) => {
                                let c = ui.visuals().warn_fg_color;
                                let tip = format!("{} {}", i.tr("Will be merged into row"), at + 1);
                                crate::icons::marker(ui, crate::icons::ui::WARNING, &tip, c)
                            }
                        };
                        ui.end_row();
                    }
                    if n_rows == 0 {
                        ui.weak(i.tr("No identifiers in this block yet."));
                        ui.end_row();
                    }
                    if let Some((from, to)) = moved {
                        let row = ed.rows.remove(from);
                        ed.rows.insert(to, row);
                        ed.selected = Some(to);
                    }
                });
        });
}

/// An identifier row being dragged to another place.
struct DraggedRow(usize);

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::PageType;

    #[test]
    fn new_identifiers_in_the_tree_go_below_the_selected_one() {
        // PDAT-004: New in the tree tab creates a child level below the selected identifier,
        // after its branch; PDAT-003: the tree nests the identifiers.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        for f in ["A1", "A2"] {
            s.create_page("1", PageType::SchematicMultiLine, "", f, "")
                .unwrap();
        }
        s.open_identifier_editor().unwrap();
        let mut ed = s.identifier_editor.take().unwrap();
        let sep = s.page_structure.syntax.separator(ed.block).to_string();
        let a1 = ed.rows.iter().position(|r| r.draft.value == "A1");
        assert!(a1.is_some(), "{:?}", ed.rows);
        ed.selected = a1;
        let at = ed.add_child("X", &sep).unwrap();
        let child = format!("A1{sep}X");
        assert_eq!(ed.rows[at].draft.value, child);
        assert_eq!(at, a1.unwrap() + 1, "after its parent, before A2");
        assert_eq!(ed.selected, Some(at), "the new identifier is selected");
        ed.selected = a1;
        assert!(ed.add_child("X", &sep).is_err(), "only once");
        assert!(ed.add_child(" ", &sep).is_err());
        let values: Vec<String> = ed.rows.iter().map(|r| r.draft.value.clone()).collect();
        let tree = crate::filter_ui::identifier_tree(&values, &sep, &Default::default());
        assert!(
            tree.iter()
                .any(|r| r.value == child && r.depth == 1 && r.label == "X")
        );
        // Without a selection: at the top level.
        ed.selected = None;
        let at = ed.add_child("A3", &sep).unwrap();
        assert_eq!(ed.rows[at].draft.value, "A3");
        assert!(ed.is_dirty());
        // PDAT-012: the sort submenu, naturally.
        ed.sort(false);
        let values: Vec<&str> = ed.rows.iter().map(|r| r.draft.value.as_str()).collect();
        assert_eq!(values[0], "A1");
        assert_eq!(*values.last().unwrap(), "A3");
        ed.sort(true);
        assert_eq!(ed.rows[0].draft.value, "A3");
        // PDAT-003: rows to a spreadsheet and back, above the selected row.
        let text = ed.rows_text();
        assert!(text.lines().next().unwrap().starts_with("A3\t"));
        let before = ed.rows.len();
        ed.selected = Some(1);
        assert_eq!(ed.paste_rows("B7\tPump\n\nB8\n"), 2);
        assert_eq!(ed.rows.len(), before + 2);
        assert_eq!(ed.rows[1].draft.value, "B7");
        assert_eq!(ed.rows[1].draft.description, "Pump");
        assert_eq!(ed.rows[2].draft.value, "B8");
        // PDAT-003: Insert into search results: A1's page.
        let block = ed.block;
        assert_eq!(s.insert_identifier_users(block, "A1").unwrap(), 1);
        assert_eq!(s.insert_identifier_users(block, "B8").unwrap(), 0);
    }
}
