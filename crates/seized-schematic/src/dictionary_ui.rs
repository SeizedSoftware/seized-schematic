//! The Dictionary dialog (ADR-0091; spec TRN-001, TRN-002, TRN-008, TRN-010, TRN-011):
//! the dictionary file and its languages, the keyword editor, the do-not-translate and the
//! AutoCorrect lists.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use eframe::egui;
use seized_core::dictionary::{self as dict, Dictionary, Keyword};
use seized_core::value::Value;
use seized_store::dictionary_store::DictionaryFile;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The open dictionary: its file and its contents as last loaded.
pub struct OpenDictionary {
    pub path: PathBuf,
    pub file: DictionaryFile,
    pub dict: Dictionary,
}

impl OpenDictionary {
    fn reload(&mut self) -> Result<(), String> {
        self.dict = self.file.load().map_err(|e| e.to_string())?;
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Management,
    Words,
    DoNotTranslate,
    AutoCorrect,
}

/// The dialog's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct DictionaryDialog {
    pub tab: Tab,
    /// Management: the language picked to add, and the one awaiting removal.
    pub add_language: String,
    pub confirm_remove: Option<String>,
    /// Edit words: the language naming keywords, the full-text filter, the selection and
    /// the keyword being edited (TRN-008).
    pub source: String,
    pub find: String,
    pub selected: BTreeSet<i64>,
    pub edit: Option<Keyword>,
    /// Do-not-translate (TRN-010): the filter, the word selected and its edit.
    pub dnt_find: String,
    pub dnt_selected: Option<String>,
    pub dnt_word: String,
    /// AutoCorrect (TRN-011): the filter, the entry selected and its edit.
    pub ac_find: String,
    pub ac_selected: Option<String>,
    pub ac_word: String,
    pub ac_replacement: String,
    /// An exchange operation waiting for its languages (TRN-015).
    pub pending: Option<Pending>,
    /// Keywords an import found with other translations, to overwrite or not (TRN-014:
    /// "prompt").
    pub conflicts: Vec<Conflict>,
    pub error: Option<String>,
}

/// An existing keyword, the incoming one and whether it overwrites.
#[derive(Debug, Clone, PartialEq)]
pub struct Conflict {
    pub existing: Keyword,
    pub incoming: Keyword,
    pub overwrite: bool,
}

/// What the language selection is for (TRN-012…015).
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    ImportProjectTexts,
    ImportPartsTexts,
    Export,
    ExportMissing,
    /// Importing the exchange file read: its contents and the language picked as its source.
    Import(seized_store::dictionary_exchange::Exchange),
}

/// Which texts a missing-word list covers (TRN-014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Scope {
    #[default]
    Project,
    SelectedPages,
    SelectedElements,
}

/// An exchange operation waiting for its languages (TRN-015).
#[derive(Debug, Clone, PartialEq)]
pub struct Pending {
    pub op: Op,
    pub languages: Vec<String>,
    pub chosen: BTreeSet<String>,
    pub scope: Scope,
}

/// The languages a dictionary may manage (TRN-002), also the targets of project and part
/// translation; British English by its standard code (NEWS-012).
pub const LANGUAGES: [&str; 21] = [
    "en", "en_GB", "de", "fr", "es", "it", "nl", "pt", "pl", "cs", "sk", "hu", "ro", "sv", "da",
    "fi", "no", "tr", "ru", "zh", "ja",
];

impl AppState {
    /// The dictionary file the settings name, its path variables resolved (TRN-001).
    fn dictionary_path(&self) -> Option<PathBuf> {
        let raw = self.settings.text(dict::CURRENT_SETTING);
        let raw = raw.trim();
        (!raw.is_empty()).then(|| {
            PathBuf::from(
                self.project_path_vars()
                    .expand(raw)
                    .unwrap_or_else(|_| raw.to_string()),
            )
        })
    }

    /// The open dictionary, opening the one the settings name when none is open.
    pub fn dictionary(&mut self) -> Result<&mut OpenDictionary, String> {
        let path = self
            .dictionary_path()
            .ok_or("Choose or create a dictionary first")?;
        if self.dictionary.as_ref().is_none_or(|d| d.path != path) {
            let file = DictionaryFile::open(&path).map_err(|e| e.to_string())?;
            let dict = file.load().map_err(|e| e.to_string())?;
            self.dictionary = Some(OpenDictionary { path, file, dict });
        }
        Ok(self.dictionary.as_mut().expect("opened above"))
    }

    /// Makes `path` the current dictionary and puts it first in the recent list (TRN-001).
    pub fn open_dictionary(&mut self, path: &Path) -> Result<(), String> {
        let file = DictionaryFile::open(path).map_err(|e| e.to_string())?;
        let dict = file.load().map_err(|e| e.to_string())?;
        let text = path.display().to_string();
        let recent = dict::push_recent(&self.settings.text(dict::RECENT_SETTING), &text);
        self.set_setting(dict::CURRENT_SETTING, Value::Text(text))?;
        self.set_setting(dict::RECENT_SETTING, Value::Text(recent))?;
        self.dictionary = Some(OpenDictionary {
            path: path.to_path_buf(),
            file,
            dict,
        });
        self.install_rules();
        self.install_parts_rules();
        Ok(())
    }

