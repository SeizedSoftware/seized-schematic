//! Translating projects (ADR-0091; spec TRN-016, TRN-017, TRN-023, TRN-024, TRN-029): the
//! Translate dialog, Remove translation and the project's translation settings.

use std::collections::BTreeSet;

use eframe::egui;
use seized_core::page::PageType;
use seized_core::translation as tr;
use seized_core::value::Value;

use crate::dictionary_ui::{Scope, language_label, language_select};
use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The Translate dialog (TRN-016): what a run covers.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TranslateDialog {
    pub scope: Scope,
    pub error: Option<String>,
}

/// Remove translation (TRN-029): the languages chosen.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoveDialog {
    pub languages: Vec<String>,
    pub chosen: BTreeSet<String>,
    pub error: Option<String>,
}

/// The project's translation settings that are lists (TRN-017, TRN-023, TRN-024).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct SettingsDialog {
    pub languages: Vec<String>,
    pub add: String,
    pub excluded_page_types: BTreeSet<String>,
    /// The class whose properties are listed (the extent).
    pub class: String,
    pub excluded_properties: BTreeSet<String>,
    pub error: Option<String>,
}

/// What a run did.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Translated {
    pub texts: usize,
    pub missing: usize,
}

impl AppState {
    /// The languages pages show (TRN-018).
    pub fn display_languages(&self) -> tr::Display {
        tr::Display::of(&self.settings, &self.lang)
    }

    /// The project's translation languages (TRN-017).
    pub fn translation_languages(&self) -> Vec<String> {
        tr::list(&self.settings.text(tr::LANGUAGES_SETTING))
    }

    /// Translates the texts of `scope` (TRN-016): one undoable step. Refused without target
    /// languages or with one the dictionary lacks.
    pub fn translate(&mut self, scope: Scope) -> Result<Translated, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        let config = tr::Config::of(&self.settings);
        if config.targets.is_empty() {
            return Err("Add translation languages in the translation settings".into());
        }
        let mut langs = config.targets.clone();
        langs.push(config.source.clone());
        self.check_languages(&langs)?;
        let ids = self.scope_objects(scope);
        let mut t = tr::Translator::new(&self.dictionary()?.dict, config);
        let label = self.i18n.tr("Translate").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        // EDT-054: the session's registry, user-defined properties included.
        let changes = t.run(&p.session.doc, &p.session.registry, ids);
        let n = changes.len();
        if n > 0 {
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(Translated {
            texts: n,
            missing: t.missing.len(),
        })
    }

