//! Parts export and import in the parts editor (T5.6; spec PART-036, SYS-008; ADR-0072): the
//! export dialog (selected records or all, referenced data completely, one file or one per
//! record) and the import dialog (files, behaviour, field assignment scheme), with the
//! field assignment schemes' editor.

use std::path::{Path, PathBuf};

use seized_core::object::{Document, ObjectId};
use seized_core::parts_exchange::{self as px, Assignment, Behaviour, LengthUnit};
use seized_core::scheme::SchemeSet;

use crate::i18n::I18n;
use crate::parts_editor::PartsEditor;
use crate::plugin_contributions::XmlFile;
use crate::state::AppState;

/// The file extension of the parts archive (ADR-0072).
pub const ARCHIVE_EXTENSION: &str = "spa";

/// The field assignment schemes, with none defined.
pub fn default_assignment_schemes() -> SchemeSet {
    SchemeSet::new(px::ASSIGNMENT_GROUP, Default::default())
}

/// The ECLASS import schemes (PART-039): Default, the shipped mapping of the BMEcat fields.
pub fn default_eclass_schemes() -> SchemeSet {
    SchemeSet::new(
        seized_core::bmecat::Scheme::GROUP,
        seized_core::bmecat::Scheme::default().to_values(),
    )
}

/// The export dialog (PART-036).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportDialog {
    /// Only the records selected in the editor, else the whole database.
    pub selected_only: bool,
    /// The parts archive: referenced data completely.
    pub archive: bool,
    /// One file per record into a folder, else one file.
    pub individual: bool,
    /// The record kinds left out (PART-036 record type check boxes), by class.
    pub without_kinds: Vec<String>,
    /// The trades left out (PART-036 trade check boxes), by generic product group.
    pub without_trades: Vec<String>,
    pub path: String,
    pub error: Option<String>,
    pub message: Option<String>,
}

/// The import dialog (PART-036).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportDialog {
    pub files: Vec<PathBuf>,
    pub behaviour: Behaviour,
    /// The field assignment scheme; empty for none.
    pub scheme: String,
    /// The scheme being edited, as text: `source=target` lines, then protected keys.
    pub editing: Option<(String, Assignment)>,
    /// The ECLASS scheme for BMEcat files (PART-039); empty for Default.
    pub eclass: String,
    /// The ECLASS scheme being edited.
    pub eclass_editing: Option<EclassEdit>,
    pub error: Option<String>,
    pub message: Option<String>,
}

/// An ECLASS scheme in the editor (PART-039): its name, the scheme, and the tables as text.
#[derive(Debug, Clone, PartialEq)]
pub struct EclassEdit {
    pub name: String,
    pub scheme: seized_core::bmecat::Scheme,
    pub classes: String,
    pub properties: String,
}

/// A file name from a record's name: characters a file system refuses replaced.
fn file_name(name: &str) -> String {
    name.chars()
        .map(|c| if "/\\:*?\"<>|".contains(c) { '_' } else { c })
        .collect()
}

