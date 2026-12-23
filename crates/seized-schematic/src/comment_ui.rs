//! Review comments (spec PRJ-069…075): inserting them on pages, the comments navigator and
//! the comment properties with their Comment and History tabs.

use eframe::egui;
use seized_core::command::Change;
use seized_core::comment as cm;
use seized_core::object::ObjectId;
use seized_core::value::{MlText, Value};
use seized_geom::{Point, Shape};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// What the comment dialog edits.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// A new comment of this kind: a text comment is placed afterwards (or stays unplaced
    /// when `unplaced`), a rectangle or polygon drawn afterwards.
    New {
        kind: cm::Kind,
        unplaced: bool,
    },
    Edit(ObjectId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Comment,
    History,
}

/// The comment properties (PRJ-075).
#[derive(Debug, Clone, PartialEq)]
pub struct CommentDialog {
    pub target: Target,
    pub tab: Tab,
    /// The comment text in the input language.
    pub text: String,
    pub status: String,
    pub cloud: bool,
    /// A reply to add.
    pub reply: String,
    pub error: Option<String>,
}

/// A comment as the navigator lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: ObjectId,
    pub page: Option<ObjectId>,
    pub page_name: String,
    pub text: String,
    pub author: String,
    pub status: String,
    pub modified: i64,
    pub kind: cm::Kind,
    pub replies: Vec<(String, String)>,
}

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NavState {
    /// Tree or list, with the list's preselection (PRJ-074).
    pub mode: crate::nav_commands::ListMode,
    pub find: String,
    pub selected: Vec<ObjectId>,
    pub confirm_delete: Option<Vec<ObjectId>>,
}

impl AppState {
    fn now(&self) -> i64 {
        self.env.now()
    }

