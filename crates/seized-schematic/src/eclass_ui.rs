//! The ECLASS scheme editor of the parts import (PART-039; ADR-0273): the class structure with
//! the classes chosen from an ECLASS dictionary, the BMEcat data fields, the property
//! assignment and the settings. The dictionary is licensed by ECLASS, so none is delivered: the
//! user loads the files of their own release once, and the program keeps what it needs of them.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use eframe::egui;
use seized_core::bmecat::{self, ClassRow, PatternRole, PropertyRow, Scheme};
use seized_core::eclass::{self, Dictionary};
use seized_core::parts;
use seized_core::props::{Editor, PropertyDef, PropertyRegistry, Slots};
use seized_core::value::Lang;

use crate::i18n::I18n;
use crate::state::AppState;

/// The tabs of the editor.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Classes,
    Fields,
    Properties,
    Settings,
}

impl Tab {
    const ALL: [Tab; 4] = [Tab::Classes, Tab::Fields, Tab::Properties, Tab::Settings];

    fn label(self) -> &'static str {
        match self {
            Tab::Classes => "Class structure",
            Tab::Fields => "BMEcat data fields",
            Tab::Properties => "Property assignment",
            Tab::Settings => "Settings",
        }
    }
}

/// The choice of ECLASS properties: as a tree with blocks (Advanced), or flat (Basic).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PropertyChoice {
    pub flat: bool,
    pub find: String,
    pub chosen: Vec<String>,
}

/// The targets of one property row being put in order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TargetChoice {
    pub row: usize,
    pub find: String,
    /// The slots added of an indexed property.
    pub from: u16,
    pub to: u16,
}

/// The editor: the scheme as edited, stored with Save.
#[derive(Debug, Clone, PartialEq)]
pub struct EclassEdit {
    pub name: String,
    pub scheme: Scheme,
    pub tab: Tab,
    pub dictionary: Rc<Dictionary>,
    /// The filter of the class choice while it is open.
    pub class_find: Option<String>,
    pub properties: Option<PropertyChoice>,
    pub targets: Option<TargetChoice>,
    pub message: Option<String>,
    pub error: Option<String>,
}

impl AppState {
    fn eclass_file(&self) -> PathBuf {
        self.config.root.join("eclass-dictionary.json")
    }

    /// The ECLASS dictionary loaded on this computer, empty without.
    pub fn eclass_dictionary(&self) -> Result<Dictionary, String> {
        let file = self.eclass_file();
        match std::fs::read(&file) {
            Ok(b) => serde_json::from_slice(&b).map_err(|e| format!("{}: {e}", file.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Dictionary::default()),
            Err(e) => Err(format!("{}: {e}", file.display())),
        }
    }

    /// Adds dictionary files `files` to `d` and keeps the result. Returns what they held.
    pub fn load_eclass_dictionary(
        &self,
        d: &mut Rc<Dictionary>,
        files: &[PathBuf],
    ) -> Result<Dictionary, String> {
        let mut read = Dictionary::default();
        for f in files {
            read.merge(seized_io::eclass::read_file(f)?);
        }
        let mut all = d.as_ref().clone();
        all.merge(read.clone());
        let json = serde_json::to_vec(&all).map_err(|e| e.to_string())?;
        write_whole(&self.eclass_file(), &json)?;
        *d = Rc::new(all);
        Ok(read)
    }

    /// Opens the editor on ECLASS scheme `name`; Default is edited as a new one.
    pub fn edit_eclass(&self, name: &str) -> EclassEdit {
        let (dictionary, error) = match self.eclass_dictionary() {
            Ok(d) => (d, None),
            Err(e) => (Dictionary::default(), Some(e)),
        };
        EclassEdit {
            name: if name.is_empty() {
                "New".into()
            } else {
                name.into()
            },
            scheme: self.eclass_scheme(name),
            tab: Tab::default(),
            dictionary: Rc::new(dictionary),
            class_find: None,
            properties: None,
            targets: None,
            message: None,
            error,
        }
    }
}

/// Writes `file` beside itself first, so that a failure leaves the old one.
fn write_whole(file: &Path, bytes: &[u8]) -> Result<(), String> {
    let named = |e: std::io::Error| format!("{}: {e}", file.display());
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(named)?;
    }
    let new = file.with_extension("new");
    std::fs::write(&new, bytes).map_err(named)?;
    std::fs::rename(&new, file).map_err(named)
}