impl AppState {
    /// Exports `ids` (all records when empty) to `path` (PART-036): one package, or with
    /// `individual` one file per part number and record into the folder `path`, a record's
    /// kind appended to its name. The record kinds `without_kinds` (classes) and the parts of
    /// the trades `without_trades` (generic product groups) are left out. Returns the files
    /// written.
    pub fn export_parts(
        &mut self,
        ids: &[ObjectId],
        archive: bool,
        individual: bool,
        path: &Path,
        without_kinds: &[String],
        without_trades: &[String],
    ) -> Result<Vec<PathBuf>, String> {
        let db = self.parts.as_ref().ok_or("no parts database is open")?;
        // A plugin that processes the files may change the program's state meanwhile.
        let doc = &db.session.doc.clone();
        let chosen = if ids.is_empty() {
            exportable(doc)
        } else {
            ids.to_vec()
        };
        let ids: Vec<ObjectId> = chosen
            .into_iter()
            .filter(|id| {
                doc.get(*id).is_some_and(|o| {
                    !without_kinds.contains(&o.class)
                        && !(o.class == seized_core::parts::CLASS
                            && without_trades
                                .iter()
                                .any(|t| t == o.text(seized_core::parts::GENERIC_GROUP_KEY)))
                })
            })
            .collect();
        let ids = &ids[..];
        let ext = if archive { ARCHIVE_EXTENSION } else { "xml" };
        let mut write = |file: &Path, ids: &[ObjectId]| -> Result<(), String> {
            let pkg = px::export(doc, ids, archive, LengthUnit::Mm);
            let xml =
                self.process_xml(XmlFile::PartsExport, seized_store::parts_xml::to_xml(&pkg))?;
            std::fs::write(file, xml).map_err(|e| format!("{}: {e}", file.display()))
        };
        if !individual {
            write(path, ids)?;
            return Ok(vec![path.to_path_buf()]);
        }
        std::fs::create_dir_all(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let mut written: Vec<PathBuf> = Vec::new();
        let mut done: Vec<String> = Vec::new();
        for id in ids {
            let Some(o) = doc.get(*id) else { continue };
            let name = if o.class == seized_core::parts::CLASS {
                seized_core::parts::Part(o).number().to_string()
            } else {
                let kind = o.class.replace('_', "-");
                format!("{}.{kind}", seized_core::parts_tree::record_name(o))
            };
            if done.contains(&name) {
                continue;
            }
            done.push(name.clone());
            let file = path.join(format!("{}.{ext}", file_name(&name)));
            write(&file, &[*id])?;
            written.push(file);
        }
        Ok(written)
    }

    /// The field assignment scheme `name`; the empty one for no name.
    pub fn assignment(&self, name: &str) -> Assignment {
        self.assignment_schemes
            .get(name)
            .map(|s| Assignment::from_values(&s.values))
            .unwrap_or_default()
    }

    /// ECLASS scheme `name` (PART-039); Default when empty or unknown.
    pub fn eclass_scheme(&self, name: &str) -> seized_core::bmecat::Scheme {
        let name = if name.trim().is_empty() {
            seized_core::scheme::DEFAULT_SCHEME
        } else {
            name.trim()
        };
        self.eclass_schemes
            .get(name)
            .and_then(|s| seized_core::bmecat::Scheme::from_values(&s.values))
            .unwrap_or_default()
    }

    /// Stores ECLASS scheme `name` (PART-039), the user's.
    pub fn save_eclass(
        &mut self,
        name: &str,
        s: &seized_core::bmecat::Scheme,
    ) -> Result<(), String> {
        let set = &mut self.eclass_schemes;
        if set.get(name).is_some() {
            set.save(name, s.to_values()).map_err(|e| e.to_string())?;
        } else {
            set.create(
                name,
                "",
                seized_core::scheme::SchemeOrigin::User,
                s.to_values(),
            )
            .map_err(|e| e.to_string())?;
        }
        self.save_user_schemes(&self.eclass_schemes)
    }

    /// Imports `files` (PART-036, SYS-008, PART-039): XML and archives as packages, CSV
    /// through the field assignment scheme, BMEcat catalogs through ECLASS scheme `eclass`,
    /// all one step. With `keep_languages` texts join a property's other languages instead of
    /// replacing them. Returns the counts and warnings.
    pub fn import_parts(
        &mut self,
        files: &[PathBuf],
        behaviour: Behaviour,
        scheme: &str,
        eclass: &str,
        keep_languages: bool,
    ) -> Result<px::Imported, String> {
        let texts = files
            .iter()
            .map(|f| {
                let text =
                    std::fs::read_to_string(f).map_err(|e| format!("{}: {e}", f.display()))?;
                if is_csv(f) {
                    Ok(text)
                } else {
                    self.process_xml(XmlFile::PartsImport, text)
                }
            })
            .collect::<Result<Vec<String>, String>>()?;
        let assignment = self.assignment(scheme);
        let eclass = self.eclass_scheme(eclass);
        let mut catalog_messages = Vec::new();
        let db = self.parts_database()?;
        let root = db.root;
        let reg = db.session.registry.clone();
        let mut scratch = db.session.doc.clone();
        let mut total = px::Imported::default();
        for (f, text) in files.iter().zip(texts) {
            let pkg = if is_csv(f) {
                px::package_from_table(&seized_core::csv::parse(&text))
            } else if text.contains("<BMECAT") {
                // PART-039: an ECLASS-classified catalog, through the ECLASS scheme.
                let catalog =
                    seized_io::bmecat::read(&text).map_err(|e| format!("{}: {e}", f.display()))?;
                let (pkg, messages) = seized_core::bmecat::package(&catalog, &eclass);
                catalog_messages.extend(
                    messages
                        .into_iter()
                        .map(|m| format!("{}: {m}", f.display())),
                );
                pkg
            } else {
                seized_store::parts_xml::from_xml(&text)
                    .map_err(|e| format!("{}: {e}", f.display()))?
            };
            let mut out = px::import(&scratch, &reg, root, &pkg, behaviour, &assignment)
                .map_err(|e| format!("{}: {e}", f.display()))?;
            if keep_languages {
                out.keep_languages(&scratch);
            }
            // Later files see what earlier ones brought.
            for c in &out.changes {
                if let seized_core::command::Change::Insert(o) = c {
                    scratch.insert(o.clone());
                }
            }
            total.added += out.added;
            total.updated += out.updated;
            total.skipped += out.skipped;
            total.warnings.extend(
                out.warnings
                    .into_iter()
                    .map(|w| format!("{}: {w}", f.display())),
            );
            total.changes.extend(out.changes);
        }
        total.warnings.extend(catalog_messages);
        let changes = std::mem::take(&mut total.changes);
        if !changes.is_empty() {
            db.session
                .commit("Import parts", changes)
                .map_err(|e| e.to_string())?;
        }
        Ok(total)
    }

    /// Stores field assignment scheme `name` (PART-036), the user's.
    pub fn save_assignment(&mut self, name: &str, a: &Assignment) -> Result<(), String> {
        let set = &mut self.assignment_schemes;
        if set.get(name).is_some() {
            set.save(name, a.to_values()).map_err(|e| e.to_string())?;
        } else {
            set.create(
                name,
                "",
                seized_core::scheme::SchemeOrigin::User,
                a.to_values(),
            )
            .map_err(|e| e.to_string())?;
        }
        self.save_user_schemes(&self.assignment_schemes)
    }
}

/// The record kinds the export offers (PART-036), by class.
const KINDS: [(&str, &str); 5] = [
    (seized_core::parts::CLASS, "Parts"),
    (seized_core::part_structure::LIST_CLASS, "Accessory lists"),
    (
        seized_core::part_structure::PLACEMENT_CLASS,
        "Accessory placements",
    ),
    (
        seized_core::part_data::PATTERN_CLASS,
        "Connection point patterns",
    ),
    (seized_core::parts::ADDRESS_CLASS, "Addresses"),
];

fn is_csv(file: &Path) -> bool {
    file.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("csv"))
}