    /// The comments of the project as the navigator lists them, by page then date.
    pub fn comment_rows(&self) -> Vec<Row> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let doc = &s.doc;
        let text = |o: &seized_core::object::Object| {
            o.get(cm::TEXT_KEY)
                .and_then(Value::as_ml)
                .map(|m| seized_core::text::in_language(m, &self.source_lang()))
                .unwrap_or_default()
        };
        let mut rows: Vec<Row> = cm::comments(doc)
            .into_iter()
            .map(|o| {
                let page = cm::page_of(doc, o);
                Row {
                    id: o.id,
                    page,
                    page_name: page
                        .and_then(|p| doc.get(p))
                        .map(|p| seized_core::page::PageRef(p).full_name(&self.page_structure))
                        .unwrap_or_default(),
                    text: text(o),
                    author: o.text(cm::AUTHOR_KEY).to_string(),
                    status: o.text(cm::STATUS_KEY).to_string(),
                    modified: cm::date(o, cm::MODIFIED_KEY),
                    kind: cm::kind(o),
                    replies: cm::replies(doc, o.id)
                        .into_iter()
                        .map(|r| (r.text(cm::AUTHOR_KEY).to_string(), text(r)))
                        .collect(),
                }
            })
            .collect();
        rows.sort_by(|a, b| {
            (a.page.is_none(), &a.page_name, a.modified, a.id).cmp(&(
                b.page.is_none(),
                &b.page_name,
                b.modified,
                b.id,
            ))
        });
        rows
    }

    /// Opens the comment dialog for a new comment of `kind` (PRJ-070, PRJ-071).
    pub fn ask_new_comment(&mut self, kind: cm::Kind, unplaced: bool) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        if !unplaced && self.open_pages().is_empty() {
            return Err("Open a page first".into());
        }
        self.dialog = Some(Dialog::Comment(CommentDialog {
            target: Target::New { kind, unplaced },
            tab: Tab::Comment,
            text: String::new(),
            status: String::new(),
            cloud: kind != cm::Kind::Text,
            reply: String::new(),
            error: None,
        }));
        Ok(())
    }

    pub fn ask_edit_comment(&mut self, id: ObjectId) -> Result<(), String> {
        let o = self
            .session()
            .and_then(|s| s.doc.get(id))
            .filter(|o| cm::is(o))
            .ok_or("the comment no longer exists")?;
        let text = o
            .get(cm::TEXT_KEY)
            .and_then(Value::as_ml)
            .and_then(|m| m.get_exact(&self.source_lang()).map(str::to_string))
            .unwrap_or_default();
        let d = CommentDialog {
            target: Target::Edit(id),
            tab: Tab::Comment,
            text,
            status: o.text(cm::STATUS_KEY).to_string(),
            cloud: matches!(o.get(cm::CLOUD_KEY), Some(Value::Bool(true))),
            reply: String::new(),
            error: None,
        };
        self.dialog = Some(Dialog::Comment(d));
        Ok(())
    }

    /// Carries out what the dialog says (PRJ-070, PRJ-071, PRJ-073): a new unplaced comment
    /// is made; a new text comment waits to be placed, a rectangle or polygon to be drawn;
    /// an edited one is changed, its reply added, in one step.
    pub fn apply_comment(&mut self, d: &CommentDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        if d.text.trim().is_empty() {
            return Err("Enter the comment text".into());
        }
        let text = self.source_text(&d.text);
        match d.target {
            Target::New { unplaced: true, .. } => {
                let root = self.project.as_ref().ok_or("no project is open")?.root;
                let (_, c) = cm::new(root, cm::Kind::Text, text, &self.editor(), self.now(), None);
                self.commit_comments("New comment", vec![c])
            }
            Target::New {
                kind: cm::Kind::Text,
                ..
            } => {
                self.start_tool(crate::tools::Tool::PlaceComment {
                    text,
                    existing: Vec::new(),
                });
                Ok(())
            }
            Target::New { kind, .. } => {
                self.start_tool(if kind == cm::Kind::Rectangle {
                    crate::tools::Tool::Rectangle {
                        first: None,
                        from_center: false,
                    }
                } else {
                    crate::tools::Tool::Polyline {
                        points: Vec::new(),
                        closed: true,
                    }
                });
                self.tools.comment = Some(crate::tools::CommentDraft {
                    kind,
                    text,
                    cloud: d.cloud,
                });
                Ok(())
            }
            Target::Edit(id) => {
                let o = self
                    .session()
                    .and_then(|s| s.doc.get(id))
                    .ok_or("the comment no longer exists")?;
                let mut ml = o
                    .get(cm::TEXT_KEY)
                    .and_then(Value::as_ml)
                    .cloned()
                    .unwrap_or_default();
                let mut changes = Vec::new();
                if ml.get_exact(&self.source_lang()) != Some(d.text.trim()) {
                    ml.set(self.source_lang(), d.text.trim());
                    changes.push(Change::set(id, cm::TEXT_KEY, Value::MlText(ml)));
                }
                if o.text(cm::STATUS_KEY) != d.status {
                    changes.push(Change::SetProp {
                        id,
                        key: cm::STATUS_KEY.into(),
                        slot: 0,
                        value: (!d.status.is_empty()).then(|| Value::Text(d.status.clone())),
                    });
                }
                let cloud = matches!(o.get(cm::CLOUD_KEY), Some(Value::Bool(true)));
                if cm::kind(o) != cm::Kind::Text && cloud != d.cloud {
                    changes.push(Change::set(id, cm::CLOUD_KEY, Value::Bool(d.cloud)));
                }
                if !d.reply.trim().is_empty() {
                    let (_, c) =
                        cm::new_reply(id, self.source_text(&d.reply), &self.editor(), self.now());
                    changes.push(c);
                }
                self.commit_comments("Edit comment", changes)
            }
        }
    }

    fn commit_comments(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// A text comment placed on `page` at `at` (PRJ-070), or the unplaced `existing` one
    /// placed there (PRJ-071). Placing new ones goes on until cancelled; placing unplaced
    /// ones ends with the last.
    pub(crate) fn place_comment(
        &mut self,
        page: ObjectId,
        at: Point,
        text: MlText,
        existing: Option<ObjectId>,
    ) -> Result<(), String> {
        let changes = match existing {
            Some(id) => cm::place(id, page, at),
            None => {
                let (_, c) = cm::new(
                    page,
                    cm::Kind::Text,
                    text,
                    &self.editor(),
                    self.now(),
                    Some(Shape::Point { at }),
                );
                vec![c]
            }
        };
        let label = self.i18n.tr("Place comment").to_string();
        self.commit_on_page(page, label, changes)?;
        if existing.is_some()
            && matches!(&self.tools.active, crate::tools::Tool::PlaceComment { existing, .. } if existing.is_empty())
        {
            self.tools.cancel();
        }
        Ok(())
    }

    /// A rectangle or polygon comment with outline `shape` on `page` (PRJ-070).
    pub(crate) fn insert_shape_comment(
        &mut self,
        page: ObjectId,
        d: &crate::tools::CommentDraft,
        shape: Shape,
    ) -> Result<(), String> {
        let shape = match shape {
            // A rectangle is a closed polyline, as a polygon is.
            Shape::Polyline { .. } => shape,
            s => {
                let b = s.bounds();
                cm::rectangle(b.min, b.max)
            }
        };
        let (id, c) = cm::new(
            page,
            d.kind,
            d.text.clone(),
            &self.editor(),
            self.now(),
            Some(shape),
        );
        let mut changes = vec![c];
        if d.cloud {
            changes.push(Change::set(id, cm::CLOUD_KEY, Value::Bool(true)));
        }
        let label = self.i18n.tr("Insert comment").to_string();
        self.commit_on_page(page, label, changes)
    }

    /// Place (PRJ-071): the unplaced ones of `ids` placed with a click each.
    pub fn place_comments(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let unplaced: Vec<ObjectId> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            ids.iter()
                .copied()
                .filter(|id| {
                    doc.get(*id)
                        .is_some_and(|o| cm::is(o) && cm::page_of(doc, o).is_none())
                })
                .collect()
        };
        if unplaced.is_empty() {
            return Err("Select unplaced comments".into());
        }
        if self.open_pages().is_empty() {
            return Err("Open a page first".into());
        }
        self.start_tool(crate::tools::Tool::PlaceComment {
            text: MlText::default(),
            existing: unplaced,
        });
        Ok(())
    }

    /// Delete placement (PRJ-071): text comments `ids` return to unplaced; refused for a
    /// rectangle or polygon.
    pub fn unplace_comments(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes = Vec::new();
        for o in ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| cm::is(o))
        {
            if cm::page_of(doc, o).is_some() {
                changes.extend(cm::unplace(o, root)?);
            }
        }
        self.commit_comments("Delete placement", changes)
    }

    /// Deletes comments `ids` with their replies and history (PRJ-073).
    pub fn delete_comments(&mut self, ids: &[ObjectId]) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = cm::delete(doc, ids);
        let n = ids
            .iter()
            .filter(|id| doc.get(**id).is_some_and(cm::is))
            .count();
        self.commit_comments("Delete comments", changes)?;
        Ok(n)
    }

    /// Go to (graphic) (PRJ-074): the comment's page opened with it selected.
    pub fn go_to_comment(&mut self, id: ObjectId) -> Result<(), String> {
        let page = self
            .session()
            .and_then(|s| {
                let o = s.doc.get(id)?;
                cm::page_of(&s.doc, o)
            })
            .ok_or("The comment is not placed")?;
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        Ok(())
    }
}