    /// Creates dictionary `path`, managing the project's source language, and makes it the
    /// current one (TRN-001).
    pub fn create_dictionary(&mut self, path: &Path) -> Result<(), String> {
        let path = path.with_extension(dict::EXTENSION);
        let source = self.settings.text("project.language.source");
        let languages = [if source.is_empty() {
            "en".into()
        } else {
            source
        }];
        drop(DictionaryFile::create(&path, &languages).map_err(|e| e.to_string())?);
        self.open_dictionary(&path)
    }

    /// "Delete entries" (TRN-001): the recent list emptied but for the current dictionary.
    pub fn clear_recent_dictionaries(&mut self) -> Result<(), String> {
        let current = self.settings.text(dict::CURRENT_SETTING);
        self.set_setting(dict::RECENT_SETTING, Value::Text(current))
    }

    pub fn ask_dictionary(&mut self) -> Result<(), String> {
        let source = self.settings.text("project.language.source");
        self.dialog = Some(Dialog::Dictionary(DictionaryDialog {
            source: if source.is_empty() {
                "en".into()
            } else {
                source
            },
            add_language: LANGUAGES[0].into(),
            ..Default::default()
        }));
        Ok(())
    }

    /// Runs `f` on the open dictionary's file, then reloads it.
    pub(crate) fn edit_dictionary(
        &mut self,
        f: impl FnOnce(&mut DictionaryFile) -> seized_store::Result<()>,
    ) -> Result<(), String> {
        let d = self.dictionary()?;
        f(&mut d.file).map_err(|e| e.to_string())?;
        d.reload()?;
        // Typed texts translate with the dictionary as it now is.
        self.install_rules();
        self.install_parts_rules();
        Ok(())
    }

    /// Saves keyword `k` (TRN-008); returns its id. A keyword needs a source-language text.
    pub fn save_keyword(&mut self, k: &Keyword, source: &str) -> Result<i64, String> {
        if k.text(source).trim().is_empty() {
            return Err("Enter the source-language text".into());
        }
        for t in k.texts.values() {
            dict::check_text(t)?;
        }
        let mut id = 0;
        self.edit_dictionary(|f| {
            id = f.save_keyword(k)?;
            Ok(())
        })?;
        Ok(id)
    }
}

/// The keywords shown (TRN-008): those with a `source` text, filtered by `find` (any text
/// of the keyword, case-insensitive, no wildcards), sorted by their source text.
pub fn shown_keywords<'a>(d: &'a Dictionary, source: &str, find: &str) -> Vec<&'a Keyword> {
    let find = find.to_lowercase();
    let mut out: Vec<&Keyword> = d
        .keywords
        .iter()
        .filter(|k| !k.text(source).is_empty())
        .filter(|k| {
            find.is_empty()
                || k.texts
                    .values()
                    .chain([&k.comment])
                    .any(|t| t.to_lowercase().contains(&find))
        })
        .collect();
    out.sort_by(|a, b| a.text(source).cmp(b.text(source)).then(a.id.cmp(&b.id)));
    out
}

/// The Dictionary dialog; returns true when it closes.
pub fn ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut DictionaryDialog) -> bool {
    ui.horizontal(|ui| {
        for (t, label) in [
            (Tab::Management, "Management"),
            (Tab::Words, "Edit words"),
            (Tab::DoNotTranslate, "Do not translate"),
            (Tab::AutoCorrect, "AutoCorrect"),
        ] {
            ui.selectable_value(&mut d.tab, t, i.tr(label));
        }
    });
    ui.separator();
    let result = match d.tab {
        Tab::Management => management(state, ui, i, d),
        Tab::Words => words(state, ui, i, d),
        Tab::DoNotTranslate => do_not_translate(state, ui, i, d),
        Tab::AutoCorrect => autocorrect(state, ui, i, d),
    };
    if let Err(e) = result {
        d.error = Some(e);
    }
    crate::backstage::show_error(ui, &d.error);
    ui.separator();
    ui.button(i.tr("Close")).clicked()
}