/// The records of the whole database an export writes: parts and the other records.
fn exportable(doc: &Document) -> Vec<ObjectId> {
    use seized_core::{part_data, part_structure, parts};
    doc.iter()
        .filter(|o| {
            [
                parts::CLASS,
                parts::ADDRESS_CLASS,
                part_data::PATTERN_CLASS,
                part_structure::LIST_CLASS,
                part_structure::PLACEMENT_CLASS,
            ]
            .contains(&o.class.as_str())
        })
        .map(|o| o.id)
        .collect()
}

/// The export dialog; false once closed.
pub fn export_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    ed: &PartsEditor,
    d: &mut ExportDialog,
) -> bool {
    ui.checkbox(&mut d.selected_only, i.tr("Selected records only"));
    ui.checkbox(
        &mut d.archive,
        i.tr("Parts archive: export referenced data completely"),
    );
    // Record types and trades (PART-036).
    if let Some(db) = state.parts.as_ref() {
        let doc = &db.session.doc;
        ui.horizontal_wrapped(|ui| {
            ui.label(i.tr("Record types"));
            for (class, label) in KINDS {
                let mut on = !d.without_kinds.iter().any(|k| k == class);
                if ui.checkbox(&mut on, i.tr(label)).changed() {
                    if on {
                        d.without_kinds.retain(|k| k != class);
                    } else {
                        d.without_kinds.push(class.to_string());
                    }
                }
            }
        });
        let mut trades: Vec<String> = seized_core::parts::parts(doc)
            .map(|o| o.text(seized_core::parts::GENERIC_GROUP_KEY).to_string())
            .collect();
        trades.sort();
        trades.dedup();
        if trades.len() > 1 {
            let names = &seized_core::product_groups::classification().generic;
            ui.horizontal_wrapped(|ui| {
                ui.label(i.tr("Trades"));
                for t in trades {
                    let label = names.get(&t).cloned().unwrap_or_else(|| {
                        if t.is_empty() {
                            i.tr("Undefined").to_string()
                        } else {
                            t.clone()
                        }
                    });
                    let mut on = !d.without_trades.contains(&t);
                    if ui.checkbox(&mut on, label).changed() {
                        if on {
                            d.without_trades.retain(|x| *x != t);
                        } else {
                            d.without_trades.push(t);
                        }
                    }
                }
            });
        }
    }
    ui.horizontal(|ui| {
        ui.radio_value(&mut d.individual, false, i.tr("Entire file"));
        ui.radio_value(&mut d.individual, true, i.tr("Individual files"));
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr(if d.individual { "Folder" } else { "File" }));
        ui.text_edit_singleline(&mut d.path).labelled_by(l.id);
        if ui.button("…").clicked() {
            let start = state.projects_dir.clone();
            let picked = if d.individual {
                state.picker.pick_folder(&start)
            } else {
                let ext = if d.archive { ARCHIVE_EXTENSION } else { "xml" };
                state.picker.save_file(
                    &start,
                    &format!("parts.{ext}"),
                    crate::picker::FileKind::PartsExchange,
                )
            };
            if let Some(p) = picked {
                d.path = p.display().to_string();
            }
        }
    });
    let mut keep = true;
    ui.horizontal(|ui| {
        if ui.button(i.tr("Export")).clicked() {
            let ids = if d.selected_only {
                state.parts_edited(ed)
            } else {
                Vec::new()
            };
            let path = state.project_path_vars().expand_reference(d.path.trim());
            match state.export_parts(
                &ids,
                d.archive,
                d.individual,
                Path::new(&path),
                &d.without_kinds,
                &d.without_trades,
            ) {
                Ok(files) => {
                    d.error = None;
                    d.message = Some(format!("{} {}", files.len(), i.tr("file(s) written")));
                }
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Close")).clicked() {
            keep = false;
        }
    });
    messages(ui, &d.error, &d.message);
    keep
}