impl EclassEdit {
    /// Adds class `number` with its name and the default classification.
    pub fn add_class(&mut self, number: &str, lang: &Lang) {
        if self.scheme.classes.iter().any(|c| c.id == number) {
            return;
        }
        let name = self
            .dictionary
            .classes
            .get(number)
            .map(|c| eclass::text(&c.name, lang).to_string())
            .unwrap_or_default();
        self.scheme.classes.push(ClassRow::new(number, &name));
    }

    /// Removes class `row` and the property rows only it has.
    pub fn remove_class(&mut self, row: usize) {
        let all: Vec<&str> = self.scheme.classes.iter().map(|c| c.id.as_str()).collect();
        let Some(gone) = all.get(row) else { return };
        let own = self.dictionary.only_of(gone, &all);
        self.scheme.properties.retain(|p| {
            let first = p.eclass.split('/').next().unwrap_or_default();
            !own.iter().any(|o| o == eclass::code(first))
        });
        self.scheme.classes.remove(row);
    }

    /// The properties of the scheme's classes.
    fn roots(&self) -> Vec<String> {
        self.dictionary
            .properties_of(self.scheme.classes.iter().map(|c| c.id.as_str()))
    }

    /// The names of property `path` in `lang`, its codes where the dictionary has none.
    fn title(&self, path: &str, lang: &Lang) -> String {
        path.split('/')
            .map(|p| {
                let code = eclass::code(p);
                let name = self.dictionary.properties.get(code);
                match name.map(|p| eclass::text(&p.name, lang)) {
                    Some(n) if !n.is_empty() => n,
                    _ => p,
                }
            })
            .collect::<Vec<_>>()
            .join(" / ")
    }
}

/// The part properties an import may write, by name; user-defined ones with `own`.
fn targets(reg: &PropertyRegistry, own: bool) -> Vec<&PropertyDef> {
    let mut out: Vec<&PropertyDef> = reg
        .listed(parts::CLASS)
        .filter(|d| !d.read_only && (own || !bmecat::is_user_defined(&d.key)))
        .collect();
    out.sort_by(|a, b| a.name.cmp(&b.name).then(a.key.cmp(&b.key)));
    out
}

/// What target `key` is called: the property's name, with its slot.
fn target_name(reg: &PropertyRegistry, i: &I18n, key: &str) -> String {
    let name = |k: &str| reg.get(parts::CLASS, k).map(|d| i.tr(&d.name).to_string());
    name(key)
        .or_else(|| {
            let (k, slot) = key.rsplit_once('-')?;
            Some(format!("{} {slot}", name(k)?))
        })
        .unwrap_or_else(|| key.to_string())
}

/// Whether `d` is called something with `find`.
fn is_called(d: &PropertyDef, i: &I18n, find: &str) -> bool {
    let find = find.trim().to_lowercase();
    i.tr(&d.name).to_lowercase().contains(&find) || d.key.contains(&find)
}

/// A property field: its name, opening a list with a filter. Returns whether it changed.
fn property_field(
    ui: &mut egui::Ui,
    i: &I18n,
    salt: impl egui::AsIdSalt,
    reg: &PropertyRegistry,
    key: &mut String,
) -> bool {
    let id = ui.scope_id().with(salt);
    let before = key.clone();
    egui::ComboBox::from_id_salt(id)
        .width(220.0)
        .height(320.0)
        .selected_text(if key.is_empty() {
            i.tr("None").to_string()
        } else {
            target_name(reg, i, key)
        })
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            let mut find: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
            ui.add(egui::TextEdit::singleline(&mut find).hint_text(i.tr("Filter")));
            if ui.selectable_label(key.is_empty(), i.tr("None")).clicked() {
                key.clear();
                ui.close();
            }
            for d in targets(reg, false)
                .into_iter()
                .filter(|d| is_called(d, i, &find))
            {
                // An indexed property is one slot of it, the first unless typed otherwise.
                let own = match d.slots {
                    Slots::Single => d.key.clone(),
                    _ => format!("{}-1", d.key),
                };
                let shown = ui
                    .selectable_label(*key == own, i.tr(&d.name))
                    .on_hover_text(&d.key);
                if shown.clicked() {
                    *key = own;
                    ui.close();
                }
            }
            ui.data_mut(|d| d.insert_temp(id, find));
        });
    *key != before
}

