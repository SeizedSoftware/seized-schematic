//! Imports into harness 3D documents in the app (T10.56, T10.57; spec HPRJ-043 … HPRJ-046): the
//! wizard every kind of import shares, opened from the document panel's Import section: the
//! source file and an import template; the data selection (separators, rows to ignore, a
//! header row, how many columns and rows) with a preview; the column mapping per field; for
//! bundles both again for their second table; the options, Save as template and Start; and
//! the result.
//! Resolving an imported name's task places its library part, or a rapid prototype, or
//! opens the part navigator.

use std::path::Path;

use eframe::egui;
use seized_core::harness_doc_import::{self as di, Log, Settings, Table, With};
use seized_core::harness_library::ItemType;
use seized_core::harness_wire_import as wi;
use seized_core::units::UnitGroup;

use crate::harness_library_ui::Ask;
use crate::picker::FileKind;
use crate::state::AppState;
use crate::widgets::text_field;

/// The kinds of import (HPRJ-043 … HPRJ-045).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Bundles,
    Names,
    Positions,
    Wires,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Bundles => "Bundles",
            Kind::Names => "Connectable object names",
            Kind::Positions => "Connectable objects",
            Kind::Wires => "Wires",
        }
    }

    /// The fields of the (first) table's column mapping.
    fn fields(self) -> &'static [&'static str] {
        match self {
            Kind::Bundles => &["ID", "X", "Y", "Z"],
            Kind::Names => &["ID", "Part number"],
            Kind::Positions => &[
                "ID",
                "Part number",
                "X",
                "Y",
                "Z",
                "Rot X",
                "Rot Y",
                "Rot Z",
                "Option",
            ],
            Kind::Wires => &wi::FIELDS,
        }
    }

    fn template_extension(self) -> &'static [&'static str] {
        match self {
            Kind::Bundles => &[di::BUNDLE_TEMPLATE],
            Kind::Names => &[di::NAMES_TEMPLATE],
            Kind::Positions => &[di::POSITIONS_TEMPLATE],
            Kind::Wires => &[di::WIRES_TEMPLATE],
        }
    }

    /// Settings mapping each field to its column in order.
    pub fn defaults(self) -> Settings {
        let map = |fs: &[&str]| {
            fs.iter()
                .enumerate()
                .map(|(k, f)| (f.to_string(), k))
                .collect()
        };
        Settings {
            mapping: map(self.fields()),
            second_table: (self == Kind::Bundles).then(Table::default),
            second_mapping: if self == Kind::Bundles {
                map(&["ID", "Color", "Starting point"])
            } else {
                Default::default()
            },
            list_separator: (self == Kind::Bundles).then_some(','),
            update_changed: true,
            update_existing: matches!(self, Kind::Positions | Kind::Wires),
            ..Settings::default()
        }
    }
}

impl AppState {
    /// Runs import `kind` of `text` with `s` into the open 3D document (HPRJ-043 …
    /// HPRJ-045); returns the result log.
    pub fn import_into_harness_document(
        &mut self,
        kind: Kind,
        text: &str,
        s: &Settings,
    ) -> Result<Log, String> {
        let document = self.required_harness_document()?;
        let with = With {
            library: self.library_doc().ok(),
            unit: seized_core::harness_unit_prefs::project(&self.settings).of(UnitGroup::Length),
            connectable: crate::harness_prototypes_ui::spec(self, ItemType::Connector),
            wire: crate::harness_prototypes_ui::spec(self, ItemType::Wire),
        };
        let doc = self.project_doc()?;
        let (cs, log) = match kind {
            Kind::Bundles => di::import_bundles(doc, document, text, s, &with)?,
            Kind::Names => di::import_names(doc, document, text, s)?,
            Kind::Positions => di::import_positions(doc, document, text, s, &with)?,
            Kind::Wires => wi::import_wires(doc, document, text, s, &with)?,
        };
        self.harness_project_commit(kind.label(), cs)?;
        Ok(log)
    }