fn management(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DictionaryDialog,
) -> Result<(), String> {
    let current = state.settings.text(dict::CURRENT_SETTING);
    ui.horizontal(|ui| {
        ui.label(i.tr("Dictionary"));
        ui.monospace(if current.is_empty() {
            i.tr("(none)").to_string()
        } else {
            current.clone()
        });
    });
    let mut pick: Option<PathBuf> = None;
    let mut create: Option<PathBuf> = None;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Open…")).clicked() {
            pick = state
                .picker
                .open_file(&state.projects_dir, crate::picker::FileKind::Dictionary);
        }
        if ui
            .button(i.tr("New…"))
            .on_hover_text(i.tr("Create an empty dictionary"))
            .clicked()
        {
            create = state.picker.save_file(
                &state.projects_dir,
                &format!("Dictionary.{}", dict::EXTENSION),
                crate::picker::FileKind::Dictionary,
            );
        }
    });
    let recent = state.settings.text(dict::RECENT_SETTING);
    if !recent.is_empty() {
        let r = egui::ComboBox::from_id_salt("recent_dictionaries")
            .selected_text(i.tr("Recent dictionaries"))
            .show_ui(ui, |ui| {
                for l in recent.lines() {
                    if ui.selectable_label(*l == current, l).clicked() {
                        pick = Some(PathBuf::from(l));
                    }
                }
            });
        r.response.context_menu(|ui| {
            if ui.button(i.tr("Delete entries")).clicked() {
                if let Err(e) = state.clear_recent_dictionaries() {
                    d.error = Some(e);
                }
                ui.close();
            }
        });
    }
    if let Some(p) = pick {
        d.error = None;
        state.open_dictionary(&p)?;
    }
    if let Some(p) = create {
        d.error = None;
        state.create_dictionary(&p)?;
    }
    if current.is_empty() {
        return Ok(());
    }
    extras(state, ui, i, d)?;
    ui.separator();
    ui.strong(i.tr("Dictionary languages"));
    let languages = state.dictionary()?.dict.languages.clone();
    for l in &languages {
        ui.horizontal(|ui| {
            ui.label(l);
            if ui.small_button(i.tr("Delete")).clicked() {
                d.confirm_remove = Some(l.clone());
            }
        });
    }
    if let Some(l) = d.confirm_remove.clone() {
        ui.horizontal(|ui| {
            ui.label(format!(
                "{} {l}?",
                i.tr("Delete the language and every keyword text in it:")
            ));
            if ui.button(i.tr("Delete")).clicked() {
                d.confirm_remove = None;
                if let Err(e) = state.edit_dictionary(|f| f.remove_language(&l)) {
                    d.error = Some(e);
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                d.confirm_remove = None;
            }
        });
    }
    ui.horizontal(|ui| {
        egui::ComboBox::from_id_salt("dictionary_add_language")
            .selected_text(&d.add_language)
            .show_ui(ui, |ui| {
                for l in LANGUAGES
                    .iter()
                    .filter(|l| !languages.iter().any(|x| x == *l))
                {
                    ui.selectable_value(&mut d.add_language, l.to_string(), *l);
                }
            });
        if ui
            .add_enabled(
                !languages.contains(&d.add_language),
                egui::Button::new(i.tr("Add")),
            )
            .clicked()
        {
            let l = d.add_language.clone();
            if let Err(e) = state.edit_dictionary(|f| f.add_language(&l)) {
                d.error = Some(e);
            }
        }
    });
    Ok(())
}

fn words(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DictionaryDialog,
) -> Result<(), String> {
    let dictionary = state.dictionary()?.dict.clone();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Source language"));
        egui::ComboBox::from_id_salt("dictionary_source")
            .selected_text(&d.source)
            .show_ui(ui, |ui| {
                for l in &dictionary.languages {
                    ui.selectable_value(&mut d.source, l.clone(), l);
                }
            })
            .response
            .labelled_by(l.id);
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        if ui.button(i.tr("Clear")).clicked() {
            d.find.clear();
        }
    });
    let mut new = false;
    let mut save = false;
    let mut copy = false;
    let mut delete = false;
    ui.horizontal(|ui| {
        new = ui.button(i.tr("New")).clicked();
        save = ui
            .add_enabled(d.edit.is_some(), egui::Button::new(i.tr("Save")))
            .clicked();
        copy = ui
            .add_enabled(d.edit.is_some(), egui::Button::new(i.tr("Copy")))
            .clicked();
        delete = ui
            .add_enabled(!d.selected.is_empty(), egui::Button::new(i.tr("Delete")))
            .clicked();
    });
    let shown = shown_keywords(&dictionary, &d.source, &d.find);
    ui.columns(2, |cols| {
        egui::ScrollArea::vertical()
            .id_salt("dictionary_keywords")
            .max_height(320.0)
            .show(&mut cols[0], |ui| {
                for k in &shown {
                    let on = d.selected.contains(&k.id);
                    let text = if k.comment.is_empty() {
                        k.text(&d.source).to_string()
                    } else {
                        format!("{}  ({})", k.text(&d.source), k.comment)
                    };
                    let r = ui.selectable_label(on, text);
                    if r.clicked() {
                        if ui.input(|inp| inp.modifiers.command) {
                            if !d.selected.remove(&k.id) {
                                d.selected.insert(k.id);
                            }
                        } else {
                            d.selected = [k.id].into_iter().collect();
                        }
                        // TRN-008: with several selected the texts are not shown.
                        d.edit = (d.selected.len() == 1).then(|| (*k).clone());
                    }
                }
            });
        let ui = &mut cols[1];
        if let Some(k) = &mut d.edit {
            egui::Grid::new("dictionary_keyword")
                .num_columns(2)
                .show(ui, |ui| {
                    for l in &dictionary.languages {
                        let label = ui.label(l);
                        let t = k.texts.entry(l.clone()).or_default();
                        ui.text_edit_singleline(t).labelled_by(label.id);
                        ui.end_row();
                    }
                    let label = ui.label(i.tr("Comment"));
                    ui.text_edit_singleline(&mut k.comment)
                        .labelled_by(label.id);
                    ui.end_row();
                });
        } else if d.selected.len() > 1 {
            ui.label(format!(
                "{} {}",
                d.selected.len(),
                i.tr("keywords selected")
            ));
        }
    });
    if new {
        d.selected.clear();
        d.edit = Some(Keyword::default());
    }
    if copy && let Some(k) = &mut d.edit {
        k.id = 0;
        d.selected.clear();
    }
    if save && let Some(k) = &mut d.edit {
        d.error = None;
        k.id = state.save_keyword(k, &d.source)?;
        d.selected = [k.id].into_iter().collect();
    }
    if delete {
        let ids: Vec<i64> = d.selected.iter().copied().collect();
        state.edit_dictionary(|f| f.delete_keywords(&ids))?;
        d.selected.clear();
        d.edit = None;
    }
    Ok(())
}