/// One of the values of choice property `key`, by name.
fn group_field(
    ui: &mut egui::Ui,
    i: &I18n,
    salt: impl egui::AsIdSalt,
    reg: &PropertyRegistry,
    property: &str,
    value: &mut String,
) {
    let choices = match reg.get(parts::CLASS, property).map(|d| &d.editor) {
        Some(Editor::Choice(c)) => &c[..],
        _ => &[],
    };
    let shown = choices
        .iter()
        .find(|(v, _)| v.as_text() == Some(value))
        .map_or(value.as_str(), |(_, n)| i.tr(n))
        .to_string();
    egui::ComboBox::from_id_salt(salt)
        .width(150.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            for (v, name) in choices {
                let Some(v) = v.as_text() else { continue };
                ui.selectable_value(value, v.to_string(), i.tr(name));
            }
        });
}

/// The editor's window; false once closed. A stored scheme's name comes back in `stored`.
pub fn window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    e: &mut EclassEdit,
    stored: &mut String,
) -> bool {
    let reg = match state.parts_database() {
        Ok(db) => db.session.registry.clone(),
        Err(err) => {
            e.error = Some(err);
            PropertyRegistry::standard()
        }
    };
    let mut keep = true;
    egui::Window::new(i.tr("ECLASS scheme"))
        .default_size([820.0, 520.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut e.name).labelled_by(l.id);
            });
            ui.horizontal(|ui| {
                for t in Tab::ALL {
                    ui.selectable_value(&mut e.tab, t, i.tr(t.label()));
                }
            });
            ui.separator();
            egui::ScrollArea::both()
                .max_height(360.0)
                .auto_shrink([false, false])
                .show(ui, |ui| match e.tab {
                    Tab::Classes => classes_tab(state, ui, i, &reg, e),
                    Tab::Fields => fields_tab(ui, i, &reg, e),
                    Tab::Properties => properties_tab(ui, i, &reg, &state.lang, e),
                    Tab::Settings => settings_tab(ui, i, e),
                });
            if let Some(m) = &e.message {
                ui.label(m);
            }
            if let Some(err) = &e.error {
                ui.colored_label(ui.visuals().error_fg_color, err);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button(i.tr("Save")).clicked() {
                    let name = e.name.trim().to_string();
                    let done = e
                        .scheme
                        .check()
                        .and_then(|()| state.save_eclass(&name, &e.scheme));
                    match done {
                        Ok(()) => {
                            *stored = name;
                            keep = false;
                        }
                        Err(err) => e.error = Some(err),
                    }
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    keep = false;
                }
            });
        });
    class_choice(ctx, i, &state.lang, e);
    property_choice(ctx, i, &state.lang, e);
    target_choice(ctx, i, &reg, &state.lang, e);
    keep
}

