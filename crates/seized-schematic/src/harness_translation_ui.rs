//! The harness translation file in the application (T10.83, ADR-0171; spec HDOC-049): the
//! file the settings name, read again when it changes, and the standalone editor.

use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::SystemTime;

use eframe::egui;
use seized_core::harness_project as hpj;
use seized_core::harness_translation::{self as ht, Translations};

use crate::state::AppState;

/// The translation file as last read: its path, its modification time and its texts.
#[derive(Debug, Clone)]
pub struct Loaded {
    path: PathBuf,
    modified: Option<SystemTime>,
    file: Rc<Translations>,
}

/// The editor (HDOC-049): the file being edited, where it is saved, and how many of its
/// languages it had when opened (those after are added and may be removed).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TranslationEditor {
    pub file: Translations,
    pub path: String,
    pub opened_languages: usize,
    pub new_language: String,
    /// Copy the new language's texts from this language; none: empty.
    pub copy_from: Option<usize>,
    /// A language whose removal waits for confirmation.
    pub confirm_remove: Option<usize>,
    pub message: Option<String>,
}

impl TranslationEditor {
    /// New: a file of the application's own language.
    pub fn new() -> Self {
        TranslationEditor {
            file: Translations::new("en"),
            opened_languages: 1,
            ..TranslationEditor::default()
        }
    }

    /// Open: the file at `path`.
    pub fn open(path: &Path) -> Result<Self, String> {
        let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file = Translations::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok(TranslationEditor {
            opened_languages: file.languages.len(),
            file,
            path: path.display().to_string(),
            ..TranslationEditor::default()
        })
    }

    /// Save (as `path` when given); the added languages become the file's own.
    pub fn save(&mut self, path: Option<&Path>) -> Result<(), String> {
        let path = match path {
            Some(p) => p.to_path_buf(),
            None if self.path.trim().is_empty() => {
                return Err("Choose where to save the file".into());
            }
            None => PathBuf::from(self.path.trim()),
        };
        std::fs::write(&path, self.file.write()).map_err(|e| format!("{}: {e}", path.display()))?;
        self.path = path.display().to_string();
        self.opened_languages = self.file.languages.len();
        Ok(())
    }

    /// Remove (HDOC-049): only a language added since the file was opened.
    pub fn remove_language(&mut self, k: usize) -> Result<(), String> {
        if k < self.opened_languages {
            return Err("Only languages added since the file was opened can be removed".into());
        }
        self.file.remove_language(k)?;
        if self
            .copy_from
            .is_some_and(|c| c >= self.file.languages.len())
        {
            self.copy_from = None;
        }
        Ok(())
    }
}

impl AppState {
    /// The translation file the settings name (HDOC-063), read again when it changed; none
    /// when no file is set.
    pub fn harness_translations(&mut self) -> Result<Option<Rc<Translations>>, String> {
        let name = self.settings.text(ht::FILE_SETTING);
        if name.trim().is_empty() {
            self.harness_translation = None;
            return Ok(None);
        }
        let path = PathBuf::from(
            self.project_path_vars()
                .expand(name.trim())
                .map_err(|e| e.to_string())?,
        );
        let modified = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        if let Some(l) = &self.harness_translation
            && l.path == path
            && l.modified == modified
        {
            return Ok(Some(l.file.clone()));
        }
        let text =
            std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let file =
            Rc::new(Translations::parse(&text).map_err(|e| format!("{}: {e}", path.display()))?);
        self.harness_translation = Some(Loaded {
            path,
            modified,
            file: file.clone(),
        });
        Ok(Some(file))
    }

    /// Switches document `id`'s user-defined translation on into `language`, or off
    /// (HDOC-075).
    pub fn set_harness_translation(
        &mut self,
        id: seized_core::object::ObjectId,
        language: Option<&str>,
    ) -> Result<(), String> {
        if language.is_some_and(|l| l.trim().is_empty()) {
            return Err("Name the language".into());
        }
        let changes = ht::set(id, language);
        let drawing = self.project_doc()?.get(id).is_some_and(hpj::is_drawing);
        if drawing {
            // Its tables are part of the page.
            self.board_step(id, "Translation", |_, _| Ok(changes))
        } else {
            self.harness_project_commit("Translation", changes)
        }
    }
}