/// A filtered word list with one edit field, as the do-not-translate and AutoCorrect tabs
/// show it. Returns the word clicked.
fn word_list<'a>(
    ui: &mut egui::Ui,
    id: &str,
    words: impl Iterator<Item = (&'a String, String)>,
    find: &str,
    selected: &Option<String>,
) -> Option<String> {
    let find = find.to_lowercase();
    let mut clicked = None;
    egui::ScrollArea::vertical()
        .id_salt(id)
        .max_height(240.0)
        .show(ui, |ui| {
            for (w, label) in words.filter(|(_, l)| l.to_lowercase().contains(&find)) {
                if ui
                    .selectable_label(selected.as_ref() == Some(w), label)
                    .clicked()
                {
                    clicked = Some(w.clone());
                }
            }
        });
    clicked
}

fn do_not_translate(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DictionaryDialog,
) -> Result<(), String> {
    let dictionary = state.dictionary()?.dict.clone();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.dnt_find).labelled_by(l.id);
    });
    let words = dictionary.do_not_translate.iter().map(|w| (w, w.clone()));
    if let Some(w) = word_list(ui, "dictionary_dnt", words, &d.dnt_find, &d.dnt_selected) {
        d.dnt_word = w.clone();
        d.dnt_selected = Some(w);
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Word"));
        ui.text_edit_singleline(&mut d.dnt_word).labelled_by(l.id);
    });
    let (mut new, mut save, mut delete) = (false, false, false);
    ui.horizontal(|ui| {
        new = ui.button(i.tr("New")).clicked();
        save = ui.button(i.tr("Save")).clicked();
        delete = ui
            .add_enabled(d.dnt_selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked();
    });
    if new {
        d.dnt_selected = None;
        d.dnt_word.clear();
    }
    if save && !d.dnt_word.trim().is_empty() {
        let (old, word) = (d.dnt_selected.clone(), d.dnt_word.trim().to_string());
        state.edit_dictionary(|f| f.save_do_not_translate(old.as_deref(), &word))?;
        d.dnt_selected = Some(word);
    }
    if delete && let Some(w) = d.dnt_selected.take() {
        state.edit_dictionary(|f| f.delete_do_not_translate(&w))?;
        d.dnt_word.clear();
    }
    Ok(())
}

fn autocorrect(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DictionaryDialog,
) -> Result<(), String> {
    let dictionary = state.dictionary()?.dict.clone();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut d.ac_find).labelled_by(l.id);
    });
    let words = dictionary
        .autocorrect
        .iter()
        .map(|(w, r)| (w, format!("{w} = {r}")));
    if let Some(w) = word_list(ui, "dictionary_ac", words, &d.ac_find, &d.ac_selected) {
        d.ac_replacement = dictionary.autocorrect[&w].clone();
        d.ac_word = w.clone();
        d.ac_selected = Some(w);
    }
    egui::Grid::new("dictionary_ac_edit")
        .num_columns(2)
        .show(ui, |ui| {
            let l = ui.label(i.tr("Word to replace"));
            ui.text_edit_singleline(&mut d.ac_word).labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Replacement"));
            ui.text_edit_singleline(&mut d.ac_replacement)
                .labelled_by(l.id);
            ui.end_row();
        });
    let (mut new, mut save, mut delete) = (false, false, false);
    ui.horizontal(|ui| {
        new = ui.button(i.tr("New")).clicked();
        save = ui.button(i.tr("Save")).clicked();
        delete = ui
            .add_enabled(d.ac_selected.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked();
    });
    if new {
        d.ac_selected = None;
        d.ac_word.clear();
        d.ac_replacement.clear();
    }
    if save && !d.ac_word.trim().is_empty() {
        let (old, word, rep) = (
            d.ac_selected.clone(),
            d.ac_word.trim().to_string(),
            d.ac_replacement.trim().to_string(),
        );
        state.edit_dictionary(|f| f.save_autocorrect(old.as_deref(), &word, &rep))?;
        d.ac_selected = Some(word);
    }
    if delete && let Some(w) = d.ac_selected.take() {
        state.edit_dictionary(|f| f.delete_autocorrect(&w))?;
        d.ac_word.clear();
        d.ac_replacement.clear();
    }
    Ok(())
}

