//! The notes of a model object (ECC-028): a table of them, and the chosen one below it in the
//! editor its kind takes: text kept in the model, a text file, or the paragraphs of a Word
//! document. Any other document opens in the system's application.

use std::path::{Path, PathBuf};

use eframe::egui;

use crate::config_workbench_ui::Ask;
use crate::state::AppState;
use seized_core::config_finder as cf;
use seized_core::config_model as cm;
use seized_core::object::{Document, ObjectId};

/// What the notes section needs from the settings and the model's place.
pub(crate) struct NoteLook {
    /// Relative documents lie beside the model.
    base: PathBuf,
    /// The extensions read as text.
    text: Vec<String>,
}

/// The document of a note while its editor shows it.
#[derive(Debug, Clone)]
struct Opened {
    note: ObjectId,
    path: PathBuf,
    /// A text file's text, or a Word document's paragraphs, each with whether it may change.
    parts: Result<Vec<(String, bool)>, String>,
    word: bool,
    changed: bool,
}

/// The notes section's state between frames.
#[derive(Debug, Clone, Default)]
pub struct NoteState {
    /// The name of a new text note, or a document's path.
    pub name: String,
    chosen: Option<ObjectId>,
    opened: Option<Opened>,
}

fn extension(path: &Path) -> String {
    path.extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default()
}

fn open(note: ObjectId, path: PathBuf) -> Opened {
    let word = extension(&path) == "docx";
    let parts = std::fs::read(&path)
        .map_err(|e| format!("{}: {e}", path.display()))
        .and_then(|b| {
            if word {
                seized_io::note_docx::paragraphs(&b)
            } else {
                // A file in another encoding would be damaged by writing it back.
                String::from_utf8(b)
                    .map(|t| vec![(t, true)])
                    .map_err(|_| format!("{} is no UTF-8 text", path.display()))
            }
        });
    Opened {
        note,
        path,
        parts,
        word,
        changed: false,
    }
}

/// Writes the opened document back.
fn write(o: &Opened) -> Result<(), String> {
    let texts: Vec<String> = o
        .parts
        .as_ref()
        .map_err(Clone::clone)?
        .iter()
        .map(|p| p.0.clone())
        .collect();
    let failed = |e: std::io::Error| format!("{}: {e}", o.path.display());
    let bytes = if o.word {
        let now = std::fs::read(&o.path).map_err(failed)?;
        seized_io::note_docx::with_paragraphs(&now, &texts)?
    } else {
        texts.concat().into_bytes()
    };
    std::fs::write(&o.path, bytes).map_err(failed)
}

impl AppState {
    pub(crate) fn config_note_look(&self) -> NoteLook {
        NoteLook {
            base: self.config_base_dir(),
            text: self
                .settings
                .text(seized_core::config_prefs::TEXT_TYPES_SETTING)
                .split([' ', ',', ';'])
                .map(|t| t.trim().trim_start_matches('.').to_lowercase())
                .filter(|t| !t.is_empty())
                .collect(),
        }
    }

    /// Writes the note document being edited.
    fn save_config_note(&mut self) -> Result<(), String> {
        if let Some(o) = self.workbench()?.notes.opened.as_mut() {
            write(o)?;
            o.changed = false;
        }
        Ok(())
    }
}