/// The editor window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut e) = state.translation_editor.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Translation editor"))
        .id(egui::Id::unique("harness_translation_editor"))
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            let mut result: Option<Result<(), String>> = None;
            ui.horizontal(|ui| {
                if ui.button(i.tr("New")).clicked() {
                    e = TranslationEditor::new();
                }
                ui.text_edit_singleline(&mut e.path);
                if ui.button(i.tr("Open")).clicked() {
                    match TranslationEditor::open(Path::new(e.path.trim())) {
                        Ok(n) => e = n,
                        Err(m) => result = Some(Err(m)),
                    }
                }
                if ui.button(i.tr("Save")).clicked() {
                    result = Some(e.save(None));
                }
            });
            ui.separator();
            let n = e.file.languages.len();
            egui::ScrollArea::both().max_height(360.0).show(ui, |ui| {
                egui::Grid::new("translation_grid")
                    .striped(true)
                    .show(ui, |ui| {
                        for (k, l) in e.file.languages.clone().iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.strong(l);
                                if k >= e.opened_languages
                                    && ui.small_button(i.tr("Remove")).clicked()
                                {
                                    e.confirm_remove = Some(k);
                                }
                            });
                        }
                        ui.end_row();
                        let mut delete = None;
                        for (r, row) in e.file.rows.iter_mut().enumerate() {
                            for cell in row.iter_mut().take(n) {
                                ui.add(egui::TextEdit::singleline(cell).desired_width(120.0));
                            }
                            if ui.small_button(i.tr("Delete")).clicked() {
                                delete = Some(r);
                            }
                            ui.end_row();
                        }
                        if let Some(r) = delete {
                            e.file.rows.remove(r);
                        }
                    });
            });
            if crate::widgets::add_button(ui, i.tr("Add text"), true) {
                e.file.rows.push(vec![String::new(); n]);
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(i.tr("Language"));
                ui.add(egui::TextEdit::singleline(&mut e.new_language).desired_width(80.0));
                let from = e
                    .copy_from
                    .and_then(|k| e.file.languages.get(k).cloned())
                    .unwrap_or_else(|| i.tr("empty").to_string());
                egui::ComboBox::from_id_salt("translation_copy_from")
                    .selected_text(from)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut e.copy_from, None, i.tr("empty"));
                        for (k, l) in e.file.languages.iter().enumerate() {
                            ui.selectable_value(&mut e.copy_from, Some(k), l);
                        }
                    });
                if crate::widgets::add_button(ui, i.tr("Add language"), true) {
                    let name = std::mem::take(&mut e.new_language);
                    result = Some(e.file.add_language(&name, e.copy_from).map(drop));
                }
            });
            if let Some(k) = e.confirm_remove {
                let name = e.file.languages.get(k).cloned().unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(format!("{} {name}?", i.tr("Remove language")));
                    if ui.button(i.tr("Remove")).clicked() {
                        e.confirm_remove = None;
                        result = Some(e.remove_language(k));
                    }
                    if ui.button(i.tr("Cancel")).clicked() {
                        e.confirm_remove = None;
                    }
                });
            }
            if let Some(r) = result {
                e.message = r.err();
            }
            if let Some(m) = &e.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if open {
        state.translation_editor = Some(e);
    }
}

/// Registers the editor's command.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "harness.translation_editor",
            "Translation editor",
            "Edit the translation file of harness reports and drawings",
        ),
        |s: &mut AppState, _| {
            if s.translation_editor.is_none() {
                s.translation_editor = Some(TranslationEditor::new());
            }
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_reports as rep;
    use seized_core::value::Value;

    #[test]
    fn the_editor_keeps_opened_languages_and_saves_what_it_adds() {
        // HDOC-049: add copies or leaves empty; remove only what was added.
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("t.csv");
        std::fs::write(&path, "en,de\nName,Name\nPart number,Artikelnummer\n").unwrap();
        let mut e = TranslationEditor::open(&path).unwrap();
        assert!(e.remove_language(1).is_err());
        let fr = e.file.add_language("fr", Some(0)).unwrap();
        assert_eq!(e.file.rows[1][fr], "Part number");
        e.remove_language(fr).unwrap();
        e.file.add_language("nl", None).unwrap();
        e.save(None).unwrap();
        // Saved, the language is the file's own.
        assert!(e.remove_language(2).is_err());
        let again = TranslationEditor::open(&path).unwrap();
        assert_eq!(again.file.languages, ["en", "de", "nl"]);
        assert!(TranslationEditor::new().save(None).is_err());
    }

    #[test]
    fn a_report_switched_to_a_second_language_translates_its_headers() {
        // HDOC-049 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_harness_project(
            &tmp.path().join("w"),
            "Car",
            &["A".to_string()],
            None,
            seized_core::harness_project::Flavour::Harness,
        )
        .unwrap();
        let variant = seized_core::harness_project::variants(s.project_doc().unwrap())[0].id;
        let w = s.report_wizard_in(variant).unwrap();
        let id = s
            .create_report(&crate::harness_report_ui::NewReport {
                name: "Parts".into(),
                report_type: rep::ReportType::AssemblyDevice,
                open_after: false,
                ..w
            })
            .unwrap();
        let file = tmp.path().join("t.csv");
        std::fs::write(
            &file,
            "en,de\nPart number,Artikelnummer\nName,Bezeichnung\n",
        )
        .unwrap();
        s.settings
            .set(ht::FILE_SETTING, Value::Text(file.display().to_string()))
            .unwrap();
        let header = |s: &mut AppState| {
            let tr = s.harness_translations().unwrap();
            {
                let doc = s.project_doc().unwrap();
                rep::header(doc, doc.get(id).unwrap(), tr.as_deref())
            }
        };
        assert_eq!(header(&mut s)[..2], ["Name", "Part number"]);
        s.set_harness_translation(id, Some("de")).unwrap();
        assert_eq!(header(&mut s)[..2], ["Bezeichnung", "Artikelnummer"]);
        // The export carries the translation; a changed file is read again.
        let csv = tmp.path().join("parts.csv");
        s.export_report(id, &csv).unwrap();
        assert!(
            std::fs::read_to_string(&csv)
                .unwrap()
                .starts_with("Bezeichnung,Artikelnummer")
        );
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&file, "en,de\nName,Benennung\n").unwrap();
        let later = SystemTime::now() + std::time::Duration::from_secs(5);
        std::fs::File::options()
            .write(true)
            .open(&file)
            .unwrap()
            .set_modified(later)
            .unwrap();
        assert_eq!(header(&mut s)[..2], ["Benennung", "Part number"]);
        s.set_harness_translation(id, None).unwrap();
        assert_eq!(header(&mut s)[0], "Name");
        assert!(s.set_harness_translation(id, Some(" ")).is_err());
    }
}