/// What an import did (TRN-012…014).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Imported {
    pub added: usize,
    pub changed: usize,
    pub unchanged: usize,
}

impl AppState {
    /// Refuses `langs` the dictionary does not manage (TRN-002: "language not available").
    pub(crate) fn check_languages(&mut self, langs: &[String]) -> Result<(), String> {
        let have = self.dictionary()?.dict.languages.clone();
        match langs.iter().find(|l| !have.contains(l)) {
            Some(l) => Err(format!(
                "{} {l}",
                self.i18n.tr("Language not available in the dictionary:")
            )),
            None => Ok(()),
        }
    }

    /// Writes `plan`'s additions and replacements; its conflicts are left to the caller.
    fn apply_plan(&mut self, plan: &dict::ImportPlan) -> Result<Imported, String> {
        let all: Vec<Keyword> = plan.add.iter().chain(&plan.replace).cloned().collect();
        self.edit_dictionary(|f| f.save_keywords(&all).map(|_| ()))?;
        Ok(Imported {
            added: plan.add.len(),
            changed: plan.replace.len(),
            unchanged: plan.unchanged,
        })
    }

    /// The multilingual texts of the open project (TRN-012) or the parts database (TRN-013).
    fn source_texts(&mut self, parts: bool) -> Result<Vec<seized_core::value::MlText>, String> {
        let doc = if parts {
            &self.parts_database()?.session.doc
        } else {
            &self.session().ok_or("no project is open")?.doc
        };
        Ok(dict::texts_of(doc.iter()).into_iter().cloned().collect())
    }

    /// The languages offered for importing project or parts texts (TRN-012, TRN-015).
    pub fn text_languages(&mut self, parts: bool) -> Result<Vec<String>, String> {
        Ok(dict::languages_of(&self.source_texts(parts)?))
    }

    /// Imports the project's (or the parts') texts in `langs` as keywords (TRN-012,
    /// TRN-013): whole entries, numbers as placeholders; existing translations stay.
    pub fn import_texts(&mut self, parts: bool, langs: &[String]) -> Result<Imported, String> {
        if langs.is_empty() {
            return Err("Choose the languages".into());
        }
        self.check_languages(langs)?;
        let options = dict::Options::of(&self.settings);
        let texts = self.source_texts(parts)?;
        let keywords = dict::keywords_from_texts(&texts, langs, &options);
        let plan = {
            let d = &self.dictionary()?.dict;
            dict::plan_import(d, &keywords, &langs[0], true, dict::Existing::Keep)
        };
        self.apply_plan(&plan)
    }

    /// Exports the keywords with a text in `langs` (TRN-014), digits as they are.
    pub fn export_dictionary(&mut self, path: &Path, langs: &[String]) -> Result<usize, String> {
        let d = &self.dictionary()?.dict;
        let x = seized_store::dictionary_exchange::Exchange {
            languages: langs.to_vec(),
            keywords: d
                .keywords
                .iter()
                .filter(|k| langs.iter().any(|l| !k.text(l).is_empty()))
                .cloned()
                .collect(),
        };
        write_exchange(path, &x)?;
        Ok(x.keywords.len())
    }

