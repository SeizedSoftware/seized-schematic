//! Imports into harness 3D documents in the app (T10.56, T10.57; spec HPRJ-043 … HPRJ-046): the
//! document panel's Import section, the staged pattern of every import wizard in one place.
//! The kind (bundles, connectable object names, connectable objects with positions) and
//! the source file; the data selection (separators, rows to ignore, a header row) with a
//! preview; the column mapping per field; the options; Load and Save template; Start; and
//! the result log. The parts of connectable objects and wires are stored from the open
//! library first.
//! Resolving an imported name's task places its library part, or a rapid prototype, or
//! opens the part navigator.

use std::path::Path;

use eframe::egui;
use seized_core::harness_doc_import::{self as di, Log, Settings, Table};

use crate::harness_library_ui::Ask;
use crate::state::AppState;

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
            Kind::Wires => &[
                "ID",
                "Part number",
                "From",
                "Pin from",
                "To",
                "Pin to",
                "Stripping length from",
                "Stripping length to",
                "Cable name",
                "Cable wire ID",
                "Option",
                "Wire harness ID",
                "Electrical class",
                "Separation code",
            ],
        }
    }

    fn template_extension(self) -> &'static str {
        match self {
            Kind::Bundles => di::BUNDLE_TEMPLATE,
            Kind::Names => di::NAMES_TEMPLATE,
            Kind::Positions => di::POSITIONS_TEMPLATE,
            Kind::Wires => di::WIRES_TEMPLATE,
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
        if matches!(kind, Kind::Positions | Kind::Wires) {
            self.store_import_parts(text, s)?;
        }
        let doc = self.project_doc()?;
        let (cs, log) = match kind {
            Kind::Bundles => di::import_bundles(doc, document, text, s)?,
            Kind::Names => di::import_names(doc, document, text, s)?,
            Kind::Positions => di::import_positions(doc, document, text, s)?,
            Kind::Wires => di::import_wires(doc, document, text, s)?,
        };
        self.harness_project_commit(kind.label(), cs)?;
        Ok(log)
    }

    /// The parts a positions or wires file names, stored from the open library when it has
    /// them.
    fn store_import_parts(&mut self, text: &str, s: &Settings) -> Result<(), String> {
        let Ok(library) = self.library_doc() else {
            return Ok(());
        };
        let Some(col) = s.mapping.get("Part number") else {
            return Ok(());
        };
        let wanted: Vec<(String, String)> = s
            .table
            .rows(text)
            .iter()
            .filter_map(|r| r.get(*col))
            .filter(|n| seized_core::parts::find(library, n, "").is_some())
            .map(|n| (n.clone(), String::new()))
            .collect();
        let cs = seized_core::part_reference::store_parts(self.project_doc()?, library, &wanted)?;
        if !cs.is_empty() {
            self.harness_project_commit("Store part", cs)?;
        }
        Ok(())
    }

    /// Resolves an imported name's task (HPRJ-044): its part from the open library placed
    /// under the name; else, with `prototype`, a rapid prototype connectable object; else
    /// the part navigator opens. Returns whether something was placed.
    pub fn resolve_harness_name(
        &mut self,
        name: &str,
        part: &str,
        prototype: bool,
    ) -> Result<bool, String> {
        let document = self.required_harness_document()?;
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
            let spec = seized_core::harness_prototypes::Spec::Connectable {
                ribbon: false,
                shape: Default::default(),
                size: 20.0,
                color: "#404040".into(),
                pins: 1,
                group_diameter: 8.0,
                prefix: String::new(),
            };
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

/// The section's state between frames.
#[derive(Debug, Clone, Default)]
struct Panel {
    kind: Kind,
    file: String,
    settings: Option<Settings>,
    log: Log,
}

fn separators(ui: &mut egui::Ui, i: &crate::i18n::I18n, t: &mut Table) {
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
        ui.checkbox(&mut t.header, i.tr("Header row"));
    });
}

fn mapping(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    salt: &str,
    fields: &[&str],
    m: &mut di::Mapping,
) {
    egui::Grid::new(salt).show(ui, |ui| {
        for f in fields {
            ui.label(i.tr(f));
            let mut k = m.get(*f).copied().unwrap_or(0) + 1;
            if ui
                .add(egui::DragValue::new(&mut k).range(1..=64).prefix("#"))
                .changed()
            {
                m.insert((*f).to_string(), k - 1);
            }
            ui.end_row();
        }
    });
}

