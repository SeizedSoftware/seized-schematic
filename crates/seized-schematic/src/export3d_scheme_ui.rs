//! The editors of the 3D exchange schemes (ADR-0246; spec P3D-047, MFG-019, MFG-039,
//! MFG-040): the scheme toolbar over one kind of values, the output rules every export
//! shares, and the STEP and IFC options.

use eframe::egui;
use seized_core::export3d::ifc::{
    self, IfcObject, IfcOptions, IfcVersion, ObjectRule, PropertyRule, SetProperty, Source,
    ValueType,
};
use seized_core::export3d::{StepOptions, StepVersion, scheme as sc};
use seized_core::machining::{Naming, Output, Subdirectories};
use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin, SchemeSet};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::i18n::I18n;
use crate::state::AppState;

/// The scheme a dialog works with: its values as edited, and the toolbar's fields.
#[derive(Debug, Clone, PartialEq)]
pub struct Chosen<T> {
    group: String,
    shipped: T,
    /// What the shipped scheme is called, when not Default.
    shipped_label: Option<&'static str>,
    pub scheme: String,
    /// The name typed for New and Copy, or the file for Import.
    pub name: String,
    pub values: T,
}

impl<T: Clone + Serialize + DeserializeOwned> Chosen<T> {
    /// The Default scheme of `group`.
    pub fn new(state: &AppState, group: &str, shipped: T) -> Chosen<T> {
        let mut c = Chosen {
            group: group.into(),
            values: shipped.clone(),
            shipped,
            shipped_label: None,
            scheme: DEFAULT_SCHEME.into(),
            name: String::new(),
        };
        // An unreadable Default leaves the shipped values.
        let _ = c.select(state, DEFAULT_SCHEME);
        c
    }

    /// The shipped scheme is called `label` (RTE-034).
    pub fn labelled(mut self, label: &'static str) -> Chosen<T> {
        self.shipped_label = Some(label);
        self
    }

    /// The schemes: Default and the user's.
    fn set(&self, state: &AppState) -> SchemeSet {
        let mut set = SchemeSet::new(&self.group, sc::to_values(&self.shipped));
        let user = state.env.user();
        let _ = seized_store::scheme_store::load(&mut set, &state.config, &user, None);
        set.default_label = self.shipped_label;
        set
    }

    /// Shows scheme `name`; Default when empty.
    pub fn select(&mut self, state: &AppState, name: &str) -> Result<(), String> {
        let name = match name.trim() {
            "" => DEFAULT_SCHEME,
            n => n,
        };
        self.values = self
            .set(state)
            .get(name)
            .and_then(|s| sc::from_values(&s.values))
            .ok_or_else(|| format!("There is no export scheme {name}"))?;
        self.scheme = name.into();
        Ok(())
    }

    /// The toolbar and the name field; what a command failed with.
    pub fn bar(&mut self, ui: &mut egui::Ui, i: &I18n, state: &mut AppState) -> Result<(), String> {
        self.bar_checked(ui, i, state, |_| Ok(()))
    }

    /// [`Self::bar`], storing only values `check` accepts.
    pub fn bar_checked(
        &mut self,
        ui: &mut egui::Ui,
        i: &I18n,
        state: &mut AppState,
        check: impl FnOnce(&T) -> Result<(), String>,
    ) -> Result<(), String> {
        let mut set = self.set(state);
        let cmd = crate::widgets::scheme_bar(ui, i, &self.group, &set, &self.scheme);
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Name"));
            ui.text_edit_singleline(&mut self.name).labelled_by(l.id);
        });
        let Some(cmd) = cmd else { return Ok(()) };
        if matches!(
            cmd,
            crate::widgets::SchemeCmd::New | crate::widgets::SchemeCmd::Save
        ) {
            check(&self.values)?;
        }
        let values = sc::to_values(&self.values);
        let root = state.config.root.clone();
        let target = crate::widgets::SchemeTarget {
            set: &mut set,
            selected: &self.scheme,
            origin: SchemeOrigin::User,
            config_root: &root,
        };
        let out = crate::widgets::run_scheme_cmd(cmd, target, &mut self.name, || values, i)?;
        if out.changed {
            state.save_scheme_set(&set)?;
        }
        if let Some(name) = out.selected {
            self.select(state, &name)?;
        }
        if let Some(s) = out.status {
            state.status = s;
        }
        Ok(())
    }
}

/// The name of property `key` in the first of `classes` that has it, else the key.
pub(crate) fn property_name(i: &I18n, classes: &[&str], key: &str) -> String {
    let registry = seized_core::props::PropertyRegistry::shared();
    classes
        .iter()
        .find_map(|c| registry.get(c, key))
        .map_or_else(|| key.to_string(), |d| i.tr(&d.name).to_string())
}