    /// Resolves an imported name's task (HPRJ-044): its part from the open library placed
    /// under the name; else, when the import had Use rapid prototype parts, a prototype
    /// connectable object; else the part navigator opens. Returns whether something was
    /// placed.
    pub fn resolve_harness_name(&mut self, name: &str, part: &str) -> Result<bool, String> {
        let document = self.required_harness_document()?;
        let prototype = di::imported_names(self.project_doc()?, document)
            .iter()
            .any(|n| n.name == name && n.prototype);
        let in_library = !part.is_empty()
            && self
                .library_doc()
                .is_ok_and(|l| seized_core::parts::find(l, part, "").is_some());
        let made = if in_library {
            let id = self.place_harness_part(
                document,
                crate::harness_place_ui::Source::Library,
                part,
                "",
                seized_core::harness_navigator::At::Free([0.0; 3]),
            )?;
            Some(id)
        } else if prototype {
            let spec = crate::harness_prototypes_ui::spec(self, ItemType::Connector);
            Some(self.place_harness_prototype(&spec, [0.0; 3], [0.0; 3])?)
        } else {
            self.harness_navigator.get_or_insert_with(Default::default);
            None
        };
        let Some(id) = made else { return Ok(false) };
        let c = seized_core::command::Change::set(
            id,
            seized_core::harness_doc::NAME_KEY,
            seized_core::value::Value::Text(name.into()),
        );
        self.harness_project_commit_system("Name", vec![c])?;
        Ok(true)
    }

    fn read_text(path: &Path) -> Result<String, String> {
        std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
    }
}

/// The import wizard (HPRJ-043).
#[derive(Debug, Clone, Default)]
pub struct ImportWizard {
    kind: Kind,
    page: Page,
    file: String,
    template: String,
    /// What the file held when it was read.
    text: String,
    settings: Settings,
    log: Log,
    error: Option<String>,
}

/// The wizard's pages; the two of the second table are for bundles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Page {
    #[default]
    Source,
    Selection,
    Mapping,
    SecondSelection,
    SecondMapping,
    Result,
}

/// The columns of a bundle import's second table.
const BUNDLE_FIELDS: [&str; 3] = ["ID", "Color", "Starting point"];

impl ImportWizard {
    fn new(kind: Kind) -> ImportWizard {
        ImportWizard {
            kind,
            settings: kind.defaults(),
            ..ImportWizard::default()
        }
    }

    fn pages(&self) -> &'static [Page] {
        use Page::*;
        if self.kind == Kind::Bundles {
            &[
                Source,
                Selection,
                Mapping,
                SecondSelection,
                SecondMapping,
                Result,
            ]
        } else {
            &[Source, Selection, Mapping, Result]
        }
    }

    fn step(&self) -> usize {
        self.pages()
            .iter()
            .position(|p| *p == self.page)
            .unwrap_or(0)
    }

    /// The text a page's table is read from, and the heading of that part of the file.
    fn part(&self) -> (std::borrow::Cow<'_, str>, &'static str) {
        let of = |name: &str| di::section(&self.text, name).into();
        match (self.kind, self.page) {
            (Kind::Bundles, Page::SecondSelection | Page::SecondMapping) => {
                (of("bundles"), "Bundles")
            }
            (Kind::Bundles, _) => (of("controlpoints"), "Control points"),
            _ => (self.text.as_str().into(), self.kind.label()),
        }
    }

    fn table(&mut self) -> (&mut Table, &mut di::Mapping, &'static [&'static str]) {
        let s = &mut self.settings;
        match self.page {
            Page::SecondSelection | Page::SecondMapping => (
                s.second_table.get_or_insert_with(Table::default),
                &mut s.second_mapping,
                &BUNDLE_FIELDS,
            ),
            _ => (&mut s.table, &mut s.mapping, self.kind.fields()),
        }
    }

    /// On to the next page, with what leaving this one asks for.
    fn next(&mut self) -> Result<(), String> {
        match self.page {
            Page::Source => {
                self.text = AppState::read_text(Path::new(self.file.trim()))?;
                if !self.template.trim().is_empty() {
                    let t = AppState::read_text(Path::new(self.template.trim()))?;
                    self.settings = Settings::from_template(&t)?;
                }
            }
            // A header that names the fields maps them, unless a template did.
            Page::Selection | Page::SecondSelection if self.template.trim().is_empty() => {
                let text = self.part().0.into_owned();
                let (table, mapping, fields) = self.table();
                if table.header
                    && let Some(m) = di::mapping_by_name(fields, &table.first(&text))
                {
                    *mapping = m;
                }
            }
            _ => {}
        }
        self.page = self.pages()[self.step() + 1];
        Ok(())
    }
}