    /// The objects a missing-word list covers (TRN-014).
    pub(crate) fn scope_objects(&self, scope: Scope) -> Vec<seized_core::object::ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        match scope {
            Scope::Project => s.doc.iter().map(|o| o.id).collect(),
            Scope::SelectedElements => self.element_selection.ids.iter().copied().collect(),
            Scope::SelectedPages => {
                let pages: BTreeSet<_> = self.selection().into_iter().collect();
                s.doc
                    .iter()
                    .filter(|o| {
                        pages.contains(&o.id) || o.parent.is_some_and(|p| pages.contains(&p))
                    })
                    .map(|o| o.id)
                    .collect()
            }
        }
    }

    /// Exports the missing-word list of `scope` for `targets` (TRN-014): the source-language
    /// units the dictionary cannot translate. Returns how many.
    pub fn export_missing_words(
        &mut self,
        path: &Path,
        scope: Scope,
        targets: &[String],
    ) -> Result<usize, String> {
        if targets.is_empty() {
            return Err("Choose the languages".into());
        }
        let source = self.settings.text("project.language.source");
        let options = dict::Options::of(&self.settings);
        let ids = self.scope_objects(scope);
        let texts: Vec<seized_core::value::MlText> = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            dict::texts_of(ids.iter().filter_map(|id| doc.get(*id)))
                .into_iter()
                .cloned()
                .collect()
        };
        let d = &self.dictionary()?.dict;
        let indexes: Vec<dict::Index> = targets
            .iter()
            .map(|t| dict::Index::new(d, &source, t, options.clone()))
            .collect();
        let missing = dict::missing_words(&texts, &source, &indexes);
        let x = seized_store::dictionary_exchange::Exchange {
            languages: std::iter::once(source.clone())
                .chain(targets.iter().filter(|t| **t != source).cloned())
                .collect(),
            keywords: missing
                .into_iter()
                .map(|m| Keyword {
                    texts: [(source.clone(), m)].into_iter().collect(),
                    ..Default::default()
                })
                .collect(),
        };
        write_exchange(path, &x)?;
        Ok(x.keywords.len())
    }

    /// Imports exchange contents `x` whose source language is `source` (TRN-014), by the
    /// user's import settings; differing keywords come back when they are to be prompted.
    pub fn import_exchange(
        &mut self,
        x: &seized_store::dictionary_exchange::Exchange,
        source: &str,
    ) -> Result<(Imported, Vec<Conflict>), String> {
        self.check_languages(&x.languages)?;
        let append = self.settings.bool(dict::APPEND_NEW_SETTING);
        let existing = dict::Existing::from_key(&self.settings.text(dict::EXISTING_SETTING));
        let plan = {
            let d = &self.dictionary()?.dict;
            dict::plan_import(d, &x.keywords, source, append, existing)
        };
        let done = self.apply_plan(&plan)?;
        let conflicts = plan
            .conflicts
            .into_iter()
            .map(|(existing, incoming)| Conflict {
                existing,
                incoming,
                overwrite: false,
            })
            .collect();
        Ok((done, conflicts))
    }

    /// Overwrites the keywords of the conflicts the user ticked (TRN-014: "prompt").
    pub fn resolve_conflicts(&mut self, conflicts: &[Conflict]) -> Result<usize, String> {
        let chosen: Vec<Keyword> = conflicts
            .iter()
            .filter(|c| c.overwrite)
            .map(|c| c.incoming.clone())
            .collect();
        self.edit_dictionary(|f| f.save_keywords(&chosen).map(|_| ()))?;
        Ok(chosen.len())
    }
}

fn write_exchange(
    path: &Path,
    x: &seized_store::dictionary_exchange::Exchange,
) -> Result<(), String> {
    let text = seized_store::dictionary_exchange::Format::of(path).write(x);
    std::fs::write(path, text).map_err(|e| format!("{}: {e}", path.display()))
}

pub(crate) fn read_exchange(
    path: &Path,
) -> Result<seized_store::dictionary_exchange::Exchange, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    seized_store::dictionary_exchange::Format::of(path).read(&text)
}

/// The language selection (TRN-015): a click selects one language, Ctrl-click adds or
/// removes one; `single` keeps one.
pub fn language_select(
    ui: &mut egui::Ui,
    langs: &[String],
    chosen: &mut BTreeSet<String>,
    single: bool,
) {
    for l in langs {
        if ui.selectable_label(chosen.contains(l), l).clicked() {
            if !single && ui.input(|i| i.modifiers.command) {
                if !chosen.remove(l) {
                    chosen.insert(l.clone());
                }
            } else {
                *chosen = [l.clone()].into_iter().collect();
            }
        }
    }
}

fn summary(i: &I18n, n: Imported) -> String {
    format!(
        "{} {}, {} {}, {} {}",
        i.tr("Keywords added:"),
        n.added,
        i.tr("changed:"),
        n.changed,
        i.tr("unchanged:"),
        n.unchanged
    )
}