/// A menu named `label` with the properties of `classes` and a find field; the key chosen.
pub(crate) fn property_menu(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    classes: &[&str],
) -> Option<String> {
    let mut chosen = None;
    ui.menu_button(label, |ui| {
        let id = ui.scope_id().with("find");
        let mut find: String = ui.data(|d| d.get_temp(id)).unwrap_or_default();
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut find).labelled_by(l.id);
        });
        egui::ScrollArea::vertical()
            .max_height(260.0)
            .show(ui, |ui| {
                for class in classes {
                    for (key, name) in crate::form_editor::find_properties(class, &find, "") {
                        if ui.button(i.tr(&name)).on_hover_text(&key).clicked() {
                            chosen = Some(key);
                            ui.close();
                        }
                    }
                    ui.separator();
                }
            });
        ui.data_mut(|d| d.insert_temp(id, find));
    });
    chosen
}

/// A list of property keys: each a button that removes it, a menu that adds one, and with
/// `separators` a menu of texts between them.
pub(crate) fn property_list(
    ui: &mut egui::Ui,
    i: &I18n,
    keys: &mut Vec<String>,
    classes: &[&str],
    separators: bool,
) {
    let mut remove = None;
    for (k, key) in keys.iter().enumerate() {
        let label = property_name(i, classes, key);
        if ui
            .button(format!("{label} ×"))
            .on_hover_text(i.tr("Remove"))
            .clicked()
        {
            remove = Some(k);
        }
    }
    if let Some(k) = remove {
        keys.remove(k);
    }
    keys.extend(property_menu(ui, i, i.tr("Add property"), classes));
    if separators {
        ui.menu_button(i.tr("Add separator"), |ui| {
            for s in ["-", "_", ".", " ", "+", "="] {
                if ui.button(format!("'{s}'")).clicked() {
                    keys.push(format!("'{s}'"));
                    ui.close();
                }
            }
        });
    }
}

/// How files are named (P3D-047, MFG-040): by number, by `designation`, or from properties
/// of `classes`.
pub fn naming_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    designation: &str,
    naming: &mut Naming,
    classes: &[&str],
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr(label));
        ui.push_id(label, |ui| {
            ui.radio_value(naming, Naming::Consecutive, i.tr("Consecutive number"));
            ui.radio_value(naming, Naming::ItemDesignation, i.tr(designation));
            let properties = matches!(naming, Naming::Properties(_));
            if ui.radio(properties, i.tr("From properties")).clicked() && !properties {
                *naming = Naming::Properties(Vec::new());
            }
            if let Naming::Properties(keys) = naming {
                property_list(ui, i, keys, classes, true);
            }
        });
    });
}

/// Which subdirectories the files go into: none, with `structure` a level per structure
/// designation of the item, or a level per property.
pub fn subdirectories_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    output: &mut Output,
    classes: &[&str],
    structure: bool,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Subdirectories"));
        let s = &mut output.subdirectories;
        ui.radio_value(s, Subdirectories::None, i.tr("None"));
        if structure {
            let by_structure = Subdirectories::ProjectStructure;
            ui.radio_value(s, by_structure, i.tr("Project structure"));
        }
        let properties = matches!(s, Subdirectories::Properties(_));
        // Its own id: the file names have a choice of the same name.
        ui.push_id("subdirectories", |ui| {
            if ui.radio(properties, i.tr("One per property")).clicked() && !properties {
                *s = Subdirectories::Properties(Vec::new());
            }
            if let Subdirectories::Properties(keys) = s {
                property_list(ui, i, keys, classes, false);
            }
        });
    });
}

/// The output directory field.
pub fn directory_ui(ui: &mut egui::Ui, i: &I18n, output: &mut Output) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Output directory"));
        ui.text_edit_singleline(&mut output.directory)
            .labelled_by(l.id);
    });
}

/// The STEP options every STEP export has (P3D-047, MFG-040).
pub fn step_options_ui(ui: &mut egui::Ui, i: &I18n, s: &mut StepOptions) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("STEP format version"));
        egui::ComboBox::from_id_salt("step_version")
            .selected_text(s.version.label())
            .show_ui(ui, |ui| {
                for v in StepVersion::ALL {
                    ui.selectable_value(&mut s.version, v, v.label());
                }
            })
            .response
            .labelled_by(l.id);
    });
    ui.checkbox(&mut s.auxiliary, i.tr("Export auxiliary elements"))
        .on_hover_text(
            i.tr("Routing paths and ranges, wiring cut-outs and restricted areas, as lines"),
        );
    ui.checkbox(&mut s.connections, i.tr("Export routing connections"));
    ui.checkbox(&mut s.strips_as_blocks, i.tr("Terminal strips as blocks"));
    ui.checkbox(
        &mut s.macros_as_cuboids,
        i.tr("3D macros, rails and wire ducts as cuboids"),
    );
}