/// The document panel's Import section: a button for each kind.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    if state.open_harness_document_id().is_none() {
        return;
    }
    egui::CollapsingHeader::new(i.tr("Import"))
        .id_salt("harness_import_section")
        .show(ui, |ui| {
            for k in [Kind::Bundles, Kind::Names, Kind::Positions, Kind::Wires] {
                if ui.button(format!("{}…", i.tr(k.label()))).clicked() {
                    asks.push(Box::new(move |st: &mut AppState| {
                        st.harness_import = Some(ImportWizard::new(k));
                        Ok(())
                    }));
                }
            }
        });
}

/// The import wizard's window.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    if state.open_harness_document_id().is_none() {
        state.harness_import = None;
    }
    let Some(mut w) = state.harness_import.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let title = format!("{}: {}", i.tr("Import"), i.tr(w.kind.label()));
    egui::Window::new(title)
        .id(egui::Id::unique("harness_import_wizard"))
        .open(&mut open)
        .default_width(520.0)
        .show(ctx, |ui| {
            if w.page != Page::Result {
                let of = w.pages().len() - 1;
                ui.weak(format!("{} / {of}", w.step() + 1));
            }
            match w.page {
                Page::Source => source(state, ui, &i, &mut w),
                Page::Selection | Page::SecondSelection => selection(ui, &i, &mut w),
                Page::Mapping | Page::SecondMapping => {
                    mapping(ui, &i, &mut w);
                    options(ui, &i, &mut w);
                }
                Page::Result => {
                    ui.strong(i.tr("Result"));
                    egui::ScrollArea::vertical()
                        .max_height(300.0)
                        .show(ui, |ui| {
                            for l in &w.log {
                                ui.label(l);
                            }
                        });
                }
            }
            if let Some(e) = &w.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.separator();
            ui.horizontal(|ui| buttons(state, ui, &i, &mut w));
        });
    // Finish leaves the wizard on its first page without a file.
    if open && !(w.page == Page::Source && !w.log.is_empty()) {
        state.harness_import = Some(w);
    }
}

fn source(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, w: &mut ImportWizard) {
    let template = FileKind::HarnessImportTemplate(w.kind.template_extension());
    egui::Grid::new("harness_import_source").show(ui, |ui| {
        for (label, file, kind) in [
            ("Source file", &mut w.file, FileKind::PartsText),
            ("Template file (optional)", &mut w.template, template),
        ] {
            let l = ui.label(i.tr(label));
            ui.add(text_field(file, 320.0)).labelled_by(l.id);
            let start = Path::new(file.trim()).parent().filter(|p| p.is_dir());
            let start = start.unwrap_or(&state.projects_dir).to_path_buf();
            if ui
                .button(i.tr("Browse…"))
                .on_hover_text(i.tr(label))
                .clicked()
                && let Some(f) = state.picker.open_file(&start, kind)
            {
                *file = f.display().to_string();
            }
            ui.end_row();
        }
    });
}