    /// Removes the texts in `langs` from the project, and the languages from its
    /// translation languages (TRN-029). The source language cannot be removed.
    pub fn remove_translation(&mut self, langs: &[String]) -> Result<usize, String> {
        if !self.can_edit() {
            return Err("the project is write-protected or open read-only".into());
        }
        if langs.is_empty() {
            return Err("Choose the languages".into());
        }
        let source = self.settings.text(tr::SOURCE_SETTING);
        if langs.contains(&source) {
            return Err("The source language cannot be removed".into());
        }
        let label = self.i18n.tr("Remove translation").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        let changes = tr::remove_languages(&p.session.doc, langs);
        let n = changes.len();
        if n > 0 {
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        let kept: Vec<String> = self
            .translation_languages()
            .into_iter()
            .filter(|l| !langs.contains(l))
            .collect();
        self.set_setting(tr::LANGUAGES_SETTING, Value::Text(kept.join(",")))?;
        Ok(n)
    }

    pub fn ask_remove_translation(&mut self) -> Result<(), String> {
        let source = self.settings.text(tr::SOURCE_SETTING);
        self.dialog = Some(Dialog::RemoveTranslation(RemoveDialog {
            languages: self
                .translation_languages()
                .into_iter()
                .filter(|l| *l != source)
                .collect(),
            ..Default::default()
        }));
        Ok(())
    }

    pub fn ask_translation_settings(&mut self) -> Result<(), String> {
        let set = |k: &str| -> BTreeSet<String> {
            tr::list(&self.settings.text(k)).into_iter().collect()
        };
        self.dialog = Some(Dialog::TranslationSettings(SettingsDialog {
            languages: self.translation_languages(),
            add: String::new(),
            excluded_page_types: set(tr::EXCLUDED_PAGE_TYPES_SETTING),
            class: seized_core::props::class::PAGE.into(),
            excluded_properties: set(tr::EXCLUDED_PROPERTIES_SETTING),
            error: None,
        }));
        Ok(())
    }

    /// Writes the list settings of `d` (TRN-017, TRN-023, TRN-024).
    pub fn apply_translation_settings(&mut self, d: &SettingsDialog) -> Result<(), String> {
        let join = |s: &BTreeSet<String>| s.iter().cloned().collect::<Vec<_>>().join(",");
        self.set_setting(tr::LANGUAGES_SETTING, Value::Text(d.languages.join(",")))?;
        self.set_setting(
            tr::EXCLUDED_PAGE_TYPES_SETTING,
            Value::Text(join(&d.excluded_page_types)),
        )?;
        self.set_setting(
            tr::EXCLUDED_PROPERTIES_SETTING,
            Value::Text(join(&d.excluded_properties)),
        )
    }
}

/// The changes making `excluded` the fragments of text `key`, `slot` of `objs` that are not
/// translated (TRN-004).
fn exclusion_changes(
    session: &seized_core::command::Session,
    objs: &[seized_core::object::ObjectId],
    key: &str,
    slot: u16,
    excluded: &[String],
) -> Vec<seized_core::command::Change> {
    use seized_core::dictionary as dict;
    objs.iter()
        .filter_map(|id| session.doc.get(*id))
        .map(|o| (o, dict::fragments_value(o, key, slot, excluded)))
        .filter(|(o, v)| o.get(dict::EXCLUDED_FRAGMENTS_KEY) != v.as_ref())
        .map(|(o, value)| seized_core::command::Change::SetProp {
            id: o.id,
            key: dict::EXCLUDED_FRAGMENTS_KEY.into(),
            slot: 0,
            value,
        })
        .collect()
}

/// Multilingual input / Translate of a property value (TRN-016, TRN-027, TRN-028).
#[derive(Debug, Clone, PartialEq)]
pub struct MultilingualDialog {
    pub src: crate::property_panel::GridDoc,
    pub objs: Vec<seized_core::object::ObjectId>,
    pub key: String,
    pub slot: u16,
    pub content: seized_core::value::MlText,
    /// The parts of the text excluded from translation (TRN-004).
    pub excluded: Vec<String>,
    pub error: Option<String>,
}

/// The pop-up item of a multilingual field that keeps its marked text out of translation, or
/// lets it in again (TRN-004); whether it was clicked.
pub fn exclude_item(ui: &mut egui::Ui, i: &I18n, marked: &str, excluded: &[String]) -> bool {
    let label = if excluded.iter().any(|f| f == marked) {
        "Translate the marked text again"
    } else {
        "Exclude the marked text from translation"
    };
    ui.add_enabled(!marked.trim().is_empty(), egui::Button::new(i.tr(label)))
        .clicked()
}

/// Puts `marked` among the excluded fragments, or takes it out.
pub fn toggle_excluded(excluded: &mut Vec<String>, marked: &str) {
    match excluded.iter().position(|f| f == marked) {
        Some(n) => {
            excluded.remove(n);
        }
        None => excluded.push(marked.to_string()),
    }
}

/// The excluded fragments of a text (TRN-004), each with a button that takes it out; nothing
/// when there are none.
pub fn excluded_ui(ui: &mut egui::Ui, i: &I18n, excluded: &mut Vec<String>) {
    if excluded.is_empty() {
        return;
    }
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Excluded from translation:"));
        for (n, f) in excluded.iter().enumerate() {
            if ui
                .small_button(format!("{f}  ×"))
                .on_hover_text(i.tr("Translate the marked text again"))
                .clicked()
            {
                out = Some(n);
            }
        }
    });
    if let Some(n) = out {
        excluded.remove(n);
    }
}

impl AppState {
    /// The source language and the translation languages of a grid's document: the
    /// project's, or the parts' (TRN-022).
    fn grid_languages(
        &self,
        src: crate::property_panel::GridDoc,
    ) -> (seized_core::value::Lang, Vec<String>) {
        match src {
            crate::property_panel::GridDoc::Project => {
                (self.source_lang(), self.translation_languages())
            }
            // The harness library translates as the project does.
            crate::property_panel::GridDoc::Library => {
                (self.source_lang(), self.translation_languages())
            }
            crate::property_panel::GridDoc::Parts => {
                let t = self.part_translation();
                (
                    t.source.clone(),
                    t.languages().into_iter().map(|l| l.0).collect(),
                )
            }
        }
    }