/// Comments read from a reviewed PDF, waiting for confirmation (PRJ-072).
#[derive(Clone)]
pub struct PdfImport {
    reviewed: std::sync::Arc<seized_io::pdf_comments::Reviewed>,
    /// The PDF's pages with the project page each shows, when the file does not say so:
    /// the reader assigns them. Empty for an export of the program.
    pub pages: Vec<AssignedPage>,
    pub comments: Vec<seized_io::pdf_comments::PdfComment>,
    /// How many are new, how many overwrite comments imported before, and how many lie on
    /// pages the project no longer has.
    pub new: usize,
    pub overwritten: usize,
    pub unknown: usize,
}

/// A page of a PDF without a page map.
#[derive(Debug, Clone, PartialEq)]
pub struct AssignedPage {
    pub number: usize,
    pub comments: usize,
    pub page: Option<ObjectId>,
}

impl std::fmt::Debug for PdfImport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PdfImport")
            .field("pages", &self.pages)
            .field("comments", &self.comments)
            .finish_non_exhaustive()
    }
}

/// Two imports are the same when they would write the same: the file read is not compared.
impl PartialEq for PdfImport {
    fn eq(&self, o: &Self) -> bool {
        self.pages == o.pages && self.comments == o.comments
    }
}

impl AppState {
    /// Reads the comments of reviewed PDF `path` (PRJ-072) and counts what importing them
    /// adds and overwrites. The pages of a PDF without a page map are taken to be the
    /// project's, in order, until the user assigns them otherwise.
    pub fn read_pdf_comments(&self, path: &std::path::Path) -> Result<PdfImport, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let reviewed = seized_io::pdf_comments::Reviewed::read(&bytes)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let pages = if reviewed.knows_its_pages() {
            Vec::new()
        } else {
            let own = seized_core::page::pages(doc, &self.page_structure);
            reviewed
                .pages()
                .into_iter()
                .enumerate()
                .map(|(n, p)| AssignedPage {
                    number: p.number,
                    comments: p.comments,
                    page: own.get(n).map(|p| p.0.id),
                })
                .collect()
        };
        let mut p = PdfImport {
            reviewed: std::sync::Arc::new(reviewed),
            pages,
            comments: Vec::new(),
            new: 0,
            overwritten: 0,
            unknown: 0,
        };
        self.lay_out_pdf_comments(&mut p)?;
        Ok(p)
    }

    /// Lays `p`'s comments on the pages assigned now and counts them anew.
    pub fn lay_out_pdf_comments(&self, p: &mut PdfImport) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        p.comments = if p.reviewed.knows_its_pages() {
            p.reviewed.mapped()
        } else {
            let sheets: Vec<Option<seized_io::pdf_comments::Sheet>> = p
                .pages
                .iter()
                .map(|a| {
                    let page = doc.get(a.page?)?;
                    Some((page.id, seized_core::page::PageRef(page).sheet_mm(doc)))
                })
                .collect();
            p.reviewed.over(&sheets)
        };
        let known: std::collections::BTreeSet<&str> = cm::comments(doc)
            .into_iter()
            .map(|o| o.text(cm::PDF_ID_KEY))
            .filter(|t| !t.is_empty())
            .collect();
        let on_page = |c: &&seized_io::pdf_comments::PdfComment| doc.get(c.page).is_some();
        p.unknown = p.comments.iter().filter(|c| !on_page(c)).count();
        p.overwritten = p
            .comments
            .iter()
            .filter(on_page)
            .filter(|c| known.contains(c.pdf_id.as_str()))
            .count();
        p.new = p.comments.len() - p.unknown - p.overwritten;
        Ok(())
    }

    /// Imports `p`'s comments (PRJ-072) as one step: new ones on the layer of PDF comments,
    /// those imported before overwritten (text, status, place) and given replies they lack.
    /// Returns how many were imported.
    pub fn import_pdf_comments(&mut self, p: &PdfImport) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let now = self.now();
        let source = self.source_lang();
        let ml = |t: &str| MlText::single(source.clone(), t.trim());
        let doc = &self.session().ok_or("no project is open")?.doc;
        let existing: std::collections::BTreeMap<String, ObjectId> = cm::comments(doc)
            .into_iter()
            .filter(|o| !o.text(cm::PDF_ID_KEY).is_empty())
            .map(|o| (o.text(cm::PDF_ID_KEY).to_string(), o.id))
            .collect();
        let mut changes = Vec::new();
        let mut n = 0;
        for c in p.comments.iter().filter(|c| doc.get(c.page).is_some()) {
            n += 1;
            let status = (!c.status.is_empty()).then(|| Value::Text(c.status.clone()));
            let id = match existing.get(&c.pdf_id) {
                Some(id) => {
                    changes.push(Change::set(*id, cm::TEXT_KEY, Value::MlText(ml(&c.text))));
                    changes.push(Change::SetProp {
                        id: *id,
                        key: cm::STATUS_KEY.into(),
                        slot: 0,
                        value: status,
                    });
                    changes.push(seized_core::graphics::set_shape(*id, c.shape.clone()));
                    if doc.get(*id).and_then(|o| o.parent) != Some(c.page) {
                        changes.push(Change::SetParent {
                            id: *id,
                            parent: Some(c.page),
                        });
                    }
                    *id
                }
                None => {
                    let author = if c.author.is_empty() {
                        self.editor()
                    } else {
                        c.author.clone()
                    };
                    let (id, insert) = cm::new(
                        c.page,
                        c.kind,
                        ml(&c.text),
                        &author,
                        c.date.unwrap_or(now),
                        Some(c.shape.clone()),
                    );
                    let Change::Insert(mut o) = insert else {
                        continue;
                    };
                    o.props.insert_raw(cm::FROM_PDF_KEY, 0, Value::Bool(true));
                    o.props
                        .insert_raw(cm::PDF_ID_KEY, 0, Value::Text(c.pdf_id.clone()));
                    if let Some(s) = status {
                        o.props.insert_raw(cm::STATUS_KEY, 0, s);
                    }
                    changes.push(Change::Insert(o));
                    id
                }
            };
            let have: Vec<(String, String)> = cm::replies(doc, id)
                .into_iter()
                .map(|r| {
                    (
                        r.text(cm::AUTHOR_KEY).to_string(),
                        r.get(cm::TEXT_KEY)
                            .and_then(Value::as_ml)
                            .map(|m| seized_core::text::in_language(m, &source))
                            .unwrap_or_default(),
                    )
                })
                .collect();
            for r in &c.replies {
                if have
                    .iter()
                    .any(|(a, t)| *a == r.author && *t == r.text.trim())
                {
                    continue;
                }
                let (_, insert) = cm::new_reply(id, ml(&r.text), &r.author, r.date.unwrap_or(now));
                changes.push(insert);
            }
        }
        self.commit_comments("Import PDF comments", changes)?;
        Ok(n)
    }

    /// Import PDF comments (PRJ-072): the file is chosen, then importing confirmed.
    pub fn ask_import_pdf_comments(&mut self) -> Result<(), String> {
        let Some(path) = self
            .picker
            .open_file(&self.projects_dir, crate::picker::FileKind::Pdf)
        else {
            return Ok(());
        };
        let p = self.read_pdf_comments(&path)?;
        self.dialog = Some(Dialog::ImportPdfComments(p));
        Ok(())
    }
}