/// The data selection of a table, with its first rows as they are read.
fn selection(ui: &mut egui::Ui, i: &crate::i18n::I18n, w: &mut ImportWizard) {
    let (text, heading) = w.part();
    let text = text.into_owned();
    ui.strong(format!("{}: {}", i.tr("Data selection"), i.tr(heading)));
    let list = w.page == Page::SecondSelection;
    let (t, ..) = w.table();
    ui.horizontal(|ui| {
        for (c, label) in [
            (';', "Semicolon"),
            (',', "Comma"),
            ('\t', "Tab"),
            (' ', "Space"),
        ] {
            let mut on = t.separators.contains(&c);
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                if on {
                    t.separators.push(c);
                } else {
                    t.separators.retain(|x| *x != c);
                }
            }
        }
    });
    let character = |ui: &mut egui::Ui, label: &str, c: &mut Option<char>| {
        let l = ui.label(i.tr(label));
        let mut text = c.map(String::from).unwrap_or_default();
        if ui
            .add(text_field(&mut text, 30.0))
            .labelled_by(l.id)
            .changed()
        {
            *c = text.chars().last();
        }
    };
    ui.horizontal(|ui| character(ui, "Ignore rows starting with", &mut t.ignore));
    ui.checkbox(&mut t.header, i.tr("Header row"));
    for (label, limit) in [
        ("Number of columns", &mut t.columns),
        ("Number of rows", &mut t.rows),
    ] {
        ui.horizontal(|ui| {
            let mut on = limit.is_some();
            if ui.checkbox(&mut on, i.tr(label)).changed() {
                *limit = on.then_some(10);
            }
            if let Some(n) = limit {
                ui.add(egui::DragValue::new(n).range(1..=100_000))
                    .accessible_name(i.tr(label));
            } else {
                ui.weak(i.tr("all"));
            }
        });
    }
    let rows = Table {
        header: false,
        rows: Some(t.rows.unwrap_or(8).min(8)),
        ..t.clone()
    }
    .rows(&text);
    if list {
        ui.horizontal(|ui| {
            let list = &mut w.settings.list_separator;
            character(ui, "Between the points of a cell", list);
        });
    }
    ui.separator();
    egui::ScrollArea::horizontal().show(ui, |ui| {
        egui::Grid::new("harness_import_preview")
            .striped(true)
            .show(ui, |ui| {
                for row in &rows {
                    for c in row {
                        ui.label(c);
                    }
                    ui.end_row();
                }
            });
    });
    if rows.is_empty() {
        ui.weak(i.tr("The file has no rows here"));
    }
}

/// The column mapping of a table: each field with the column it is read from.
fn mapping(ui: &mut egui::Ui, i: &crate::i18n::I18n, w: &mut ImportWizard) {
    let (text, heading) = w.part();
    let text = text.into_owned();
    ui.strong(format!("{}: {}", i.tr("Column mapping"), i.tr(heading)));
    let (t, m, fields) = w.table();
    let first = t.first(&text);
    let count = first
        .len()
        .max(t.rows(&text).iter().map(Vec::len).max().unwrap_or(0));
    let name = |k: usize| match first.get(k).filter(|h| t.header && !h.is_empty()) {
        Some(h) => format!("{} {h}", k + 1),
        None => format!("{} {}", i.tr("Column"), k + 1),
    };
    egui::ScrollArea::vertical()
        .max_height(320.0)
        .show(ui, |ui| {
            egui::Grid::new("harness_import_mapping").show(ui, |ui| {
                for f in fields {
                    let l = ui.label(i.tr(f));
                    let now = m.get(*f).copied().filter(|k| *k < count);
                    let mut chosen = now;
                    egui::ComboBox::from_id_salt(("harness_import_field", *f))
                        .selected_text(now.map_or("–".into(), name))
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut chosen, None, "–");
                            for k in 0..count {
                                ui.selectable_value(&mut chosen, Some(k), name(k));
                            }
                        })
                        .response
                        .labelled_by(l.id);
                    if chosen != now {
                        match chosen {
                            Some(k) => m.insert((*f).to_string(), k),
                            None => m.remove(*f),
                        };
                    }
                    ui.end_row();
                }
            });
        });
}