fn messages(ui: &mut egui::Ui, error: &Option<String>, message: &Option<String>) {
    if let Some(e) = error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(m) = message {
        ui.label(m);
    }
}

/// The import dialog; false once closed.
pub fn import_dialog(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ImportDialog,
) -> bool {
    ui.horizontal(|ui| {
        if ui.button(i.tr("Files…")).clicked() {
            let start = state.projects_dir.clone();
            d.files = state
                .picker
                .open_files(&start, crate::picker::FileKind::PartsExchange);
        }
        ui.label(
            d.files
                .iter()
                .map(|f| f.display().to_string())
                .collect::<Vec<_>>()
                .join(", "),
        );
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Import behaviour"));
        egui::ComboBox::from_id_salt("parts_import_behaviour")
            .selected_text(i.tr(d.behaviour.label()))
            .show_ui(ui, |ui| {
                for b in Behaviour::ALL {
                    ui.selectable_value(&mut d.behaviour, b, i.tr(b.label()));
                }
            })
            .response
            .labelled_by(l.id);
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Field assignment"));
        egui::ComboBox::from_id_salt("parts_import_scheme")
            .selected_text(if d.scheme.is_empty() {
                i.tr("None").to_string()
            } else {
                d.scheme.clone()
            })
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut d.scheme, String::new(), i.tr("None"));
                for n in state.assignment_schemes.names() {
                    ui.selectable_value(&mut d.scheme, n.to_string(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .button("…")
            .on_hover_text(i.tr("Edit the scheme"))
            .clicked()
        {
            let name = if d.scheme.is_empty() {
                "New".to_string()
            } else {
                d.scheme.clone()
            };
            d.editing = Some((name.clone(), state.assignment(&name)));
        }
    });
    if let Some((name, a)) = d.editing.as_mut() {
        let mut close = false;
        ui.group(|ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(name).labelled_by(l.id);
            });
            ui.label(i.tr("Source field = target field (empty target: ignored)"));
            let mut map: String = a
                .map
                .iter()
                .map(|(s, t)| format!("{s}={t}"))
                .collect::<Vec<_>>()
                .join("\n");
            if ui.add(crate::widgets::multiline(&mut map)).changed() {
                a.map = Assignment::from_values(&std::collections::BTreeMap::from([(
                    "map".to_string(),
                    seized_core::value::Value::Text(map),
                )]))
                .map;
            }
            ui.label(i.tr("Protected properties, one key per line"));
            let mut protected = a.protected.join("\n");
            if ui.add(crate::widgets::multiline(&mut protected)).changed() {
                a.protected = protected
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            ui.checkbox(&mut a.protect_templates, i.tr("Protect function templates"));
            ui.checkbox(&mut a.protect_accessories, i.tr("Protect accessories"));
            ui.horizontal(|ui| {
                if ui.button(i.tr("Save")).clicked() {
                    let (n, s) = (name.trim().to_string(), a.clone());
                    match state.save_assignment(&n, &s) {
                        Ok(()) => {
                            d.scheme = n;
                            close = true;
                        }
                        Err(e) => d.error = Some(e),
                    }
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    close = true;
                }
            });
        });
        if close {
            d.editing = None;
        }
    }
    eclass_scheme_ui(state, ui, i, d);
    let mut keep = true;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(!d.files.is_empty(), egui::Button::new(i.tr("Import")))
            .clicked()
        {
            match state.import_parts(&d.files, d.behaviour, &d.scheme, &d.eclass, false) {
                Ok(out) => {
                    d.error = None;
                    let mut m = format!(
                        "{} {}, {} {}, {} {}",
                        out.added,
                        i.tr("added"),
                        out.updated,
                        i.tr("updated"),
                        out.skipped,
                        i.tr("skipped")
                    );
                    if !out.warnings.is_empty() {
                        m.push_str(&format!("; {}", out.warnings.join("; ")));
                    }
                    d.message = Some(m);
                }
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Close")).clicked() {
            keep = false;
        }
    });
    messages(ui, &d.error, &d.message);
    keep
}