/// Class structure: where the class number's four levels go, and the classes with the product
/// groups their parts get.
fn classes_tab(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    reg: &PropertyRegistry,
    e: &mut EclassEdit,
) {
    egui::Grid::new("eclass_levels")
        .num_columns(2)
        .show(ui, |ui| {
            let levels = [
                "ECLASS segment",
                "ECLASS main group",
                "ECLASS group",
                "ECLASS subgroup",
            ];
            for (name, key) in levels.into_iter().zip(&mut e.scheme.class_fields) {
                ui.label(i.tr(name));
                property_field(ui, i, name, reg, key);
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        let none = e.dictionary.classes.is_empty();
        if ui
            .add_enabled(!none, egui::Button::new(i.tr("New class…")))
            .on_disabled_hover_text(i.tr("Load the files of your ECLASS release first"))
            .clicked()
        {
            e.class_find = Some(String::new());
        }
        let import = ui
            .button(i.tr("Import classes…"))
            .on_hover_text(i.tr("Adds the application classes of an ECLASS file"))
            .clicked();
        let load = ui
            .button(i.tr("Load dictionary…"))
            .on_hover_text(i.tr("ECLASS files, XML or CSV, to choose classes and properties from"))
            .clicked();
        if import || load {
            let start = state.projects_dir.clone();
            let files = state
                .picker
                .open_files(&start, crate::picker::FileKind::EclassDictionary);
            if files.is_empty() {
                return;
            }
            match state.load_eclass_dictionary(&mut e.dictionary, &files) {
                Ok(read) => {
                    e.error = None;
                    e.message = Some(format!(
                        "{} {}, {} {}",
                        read.classes.len(),
                        i.tr("classes"),
                        read.properties.len(),
                        i.tr("properties")
                    ));
                    if import {
                        for (n, _) in read.application_classes("") {
                            e.add_class(n, &state.lang);
                        }
                    }
                }
                Err(err) => e.error = Some(err),
            }
        }
    });
    let mut gone = None;
    egui::Grid::new("eclass_classes")
        .num_columns(6)
        .striped(true)
        .show(ui, |ui| {
            for title in [
                "Class ID",
                "Class name",
                "Generic product group",
                "Product group",
                "Product subgroup",
            ] {
                ui.strong(i.tr(title));
            }
            ui.end_row();
            for (k, c) in e.scheme.classes.iter_mut().enumerate() {
                ui.label(&c.id);
                ui.label(&c.name);
                for (column, (key, value)) in [
                    (parts::GENERIC_GROUP_KEY, &mut c.generic),
                    (parts::GROUP_KEY, &mut c.group),
                    (parts::SUBGROUP_KEY, &mut c.subgroup),
                ]
                .into_iter()
                .enumerate()
                {
                    group_field(ui, i, ("eclass_group", k, column), reg, key, value);
                }
                if ui
                    .small_button(i.tr("Delete"))
                    .on_hover_text(i.tr("Deletes the class and the properties only it has"))
                    .clicked()
                {
                    gone = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = gone {
        e.remove_class(k);
    }
}

fn fields_tab(ui: &mut egui::Ui, i: &I18n, reg: &PropertyRegistry, e: &mut EclassEdit) {
    egui::Grid::new("eclass_fields")
        .num_columns(2)
        .striped(true)
        .show(ui, |ui| {
            for (field, key) in &mut e.scheme.fields {
                ui.label(field.as_str());
                property_field(ui, i, field.as_str(), reg, key);
                ui.end_row();
            }
        });
}

fn properties_tab(
    ui: &mut egui::Ui,
    i: &I18n,
    reg: &PropertyRegistry,
    lang: &Lang,
    e: &mut EclassEdit,
) {
    if ui
        .add_enabled(
            !e.scheme.classes.is_empty(),
            egui::Button::new(i.tr("New property…")),
        )
        .on_disabled_hover_text(i.tr("Choose the classes first"))
        .clicked()
    {
        e.properties = Some(PropertyChoice::default());
    }
    let titles: Vec<String> = e
        .scheme
        .properties
        .iter()
        .map(|p| e.title(&p.eclass, lang))
        .collect();
    let own: Vec<(String, String)> = e
        .scheme
        .properties
        .iter()
        .map(|p| p.eclass.clone())
        .chain(e.dictionary.find(&e.roots(), ""))
        .fold(Vec::new(), |mut all: Vec<String>, p| {
            if !all.contains(&p) {
                all.push(p);
            }
            all
        })
        .into_iter()
        .map(|p| (e.title(&p, lang), p))
        .collect();
    let mut gone = None;
    egui::Grid::new("eclass_properties")
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            for title in ["ECLASS property", "Part properties", "Condition"] {
                ui.strong(i.tr(title));
            }
            ui.end_row();
            for (k, (p, title)) in e.scheme.properties.iter_mut().zip(&titles).enumerate() {
                ui.label(title).on_hover_text(&p.eclass);
                let to: Vec<String> = p.targets.iter().map(|t| target_name(reg, i, t)).collect();
                let to = match to.len() {
                    0 => "…".to_string(),
                    1..=3 => to.join(", "),
                    n => format!("{}, … {} ({n})", to[0], to[n - 1]),
                };
                if ui.button(to).clicked() {
                    e.targets = Some(TargetChoice {
                        row: k,
                        from: 1,
                        to: 1,
                        ..Default::default()
                    });
                }
                ui.horizontal(|ui| condition_field(ui, i, k, p, &own));
                if ui.small_button(i.tr("Delete")).clicked() {
                    gone = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = gone {
        e.scheme.properties.remove(k);
        e.targets = None;
    }
}

/// The condition of row `p`: another property and the value it must have.
fn condition_field(
    ui: &mut egui::Ui,
    i: &I18n,
    row: usize,
    p: &mut PropertyRow,
    own: &[(String, String)],
) {
    let shown = match &p.condition {
        None => i.tr("None").to_string(),
        Some((other, _)) => own
            .iter()
            .find(|(_, k)| k == other)
            .map_or(other.clone(), |(n, _)| n.clone()),
    };
    egui::ComboBox::from_id_salt(("eclass_condition", row))
        .width(160.0)
        .selected_text(shown)
        .show_ui(ui, |ui| {
            if ui
                .selectable_label(p.condition.is_none(), i.tr("None"))
                .clicked()
            {
                p.condition = None;
            }
            for (name, key) in own.iter().filter(|(_, k)| *k != p.eclass) {
                let on = p.condition.as_ref().is_some_and(|(o, _)| o == key);
                if ui.selectable_label(on, name).on_hover_text(key).clicked() {
                    let value = p.condition.take().map(|(_, v)| v).unwrap_or_default();
                    p.condition = Some((key.clone(), value));
                }
            }
        });
    if let Some((_, value)) = &mut p.condition {
        ui.label("=");
        ui.add(egui::TextEdit::singleline(value).desired_width(90.0));
    }
}

fn settings_tab(ui: &mut egui::Ui, i: &I18n, e: &mut EclassEdit) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Manufacturer prefix"));
        ui.add(egui::TextEdit::singleline(&mut e.scheme.prefix).desired_width(80.0))
            .labelled_by(l.id)
            .on_hover_text(i.tr(
                "Put before part numbers and pattern names; three characters suit most portals",
            ));
    });
    ui.checkbox(
        &mut e.scheme.connection_patterns,
        i.tr("Generate connection point patterns"),
    );
    ui.checkbox(
        &mut e.scheme.drilling_patterns,
        i.tr("Generate drilling patterns"),
    );
    if !(e.scheme.connection_patterns || e.scheme.drilling_patterns) {
        return;
    }
    ui.label(i.tr("Read from the ECLASS properties, by name or code, separated by semicolons"));
    egui::Grid::new("eclass_roles")
        .num_columns(2)
        .show(ui, |ui| {
            for r in PatternRole::ALL {
                let l = ui.label(i.tr(r.label()));
                let mut names = e.scheme.names_of(r).join("; ");
                if ui
                    .add(egui::TextEdit::singleline(&mut names).desired_width(380.0))
                    .labelled_by(l.id)
                    .changed()
                {
                    // As typed, so that a separator can be typed; matching trims the names.
                    let names: Vec<String> = names.split("; ").map(str::to_string).collect();
                    e.scheme.pattern_names.insert(r, names);
                }
                ui.end_row();
            }
        });
}

/// New class: the application classes of the dictionary.
fn class_choice(ctx: &egui::Context, i: &I18n, lang: &Lang, e: &mut EclassEdit) {
    let Some(mut find) = e.class_find.take() else {
        return;
    };
    let mut open = true;
    let mut chosen = None;
    egui::Window::new(i.tr("Application classes"))
        .open(&mut open)
        .default_size([460.0, 400.0])
        .show(ctx, |ui| {
            let l = ui.label(i.tr("Filter"));
            ui.text_edit_singleline(&mut find).labelled_by(l.id);
            let d = e.dictionary.clone();
            let found = d.application_classes(&find);
            let height = ui.text_style_height(&egui::TextStyle::Button);
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show_rows(ui, height, found.len(), |ui, rows| {
                    for (number, class) in &found[rows] {
                        let on = e.scheme.classes.iter().any(|c| c.id == **number);
                        let text = format!("{number} {}", eclass::text(&class.name, lang));
                        if ui.selectable_label(on, text).clicked() {
                            chosen = Some((number.to_string(), on));
                        }
                    }
                });
        });
    match chosen {
        Some((number, true)) => {
            if let Some(k) = e.scheme.classes.iter().position(|c| c.id == number) {
                e.remove_class(k);
            }
        }
        Some((number, false)) => e.add_class(&number, lang),
        None => {}
    }
    if open {
        e.class_find = Some(find);
    }
}

/// New property: those of the scheme's classes, as a tree or flat.
fn property_choice(ctx: &egui::Context, i: &I18n, lang: &Lang, e: &mut EclassEdit) {
    let Some(mut c) = e.properties.take() else {
        return;
    };
    let mut keep = true;
    let mut open = true;
    egui::Window::new(i.tr("ECLASS properties"))
        .open(&mut open)
        .default_size([520.0, 440.0])
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(i.tr("ECLASS type"));
                ui.selectable_value(&mut c.flat, false, i.tr("Advanced"));
                ui.selectable_value(&mut c.flat, true, i.tr("Basic"));
                let l = ui.label(i.tr("Filter"));
                ui.text_edit_singleline(&mut c.find).labelled_by(l.id);
            });
            let d = e.dictionary.clone();
            let roots = e.roots();
            if roots.is_empty() {
                ui.label(i.tr("The dictionary has no properties of these classes"));
            }
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if c.flat {
                        let plain = roots
                            .iter()
                            .filter(|p| d.inside(p).is_empty() && d.matches(p, &c.find));
                        for p in plain {
                            property_check(ui, e, lang, p, p, &mut c.chosen);
                        }
                    } else if c.find.trim().is_empty() {
                        for p in &roots {
                            property_node(ui, e, lang, p, &mut c.chosen);
                        }
                    } else {
                        for path in d.find(&roots, &c.find) {
                            let last = path.rsplit('/').next().unwrap_or_default();
                            if d.inside(last).is_empty() {
                                property_check(ui, e, lang, &path, &path, &mut c.chosen);
                            }
                        }
                    }
                });
            if let Some(ok) = crate::app::ok_cancel(ui, i, "OK") {
                keep = false;
                if ok {
                    for p in std::mem::take(&mut c.chosen) {
                        e.scheme.properties.push(PropertyRow {
                            eclass: p,
                            targets: Vec::new(),
                            condition: None,
                        });
                    }
                }
            }
        });
    if keep && open {
        e.properties = Some(c);
    }
}