/// The project page each PDF page with comments shows, for a PDF that does not say; true
/// when one was changed.
fn assign_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, pages: &mut [AssignedPage]) -> bool {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return false;
    };
    let own: Vec<(ObjectId, String)> = seized_core::page::pages(doc, &state.page_structure)
        .into_iter()
        .map(|p| (p.0.id, p.full_name(&state.page_structure)))
        .collect();
    let mut changed = false;
    ui.label(i.tr("The PDF does not name the project pages it shows. Assign them:"));
    egui::ScrollArea::vertical()
        .max_height(240.0)
        .show(ui, |ui| {
            egui::Grid::new("pdf_comment_pages")
                .num_columns(3)
                .show(ui, |ui| {
                    for h in ["PDF page", "Comments", "Page"] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for a in pages.iter_mut().filter(|a| a.comments > 0) {
                        let l = ui.label(a.number.to_string());
                        ui.label(a.comments.to_string());
                        let none = i.tr("Do not import");
                        let shown = own
                            .iter()
                            .find(|(id, _)| Some(*id) == a.page)
                            .map_or(none, |(_, n)| n.as_str());
                        egui::ComboBox::from_id_salt(("pdf_page", a.number))
                            .selected_text(shown)
                            .show_ui(ui, |ui| {
                                changed |= ui.selectable_value(&mut a.page, None, none).changed();
                                for (id, name) in &own {
                                    changed |=
                                        ui.selectable_value(&mut a.page, Some(*id), name).changed();
                                }
                            })
                            .response
                            .labelled_by(l.id);
                        ui.end_row();
                    }
                });
        });
    ui.separator();
    changed
}

/// The confirmation of a PDF comment import; returns true when it closes.
pub fn import_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, p: &mut PdfImport) -> bool {
    if p.pages.iter().any(|a| a.comments > 0)
        && assign_ui(state, ui, i, &mut p.pages)
        && let Err(e) = state.lay_out_pdf_comments(p)
    {
        state.status = e;
        return true;
    }
    ui.label(format!("{} {}", i.tr("New comments:"), p.new));
    ui.label(format!(
        "{} {}",
        i.tr("Comments overwritten:"),
        p.overwritten
    ));
    if p.unknown > 0 {
        ui.label(format!(
            "{} {}",
            i.tr("On pages the project no longer has:"),
            p.unknown
        ));
    }
    match crate::app::ok_cancel(ui, i, "Import") {
        Some(true) => {
            match state.import_pdf_comments(p) {
                Ok(n) => state.status = format!("{} {n}", i.tr("Comments imported:")),
                Err(e) => state.status = e,
            }
            true
        }
        Some(false) => true,
        None => false,
    }
}