    /// Runs a translation item of a multilingual field's pop-up menu (TRN-016).
    pub fn text_action(
        &mut self,
        src: crate::property_panel::GridDoc,
        objs: &[seized_core::object::ObjectId],
        key: &str,
        slot: u16,
        a: crate::property_panel::TextAction,
    ) -> Result<(), String> {
        let value = |o: &seized_core::object::Object| match o.props.get(key, slot) {
            Some(Value::MlText(m)) => m.clone(),
            _ => seized_core::value::MlText::default(),
        };
        let session = self.grid_session(src).ok_or("nothing is open")?;
        match a {
            crate::property_panel::TextAction::Input => {
                let first = objs.first().and_then(|id| session.doc.get(*id));
                let content = first.map(value).unwrap_or_default();
                let excluded = first
                    .map(|o| seized_core::dictionary::fragments(o, key, slot))
                    .unwrap_or_default();
                self.dialog = Some(Dialog::Multilingual(MultilingualDialog {
                    src,
                    objs: objs.to_vec(),
                    key: key.to_string(),
                    slot,
                    content,
                    excluded,
                    error: None,
                }));
                Ok(())
            }
            crate::property_panel::TextAction::Exclude(marked) => {
                // The first object says whether the item excludes or includes again.
                let mut excluded = objs
                    .first()
                    .and_then(|id| session.doc.get(*id))
                    .map(|o| seized_core::dictionary::fragments(o, key, slot))
                    .unwrap_or_default();
                toggle_excluded(&mut excluded, &marked);
                let changes = exclusion_changes(session, objs, key, slot, &excluded);
                self.commit_grid(src, "Exclude from translation", changes)
            }
            crate::property_panel::TextAction::Remove => {
                let (source, _) = self.grid_languages(src);
                let changes: Vec<_> = objs
                    .iter()
                    .filter_map(|id| session.doc.get(*id))
                    .map(|o| (o.id, value(o)))
                    .filter(|(_, m)| m.0.len() > 1)
                    .map(|(id, m)| seized_core::command::Change::SetProp {
                        id,
                        key: key.to_string(),
                        slot,
                        value: Some(Value::MlText(tr::neutral(&m, &source.0))),
                    })
                    .collect();
                self.commit_grid(src, "Remove translation", changes)
            }
        }
    }

    /// Commits `changes` to a grid's document as one step.
    fn commit_grid(
        &mut self,
        src: crate::property_panel::GridDoc,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr(label).to_string();
        let session = match src {
            crate::property_panel::GridDoc::Project => {
                &mut self.project.as_mut().ok_or("no project is open")?.session
            }
            crate::property_panel::GridDoc::Parts => &mut self.parts_database()?.session,
            crate::property_panel::GridDoc::Library => {
                &mut self
                    .harness_library
                    .as_mut()
                    .ok_or("no harness library is open")?
                    .db
                    .session
            }
        };
        session.commit(&label, changes).map_err(|e| e.to_string())
    }

    /// Stores what Multilingual input holds into every object edited (TRN-028: the
    /// translations apply once).
    pub fn store_multilingual_value(&mut self, d: &MultilingualDialog) -> Result<(), String> {
        let value = (!d.content.is_empty()).then(|| Value::MlText(d.content.clone()));
        let mut changes: Vec<_> = d
            .objs
            .iter()
            .map(|id| seized_core::command::Change::SetProp {
                id: *id,
                key: d.key.clone(),
                slot: d.slot,
                value: value.clone(),
            })
            .collect();
        // What the text no longer holds is not excluded any more.
        let mut excluded = d.excluded.clone();
        excluded.retain(|f| d.content.0.values().any(|t| t.contains(f.as_str())));
        let session = self.grid_session(d.src).ok_or("nothing is open")?;
        changes.extend(exclusion_changes(
            session, &d.objs, &d.key, d.slot, &excluded,
        ));
        self.commit_grid(d.src, "Multilingual input", changes)
    }
}