/// Property `path` in the tree: a block with what is in it, or a check box.
fn property_node(
    ui: &mut egui::Ui,
    e: &EclassEdit,
    lang: &Lang,
    path: &str,
    chosen: &mut Vec<String>,
) {
    let last = path.rsplit('/').next().unwrap_or_default();
    let inside = e.dictionary.inside(last);
    if inside.is_empty() {
        property_check(ui, e, lang, path, last, chosen);
        return;
    }
    egui::CollapsingHeader::new(e.title(last, lang))
        .id_salt(path)
        .show(ui, |ui| {
            for p in inside {
                property_node(ui, e, lang, &format!("{path}/{p}"), chosen);
            }
        });
}

/// The check box of property `path`, titled by `shown`, all or the end of the path.
fn property_check(
    ui: &mut egui::Ui,
    e: &EclassEdit,
    lang: &Lang,
    path: &str,
    shown: &str,
    chosen: &mut Vec<String>,
) {
    let code = path.rsplit('/').next().unwrap_or_default();
    let mut on = chosen.iter().any(|c| c == path);
    let r = ui.checkbox(&mut on, e.title(shown, lang));
    let meaning = e.dictionary.properties.get(code);
    let r = r.on_hover_text(match meaning.map(|p| eclass::text(&p.definition, lang)) {
        Some(t) if !t.is_empty() => format!("{path}\n{t}"),
        _ => path.to_string(),
    });
    if r.changed() {
        if on {
            chosen.push(path.to_string());
        } else {
            chosen.retain(|c| c != path);
        }
    }
}

