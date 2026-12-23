//! Hyperlinks (T2.20; spec GED-045, GED-046): texts that open a file, a web page or a new
//! mail; inserted and edited in the hyperlink dialog, opened with Ctrl+click.

use std::path::PathBuf;

use eframe::egui;
use seized_core::command::Change;
use seized_core::files::FileRef;
use seized_core::object::ObjectId;
use seized_core::text::{self, Link};
use seized_core::value::{MlText, Value};

use crate::i18n::I18n;
use crate::state::AppState;

/// The hyperlink dialog (GED-046): the document, the text shown and a description.
#[derive(Debug, Clone, PartialEq)]
pub struct HyperlinkDialog {
    /// The hyperlink being changed; `None`: a new one, placed after OK.
    pub id: Option<ObjectId>,
    pub document: String,
    pub text: String,
    pub description: String,
    /// A file chosen by Browse: copied into the project's documents folder, or kept where
    /// it is (GED-045: web and mail addresses are never copied).
    pub file: Option<PathBuf>,
    pub copy: bool,
}

impl HyperlinkDialog {
    pub fn new() -> Self {
        HyperlinkDialog {
            id: None,
            document: String::new(),
            text: String::new(),
            description: String::new(),
            file: None,
            copy: false,
        }
    }
}

impl AppState {
    /// Insert hyperlink (GED-045).
    pub fn insert_hyperlink(&mut self) {
        self.dialog = Some(crate::state::Dialog::Hyperlink(HyperlinkDialog::new()));
    }

    /// The hyperlink dialog on hyperlink `id` (double-click).
    pub fn open_hyperlink_dialog(&mut self, id: ObjectId) -> bool {
        let Some(o) = self.session().and_then(|s| s.doc.get(id)) else {
            return false;
        };
        let Some(document) = text::hyperlink_of(o) else {
            return false;
        };
        let content = match o.get(text::CONTENT_KEY) {
            Some(Value::MlText(ml)) => text::in_language(ml, &self.lang),
            Some(Value::Text(t)) => t.clone(),
            _ => String::new(),
        };
        self.dialog = Some(crate::state::Dialog::Hyperlink(HyperlinkDialog {
            id: Some(id),
            document: document.to_string(),
            text: content,
            description: o.text(text::HYPERLINK_DESCRIPTION_KEY).to_string(),
            file: None,
            copy: false,
        }));
        true
    }

    /// The URL that opens `document` (GED-045): web and mail addresses as they are, a file
    /// from the project's documents folder or its path.
    pub fn link_url(&self, document: &str) -> Option<String> {
        Some(match Link::of(document) {
            Link::Web(url) => url,
            Link::Mail(addr) => format!("mailto:{addr}"),
            Link::File(f) => {
                let p = self.project.as_ref()?;
                crate::state::file_url(&seized_store::documents::resolve(
                    &p.path,
                    &f,
                    &self.project_path_vars(),
                ))
            }
        })
    }

    /// Opens what element `id` links to (Ctrl+click or "Open hyperlink", GED-045): the
    /// document of a hyperlink, or a QR code's content when it is a web or mail address.
    /// False when it links nowhere.
    pub fn open_link(&mut self, id: ObjectId) -> bool {
        let Some(o) = self.session().and_then(|s| s.doc.get(id)) else {
            return false;
        };
        let document = match text::hyperlink_of(o) {
            Some(d) => d.to_string(),
            None => match self.qr_link(id) {
                Some(d) => d,
                None => return false,
            },
        };
        self.open_document(&document)
    }

    /// Opens hyperlink `document` (GED-045); false when it leads nowhere.
    pub fn open_document(&mut self, document: &str) -> bool {
        match self.link_url(document) {
            Some(url) => {
                self.launch = Some(url);
                true
            }
            None => false,
        }
    }

    /// The selected element that links somewhere, for "Open hyperlink".
    pub fn selected_link(&self) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let [id] = self
            .element_selection
            .ids
            .iter()
            .copied()
            .collect::<Vec<_>>()[..]
        else {
            return None;
        };
        doc.get(id)?;
        self.is_link(id).then_some(id)
    }

    /// Whether element `id` links somewhere: a hyperlink, or a QR code holding an address.
    pub fn is_link(&self, id: ObjectId) -> bool {
        self.session()
            .and_then(|s| s.doc.get(id))
            .is_some_and(|o| text::hyperlink_of(o).is_some())
            || self.qr_link(id).is_some()
    }
}