/// The options of the page's import.
fn options(ui: &mut egui::Ui, i: &crate::i18n::I18n, w: &mut ImportWizard) {
    let s = &mut w.settings;
    ui.separator();
    if w.page == Page::SecondMapping {
        ui.checkbox(&mut s.update_changed, i.tr("Update changed objects"));
        ui.checkbox(
            &mut s.delete_not_in_list,
            i.tr("Delete objects not in list"),
        );
        return;
    }
    ui.checkbox(&mut s.case_sensitive, i.tr("Case-sensitive"));
    match w.kind {
        Kind::Bundles => return,
        Kind::Names => {}
        Kind::Positions | Kind::Wires => {
            ui.checkbox(&mut s.delete_all_before, i.tr("Delete all before import"));
            ui.add_enabled_ui(!s.delete_all_before, |ui| {
                ui.checkbox(&mut s.update_existing, i.tr("Update existing ones"));
                ui.add_enabled_ui(s.update_existing, |ui| {
                    ui.checkbox(&mut s.update_changed, i.tr("Update changed objects"));
                    ui.checkbox(
                        &mut s.delete_not_in_list,
                        i.tr("Delete objects not in list"),
                    );
                });
            });
            ui.checkbox(
                &mut s.highest_version,
                i.tr("Check for highest library version"),
            );
            ui.checkbox(
                &mut s.mandatory_accessories,
                i.tr("Add mandatory accessories"),
            );
            ui.checkbox(
                &mut s.optional_accessories,
                i.tr("Add optional accessories"),
            );
        }
    }
    ui.checkbox(&mut s.rapid_prototypes, i.tr("Use rapid prototype parts"));
}

fn buttons(state: &mut AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, w: &mut ImportWizard) {
    if w.page == Page::Result {
        if ui.button(i.tr("Finish")).clicked() {
            w.page = Page::Source;
        }
        return;
    }
    let step = w.step();
    if step > 0 && ui.button(i.tr("Back")).clicked() {
        w.page = w.pages()[step - 1];
        w.error = None;
    }
    // The page before the result has the last of the options.
    if step + 2 < w.pages().len() {
        let ready = !w.file.trim().is_empty();
        if ui
            .add_enabled(ready, egui::Button::new(i.tr("Continue")))
            .clicked()
        {
            w.error = w.next().err();
        }
        return;
    }
    if ui.button(i.tr("Save as template")).clicked() {
        let ext = w.kind.template_extension();
        let source = Path::new(w.file.trim());
        let name = source.with_extension(ext[0]);
        let name = name.file_name().unwrap_or_default().to_string_lossy();
        let folder = source.parent().unwrap_or(&state.projects_dir);
        let kind = FileKind::HarnessImportTemplate(ext);
        if let Some(to) = state.picker.save_file(folder, &name, kind) {
            w.error = std::fs::write(&to, w.settings.to_template())
                .map_err(|e| format!("{}: {e}", to.display()))
                .err();
        }
    }
    if ui.button(i.tr("Start import")).clicked() {
        match state.import_into_harness_document(w.kind, &w.text, &w.settings) {
            Ok(log) => {
                w.log = log;
                if w.log.is_empty() {
                    w.log.push(i.tr("The file has no rows here").to_string());
                }
                w.error = None;
                w.page = Page::Result;
            }
            Err(e) => w.error = Some(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_project as hpj;

    #[test]
    fn bundles_and_names_imported_from_the_app_and_a_name_s_task_opens_the_navigator() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let text = "[ControlPoints]\nID;X;Y;Z\nP1;0;0;0\nP2;100;0;0\nP3;200;0;0\n[Bundles]\nID;Color;Points\nB1;;P1,P2\nB2;;P2,P3\n";
        let log = s
            .import_into_harness_document(Kind::Bundles, text, &Kind::Bundles.defaults())
            .unwrap();
        assert_eq!(log, ["B1: imported", "B2: imported"]);
        let names = "ID;Part\nX7;NOPE\n";
        let mut settings = Kind::Names.defaults();
        s.import_into_harness_document(Kind::Names, names, &settings)
            .unwrap();
        assert!(s.harness_navigator.is_none());
        assert!(!s.resolve_harness_name("X7", "NOPE").unwrap());
        assert!(s.harness_navigator.is_some());
        // With rapid prototypes it is placed under its name, and its task is gone.
        settings.rapid_prototypes = true;
        s.import_into_harness_document(Kind::Names, names, &settings)
            .unwrap();
        assert!(s.resolve_harness_name("X7", "NOPE").unwrap());
        let doc = &s.session().unwrap().doc;
        assert!(di::unplaced_names(doc, ws).is_empty());
    }
}