/// The comment dialog; returns true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut CommentDialog) -> bool {
    let editing = match d.target {
        Target::Edit(id) => Some(id),
        Target::New { .. } => None,
    };
    ui.horizontal(|ui| {
        ui.selectable_value(&mut d.tab, Tab::Comment, i.tr("Comment"));
        if editing.is_some() {
            ui.selectable_value(&mut d.tab, Tab::History, i.tr("History"));
        }
    });
    ui.separator();
    let fmt = state.display_format();
    let date = |t: i64| Value::DateTime(t).display(&fmt);
    crate::multi_user_ui::fields(ui, i, |ui| match (d.tab, editing) {
        (Tab::History, Some(id)) => {
            let rows: Vec<[String; 6]> = state
                .session()
                .map(|s| {
                    cm::history(&s.doc, id)
                        .into_iter()
                        .map(|h| {
                            use seized_core::format::Choice;
                            let kind = h
                                .get(cm::CHANGE_KIND_KEY)
                                .and_then(Value::as_int)
                                .map(cm::ChangeKind::from_code)
                                .map(|k| i.tr(k.name()).to_string())
                                .unwrap_or_default();
                            [
                                kind,
                                h.text(cm::CHANGE_USER_KEY).to_string(),
                                date(cm::date(h, cm::CHANGE_DATE_KEY)),
                                i.tr(h.text(cm::CHANGE_PROPERTY_KEY)).to_string(),
                                h.text(cm::CHANGE_OLD_KEY).to_string(),
                                h.text(cm::CHANGE_NEW_KEY).to_string(),
                            ]
                        })
                        .collect()
                })
                .unwrap_or_default();
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .show(ui, |ui| {
                    egui::Grid::new("comment_history")
                        .striped(true)
                        .show(ui, |ui| {
                            for h in [
                                "Change",
                                "User name",
                                "Modification date",
                                "Property",
                                "Previous value",
                                "New value",
                            ] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for r in rows {
                                for c in r {
                                    ui.label(c);
                                }
                                ui.end_row();
                            }
                        });
                });
        }
        _ => {
            if let Some(id) = editing {
                let info = state.session().and_then(|s| s.doc.get(id)).map(|o| {
                    (
                        o.text(cm::AUTHOR_KEY).to_string(),
                        date(cm::date(o, cm::CREATED_KEY)),
                        date(cm::date(o, cm::MODIFIED_KEY)),
                    )
                });
                if let Some((author, created, modified)) = info {
                    egui::Grid::new("comment_info")
                        .num_columns(2)
                        .show(ui, |ui| {
                            ui.label(i.tr("Author"));
                            ui.label(author);
                            ui.end_row();
                            ui.label(i.tr("Creation date"));
                            ui.label(created);
                            ui.end_row();
                            ui.label(i.tr("Modification date"));
                            ui.label(modified);
                            ui.end_row();
                        });
                }
            }
            let l = ui.label(i.tr("Comment text"));
            ui.add(crate::widgets::multiline(&mut d.text).desired_rows(3))
                .labelled_by(l.id);
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Status"));
                egui::ComboBox::from_id_salt("comment_status")
                    .selected_text(if d.status.is_empty() {
                        i.tr("None").to_string()
                    } else {
                        i.tr(&d.status).to_string()
                    })
                    .show_ui(ui, |ui| {
                        for s in cm::STATUSES {
                            let key = if s == "None" {
                                String::new()
                            } else {
                                s.to_string()
                            };
                            ui.selectable_value(&mut d.status, key, i.tr(s));
                        }
                    })
                    .response
                    .labelled_by(l.id);
            });
            let graphic = match d.target {
                Target::New { kind, .. } => kind != cm::Kind::Text,
                Target::Edit(id) => state
                    .session()
                    .and_then(|s| s.doc.get(id))
                    .is_some_and(|o| cm::kind(o) != cm::Kind::Text),
            };
            if graphic {
                ui.checkbox(&mut d.cloud, i.tr("Cloud line"));
            }
            if let Some(id) = editing {
                ui.separator();
                ui.strong(i.tr("Replies"));
                let replies: Vec<(String, String, String)> = state
                    .session()
                    .map(|s| {
                        cm::replies(&s.doc, id)
                            .into_iter()
                            .map(|r| {
                                (
                                    r.text(cm::AUTHOR_KEY).to_string(),
                                    date(cm::date(r, cm::MODIFIED_KEY)),
                                    r.get(cm::TEXT_KEY)
                                        .and_then(Value::as_ml)
                                        .map(|m| {
                                            seized_core::text::in_language(m, &state.source_lang())
                                        })
                                        .unwrap_or_default(),
                                )
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                for (author, when, text) in replies {
                    ui.label(format!("{author}, {when}: {text}"));
                }
                let l = ui.label(i.tr("Reply text"));
                ui.text_edit_singleline(&mut d.reply).labelled_by(l.id);
            }
        }
    });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_comment(d) {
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

enum Ask {
    New,
    Delete(Vec<ObjectId>),
    GoTo(ObjectId),
    Place(Vec<ObjectId>),
    Unplace(Vec<ObjectId>),
    Properties(ObjectId),
    /// A command shared by the navigators (List with preselection, Select in tree, Edit in
    /// table, Insert into search results).
    Common(crate::nav_commands::Common),
}

/// The list view (PRJ-074): text, author, status and page, then the configured property
/// columns of comments.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "comments_nav_list",
    class: cm::CLASS,
    titles: &["Comment text", "Author", "Status", "Page"],
};

/// The comments navigator (PRJ-074): a tree of the pages with their comments (replies
/// under them) and the unplaced ones, or a list.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Comments);
    let rows = state.comment_rows();
    let mut ask: Option<Ask> = None;
    ui.horizontal(|ui| {
        state.comments_nav.mode.bar(ui, &i);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.comments_nav.find)
            .labelled_by(l.id);
    });
    let find = state.comments_nav.find.to_lowercase();
    let passes = |r: &Row| {
        state
            .session()
            .and_then(|s| s.doc.get(r.id))
            .is_some_and(|o| state.nav_passes(crate::filter_ui::NavList::Comments, o))
    };
    let shown: Vec<&Row> = rows
        .iter()
        .filter(|r| passes(r))
        .filter(|r| {
            find.is_empty()
                || r.text.to_lowercase().contains(&find)
                || r.author.to_lowercase().contains(&find)
        })
        .collect();
    let edit = state.can_edit();
    let mode = state.comments_nav.mode.clone();
    let list = mode.list;
    let selected = state.comments_nav.selected.clone();
    let menu = |ui: &mut egui::Ui, r: &Row, ask: &mut Option<Ask>| {
        let ids = if selected.contains(&r.id) {
            selected.clone()
        } else {
            vec![r.id]
        };
        let mut item = |ui: &mut egui::Ui, enabled: bool, label: &str, a: Ask| {
            if ui
                .add_enabled(enabled, egui::Button::new(i.tr(label)))
                .clicked()
            {
                *ask = Some(a);
                ui.close();
            }
        };
        item(ui, edit, "New", Ask::New);
        item(ui, r.page.is_some(), "Go to (graphic)", Ask::GoTo(r.id));
        item(
            ui,
            edit && r.page.is_none(),
            "Place",
            Ask::Place(ids.clone()),
        );
        item(
            ui,
            edit && r.page.is_some() && r.kind == cm::Kind::Text,
            "Delete placement",
            Ask::Unplace(ids.clone()),
        );
        item(ui, edit, "Delete", Ask::Delete(ids.clone()));
        ui.separator();
        let common =
            crate::nav_commands::menu(ui, &i, &ids, crate::nav_commands::Rows::Other, Some(&mode));
        item(ui, true, "Properties", Ask::Properties(r.id));
        if let Some(c) = common {
            *ask = Some(Ask::Common(c));
        }
    };
    let mut clicked: Option<(ObjectId, bool)> = None;
    let mut row_ui = |ui: &mut egui::Ui, r: &Row, label: String, ask: &mut Option<Ask>| {
        let resp = ui.selectable_label(selected.contains(&r.id), label);
        if resp.clicked() {
            clicked = Some((r.id, ui.input(|inp| inp.modifiers.command)));
        }
        if resp.double_clicked() {
            *ask = Some(Ask::Properties(r.id));
        }
        resp.context_menu(|ui| menu(ui, r, ask));
    };
    // The navigators' list (PRJ-074): columns configured, sorted and remembered.
    let mut list_out = None;
    if list {
        let ids: Vec<ObjectId> = shown
            .iter()
            .filter(|r| mode.shows(r.id))
            .map(|r| r.id)
            .collect();
        let by_id: std::collections::HashMap<ObjectId, &Row> =
            shown.iter().map(|r| (r.id, *r)).collect();
        let own = |id: ObjectId, c: usize| {
            let Some(r) = by_id.get(&id) else {
                return String::new();
            };
            match c {
                0 => r.text.clone(),
                1 => r.author.clone(),
                2 => i.tr(&r.status).to_string(),
                _ if r.page.is_some() => r.page_name.clone(),
                _ => i.tr("Unplaced").to_string(),
            }
        };
        list_out = Some(LIST.show(state, ui, &i, &mode, &ids, own, |ui, id, text| {
            if let Some(r) = by_id.get(&id) {
                let text = if text.is_empty() {
                    "–".to_string()
                } else {
                    text
                };
                row_ui(ui, r, text, &mut ask);
            }
        }));
    }
    if !list {
        egui::ScrollArea::vertical().show(ui, |ui| {
            let project = egui::CollapsingHeader::new(i.tr("Project"))
                .id_salt("comments_project")
                .default_open(true)
                .show(ui, |ui| {
                    let mut groups: Vec<(String, Vec<&Row>)> = Vec::new();
                    for r in &shown {
                        let key = if r.page.is_some() {
                            r.page_name.clone()
                        } else {
                            i.tr("Unplaced").to_string()
                        };
                        match groups.iter_mut().find(|(k, _)| *k == key) {
                            Some((_, v)) => v.push(r),
                            None => groups.push((key, vec![r])),
                        }
                    }
                    for (name, rs) in groups {
                        egui::CollapsingHeader::new(&name)
                            .id_salt(("comments_page", &name))
                            .default_open(true)
                            .show(ui, |ui| {
                                for r in rs {
                                    let label = format!("{} ({})", r.text, r.author);
                                    row_ui(ui, r, label, &mut ask);
                                    for (author, text) in &r.replies {
                                        ui.weak(format!("    > {text} ({author})"));
                                    }
                                }
                            });
                    }
                });
            // PRJ-073: Delete at the project node removes every comment.
            project.header_response.context_menu(|ui| {
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("New")))
                    .clicked()
                {
                    ask = Some(Ask::New);
                    ui.close();
                }
                if ui
                    .add_enabled(edit && !rows.is_empty(), egui::Button::new(i.tr("Delete")))
                    .clicked()
                {
                    ask = Some(Ask::Delete(rows.iter().map(|r| r.id).collect()));
                    ui.close();
                }
            });
        });
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.comments_nav.mode);
    }
    if let Some((id, add)) = clicked {
        let sel = &mut state.comments_nav.selected;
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
    if let Some(ids) = state.comments_nav.confirm_delete.clone() {
        ui.separator();
        ui.label(format!("{} {}?", i.tr("Delete comments:"), ids.len()));
        ui.horizontal(|ui| {
            if ui.button(i.tr("Delete")).clicked() {
                state.comments_nav.confirm_delete = None;
                if let Err(e) = state.delete_comments(&ids) {
                    state.status = e;
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                state.comments_nav.confirm_delete = None;
            }
        });
    }
    let result = match ask {
        None => Ok(()),
        Some(Ask::New) => state.ask_new_comment(cm::Kind::Text, true),
        Some(Ask::Delete(ids)) => {
            state.comments_nav.confirm_delete = Some(ids);
            Ok(())
        }
        Some(Ask::GoTo(id)) => state.go_to_comment(id),
        Some(Ask::Place(ids)) => state.place_comments(&ids),
        Some(Ask::Unplace(ids)) => state.unplace_comments(&ids),
        Some(Ask::Properties(id)) => state.ask_edit_comment(id),
        Some(Ask::Common(c)) => {
            fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
                let n = &mut s.comments_nav;
                (&mut n.mode, &mut n.selected)
            }
            crate::nav_commands::run(state, c, Some(view));
            Ok(())
        }
    };
    if let Err(e) = result {
        state.status = e;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_geom::pt;

    #[test]
    fn comments_are_inserted_placed_edited_and_deleted() {
        // PRJ-070 AC: a polygon comment with a cloud line appears on the page and in the
        // navigator. PRJ-071 AC: an unplaced comment is placed, its placement deleted.
        // PRJ-074 AC: Go to opens its page. PRJ-075 AC: a changed text shows in History.
        // PRJ-073 AC: Delete at the project node removes every comment.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        reg.execute(&mut s, "insert.comment_polygon", &mut ActionContext::new())
            .unwrap();
        let Some(Dialog::Comment(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.text = "Check the wiring".into();
        assert!(d.cloud);
        s.apply_comment(&d).unwrap();
        for p in [pt(10.0, 10.0), pt(60.0, 10.0), pt(40.0, 40.0)] {
            s.pick_point(page, p, false).unwrap();
        }
        s.complete_tool().unwrap();
        let rows = s.comment_rows();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].kind, cm::Kind::Polygon);
        assert_eq!(rows[0].page, Some(page));
        let content = s.page_content(page).unwrap();
        let arcs = content
            .items
            .iter()
            .filter(|it| it.id == rows[0].id && matches!(it.shape, Shape::Arc(_)))
            .count();
        assert!(arcs >= 3, "a cloud line");
        // An unplaced comment, placed and unplaced.
        s.ask_new_comment(cm::Kind::Text, true).unwrap();
        let Some(Dialog::Comment(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.text = "Later".into();
        s.apply_comment(&d).unwrap();
        let unplaced = s
            .comment_rows()
            .into_iter()
            .find(|r| r.page.is_none())
            .unwrap()
            .id;
        s.place_comments(&[unplaced]).unwrap();
        s.pick_point(page, pt(100.0, 100.0), false).unwrap();
        assert!(
            matches!(s.tools.active, crate::tools::Tool::Idle),
            "the last ends"
        );
        assert!(s.comment_rows().iter().all(|r| r.page == Some(page)));
        s.unplace_comments(&[unplaced]).unwrap();
        assert!(
            s.comment_rows()
                .iter()
                .any(|r| r.id == unplaced && r.page.is_none())
        );
        assert!(
            s.unplace_comments(&[rows[0].id]).is_err(),
            "a polygon stays placed"
        );
        // Go to, edit with a reply, history.
        s.go_to_comment(rows[0].id).unwrap();
        assert!(s.element_selection.ids.contains(&rows[0].id));
        s.ask_edit_comment(rows[0].id).unwrap();
        let Some(Dialog::Comment(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.text = "Check the wiring of K1".into();
        d.status = "Accepted".into();
        d.reply = "Done".into();
        s.apply_comment(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let h = cm::history(doc, rows[0].id);
        assert_eq!(h.len(), 3, "text, status and reply");
        assert!(
            h.iter()
                .any(|r| r.text(cm::CHANGE_OLD_KEY) == "Check the wiring")
        );
        // Delete every comment.
        let all: Vec<ObjectId> = s.comment_rows().iter().map(|r| r.id).collect();
        assert_eq!(s.delete_comments(&all).unwrap(), 2);
        assert!(s.comment_rows().is_empty());
        reg.execute(
            &mut s,
            "tools.comments_navigator",
            &mut ActionContext::new(),
        )
        .unwrap();
        assert!(crate::dock::contains(&s.dock, crate::dock::Tab::Comments));
    }

    #[test]
    fn comments_come_back_from_a_reviewed_pdf() {
        // PRJ-069 AC, PRJ-072 AC: export the project as PDF, add comments in a viewer,
        // import them: they appear in the navigator, on their page, on the PDF layer; a
        // second import overwrites instead of adding.
        use lopdf::{Object, dictionary};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let file = tmp.path().join("P.pdf");
        let mut d = s.pdf_dialog();
        d.entire_project = true;
        d.file = file.display().to_string();
        s.export_pdf(&d).unwrap();
        // A reviewer's viewer adds three notes to the first page.
        let mut doc = lopdf::Document::load(&file).unwrap();
        let first = *doc.get_pages().values().next().unwrap();
        let mut annots = Vec::new();
        for (n, t) in ["One", "Two", "Three"].into_iter().enumerate() {
            let x = 100.0 + 50.0 * n as f32;
            annots.push(Object::Reference(doc.add_object(dictionary! {
                "Type" => "Annot", "Subtype" => "Text",
                "Rect" => vec![x.into(), 300.0.into(), (x + 20.0).into(), 320.0.into()],
                "Contents" => lopdf::text_string(t),
                "T" => lopdf::text_string("Reviewer"),
                "NM" => lopdf::text_string(&format!("n{n}")),
            })));
        }
        doc.get_dictionary_mut(first)
            .unwrap()
            .set("Annots", Object::Array(annots));
        doc.save(&file).unwrap();
        let p = s.read_pdf_comments(&file).unwrap();
        assert_eq!((p.new, p.overwritten, p.unknown), (3, 0, 0));
        assert_eq!(s.import_pdf_comments(&p).unwrap(), 3);
        let rows = s.comment_rows();
        assert_eq!(rows.len(), 3);
        assert!(
            rows.iter()
                .all(|r| r.page == Some(page) && r.author == "Reviewer")
        );
        let doc = &s.session().unwrap().doc;
        let layers = seized_core::layers::Layers::of(doc);
        let o = doc.get(rows[0].id).unwrap();
        assert_eq!(layers.of_element(o).id, seized_core::layers::PDF_COMMENTS);
        let p = s.read_pdf_comments(&file).unwrap();
        assert_eq!((p.new, p.overwritten), (0, 3));
        s.import_pdf_comments(&p).unwrap();
        assert_eq!(s.comment_rows().len(), 3, "overwritten, not added");
    }

    #[test]
    fn comments_of_a_foreign_pdf_go_to_the_pages_assigned_and_the_filter_limits_the_list() {
        // PRJ-072: a PDF of another program names no project pages: its pages are the
        // project's in order until assigned otherwise. PRJ-074: a filter scheme limits the
        // navigator by status and placement.
        use lopdf::{Object, dictionary};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let [first, second] = ["1", "2"].map(|n| {
            s.create_page(n, seized_core::PageType::SchematicMultiLine, "", "", "")
                .unwrap()
        });
        let mut doc = lopdf::Document::with_version("1.7");
        let tree = doc.new_object_id();
        let note = doc.add_object(dictionary! {
            "Type" => "Annot", "Subtype" => "Text",
            "Rect" => vec![0.into(), 0.into(), 10.into(), 10.into()],
            "Contents" => lopdf::text_string("Why?"),
            "NM" => lopdf::text_string("n"),
        });
        let page = doc.add_object(dictionary! {
            "Type" => "Page", "Parent" => tree,
            "MediaBox" => vec![0.into(), 0.into(), 842.into(), 595.into()],
            "Annots" => vec![Object::Reference(note)],
        });
        doc.objects.insert(
            tree,
            Object::Dictionary(dictionary! {
                "Type" => "Pages", "Kids" => vec![page.into()], "Count" => 1,
            }),
        );
        let root = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => tree });
        doc.trailer.set("Root", root);
        let file = tmp.path().join("other.pdf");
        doc.save(&file).unwrap();
        let mut p = s.read_pdf_comments(&file).unwrap();
        assert_eq!((p.new, p.pages.len()), (1, 1));
        assert_eq!(p.pages[0].page, Some(first));
        p.pages[0].page = Some(second);
        s.lay_out_pdf_comments(&mut p).unwrap();
        assert_eq!(s.import_pdf_comments(&p).unwrap(), 1);
        assert_eq!(s.comment_rows()[0].page, Some(second));
        p.pages[0].page = None;
        s.lay_out_pdf_comments(&mut p).unwrap();
        assert!(p.comments.is_empty(), "not imported");

        use crate::filter_ui::NavList;
        use seized_core::filter::{Criterion, Filter, Operator, Row as FilterRow};
        let passing = |s: &mut AppState, key: &str, value: &str| {
            let f = Filter {
                rows: vec![FilterRow::Criterion(Criterion {
                    active: true,
                    ..Criterion::new(key, Operator::Equal, value)
                })],
            };
            s.nav_filters.get_mut(&NavList::Comments).unwrap().active = Some(("F".into(), f));
            let doc = &s.session().unwrap().doc;
            cm::comments(doc)
                .into_iter()
                .filter(|o| s.nav_passes(NavList::Comments, o))
                .count()
        };
        let name = s.comment_rows()[0].page_name.clone();
        assert_eq!(
            passing(&mut s, seized_core::derived::PAGE_NAME_FULL_KEY, &name),
            1
        );
        assert_eq!(passing(&mut s, cm::STATUS_KEY, "Accepted"), 0);
    }
}