/// The hyperlink dialog's contents (GED-046); true when it closes.
pub fn hyperlink_dialog_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut HyperlinkDialog,
) -> bool {
    crate::multi_user_ui::fields(ui, i, |ui| {
        egui::Grid::new("hyperlink").num_columns(2).show(ui, |ui| {
            let l = ui.label(i.tr("Document"));
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut d.document).desired_width(260.0))
                    .labelled_by(l.id);
                crate::widgets::path_variable_menu(
                    ui,
                    i,
                    &state.project_path_vars(),
                    &mut d.document,
                );
                if ui.button(i.tr("Browse…")).clicked()
                    && let Some(f) = state
                        .picker
                        .open_file(&state.projects_dir, crate::picker::FileKind::Document)
                {
                    // GED-046: the text defaults to the file's name without extension.
                    if d.text.trim().is_empty()
                        || Some(d.text.as_str())
                            == d.file
                                .as_ref()
                                .and_then(|p| p.file_stem())
                                .and_then(|s| s.to_str())
                    {
                        d.text = f
                            .file_stem()
                            .map(|s| s.to_string_lossy().into_owned())
                            .unwrap_or_default();
                    }
                    d.document = f.to_string_lossy().into_owned();
                    d.file = Some(f);
                }
            });
            ui.end_row();
            let l = ui.label(i.tr("Text"));
            ui.text_edit_singleline(&mut d.text).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Description"));
            ui.text_edit_singleline(&mut d.description)
                .labelled_by(l.id);
            ui.end_row();
        });
    });
    // GED-045: a file can be copied into the project; web and mail addresses never are.
    if d.file.is_some() {
        ui.radio_value(&mut d.copy, false, i.tr("Keep source directory"));
        ui.radio_value(&mut d.copy, true, i.tr("Copy into the project"));
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match finish(state, d) {
            Ok(()) => true,
            Err(e) => {
                state.status = e;
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// OK: the document (copied if asked) and text go on the new hyperlink, placed next, or on
/// the one being changed. A document left as it was keeps how it is stored (ADR-0013).
fn finish(state: &mut AppState, d: &HyperlinkDialog) -> Result<(), String> {
    let p = state.project.as_ref().ok_or("no project is open")?;
    let document = d.document.trim();
    if document.is_empty() {
        return Err(state.i18n.tr("Enter a document").to_string());
    }
    let unchanged = d.file.is_none()
        && d.id
            .and_then(|id| state.session()?.doc.get(id))
            .and_then(text::hyperlink_of)
            == Some(document);
    let file = match (&d.file, d.copy) {
        _ if unchanged => None,
        (Some(f), true) => Some(FileRef::manual(
            seized_store::documents::store(&p.path, f).map_err(|e| e.to_string())?,
            f.to_string_lossy(),
        )),
        // A bare name is a document already in the project.
        _ if seized_store::documents::is_stored(document)
            && matches!(Link::of(document), Link::File(_)) =>
        {
            Some(FileRef::manual(document, ""))
        }
        _ => Some(FileRef::referenced(document)),
    };
    let shown = if d.text.trim().is_empty() {
        document.to_string()
    } else {
        d.text.clone()
    };
    let content = Value::MlText(MlText::single(state.lang.clone(), shown));
    let description = (
        text::HYPERLINK_DESCRIPTION_KEY,
        Value::Text(d.description.clone()),
    );
    match d.id {
        None => {
            let mut props = vec![(text::CONTENT_KEY, content), description];
            props.extend(file.into_iter().flat_map(|f| f.values(text::HYPERLINK_KEY)));
            state.start_tool(crate::tools::Tool::PlaceText { props });
            Ok(())
        }
        Some(id) => {
            let page = state
                .session()
                .and_then(|s| s.doc.get(id))
                .and_then(|o| o.parent)
                .ok_or("the hyperlink no longer exists")?;
            let changes = vec![
                Change::set(id, text::CONTENT_KEY, content),
                Change::set(id, description.0, description.1),
            ];
            // The document with how it is stored: read-only, so a system change.
            let system = file
                .map(|f| f.changes(id, text::HYPERLINK_KEY))
                .unwrap_or_default();
            let label = state.i18n.tr("Hyperlink").to_string();
            state.commit_on_page_with(page, label, changes, system)
        }
    }
}