/// Multilingual input of a property value; returns true when it closes.
pub fn multilingual_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut MultilingualDialog,
) -> bool {
    let (source, langs) = state.grid_languages(d.src);
    multilingual_panel(
        state,
        ui,
        i,
        &source,
        &langs,
        &mut d.content,
        &mut d.excluded,
    );
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.store_multilingual_value(d) {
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

/// The test input dialog (TRN-026): a text and its translation per language.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TestDialog {
    pub input: String,
    pub rows: Vec<(String, String)>,
    pub error: Option<String>,
}

impl AppState {
    /// The translations of `input` into each translation language (TRN-026): empty where
    /// the dictionary has none.
    pub fn test_translation(&mut self, input: &str) -> Result<Vec<(String, String)>, String> {
        let config = tr::Config::of(&self.settings);
        let d = &self.dictionary()?.dict;
        Ok(config
            .targets
            .iter()
            .map(|t| {
                let r = seized_core::dictionary::Index::new(
                    d,
                    &config.source,
                    t,
                    config.options.clone(),
                )
                .translate(input);
                (t.clone(), if r.complete() { r.text } else { String::new() })
            })
            .collect())
    }

    /// Adds a keyword with the texts of `content` (TRN-028: the Dictionary button), its
    /// `excluded` parts as placeholders (TRN-004). Nothing is saved when a keyword with the source text exists; returns whether one was added.
    pub fn add_keyword_from(
        &mut self,
        content: &seized_core::value::MlText,
        excluded: &[String],
        source: &seized_core::value::Lang,
    ) -> Result<bool, String> {
        let keyword = |t: &str| seized_core::dictionary::with_placeholders(t.trim(), excluded);
        let text = keyword(content.get_exact(source).unwrap_or(""));
        if text.is_empty() {
            return Err("Enter the source-language text".into());
        }
        self.check_languages(std::slice::from_ref(&source.0))?;
        if self
            .dictionary()?
            .dict
            .keywords
            .iter()
            .any(|k| k.text(&source.0) == text)
        {
            return Ok(false);
        }
        let languages = self.dictionary()?.dict.languages.clone();
        let k = seized_core::dictionary::Keyword {
            texts: content
                .0
                .iter()
                .filter(|(l, t)| languages.contains(&l.0) && !t.trim().is_empty())
                .map(|(l, t)| (l.0.clone(), keyword(t)))
                .collect(),
            ..Default::default()
        };
        self.save_keyword(&k, &source.0)?;
        Ok(true)
    }
}

/// AutoComplete (TRN-021): the dictionary's completions of the word `entry` ends with, as
/// buttons; returns `entry` completed when one is clicked.
pub fn autocomplete(
    state: &mut AppState,
    ui: &mut egui::Ui,
    lang: &seized_core::value::Lang,
    entry: &str,
) -> Option<String> {
    if !state
        .settings
        .bool(seized_core::dictionary::AUTOCOMPLETE_SETTING)
    {
        return None;
    }
    let d = state.dictionary().ok()?;
    let found = seized_core::dictionary::completions(&d.dict, &lang.0, entry, 6);
    let mut out = None;
    ui.horizontal_wrapped(|ui| {
        for c in found {
            if ui.small_button(&c).clicked() {
                out = Some(seized_core::dictionary::complete(entry, &c));
            }
        }
    });
    out
}

/// The Translate and multilingual input panel of a text (TRN-027, TRN-028): the keywords
/// found for its source text, with their translations and comments, to choose from; a
/// field per translation language; the Dictionary button adding the typed texts as a
/// keyword.
pub fn multilingual_panel(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    source: &seized_core::value::Lang,
    langs: &[String],
    content: &mut seized_core::value::MlText,
    excluded: &mut Vec<String>,
) {
    use seized_core::value::Lang;
    let mut langs = langs.to_vec();
    if !langs.contains(&source.0) {
        langs.insert(0, source.0.clone());
    }
    let text = content.get_exact(source).unwrap_or("").to_string();
    let found: Vec<seized_core::dictionary::Keyword> = match state.dictionary() {
        Ok(d) => seized_core::dictionary::found_words(&d.dict, &source.0, &text)
            .into_iter()
            .take(20)
            .cloned()
            .collect(),
        Err(_) => Vec::new(),
    };
    if !found.is_empty() {
        ui.label(i.tr("Found words"));
        egui::ScrollArea::vertical()
            .id_salt("found_words")
            .max_height(120.0)
            .show(ui, |ui| {
                for k in &found {
                    let mut row = langs
                        .iter()
                        .filter(|l| !k.text(l).is_empty())
                        .map(|l| format!("{l}: {}", k.text(l)))
                        .collect::<Vec<_>>()
                        .join("  |  ");
                    if !k.comment.is_empty() {
                        row.push_str(&format!("  ({})", k.comment));
                    }
                    if ui.selectable_label(false, row).clicked() {
                        for l in &langs {
                            if !k.text(l).is_empty() {
                                content.set(Lang::new(l.as_str()), k.text(l));
                            }
                        }
                    }
                }
            });
    }
    egui::Grid::new("multilingual_input")
        .num_columns(2)
        .show(ui, |ui| {
            for l in &langs {
                let label = ui.label(language_label(i, l));
                let before = content
                    .get_exact(&Lang::new(l.as_str()))
                    .unwrap_or("")
                    .to_string();
                let mut t = before.clone();
                let r = ui.text_edit_singleline(&mut t).labelled_by(label.id);
                let marked = crate::widgets::marked_text(ui.ctx(), &r, &t);
                crate::widgets::text_menu_with(&r, &mut t, i, |ui| {
                    if *l == source.0 && exclude_item(ui, i, &marked, excluded) {
                        toggle_excluded(excluded, &marked);
                        ui.close();
                    }
                });
                if t != before {
                    content.set(Lang::new(l.as_str()), t);
                }
                ui.end_row();
            }
        });
    excluded_ui(ui, i, excluded);
    if ui
        .button(i.tr("Dictionary"))
        .on_hover_text(i.tr("Add the texts to the dictionary as a keyword"))
        .clicked()
    {
        state.status = match state.add_keyword_from(content, excluded, source) {
            Ok(true) => i.tr("Keyword added").to_string(),
            Ok(false) => i
                .tr("The keyword exists; the texts were not saved")
                .to_string(),
            Err(e) => e,
        };
    }
}

/// The test input dialog; returns true when it closes.
pub fn test_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut TestDialog) -> bool {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Text"));
        ui.text_edit_singleline(&mut d.input).labelled_by(l.id);
        if ui.button(i.tr("Translate")).clicked() {
            match state.test_translation(&d.input) {
                Ok(r) => {
                    d.rows = r;
                    d.error = None;
                }
                Err(e) => d.error = Some(e),
            }
        }
    });
    egui::Grid::new("translation_test")
        .striped(true)
        .show(ui, |ui| {
            for (l, t) in &d.rows {
                ui.label(language_label(i, l));
                ui.label(t);
                ui.end_row();
            }
        });
    crate::backstage::show_error(ui, &d.error);
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Settings…")).clicked() && state.ask_translation_settings().is_ok() {
            close = true;
        }
        close |= ui.button(i.tr("Close")).clicked();
    });
    close
}