/// The part properties of one ECLASS property, in the order its values fill them.
fn target_choice(
    ctx: &egui::Context,
    i: &I18n,
    reg: &PropertyRegistry,
    lang: &Lang,
    e: &mut EclassEdit,
) {
    let Some(mut c) = e.targets.take() else {
        return;
    };
    let Some(path) = e.scheme.properties.get(c.row).map(|p| p.eclass.clone()) else {
        return;
    };
    let title = e.title(&path, lang);
    let row = &mut e.scheme.properties[c.row];
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Assign part properties"))
        .open(&mut open)
        .default_size([620.0, 420.0])
        .show(ctx, |ui| {
            ui.label(title);
            ui.label(i.tr("Several values fill the assigned properties from top to bottom"));
            ui.columns(2, |cols| {
                let ui = &mut cols[0];
                ui.strong(i.tr("Available"));
                let l = ui.label(i.tr("Filter"));
                ui.text_edit_singleline(&mut c.find).labelled_by(l.id);
                ui.horizontal(|ui| {
                    ui.label(i.tr("Index from"));
                    ui.add(egui::DragValue::new(&mut c.from).range(1..=u16::MAX));
                    ui.label(i.tr("to"));
                    ui.add(egui::DragValue::new(&mut c.to).range(1..=u16::MAX));
                });
                egui::ScrollArea::vertical()
                    .id_salt("eclass_available")
                    .max_height(260.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        for d in targets(reg, true)
                            .into_iter()
                            .filter(|d| is_called(d, i, &c.find))
                        {
                            let r = ui
                                .selectable_label(false, i.tr(&d.name))
                                .on_hover_text(&d.key);
                            if r.clicked() {
                                add_targets(&mut row.targets, d, c.from, c.to);
                            }
                        }
                    });
                let ui = &mut cols[1];
                ui.strong(i.tr("Assigned"));
                egui::ScrollArea::vertical()
                    .id_salt("eclass_assigned")
                    .max_height(320.0)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut act = None;
                        let n = row.targets.len();
                        for (k, t) in row.targets.iter().enumerate() {
                            ui.horizontal(|ui| {
                                ui.label(target_name(reg, i, t)).on_hover_text(t);
                                for (on, text, hint, to) in [
                                    (k > 0, "⏶", "Move up", k.wrapping_sub(1)),
                                    (k + 1 < n, "⏷", "Move down", k + 1),
                                ] {
                                    if ui
                                        .add_enabled(on, egui::Button::new(text).small())
                                        .on_hover_text(i.tr(hint))
                                        .clicked()
                                    {
                                        act = Some((k, Some(to)));
                                    }
                                }
                                if ui.small_button(i.tr("Remove")).clicked() {
                                    act = Some((k, None));
                                }
                            });
                        }
                        match act {
                            Some((k, Some(to))) => row.targets.swap(k, to),
                            Some((k, None)) => {
                                row.targets.remove(k);
                            }
                            None => {}
                        }
                    });
            });
            close = ui.button(i.tr("Close")).clicked();
        });
    if open && !close {
        e.targets = Some(c);
    }
}