fn object_choice(ui: &mut egui::Ui, id: (&str, usize), label: egui::Id, o: &mut IfcObject) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(o.label())
        .show_ui(ui, |ui| {
            for x in IfcObject::ALL {
                ui.selectable_value(o, x, x.label());
            }
        })
        .response
        .labelled_by(label);
}

fn source_choice(ui: &mut egui::Ui, i: &I18n, id: (&str, usize), label: egui::Id, s: &mut Source) {
    egui::ComboBox::from_id_salt(id)
        .selected_text(i.tr(s.label()))
        .width(80.0)
        .show_ui(ui, |ui| {
            for x in Source::ALL {
                ui.selectable_value(s, x, i.tr(x.label()));
            }
        })
        .response
        .labelled_by(label);
}

/// The property a table row reads, as a menu of its source's properties.
fn key_choice(ui: &mut egui::Ui, i: &I18n, id: (&str, usize), source: Source, key: &mut String) {
    let class = match source {
        Source::Function => seized_core::function::CLASS,
        Source::Part => seized_core::parts::CLASS,
    };
    let label = if key.is_empty() {
        i.tr("Choose a property").to_string()
    } else {
        property_name(i, &[class], key)
    };
    ui.push_id(id, |ui| {
        if let Some(k) = property_menu(ui, i, &label, &[class]) {
            *key = k;
        }
    });
}

/// The IFC options (P3D-047): the version, the object table and the properties table. A
/// failed import of property sets is returned.
pub fn ifc_options_ui(
    ui: &mut egui::Ui,
    i: &I18n,
    state: &AppState,
    o: &mut IfcOptions,
) -> Result<(), String> {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("IFC version"));
        egui::ComboBox::from_id_salt("ifc_version")
            .selected_text(o.version.label())
            .show_ui(ui, |ui| {
                for v in IfcVersion::ALL {
                    ui.selectable_value(&mut o.version, v, v.label());
                }
            })
            .response
            .labelled_by(l.id);
    });
    ui.collapsing(i.tr("IFC objects"), |ui| objects_ui(ui, i, &mut o.objects));
    ui.collapsing(i.tr("IFC properties"), |ui| {
        properties_ui(ui, i, &mut o.properties, &o.sets);
        if !ui.button(i.tr("Import property sets…")).clicked() {
            return Ok(());
        }
        let Some(file) = state
            .picker
            .open_file(&state.projects_dir, crate::picker::FileKind::Table)
        else {
            return Ok(());
        };
        o.sets = read_property_sets(&file)?;
        Ok(())
    })
    .body_returned
    .unwrap_or(Ok(()))
}

/// The property sets of the Excel or CSV file `file` (P3D-047).
pub fn read_property_sets(file: &std::path::Path) -> Result<Vec<SetProperty>, String> {
    // A spreadsheet writes CSV with semicolons where the comma is the decimal separator.
    let sep = std::fs::read(file)
        .map_err(|e| format!("{}: {e}", file.display()))?
        .split(|b| *b == b'\n')
        .next()
        .filter(|line| line.contains(&b';'))
        .map_or(',', |_| ';');
    let rows: Vec<Vec<String>> = seized_io::config_table::read_table(file, sep)?
        .into_iter()
        .next()
        .map(|s| s.rows)
        .unwrap_or_default();
    let sets = ifc::read_sets(&rows).map_err(|e| format!("{}: {e}", file.display()))?;
    if sets.is_empty() {
        return Err(format!("{}: no property sets", file.display()));
    }
    Ok(sets)
}