/// The classes with translatable properties and those properties (TRN-023: the extent;
/// EDT-054: user-defined properties among them).
fn extent(state: &AppState) -> Vec<(String, Vec<(String, String)>)> {
    let reg = state
        .session()
        .map(|s| s.registry.clone())
        .unwrap_or_else(seized_core::props::PropertyRegistry::standard);
    let mut out: Vec<(String, Vec<(String, String)>)> = reg
        .classes()
        .map(|c| {
            let props: Vec<(String, String)> = reg
                .listed(c)
                .filter(|d| d.value_type == seized_core::value::ValueType::MlText && !d.read_only)
                .map(|d| (d.key.clone(), d.name.clone()))
                .collect();
            (c.to_string(), props)
        })
        .filter(|(_, p)| !p.is_empty())
        .collect();
    out.sort();
    out
}

/// The Translate dialog; returns true when it closes.
pub fn translate_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut TranslateDialog,
) -> bool {
    for (s, label) in [
        (Scope::Project, "Project"),
        (Scope::SelectedPages, "Selected pages"),
        (Scope::SelectedElements, "Selected elements"),
    ] {
        ui.radio_value(&mut d.scope, s, i.tr(label));
    }
    ui.label(format!(
        "{} {}",
        i.tr("Translation languages:"),
        state
            .translation_languages()
            .iter()
            .map(|l| language_label(i, l))
            .collect::<Vec<_>>()
            .join(", ")
    ));
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Translate") {
        Some(true) => match state.translate(d.scope) {
            Ok(n) => {
                state.status = format!(
                    "{} {}, {} {}",
                    i.tr("Texts translated:"),
                    n.texts,
                    i.tr("missing words:"),
                    n.missing
                );
                true
            }
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Remove translation; returns true when it closes.
pub fn remove_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut RemoveDialog) -> bool {
    ui.label(i.tr("Languages (Ctrl-click for several)"));
    language_select(ui, i, &d.languages, &mut d.chosen, false);
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "Remove") {
        Some(true) => {
            let langs: Vec<String> = d.chosen.iter().cloned().collect();
            match state.remove_translation(&langs) {
                Ok(_) => true,
                Err(e) => {
                    d.error = Some(e);
                    false
                }
            }
        }
        Some(false) => true,
        None => false,
    }
}