/// The notes on object `id`.
pub(crate) fn section(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    doc: &Document,
    id: ObjectId,
    look: &NoteLook,
    state: &mut NoteState,
    asks: &mut Vec<Ask>,
) {
    let notes = cf::notes(doc, id);
    if !notes.iter().any(|n| Some(n.id) == state.chosen) {
        state.chosen = notes.first().map(|n| n.id);
    }
    if !notes.is_empty() {
        egui::Grid::new(("config_note_rows", id))
            .striped(true)
            .show(ui, |ui| {
                ui.strong(i.tr("Name"));
                ui.strong(i.tr("Document"));
                ui.end_row();
                for n in &notes {
                    if ui
                        .selectable_label(state.chosen == Some(n.id), cm::name(n))
                        .clicked()
                    {
                        state.chosen = Some(n.id);
                    }
                    ui.label(n.text(cf::NOTE_FILE_KEY));
                    let nid = n.id;
                    if ui.small_button(i.tr("Remove")).clicked() {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.config_commit(
                                "Remove note",
                                vec![seized_core::command::Change::Remove(nid)],
                            )
                        }));
                    }
                    ui.end_row();
                }
            });
    }
    if let Some(n) = notes.iter().find(|n| Some(n.id) == state.chosen) {
        let nid = n.id;
        let file = n.text(cf::NOTE_FILE_KEY);
        if file.is_empty() {
            let l = ui.label(cm::name(n));
            let mut text = n.text(cf::NOTE_TEXT_KEY).to_string();
            if crate::widgets::kept(ui, nid, &mut text, |ui, t| {
                ui.add(crate::widgets::multiline(t).desired_rows(3))
                    .labelled_by(l.id)
            }) {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.config_commit("Note", vec![cf::set_note_text(nid, &text)])
                }));
            }
        } else {
            let path = look.base.join(file);
            ui.horizontal(|ui| {
                if ui.button(i.tr("Open")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| s.open_config_note(nid)));
                }
                let changed = state
                    .opened
                    .as_ref()
                    .is_some_and(|o| o.note == nid && o.changed);
                if ui
                    .add_enabled(changed, egui::Button::new(i.tr("Save document")))
                    .clicked()
                {
                    asks.push(Box::new(|s: &mut AppState| s.save_config_note()));
                }
            });
            let kind = extension(&path);
            if kind == "docx" || look.text.contains(&kind) {
                document(ui, i, nid, path, state);
            } else {
                ui.weak(i.tr("Opens in its own application; the preferences list the file types edited here as text"));
            }
        }
    }
    ui.horizontal_wrapped(|ui| {
        let nl = ui.label(i.tr("Name or document"));
        ui.text_edit_singleline(&mut state.name).labelled_by(nl.id);
        if ui.button(i.tr("Add text note")).clicked() {
            let n = state.name.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.add_config_note(id, &n, None)
            }));
        }
        if ui.button(i.tr("Add document")).clicked() {
            let path = state.name.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.add_config_document(id, &path)
            }));
        }
        // ECA-024: the dialog starts in the notes folder of the preferences.
        if ui.button(i.tr("Choose document…")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.choose_config_document(id)
            }));
        }
    });
}

/// The text or paragraphs of note `note`'s document.
fn document(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    note: ObjectId,
    path: PathBuf,
    state: &mut NoteState,
) {
    let other = state
        .opened
        .as_ref()
        .is_none_or(|o| o.note != note || o.path != path);
    if other {
        // Changes of a document left without saving are dropped, as in the editors.
        state.opened = Some(open(note, path));
    }
    let Some(o) = state.opened.as_mut() else {
        return;
    };
    let parts = match &mut o.parts {
        Ok(p) => p,
        Err(e) => {
            ui.colored_label(ui.visuals().error_fg_color, e.as_str());
            return;
        }
    };
    egui::ScrollArea::vertical()
        .id_salt(("config_note_document", note))
        .max_height(320.0)
        .show(ui, |ui| {
            for (k, (text, may)) in parts.iter_mut().enumerate() {
                if o.word && !*may {
                    // An empty line, or one with a picture or a field.
                    ui.weak(if text.is_empty() { " " } else { text.as_str() })
                        .on_hover_text(i.tr("Changed in the document's own application only"));
                    continue;
                }
                let rows = if o.word { 1 } else { 8 };
                let r = ui.add(
                    // Enter is a line here, not the end of the edit.
                    crate::widgets::multiline(text)
                        .desired_rows(rows)
                        .desired_width(f32::INFINITY),
                );
                let label = format!("{} {}", i.tr("Paragraph"), k + 1);
                r.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, &label)
                });
                o.changed |= r.changed();
            }
        });
}