/// The document panel's Import section.
pub fn section(state: &AppState, ui: &mut egui::Ui, i: &crate::i18n::I18n, asks: &mut Vec<Ask>) {
    if state.open_harness_document_id().is_none() {
        return;
    }
    let salt = egui::Id::unique("harness_import_panel");
    let mut p: Panel = ui.data_mut(|x| x.get_temp(salt)).unwrap_or_default();
    egui::CollapsingHeader::new(i.tr("Import"))
        .id_salt("harness_import_section")
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                for k in [Kind::Bundles, Kind::Names, Kind::Positions, Kind::Wires] {
                    if ui.selectable_label(p.kind == k, i.tr(k.label())).clicked() && p.kind != k {
                        p.kind = k;
                        p.settings = None;
                    }
                }
            });
            let kind = p.kind;
            let s = p.settings.get_or_insert_with(|| kind.defaults());
            ui.horizontal(|ui| {
                ui.label(i.tr("Source file"));
                ui.text_edit_singleline(&mut p.file);
            });
            ui.label(i.tr("Data selection"));
            separators(ui, i, &mut s.table);
            // A preview of the first rows read as set.
            if let Ok(text) = AppState::read_text(Path::new(p.file.trim())) {
                for row in s.table.rows(&text).iter().take(3) {
                    ui.weak(row.join(" | "));
                }
            }
            ui.label(i.tr("Column mapping"));
            mapping(ui, i, "harness_import_map", kind.fields(), &mut s.mapping);
            if kind == Kind::Bundles {
                ui.label(i.tr("Bundles"));
                mapping(
                    ui,
                    i,
                    "harness_import_map2",
                    &["ID", "Color", "Starting point"],
                    &mut s.second_mapping,
                );
            }
            ui.checkbox(&mut s.case_sensitive, i.tr("Case-sensitive"));
            match kind {
                Kind::Bundles => {
                    ui.checkbox(&mut s.update_changed, i.tr("Update changed objects"));
                    ui.checkbox(
                        &mut s.delete_not_in_list,
                        i.tr("Delete objects not in list"),
                    );
                }
                Kind::Names => {
                    ui.checkbox(&mut s.rapid_prototypes, i.tr("Use rapid prototype parts"));
                }
                Kind::Positions | Kind::Wires => {
                    if kind == Kind::Wires {
                        ui.checkbox(&mut s.rapid_prototypes, i.tr("Use rapid prototype parts"));
                    }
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
                }
            }
            let ext = kind.template_extension();
            ui.horizontal(|ui| {
                if ui.button(i.tr("Start")).clicked() {
                    let (file, settings) = (p.file.trim().to_string(), s.clone());
                    let id = egui::Id::unique("harness_import_log");
                    let ctx = ui.ctx().clone();
                    asks.push(Box::new(move |st: &mut AppState| {
                        let text = AppState::read_text(Path::new(&file))?;
                        let log = st.import_into_harness_document(kind, &text, &settings)?;
                        ctx.data_mut(|x| x.insert_temp(id, log));
                        Ok(())
                    }));
                }
                if ui.button(i.tr("Save as template")).clicked() {
                    let t = s.to_template();
                    let path = format!("{}.{ext}", p.file.trim());
                    asks.push(Box::new(move |_: &mut AppState| {
                        std::fs::write(&path, &t).map_err(|e| format!("{path}: {e}"))
                    }));
                }
                if ui.button(i.tr("Load template")).clicked() {
                    let path = format!("{}.{ext}", p.file.trim());
                    if let Ok(t) = AppState::read_text(Path::new(&path))
                        && let Ok(loaded) = Settings::from_template(&t)
                    {
                        *s = loaded;
                    }
                }
            });
            if let Some(log) =
                ui.data_mut(|x| x.remove_temp::<Log>(egui::Id::unique("harness_import_log")))
            {
                p.log = log;
            }
            for l in &p.log {
                ui.label(l);
            }
        });
    ui.data_mut(|x| x.insert_temp(salt, p));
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
        s.import_into_harness_document(Kind::Names, "ID;Part\nX7;NOPE\n", &Kind::Names.defaults())
            .unwrap();
        assert!(s.harness_navigator.is_none());
        assert!(!s.resolve_harness_name("X7", "NOPE", false).unwrap());
        assert!(s.harness_navigator.is_some());
        // With rapid prototypes it is placed under its name, and its task is gone.
        assert!(s.resolve_harness_name("X7", "NOPE", true).unwrap());
        let doc = &s.session().unwrap().doc;
        assert!(di::unplaced_names(doc, ws).is_empty());
    }
}