/// The translation settings; returns true when it closes.
pub fn settings_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SettingsDialog,
) -> bool {
    ui.strong(i.tr("Translation languages"));
    let source = state.settings.text(tr::SOURCE_SETTING);
    let mut remove = None;
    for l in &d.languages {
        ui.horizontal(|ui| {
            ui.label(language_label(i, l));
            if *l == source {
                ui.weak(i.tr("(source language)"));
            } else if ui.small_button(i.tr("Delete")).clicked() {
                remove = Some(l.clone());
            }
        });
    }
    if let Some(l) = remove {
        d.languages.retain(|x| *x != l);
    }
    if let Some(l) = crate::dictionary_ui::add_language_ui(
        ui,
        i,
        "translation_add_language",
        &d.languages,
        &mut d.add,
    ) {
        d.languages.push(l);
    }
    ui.separator();
    ui.strong(i.tr("Translated page types"));
    ui.horizontal_wrapped(|ui| {
        for t in PageType::ALL {
            let key = t.key().to_string();
            let mut on = !d.excluded_page_types.contains(&key);
            if ui.checkbox(&mut on, i.tr(t.label())).changed() {
                if on {
                    d.excluded_page_types.remove(&key);
                } else {
                    d.excluded_page_types.insert(key);
                }
            }
        }
    });
    ui.separator();
    ui.strong(i.tr("Extent"));
    let extent = extent(state);
    egui::ComboBox::from_id_salt("translation_extent")
        .selected_text(&d.class)
        .show_ui(ui, |ui| {
            for (c, _) in &extent {
                ui.selectable_value(&mut d.class, c.clone(), c);
            }
        });
    egui::ScrollArea::vertical()
        .id_salt("translation_extent_props")
        .max_height(200.0)
        .show(ui, |ui| {
            for (key, name) in extent
                .iter()
                .filter(|(c, _)| *c == d.class)
                .flat_map(|(_, p)| p)
            {
                let full = format!("{}.{key}", d.class);
                let mut on = !d.excluded_properties.contains(&full);
                if ui.checkbox(&mut on, i.tr(name)).changed() {
                    if on {
                        d.excluded_properties.remove(&full);
                    } else {
                        d.excluded_properties.insert(full);
                    }
                }
            }
        });
    crate::backstage::show_error(ui, &d.error);
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_translation_settings(d) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_core::dictionary::Keyword;
    use seized_core::value::{Lang, MlText};

    fn description(s: &AppState, page: seized_core::object::ObjectId) -> MlText {
        s.session()
            .unwrap()
            .doc
            .get(page)
            .and_then(|o| o.get("page_description"))
            .and_then(Value::as_ml)
            .cloned()
            .unwrap_or_default()
    }

    #[test]
    fn test_input_and_the_dictionary_button() {
        // TRN-026 AC: an existing keyword shows its text in every translation language.
        // TRN-028 AC: a translation typed for an unknown word is added as a keyword.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(tr::SOURCE_SETTING, Value::Text("en".into()))
            .unwrap();
        s.set_setting(tr::LANGUAGES_SETTING, Value::Text("en,fr,de".into()))
            .unwrap();
        s.create_dictionary(&tmp.path().join("d.sdict")).unwrap();
        s.edit_dictionary(|f| f.add_language("fr")).unwrap();
        s.edit_dictionary(|f| f.add_language("de")).unwrap();
        let mut typed = MlText::single(Lang::new("en"), "Tacho");
        typed.set(Lang::new("fr"), "Tachymètre");
        typed.set(Lang::new("de"), "Tacho");
        assert!(s.add_keyword_from(&typed, &[], &Lang::new("en")).unwrap());
        assert!(
            !s.add_keyword_from(&typed, &[], &Lang::new("en")).unwrap(),
            "exists"
        );
        let rows = s.test_translation("Tacho").unwrap();
        assert_eq!(
            rows,
            [
                ("fr".to_string(), "Tachymètre".to_string()),
                ("de".to_string(), "Tacho".to_string())
            ]
        );
        assert!(
            s.test_translation("Fan")
                .unwrap()
                .iter()
                .all(|(_, t)| t.is_empty())
        );
        // TRN-017, TRN-026: with translate on input, a typed page description is translated.
        s.set_setting(tr::ON_INPUT_SETTING, Value::Bool(true))
            .unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "Tacho", "", "")
            .unwrap();
        assert_eq!(
            description(&s, page).get_exact(&Lang::new("fr")),
            Some("Tachymètre")
        );
        // CON-030: the connection colour table's names are translated with the dictionary.
        let mut colors = vec![seized_core::connection_data::ColorEntry {
            code: "TC".into(),
            name: MlText::single(Lang::new("en"), "Tacho"),
            display: 0,
        }];
        assert_eq!(s.translate_color_names(&mut colors).unwrap(), 1);
        assert_eq!(
            colors[0].name.get_exact(&Lang::new("fr")),
            Some("Tachymètre")
        );
    }

    #[test]
    fn pdf_output_languages() {
        // PAGE-045: a PDF scheme's output languages replace the display languages.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(tr::DISPLAY_LANGUAGES_SETTING, Value::Text("en".into()))
            .unwrap();
        assert_eq!(s.output_languages("").languages, [Lang::new("en")]);
        assert_eq!(
            s.output_languages("de, fr").languages,
            [Lang::new("de"), Lang::new("fr")]
        );
        let scheme = crate::pdf_ui::PdfScheme {
            languages: "de".into(),
            ..Default::default()
        };
        assert_eq!(
            crate::pdf_ui::PdfScheme::from_values(&scheme.to_values()).languages,
            "de"
        );
        // PAGE-047: the texts in the PDF name the bookmarks' page types, in the first output
        // language that has a text, else in the first the text has.
        let term = PageType::SchematicMultiLine.label();
        let mut names = MlText::single(Lang::new("fr"), "Schéma");
        names.set(Lang::new("de"), "Stromlaufplan");
        let scheme = crate::pdf_ui::PdfScheme {
            texts: [(term.to_string(), names)].into_iter().collect(),
            ..scheme
        };
        let back = crate::pdf_ui::PdfScheme::from_values(&scheme.to_values());
        assert_eq!(back.texts, scheme.texts);
        assert_eq!(
            back.text_of(term, &[Lang::new("de")]).as_deref(),
            Some("Stromlaufplan")
        );
        // Without the output language: the first language the text has, in language order.
        assert_eq!(
            back.text_of(term, &[Lang::new("it")]).as_deref(),
            Some("Stromlaufplan")
        );
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let langs = s.output_languages("de");
        let prepared = s.prepare_output_in(&[page], true, &langs, &back).unwrap();
        assert_eq!(prepared[0].bookmark[0], "Stromlaufplan");
    }

    #[test]
    fn pop_up_menu_translation_items() {
        // TRN-016 AC: Remove translation returns a translated value to language-neutral;
        // Multilingual input stores typed translations.
        use crate::property_panel::{GridDoc, TextAction};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(tr::SOURCE_SETTING, Value::Text("en".into()))
            .unwrap();
        s.set_setting(tr::LANGUAGES_SETTING, Value::Text("en,fr".into()))
            .unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "Motor", "", "")
            .unwrap();
        s.text_action(
            GridDoc::Project,
            &[page],
            "page_description",
            0,
            TextAction::Input,
        )
        .unwrap();
        let Some(Dialog::Multilingual(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.content.set(Lang::new("fr"), "Moteur");
        s.store_multilingual_value(&d).unwrap();
        assert_eq!(description(&s, page).0.len(), 2);
        s.text_action(
            GridDoc::Project,
            &[page],
            "page_description",
            0,
            TextAction::Remove,
        )
        .unwrap();
        assert_eq!(
            description(&s, page),
            MlText::single(Lang::new("en"), "Motor")
        );
    }

    #[test]
    fn pages_show_the_display_languages() {
        // TRN-018 AC (T6.18): a project in DE/EN switches its display language; a text
        // lacking the display language shows the info text.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let mut both = MlText::single(Lang::new("de"), "Motor ein");
        both.set(Lang::new("en"), "Motor on");
        let mut en_fr = MlText::single(Lang::new("en"), "Pump");
        en_fr.set(Lang::new("fr"), "Pompe");
        let mut ids = Vec::new();
        for (n, t) in [both, en_fr].into_iter().enumerate() {
            let (id, c) = seized_core::text::new_text(
                page,
                seized_geom::Point::new(20.0, 20.0 + 20.0 * n as f64),
                [(seized_core::text::CONTENT_KEY, Value::MlText(t))],
            );
            s.commit_on_page(page, "text".into(), vec![c]).unwrap();
            ids.push(id);
        }
        let shown = |s: &AppState, id| {
            s.page_content(page)
                .unwrap()
                .items
                .iter()
                .find(|it| it.id == id)
                .and_then(|it| it.text.as_ref())
                .map(|t| t.lines.join("|"))
                .unwrap_or_default()
        };
        s.set_setting(tr::DISPLAY_LANGUAGES_SETTING, Value::Text("de".into()))
            .unwrap();
        assert_eq!(shown(&s, ids[0]), "Motor ein");
        s.set_setting(tr::DISPLAY_LANGUAGES_SETTING, Value::Text("en".into()))
            .unwrap();
        assert_eq!(shown(&s, ids[0]), "Motor on");
        s.set_setting(tr::DISPLAY_LANGUAGES_SETTING, Value::Text("de,en".into()))
            .unwrap();
        assert_eq!(shown(&s, ids[0]), "Motor ein|Motor on");
        s.set_setting(tr::SHOW_MISSING_SETTING, Value::Bool(true))
            .unwrap();
        assert_eq!(shown(&s, ids[1]), "???|Pump");
    }

    #[test]
    fn a_project_is_translated_and_a_language_removed() {
        // TRN-016 AC: a text run through translation becomes language-dependent; TRN-024 AC:
        // report pages are left alone; TRN-029 AC: removing fr leaves no French text and fr
        // leaves the languages.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(tr::SOURCE_SETTING, Value::Text("en".into()))
            .unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "Motor", "", "")
            .unwrap();
        let report = s
            .create_page("2", PageType::Report, "Motor", "", "")
            .unwrap();
        s.create_dictionary(&tmp.path().join("d.sdict")).unwrap();
        s.edit_dictionary(|f| f.add_language("fr")).unwrap();
        let mut k = Keyword::default();
        k.texts.insert("en".into(), "Motor".into());
        k.texts.insert("fr".into(), "Moteur".into());
        s.save_keyword(&k, "en").unwrap();
        assert!(s.translate(Scope::Project).is_err(), "no target languages");
        reg.execute(
            &mut s,
            "tools.translation_settings",
            &mut ActionContext::new(),
        )
        .unwrap();
        let Some(Dialog::TranslationSettings(mut d)) = s.dialog.take() else {
            panic!()
        };
        d.languages = vec!["en".into(), "fr".into()];
        d.excluded_page_types.insert(PageType::Report.key().into());
        s.apply_translation_settings(&d).unwrap();
        reg.execute(&mut s, "tools.translate", &mut ActionContext::new())
            .unwrap();
        assert!(matches!(s.dialog, Some(Dialog::Translate(_))));
        let n = s.translate(Scope::Project).unwrap();
        assert_eq!(n.texts, 1);
        let fr = Lang::new("fr");
        assert_eq!(description(&s, page).get_exact(&fr), Some("Moteur"));
        assert_eq!(description(&s, report).get_exact(&fr), None);
        reg.execute(
            &mut s,
            "tools.remove_translation",
            &mut ActionContext::new(),
        )
        .unwrap();
        let Some(Dialog::RemoveTranslation(d)) = s.dialog.take() else {
            panic!()
        };
        assert_eq!(d.languages, ["fr"]);
        assert!(s.remove_translation(&["en".into()]).is_err(), "the source");
        s.remove_translation(&["fr".into()]).unwrap();
        assert_eq!(description(&s, page).get_exact(&fr), None);
        assert_eq!(s.translation_languages(), ["en"]);
    }
}