fn objects_ui(ui: &mut egui::Ui, i: &I18n, rows: &mut Vec<ObjectRule>) {
    let mut remove = None;
    egui::Grid::new("ifc_objects").striped(true).show(ui, |ui| {
        let heads = ["Source", "Property", "Value", "IFC object", "Geometry"]
            .map(|t| ui.strong(i.tr(t)).id);
        ui.end_row();
        for (k, r) in rows.iter_mut().enumerate() {
            source_choice(ui, i, ("object_source", k), heads[0], &mut r.source);
            key_choice(ui, i, ("object_key", k), r.source, &mut r.key);
            field(ui, &mut r.value, 200.0).labelled_by(heads[2]);
            object_choice(ui, ("object_class", k), heads[3], &mut r.object);
            ui.checkbox(&mut r.graphics, "").labelled_by(heads[4]);
            if ui.small_button("-").on_hover_text(i.tr("Remove")).clicked() {
                remove = Some(k);
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        rows.remove(k);
    }
    if ui.button(i.tr("Add IFC object")).clicked() {
        rows.push(ObjectRule {
            source: Source::Function,
            key: seized_core::function::DEFINITION_KEY.into(),
            value: "*".into(),
            object: IfcObject::default(),
            graphics: true,
        });
    }
}

fn properties_ui(ui: &mut egui::Ui, i: &I18n, rows: &mut Vec<PropertyRule>, sets: &[SetProperty]) {
    let mut remove = None;
    egui::Grid::new("ifc_properties")
        .striped(true)
        .show(ui, |ui| {
            let heads = [
                "IFC object",
                "Source",
                "Property",
                "IFC property set",
                "IFC property",
                "Value type",
            ]
            .map(|t| ui.strong(i.tr(t)).id);
            ui.end_row();
            for (k, r) in rows.iter_mut().enumerate() {
                egui::ComboBox::from_id_salt(("property_object", k))
                    .selected_text(r.object.map_or_else(|| i.tr("All"), |o| o.label()))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut r.object, None, i.tr("All"));
                        for x in IfcObject::ALL {
                            ui.selectable_value(&mut r.object, Some(x), x.label());
                        }
                    })
                    .response
                    .labelled_by(heads[0]);
                source_choice(ui, i, ("property_source", k), heads[1], &mut r.source);
                key_choice(ui, i, ("property_key", k), r.source, &mut r.key);
                let t = &mut r.target;
                ui.horizontal(|ui| {
                    field(ui, &mut t.set, 130.0).labelled_by(heads[3]);
                    if !sets.is_empty() {
                        ui.push_id(("imported", k), |ui| {
                            ui.menu_button("…", |ui| {
                                egui::ScrollArea::vertical()
                                    .max_height(260.0)
                                    .show(ui, |ui| {
                                        for s in sets {
                                            let label = format!("{}: {}", s.set, s.name);
                                            if ui.button(label).clicked() {
                                                *t = s.clone();
                                                ui.close();
                                            }
                                        }
                                    });
                            })
                            .response
                            .on_hover_text(i.tr("Imported property sets"));
                        });
                    }
                });
                field(ui, &mut t.name, 130.0).labelled_by(heads[4]);
                let shown = |v: ValueType| {
                    let (name, unit) = v.names();
                    if unit.is_empty() {
                        i.tr(name).to_string()
                    } else {
                        format!("{name} ({unit})")
                    }
                };
                egui::ComboBox::from_id_salt(("property_type", k))
                    .selected_text(shown(t.value_type))
                    .show_ui(ui, |ui| {
                        for v in ValueType::ALL {
                            ui.selectable_value(&mut t.value_type, v, shown(v));
                        }
                    })
                    .response
                    .labelled_by(heads[5]);
                if ui.small_button("-").on_hover_text(i.tr("Remove")).clicked() {
                    remove = Some(k);
                }
                ui.end_row();
            }
        });
    if let Some(k) = remove {
        rows.remove(k);
    }
    if ui.button(i.tr("Add IFC property")).clicked() {
        rows.push(PropertyRule::default());
    }
}

/// A text field of a fixed width in a table: a grid gives a plain one no more than the width
/// of the column's heading.
pub(crate) fn field(ui: &mut egui::Ui, text: &mut String, width: f32) -> egui::Response {
    let height = ui.spacing().interact_size.y;
    ui.add_sized([width, height], egui::TextEdit::singleline(text))
}

/// Files made and not yet written, because some of them exist (the overwrite prompt of
/// P3D-047 and MFG-019).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Pending {
    files: Vec<crate::export3d_ui::Written>,
    existing: usize,
}

impl Pending {
    /// Writes `files`, or keeps them to ask when some exist: the paths written.
    pub fn write(
        files: Vec<crate::export3d_ui::Written>,
    ) -> Result<Result<Vec<std::path::PathBuf>, Pending>, String> {
        let existing = files.iter().filter(|(p, _)| p.exists()).count();
        if existing > 0 {
            return Ok(Err(Pending { files, existing }));
        }
        crate::export3d_ui::write_all(files).map(Ok)
    }

    /// The question; `Some(true)` to overwrite, `Some(false)` not to.
    pub fn ui(&self, ui: &mut egui::Ui, i: &I18n) -> Option<bool> {
        let mut answer = None;
        ui.separator();
        ui.label(
            i.tr("{n} of the files exist. Overwrite them?")
                .replace("{n}", &self.existing.to_string()),
        );
        ui.horizontal(|ui| {
            if ui.button(i.tr("Overwrite")).clicked() {
                answer = Some(true);
            }
            if ui.button(i.tr("Cancel")).clicked() {
                answer = Some(false);
            }
        });
        answer
    }

    pub fn overwrite(self) -> Result<Vec<std::path::PathBuf>, String> {
        crate::export3d_ui::write_all(self.files)
    }
}