/// The ECLASS scheme of BMEcat catalogs (PART-039): its picker, and its editor with the
/// class table, the class structure fields, the BMEcat data fields, the property assignment
/// and the manufacturer prefix.
fn eclass_scheme_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ImportDialog) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("ECLASS scheme"));
        egui::ComboBox::from_id_salt("parts_import_eclass")
            .selected_text(if d.eclass.is_empty() {
                seized_core::scheme::DEFAULT_SCHEME.to_string()
            } else {
                d.eclass.clone()
            })
            .show_ui(ui, |ui| {
                for n in state.eclass_schemes.names() {
                    ui.selectable_value(&mut d.eclass, n.to_string(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .button("…")
            .on_hover_text(i.tr("Edit the scheme"))
            .clicked()
        {
            let scheme = state.eclass_scheme(&d.eclass);
            d.eclass_editing = Some(EclassEdit {
                name: if d.eclass.is_empty() {
                    "New".into()
                } else {
                    d.eclass.clone()
                },
                classes: scheme.classes_text(),
                properties: scheme.properties_text(),
                scheme,
            });
        }
    });
    let Some(e) = d.eclass_editing.as_mut() else {
        return;
    };
    let mut close = false;
    ui.group(|ui| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut e.name).labelled_by(l.id);
        });
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Manufacturer prefix"));
            ui.text_edit_singleline(&mut e.scheme.prefix)
                .labelled_by(l.id);
        });
        ui.label(i.tr("Classes: id;name;generic product group;product group;subgroup"));
        ui.add(crate::widgets::multiline(&mut e.classes));
        ui.label(i.tr("Segment, main group, group and subgroup go to"));
        ui.horizontal(|ui| {
            for f in &mut e.scheme.class_fields {
                ui.add(egui::TextEdit::singleline(f).desired_width(120.0));
            }
        });
        ui.label(i.tr("BMEcat data fields"));
        for (field, key) in &mut e.scheme.fields {
            ui.horizontal(|ui| {
                ui.label(field.as_str());
                ui.text_edit_singleline(key);
            });
        }
        ui.label(i.tr("Properties: ECLASS=property, property if ECLASS=value"));
        ui.add(crate::widgets::multiline(&mut e.properties));
        ui.horizontal(|ui| {
            if ui.button(i.tr("Save")).clicked() {
                let mut scheme = e.scheme.clone();
                let parsed = scheme
                    .set_classes_text(&e.classes)
                    .and_then(|()| scheme.set_properties_text(&e.properties))
                    .and_then(|()| state.save_eclass(e.name.trim(), &scheme));
                match parsed {
                    Ok(()) => {
                        d.eclass = e.name.trim().to_string();
                        close = true;
                    }
                    Err(err) => d.error = Some(err),
                }
            }
            if ui.button(i.tr("Cancel")).clicked() {
                close = true;
            }
        });
    });
    if close {
        d.eclass_editing = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::parts;
    use seized_core::value::Value;

    #[test]
    fn a_bmecat_catalog_imports_with_the_manufacturer_prefix() {
        // PART-039 AC through the parts import: prefix ABC makes part 4711 ABC.4711, under
        // the groups its class maps to.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("A")).unwrap();
        let mut scheme = seized_core::bmecat::Scheme {
            prefix: "ABC".into(),
            ..Default::default()
        };
        scheme
            .set_classes_text("27371001;Contactor;electrical_engineering;relays_contactors")
            .unwrap();
        s.save_eclass("Acme", &scheme).unwrap();
        let file = tmp.path().join("catalog.xml");
        std::fs::write(
            &file,
            r#"<BMECAT version="2005"><HEADER><CATALOG><LANGUAGE>eng</LANGUAGE></CATALOG></HEADER>
<T_NEW_CATALOG><PRODUCT><SUPPLIER_PID>4711</SUPPLIER_PID>
<PRODUCT_DETAILS><DESCRIPTION_SHORT>Contactor</DESCRIPTION_SHORT></PRODUCT_DETAILS>
<PRODUCT_FEATURES><REFERENCE_FEATURE_SYSTEM_NAME>ECLASS-13.0</REFERENCE_FEATURE_SYSTEM_NAME>
<REFERENCE_FEATURE_GROUP_ID>27371001</REFERENCE_FEATURE_GROUP_ID></PRODUCT_FEATURES>
</PRODUCT></T_NEW_CATALOG></BMECAT>"#,
        )
        .unwrap();
        let out = s
            .import_parts(&[file], Behaviour::AddNew, "", "Acme", false)
            .unwrap();
        assert_eq!(out.added, 1, "{:?}", out.warnings);
        let doc = &s.parts.as_ref().unwrap().session.doc;
        let p = parts::find(doc, "ABC.4711", "").unwrap();
        assert_eq!(p.text(parts::GROUP_KEY), "relays_contactors");
    }

    #[test]
    fn parts_go_out_and_come_back_through_files() {
        // PART-036: export the whole database to one file and to individual files; import
        // into a new database; CSV through a field assignment scheme updates prices only.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_parts_database(&tmp.path().join("A")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let root = db.root;
        let (p, c) = parts::new_part(&db.session.doc, root, "P/1", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let (_, c) = seized_core::part_data::new_pattern(&db.session.doc, root);
        db.session.commit("pattern", vec![c]).unwrap();
        let file = tmp.path().join("all.xml");
        assert_eq!(
            s.export_parts(&[], false, false, &file, &[], &[])
                .unwrap()
                .len(),
            1
        );
        // Without patterns: one file per part only.
        let only = s
            .export_parts(
                &[],
                false,
                true,
                &tmp.path().join("parts_only"),
                &[seized_core::part_data::PATTERN_CLASS.to_string()],
                &[],
            )
            .unwrap();
        assert_eq!(only.len(), 1);
        let dir = tmp.path().join("each");
        let files = s.export_parts(&[], false, true, &dir, &[], &[]).unwrap();
        let names: Vec<String> = files
            .iter()
            .map(|f| f.file_name().unwrap().to_string_lossy().to_string())
            .collect();
        assert!(names.contains(&"P_1.xml".to_string()), "{names:?}");
        assert!(
            names.contains(&"New(1).connection-point-pattern.xml".to_string()),
            "{names:?}"
        );
        // Into a second database.
        s.create_parts_database(&tmp.path().join("B")).unwrap();
        let out = s
            .import_parts(&[file], Behaviour::AddNew, "", "", false)
            .unwrap();
        assert_eq!(out.added, 2, "{:?}", out.warnings);
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert!(parts::find(doc, "P/1", "").is_some());
        // CSV with a scheme: update existing only.
        let a = Assignment {
            map: vec![
                ("No".into(), "part_number".into()),
                (
                    "Price".into(),
                    "purchase_price_price_unit_currency_1".into(),
                ),
            ],
            ..Default::default()
        };
        s.save_assignment("Prices", &a).unwrap();
        let csv = tmp.path().join("prices.csv");
        std::fs::write(&csv, "No;Price\nP/1;9.5\nNEW;1\n").unwrap();
        let out = s
            .import_parts(&[csv], Behaviour::UpdateExisting, "Prices", "", false)
            .unwrap();
        assert_eq!((out.updated, out.added), (1, 0));
        let doc = &s.parts.as_ref().unwrap().session.doc;
        assert_eq!(
            parts::find(doc, "P/1", "")
                .unwrap()
                .get("part.purchase_price_price_unit_currency_1"),
            Some(&Value::Dec(9.5))
        );
        let _ = (p, Change::Remove(p));
    }
}