/// The Extras of the Management tab (TRN-012…015).
fn extras(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut DictionaryDialog,
) -> Result<(), String> {
    ui.separator();
    ui.strong(i.tr("Extras"));
    let languages = state.dictionary()?.dict.languages.clone();
    let open = |op: Op, languages: Vec<String>| Pending {
        op,
        languages,
        chosen: BTreeSet::new(),
        scope: Scope::Project,
    };
    ui.horizontal_wrapped(|ui| {
        if ui.button(i.tr("Import…")).clicked()
            && let Some(p) = state.picker.open_file(
                &state.projects_dir,
                crate::picker::FileKind::DictionaryExchange,
            )
        {
            match read_exchange(&p) {
                Ok(x) => d.pending = Some(open(Op::Import(x.clone()), x.languages)),
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Export…")).clicked() {
            d.pending = Some(open(Op::Export, languages.clone()));
        }
        let project = state.project.is_some();
        if ui
            .add_enabled(
                project,
                egui::Button::new(i.tr("Export missing-word list…")),
            )
            .clicked()
        {
            d.pending = Some(open(Op::ExportMissing, languages.clone()));
        }
        if ui
            .add_enabled(project, egui::Button::new(i.tr("Import project texts…")))
            .clicked()
        {
            match state.text_languages(false) {
                Ok(l) => d.pending = Some(open(Op::ImportProjectTexts, l)),
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Import parts texts…")).clicked() {
            match state.text_languages(true) {
                Ok(l) => d.pending = Some(open(Op::ImportPartsTexts, l)),
                Err(e) => d.error = Some(e),
            }
        }
    });
    if let Some(p) = &mut d.pending {
        let single = matches!(p.op, Op::Import(_));
        ui.label(i.tr(if single {
            "Source language of the file"
        } else {
            "Languages (Ctrl-click for several)"
        }));
        language_select(ui, &p.languages, &mut p.chosen, single);
        if p.op == Op::ExportMissing {
            ui.horizontal(|ui| {
                for (s, label) in [
                    (Scope::Project, "Project"),
                    (Scope::SelectedPages, "Selected pages"),
                    (Scope::SelectedElements, "Selected elements"),
                ] {
                    ui.radio_value(&mut p.scope, s, i.tr(label));
                }
            });
        }
        match crate::app::ok_cancel(ui, i, "OK") {
            Some(true) => {
                let p = d.pending.take().expect("pending above");
                d.error = None;
                run(state, i, d, p)?;
            }
            Some(false) => d.pending = None,
            None => {}
        }
    }
    if !d.conflicts.is_empty() {
        ui.separator();
        ui.label(i.tr("These keywords have other translations. Overwrite?"));
        egui::ScrollArea::vertical()
            .id_salt("dictionary_conflicts")
            .max_height(200.0)
            .show(ui, |ui| {
                for c in &mut d.conflicts {
                    let show = |k: &Keyword| {
                        k.texts
                            .iter()
                            .map(|(l, t)| format!("{l}: {t}"))
                            .collect::<Vec<_>>()
                            .join("; ")
                    };
                    ui.checkbox(
                        &mut c.overwrite,
                        format!("{}  <-  {}", show(&c.existing), show(&c.incoming)),
                    );
                }
            });
        if ui.button(i.tr("Apply")).clicked() {
            let n = state.resolve_conflicts(&d.conflicts)?;
            d.conflicts.clear();
            state.status = format!("{} {n}", i.tr("Keywords overwritten:"));
        }
    }
    Ok(())
}

/// Runs the exchange operation `p` with its chosen languages.
fn run(state: &mut AppState, i: &I18n, d: &mut DictionaryDialog, p: Pending) -> Result<(), String> {
    let chosen: Vec<String> = p
        .languages
        .iter()
        .filter(|l| p.chosen.contains(*l))
        .cloned()
        .collect();
    if chosen.is_empty() {
        return Err("Choose the languages".into());
    }
    let save = |state: &AppState, name: &str| {
        state.picker.save_file(
            &state.projects_dir,
            name,
            crate::picker::FileKind::DictionaryExchange,
        )
    };
    match p.op {
        Op::ImportProjectTexts | Op::ImportPartsTexts => {
            let n = state.import_texts(p.op == Op::ImportPartsTexts, &chosen)?;
            state.status = summary(i, n);
        }
        Op::Export => {
            if let Some(path) = save(state, "Dictionary.xdict") {
                let n = state.export_dictionary(&path, &chosen)?;
                state.status = format!("{} {n}", i.tr("Keywords exported:"));
            }
        }
        Op::ExportMissing => {
            if let Some(path) = save(state, "Missing words.txt") {
                let n = state.export_missing_words(&path, p.scope, &chosen)?;
                state.status = format!("{} {n}", i.tr("Missing words exported:"));
            }
        }
        Op::Import(x) => {
            let (n, conflicts) = state.import_exchange(&x, &chosen[0])?;
            state.status = summary(i, n);
            d.conflicts = conflicts;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;

    #[test]
    fn a_dictionary_is_created_switched_and_edited() {
        // TRN-001 AC: create a local dictionary, then switch to another; the setting follows
        // the newest choice. TRN-008 AC: "Relay" with a French text is found by "rel".
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        reg.execute(&mut s, "tools.dictionary", &mut ActionContext::new())
            .unwrap();
        assert!(matches!(s.dialog, Some(Dialog::Dictionary(_))));
        let a = tmp.path().join("a");
        s.create_dictionary(&a).unwrap();
        let a = a.with_extension(dict::EXTENSION);
        assert_eq!(
            s.settings.text(dict::CURRENT_SETTING),
            a.display().to_string()
        );
        s.edit_dictionary(|f| f.add_language("fr")).unwrap();
        // NEWS-012: British English by its standard code, offered for dictionaries and as
        // a project translation language.
        assert!(LANGUAGES.contains(&"en_GB"));
        s.edit_dictionary(|f| f.add_language("en_GB")).unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            seized_core::translation::LANGUAGES_SETTING,
            Value::Text("en,en_GB".into()),
        )
        .unwrap();
        assert!(
            seized_core::translation::list(
                &s.settings.text(seized_core::translation::LANGUAGES_SETTING)
            )
            .contains(&"en_GB".to_string())
        );
        let mut k = Keyword::default();
        k.texts.insert("en".into(), "Relay".into());
        k.texts.insert("fr".into(), "Relais".into());
        assert!(
            s.save_keyword(&Keyword::default(), "en").is_err(),
            "a source text is needed"
        );
        s.save_keyword(&k, "en").unwrap();
        let found = shown_keywords(&s.dictionary().unwrap().dict, "en", "rel")
            .into_iter()
            .map(|k| k.text("fr").to_string())
            .collect::<Vec<_>>();
        assert_eq!(found, ["Relais"]);
        assert!(shown_keywords(&s.dictionary().unwrap().dict, "en", "x").is_empty());
        let b = tmp.path().join("b.sdict");
        s.create_dictionary(&b).unwrap();
        assert_eq!(
            s.settings.text(dict::CURRENT_SETTING),
            b.display().to_string()
        );
        assert!(s.dictionary().unwrap().dict.keywords.is_empty());
        let recent = s.settings.text(dict::RECENT_SETTING);
        assert_eq!(
            recent.lines().collect::<Vec<_>>(),
            [b.display().to_string(), a.display().to_string()]
        );
        // "Delete entries" keeps the dictionary in use.
        s.clear_recent_dictionaries().unwrap();
        assert_eq!(
            s.settings.text(dict::RECENT_SETTING),
            b.display().to_string()
        );
        s.open_dictionary(&a).unwrap();
        assert_eq!(s.dictionary().unwrap().dict.keywords.len(), 1);
    }

    #[test]
    fn texts_are_imported_and_missing_words_exchanged() {
        // TRN-012 AC: the project's English texts become keywords, digits as %n. TRN-002 AC:
        // a language the dictionary lacks is refused. TRN-014 AC: a missing-word list,
        // filled in a spreadsheet and imported with overwrite off, adds only new keywords.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting("project.language.source", Value::Text("en".into()))
            .unwrap();
        s.set_setting(dict::SEGMENTATION_SETTING, Value::Text("entry".into()))
            .unwrap();
        for (n, t) in [("1", "Motor 3 on"), ("2", "Pump"), ("3", "Fan")] {
            s.create_page(n, seized_core::PageType::SchematicMultiLine, t, "", "")
                .unwrap();
        }
        s.create_dictionary(&tmp.path().join("d.sdict")).unwrap();
        assert!(
            s.import_texts(false, &["fr".into()]).is_err(),
            "not available"
        );
        s.edit_dictionary(|f| f.add_language("fr")).unwrap();
        let mut k = Keyword::default();
        k.texts.insert("en".into(), "Pump".into());
        k.texts.insert("fr".into(), "Pompe".into());
        s.save_keyword(&k, "en").unwrap();
        assert!(s.text_languages(false).unwrap().contains(&"en".to_string()));
        let path = tmp.path().join("missing.txt");
        let n = s
            .export_missing_words(&path, Scope::Project, &["fr".into()])
            .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(
            text.contains("Motor %0 on") && text.contains("Fan"),
            "{text}"
        );
        assert!(!text.contains("Pump"));
        // Filled in: one new, one differing from the dictionary.
        let filled = text
            .replace("Fan\t", "Fan\tVentilateur")
            .replace("Motor %0 on\t", "Motor %0 on\tMoteur %0 marche")
            + "Pump\tPompe à eau\t\n";
        std::fs::write(&path, filled).unwrap();
        let x = read_exchange(&path).unwrap();
        s.set_setting(dict::EXISTING_SETTING, Value::Text("keep".into()))
            .unwrap();
        let (done, conflicts) = s.import_exchange(&x, "en").unwrap();
        assert_eq!((done.added, done.changed), (2, 0));
        assert!(conflicts.is_empty());
        let d = s.dictionary().unwrap().dict.clone();
        let fr = |en: &str| {
            d.keywords
                .iter()
                .find(|k| k.text("en") == en)
                .map(|k| k.text("fr").to_string())
        };
        assert_eq!(fr("Pump").as_deref(), Some("Pompe"), "not overwritten");
        assert_eq!(fr("Fan").as_deref(), Some("Ventilateur"));
        assert!(n >= 2);
        // Prompting returns the differing keyword; ticking it overwrites.
        s.set_setting(dict::EXISTING_SETTING, Value::Text("prompt".into()))
            .unwrap();
        let (_, mut conflicts) = s.import_exchange(&x, "en").unwrap();
        assert_eq!(conflicts.len(), 1);
        conflicts[0].overwrite = true;
        s.resolve_conflicts(&conflicts).unwrap();
        let d = s.dictionary().unwrap().dict.clone();
        assert!(d.keywords.iter().any(|k| k.text("fr") == "Pompe à eau"));
        // Project texts: entire entries with placeholders.
        let before = d.keywords.len();
        let n = s.import_texts(false, &["en".into()]).unwrap();
        assert!(n.unchanged >= 3, "{n:?}");
        assert_eq!(
            s.dictionary().unwrap().dict.keywords.len(),
            before + n.added
        );
        // The dictionary exported and read back keeps its keywords.
        let out = tmp.path().join("d.xdict");
        let count = s
            .export_dictionary(&out, &["en".into(), "fr".into()])
            .unwrap();
        assert_eq!(read_exchange(&out).unwrap().keywords.len(), count);
    }
}