/// Assigns `d`, of an indexed property slots `from` to `to`. A user-defined property stands
/// alone: it takes the place of the others, and any other takes its place.
fn add_targets(all: &mut Vec<String>, d: &PropertyDef, from: u16, to: u16) {
    if bmecat::is_user_defined(&d.key) {
        *all = vec![d.key.clone()];
        return;
    }
    all.retain(|t| !bmecat::is_user_defined(t));
    let new: Vec<String> = match d.slots {
        Slots::Single => vec![d.key.clone()],
        _ => (from..=to.max(from))
            .filter(|s| d.slots.accepts(*s))
            // Open properties end nowhere; no catalog repeats a value more often.
            .take(1000)
            .map(|s| format!("{}-{s}", d.key))
            .collect(),
    };
    for t in new {
        if !all.contains(&t) {
            all.push(t);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    /// An editor with two classes that share a property.
    fn editor(s: &AppState) -> EclassEdit {
        use seized_core::eclass::{Class, Property};
        use seized_core::value::MlText;
        let en = |t: &str| MlText::single(Lang::new("en"), t);
        let mut d = Dictionary::default();
        for (n, name, properties) in [
            ("27371001", "Contactor", vec!["AAA001", "AAB001"]),
            ("27371601", "Relay", vec!["AAA001"]),
        ] {
            d.classes.insert(
                n.into(),
                Class {
                    name: en(name),
                    properties: properties.into_iter().map(String::from).collect(),
                },
            );
        }
        for (k, name, block) in [
            ("AAA001", "Rated voltage", None),
            ("AAB001", "Connection", Some("BLK001")),
            ("AAB002", "Connection identifier", None),
        ] {
            d.properties.insert(
                k.into(),
                Property {
                    name: en(name),
                    definition: MlText::default(),
                    block: block.map(String::from),
                },
            );
        }
        d.blocks.insert("BLK001".into(), vec!["AAB002".into()]);
        let mut e = s.edit_eclass("");
        e.dictionary = Rc::new(d);
        e
    }

    #[test]
    fn a_class_leaves_with_the_properties_only_it_has() {
        // PART-039: Delete removes the class and its characteristics.
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        let mut e = editor(&s);
        let lang = Lang::new("en");
        for n in ["27371001", "27371601", "27371001"] {
            e.add_class(n, &lang);
        }
        assert_eq!(e.scheme.classes.len(), 2);
        assert_eq!(e.scheme.classes[0].name, "Contactor");
        for p in ["AAA001", "AAB001/AAB002"] {
            e.scheme.properties.push(PropertyRow {
                eclass: p.into(),
                targets: Vec::new(),
                condition: None,
            });
        }
        assert_eq!(
            e.title("AAB001/AAB002", &lang),
            "Connection / Connection identifier"
        );
        e.remove_class(0);
        assert_eq!(e.scheme.classes.len(), 1);
        let left: Vec<&str> = e
            .scheme
            .properties
            .iter()
            .map(|p| p.eclass.as_str())
            .collect();
        assert_eq!(left, ["AAA001"]);
    }

    #[test]
    fn a_range_of_slots_is_assigned_in_order_and_an_own_property_stands_alone() {
        let reg = PropertyRegistry::standard();
        let def = |k: &str| reg.get(parts::CLASS, k).unwrap();
        let mut t = Vec::new();
        add_targets(&mut t, def("part.attributes"), 10, 12);
        assert_eq!(
            t,
            [
                "part.attributes-10",
                "part.attributes-11",
                "part.attributes-12"
            ]
        );
        add_targets(&mut t, def("part.attributes"), 12, 12);
        assert_eq!(t.len(), 3, "once each");
        let own = PropertyDef::new("Acme.Color", "Color", seized_core::value::ValueType::Text);
        add_targets(&mut t, &own, 1, 1);
        assert_eq!(t, ["Acme.Color"]);
        add_targets(&mut t, def("part.type_number"), 1, 1);
        assert_eq!(t, ["part.type_number"]);
    }

    #[test]
    fn a_loaded_dictionary_is_kept_and_a_wrong_file_changes_nothing() {
        let tmp = tempfile::tempdir().unwrap();
        let s = test_state(tmp.path());
        let mut d = Rc::new(Dictionary::default());
        let wrong = tmp.path().join("wrong.csv");
        std::fs::write(&wrong, "a;b\n1;2\n").unwrap();
        assert!(s.load_eclass_dictionary(&mut d, &[wrong]).is_err());
        assert!(s.eclass_dictionary().unwrap().classes.is_empty());
        let right = tmp.path().join("classes.csv");
        std::fs::write(
            &right,
            "Supplier;IdCC;Identifier;VersionNumber;CodedName;PreferredName;Definition;\
             ISOLanguageCode;IrdiCC\n\
             0173-1;AFZ769012;AFZ769;012;27371001;Contactor;;en;0173-1#01-AFZ769#012\n",
        )
        .unwrap();
        s.load_eclass_dictionary(&mut d, &[right]).unwrap();
        assert!(!d.classes.is_empty());
        assert_eq!(s.eclass_dictionary().unwrap(), *d);
    }

    #[test]
    fn every_tab_and_choice_draws() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("A")).unwrap();
        let mut e = editor(&s);
        e.add_class("27371001", &Lang::new("en"));
        e.scheme.connection_patterns = true;
        e.scheme.properties.push(PropertyRow {
            eclass: "AAB001/AAB002".into(),
            targets: vec!["part.attributes-10".into()],
            condition: Some(("AAA001".into(), "24".into())),
        });
        e.class_find = Some("cont".into());
        e.properties = Some(PropertyChoice::default());
        e.targets = Some(TargetChoice::default());
        let i = s.i18n.clone();
        let ctx = egui::Context::default();
        let mut stored = String::new();
        for tab in Tab::ALL {
            e.tab = tab;
            for find in ["", "ident"] {
                if let Some(p) = &mut e.properties {
                    p.find = find.into();
                }
                let mut out = ctx.run_ui(Default::default(), |ui| {
                    assert!(window(&mut s, ui.ctx(), &i, &mut e, &mut stored));
                });
                out.textures_delta.clear();
            }
        }
        assert_eq!(e.error, None);
    }
}
