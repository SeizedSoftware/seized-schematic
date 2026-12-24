//! Parts data, archives and instructions for the configurator (T11.35, T11.36; spec ECM-050,
//! ECU-049, ECU-052, ECU-054 to ECU-056, ECA-043, ECA-044): the parts database filtered into
//! the parts mapping file and a map parameter, the mapping file mirrored into an SQL data
//! source, parts archives and macro-plus-parts archives, the instruction file with the
//! macros, and the legacy typical-definition file refused.

use std::path::PathBuf;

use seized_core::action::{ActionDef, ActionError, Channels, Param};
use seized_core::config_component::{self as cc, Datum};
use seized_core::config_model as cm;
use seized_core::config_parts as cp;
use seized_core::object::ObjectId;

use crate::state::AppState;

/// The name of the bundled macro project template (ECA-044): the program's own defaults.
pub const BUNDLED_TEMPLATE: &str = "IEC_bsc";

fn variable(s: &AppState, k: &str) -> String {
    s.model_var(&format!("config_model.{k}")).trim().to_string()
}

impl AppState {
    /// The parts database the configurator reads (ECA-043): the application's own when the
    /// server, catalog and user are empty; another is not opened from here yet.
    pub fn config_parts_db(&self) -> Result<&seized_core::object::Document, String> {
        let server = variable(self, "parts_db_server");
        let catalog = variable(self, "parts_db_catalog");
        if !server.is_empty() || !catalog.is_empty() {
            return Err(format!(
                "The parts database {server}/{catalog} is opened through Parts management; \
                 with the server and catalog empty the configurator uses the open one"
            ));
        }
        self.parts
            .as_ref()
            .map(|p| &p.session.doc)
            .ok_or_else(|| "No parts database is open".into())
    }

    /// The parts mapping file (ECU-049).
    fn parts_mapping_file(&self) -> Result<PathBuf, String> {
        let v = self.model_var("config_model.parts_mapping_file");
        let p = PathBuf::from(
            self.project_path_vars()
                .expand(v.trim())
                .map_err(|e| e.to_string())?,
        );
        Ok(if p.is_absolute() {
            p
        } else {
            self.config_base_dir().join(p)
        })
    }

    /// Get parts data (ECM-050, ECU-049): the parts the filter parameter of component
    /// `component` takes, written as a parts package to the parts mapping file and loaded
    /// into its parts-data map parameter.
    pub fn get_parts_data(&mut self, component: ObjectId) -> Result<usize, String> {
        self.log_config_action("Get parts data");
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let filter_name = variable(self, "parts_filter_parameter");
        let filter: Vec<(String, String)> = if cc::has_parameter(&doc, component, &filter_name) {
            match cc::value(&doc, component, &filter_name)? {
                Datum::Map(_, m) => m
                    .iter()
                    .map(|(k, v)| {
                        (
                            seized_core::config_discipline::text_of(&doc, k),
                            seized_core::config_discipline::text_of(&doc, v),
                        )
                    })
                    .collect(),
                Datum::Null => Vec::new(),
                other => {
                    return Err(format!(
                        "{filter_name} is a map of property and value, not {}",
                        seized_core::config_discipline::text_of(&doc, &other)
                    ));
                }
            }
        } else {
            Vec::new()
        };
        let pkg = {
            let parts = self.config_parts_db()?;
            let ids: Vec<ObjectId> = seized_core::parts::parts(parts).map(|o| o.id).collect();
            let all = seized_core::parts_exchange::export(
                parts,
                &ids,
                false,
                seized_core::parts_exchange::LengthUnit::default(),
            );
            cp::filter_package(&all, &filter)
        };
        let file = self.parts_mapping_file()?;
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        std::fs::write(&file, seized_store::parts_xml::to_xml(&pkg))
            .map_err(|e| format!("{}: {e}", file.display()))?;
        let map = cp::parts_map(&pkg);
        let n = match &map {
            Datum::Map(_, m) => m.len(),
            _ => 0,
        };
        let data_name = variable(self, "parts_data_parameter");
        let c = cc::set_value(&doc, component, &data_name, &map)?;
        self.config_commit("Get parts data", vec![c])?;
        Ok(n)
    }

    /// Sync parts XML to the database (ECU-049): the parts mapping file's parts written into
    /// the table of the data source the preferences name, replacing it.
    pub fn sync_parts_to_db(&mut self) -> Result<usize, String> {
        self.log_config_action("Synchronize parts data");
        let file = self.parts_mapping_file()?;
        let text = std::fs::read_to_string(&file)
            .map_err(|e| format!("{}: {e} (get the parts data first)", file.display()))?;
        let pkg = seized_store::parts_xml::from_xml(&text)?;
        let (columns, rows) = cp::table(&pkg);
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let name = variable(self, "parts_data_source");
        let id = seized_core::config_action::named(doc, &name)
            .filter(|o| o.class == seized_core::config_source::SOURCE_CLASS)
            .map(|o| o.id)
            .ok_or_else(|| format!("There is no data source {name}"))?;
        let mut src = seized_core::config_source::source(doc, id, &|k| self.config_env(k))?;
        if src.kind.is_file() {
            if seized_core::config_resource::internal(doc, id).is_some() {
                return Err(format!(
                    "{name} is kept in the model: externalize its file to write into it"
                ));
            }
            src.file = self.resource_file(id, &src.file)?.display().to_string();
        }
        let table = match variable(self, "parts_table") {
            t if t.is_empty() => "parts".to_string(),
            t => t,
        };
        let w = self
            .config_workbench
            .as_ref()
            .ok_or("The configurator is not open")?;
        w.sources
            .replace_table(&self.config_base_dir(), &src, &table, &columns, &rows)?;
        Ok(rows.len())
    }

    /// Generate parts archive (ECU-054): a ZIP holding the part description and the part
    /// image below the company code, each under its path shortened below `partxml` and
    /// `pictures`, written into `target` (relative to the model folder) as `<project>.zip`.
    /// Empty paths and code come from the schematic's parameters the preferences name.
    pub fn generate_parts_archive(
        &mut self,
        project: ObjectId,
        part_xml: &str,
        picture: &str,
        company: &str,
        target: &str,
    ) -> Result<PathBuf, String> {
        let plan = self.schematic_plan(project)?;
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let from = |v: &str, k: &str| -> String {
            if !v.trim().is_empty() {
                return v.trim().to_string();
            }
            let p = variable(self, k);
            plan.diagram
                .filter(|d| cc::has_parameter(&doc, *d, &p))
                .and_then(|d| cc::value(&doc, d, &p).ok())
                .map(|d| seized_core::config_discipline::text_of(&doc, &d))
                .unwrap_or_default()
        };
        let (xml, pic, code) = (
            from(part_xml, "part_xml_parameter"),
            from(picture, "picture_parameter"),
            from(company, "company_code_parameter"),
        );
        if !cp::valid_company_code(&code) {
            return Err(format!(
                "{code:?} is no company code: a folder name, not empty"
            ));
        }
        let mut files: Vec<(String, Vec<u8>)> = Vec::new();
        for (path, folder, marker) in [(&xml, "partxml", "partxml"), (&pic, "pictures", "picture")]
        {
            if path.is_empty() {
                continue;
            }
            let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            files.push((
                format!("{code}/{folder}/{}", cp::shortened(path, marker)),
                bytes,
            ));
        }
        if files.is_empty() {
            return Err("Name the part description or the picture".into());
        }
        let name = doc
            .get(project)
            .map(cm::name)
            .unwrap_or_default()
            .to_string();
        self.write_archive(target, &format!("{name}.zip"), &files)
    }

    /// The ZIP of `files` written as `name` into `target`, relative to the model folder.
    fn write_archive(
        &mut self,
        target: &str,
        name: &str,
        files: &[(String, Vec<u8>)],
    ) -> Result<PathBuf, String> {
        let dir = {
            let t = PathBuf::from(target.trim());
            if t.is_absolute() {
                t
            } else {
                self.config_base_dir().join(t)
            }
        };
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let refs: Vec<(&str, Vec<u8>)> =
            files.iter().map(|(n, b)| (n.as_str(), b.clone())).collect();
        let out = dir.join(name);
        std::fs::write(&out, seized_io::list_file::zip(&refs))
            .map_err(|e| format!("{}: {e}", out.display()))?;
        self.status = format!("Wrote {}", out.display());
        Ok(out)
    }

    /// Generate macro and parts archive (ECU-055, ECA-044): the schematic of `project`, which
    /// must have exactly one page, generated, its page saved as a page macro and packed with a
    /// part description built from the part-attributes parameter into `<part number>.zip`.
    /// The macro project template may only be the bundled one.
    pub fn generate_macro_archive(
        &mut self,
        project: ObjectId,
        target: &str,
    ) -> Result<PathBuf, String> {
        let template = variable(self, "archive_template");
        if !template.is_empty() && template != BUNDLED_TEMPLATE {
            return Err(format!(
                "Archives are generated on the bundled template {BUNDLED_TEMPLATE}, not {template}"
            ));
        }
        let plan = self.schematic_plan(project)?;
        if plan.pages.len() != 1 {
            return Err(format!(
                "A macro archive is made of a schematic with exactly one page, not {}",
                plan.pages.len()
            ));
        }
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let d = plan.diagram.ok_or("The project has no schematic")?;
        let attributes = variable(self, "part_attributes_parameter");
        let attrs: Vec<(String, String)> = match cc::has_parameter(&doc, d, &attributes)
            .then(|| cc::value(&doc, d, &attributes))
            .transpose()?
        {
            Some(Datum::Map(_, m)) => m
                .iter()
                .map(|(k, v)| {
                    (
                        seized_core::config_discipline::text_of(&doc, k),
                        seized_core::config_discipline::text_of(&doc, v),
                    )
                })
                .collect(),
            _ => Vec::new(),
        };
        let number = attrs
            .iter()
            .find(|(k, _)| k == "part_number")
            .map(|(_, v)| v.clone())
            .filter(|v| !v.trim().is_empty())
            .ok_or_else(|| format!("{attributes} names no part_number"))?;
        let macro_name = {
            let p = variable(self, "macro_path_parameter");
            cc::has_parameter(&doc, d, &p)
                .then(|| cc::value(&doc, d, &p).ok())
                .flatten()
                .map(|v| seized_core::config_discipline::text_of(&doc, &v))
                .filter(|v| !v.trim().is_empty())
                .unwrap_or_else(|| number.clone())
        };
        // The page is generated afresh and saved as a page macro beside the archive's parts.
        let scratch = self
            .config_temp_dir()
            .join(format!("seized-archive-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&scratch);
        std::fs::create_dir_all(&scratch).map_err(|e| e.to_string())?;
        self.generate_schematic_project(project, None, crate::config_generate_ui::Reuse::Fresh)?;
        let pages: Vec<ObjectId> = {
            let pdoc = self.project_doc()?;
            pdoc.of_class(seized_core::props::class::PAGE)
                .map(|p| p.id)
                .collect()
        };
        let macro_file = scratch.join(format!("{macro_name}.sschpm"));
        self.write_page_macro(
            &pages,
            &macro_file,
            &macro_name,
            seized_core::macros::Variant::new('A'),
            false,
        )
        .map_err(|e| e.to_string())?;
        let mut part = seized_core::parts_exchange::Element::new("part");
        part.attrs = attrs;
        let pkg = seized_core::parts_exchange::Element {
            name: "parts-package".into(),
            attrs: Vec::new(),
            children: vec![part],
        };
        let files = vec![
            (
                format!("macros/{macro_name}.sschpm"),
                std::fs::read(&macro_file).map_err(|e| e.to_string())?,
            ),
            (
                format!("partxml/{number}.xml"),
                seized_store::parts_xml::to_xml(&pkg).into_bytes(),
            ),
        ];
        let _ = std::fs::remove_dir_all(&scratch);
        self.write_archive(target, &format!("{number}.zip"), &files)
    }

    /// Generate instruction XML and macros (ECU-056): the schematic's pages and fragments
    /// with their macro files and values, the macros copied beside; into `target` (relative
    /// to the model folder), else the user's temporary `EcExport` folder.
    pub fn generate_instructions(
        &mut self,
        project: ObjectId,
        target: &str,
    ) -> Result<PathBuf, String> {
        let plan = self.schematic_plan(project)?;
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let dir = if target.trim().is_empty() {
            self.config_temp_dir().join("EcExport")
        } else {
            let t = PathBuf::from(target.trim());
            if t.is_absolute() {
                t
            } else {
                self.config_base_dir().join(t)
            }
        };
        std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let mut entries = Vec::new();
        let copy = |s: &AppState, component: ObjectId, resource: &str| -> Result<String, String> {
            let src = s.resource_file(component, resource)?;
            let name = src
                .file_name()
                .map_or_else(|| "macro".into(), |n| n.to_string_lossy().into_owned());
            std::fs::copy(&src, dir.join(&name)).map_err(|e| format!("{}: {e}", src.display()))?;
            Ok(name)
        };
        for (k, p) in plan.pages.iter().enumerate() {
            let page_name = (k + 1).to_string();
            let file = copy(self, p.placed.component, &p.placed.resource)?;
            entries.push(cp::Instruction {
                component: cm::absolute_name(&doc, p.placed.component),
                kind: "page",
                page: page_name.clone(),
                macro_file: file,
                values: p.placed.values.clone(),
            });
            for socket in &p.sockets {
                for f in &socket.fragments {
                    let file = copy(self, f.placed.component, &f.placed.resource)?;
                    entries.push(cp::Instruction {
                        component: cm::absolute_name(&doc, f.placed.component),
                        kind: "fragment",
                        page: page_name.clone(),
                        macro_file: file,
                        values: f.placed.values.clone(),
                    });
                }
            }
        }
        let name = doc
            .get(project)
            .map(cm::name)
            .unwrap_or_default()
            .to_string();
        let out = dir.join(format!("{name}.xml"));
        std::fs::write(&out, cp::instruction_xml(&name, &entries))
            .map_err(|e| format!("{}: {e}", out.display()))?;
        Ok(out)
    }
}

/// The project a command names, by project name or a component's absolute name.
fn project_of(s: &AppState, name: &str) -> Result<ObjectId, String> {
    let doc = s.config_doc().ok_or("Open the configurator first")?;
    let name = name.trim();
    cm::assemblies(doc, cm::AssemblyKind::Project)
        .into_iter()
        .find(|p| cm::name(p) == name)
        .map(|p| p.id)
        .or_else(|| {
            seized_core::config_action::named(doc, name)
                .and_then(|o| cm::assembly_of(doc, o.id))
                .filter(|a| cm::kind(a) == Some(cm::AssemblyKind::Project))
                .map(|a| a.id)
        })
        .ok_or_else(|| format!("There is no project or component {name}"))
}

/// The commands (ECU-049, ECU-052, ECU-054 to ECU-056).
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    let off_ribbon = Channels::new(true, true, false);
    const COMPONENT: &[Param] = &[Param::required(
        "Component",
        "The component, by absolute name",
    )];
    const ARCHIVE: &[Param] = &[
        Param::required("Project", "The project, or one of its components"),
        Param::optional(
            "Target",
            "The folder, relative to the model or absolute",
            "archives",
        ),
        Param::optional(
            "PartXml",
            "The part description file (the schematic's parameter when empty)",
            "",
        ),
        Param::optional(
            "Picture",
            "The part image (the schematic's parameter when empty)",
            "",
        ),
        Param::optional(
            "CompanyCode",
            "The company code (the schematic's parameter when empty)",
            "",
        ),
    ];
    const MACRO_ARCHIVE: &[Param] = &[
        Param::required("Project", "The project, or one of its components"),
        Param::optional(
            "Target",
            "The folder, relative to the model or absolute",
            "archives",
        ),
    ];
    const INSTRUCTIONS: &[Param] = &[
        Param::required("Project", "The project, or one of its components"),
        Param::optional(
            "Target",
            "The folder; the temporary EcExport folder when empty",
            "",
        ),
    ];
    const TYPICAL: &[Param] = &[Param::required("File", "The typical-definition file")];
    type Run = fn(&mut AppState, &dyn Fn(&str) -> String) -> Result<(), String>;
    let commands: [(&str, &str, &str, &[Param], Run); 6] = [
        (
            "customizing.get_parts_data",
            "Get parts data",
            "Read the filtered parts into the parts mapping file and the map parameter (ECU-049)",
            COMPONENT,
            |s, get| {
                let doc = s.config_doc().ok_or("Open the configurator first")?;
                let c = seized_core::config_action::named(doc, get("Component").trim())
                    .map(|o| o.id)
                    .ok_or_else(|| format!("There is no component {}", get("Component")))?;
                s.get_parts_data(c).map(drop)
            },
        ),
        (
            "customizing.sync_parts_xml_to_db",
            "Synchronize parts data to the database",
            "Write the parts mapping file into the parts data source (ECU-049)",
            COMPONENT,
            |s, _| s.sync_parts_to_db().map(drop),
        ),
        (
            "config.generate_parts_archive",
            "Generate parts archive",
            "Pack the part description and image into an archive (ECU-054)",
            ARCHIVE,
            |s, get| {
                let p = project_of(s, &get("Project"))?;
                s.generate_parts_archive(
                    p,
                    &get("PartXml"),
                    &get("Picture"),
                    &get("CompanyCode"),
                    &get("Target"),
                )
                .map(drop)
            },
        ),
        (
            "config.generate_macro_archive",
            "Generate macro and parts archive",
            "A one-page schematic as a macro packed with its part description (ECU-055)",
            MACRO_ARCHIVE,
            |s, get| {
                let p = project_of(s, &get("Project"))?;
                s.generate_macro_archive(p, &get("Target")).map(drop)
            },
        ),
        (
            "config.generate_instructions",
            "Generate instruction file and macros",
            "The schematic's pages and fragments with their macros into a folder (ECU-056)",
            INSTRUCTIONS,
            |s, get| {
                let p = project_of(s, &get("Project"))?;
                s.generate_instructions(p, &get("Target")).map(drop)
            },
        ),
        (
            "config.generate_from_typical",
            "Generate project from typical definition",
            "The legacy typical-definition file is refused (ECU-052)",
            TYPICAL,
            |_, get| {
                Err(format!(
                    "{}: the legacy single-file typical-definition format has no specification \
                     and is not read (KNOWN-GAPS, ECU-052); describe the project as an IMX file instead",
                    get("File")
                ))
            },
        ),
    ];
    for (id, label, help, params, run) in commands {
        r.register(
            ActionDef::new(id, label, help)
                .params(params)
                .channels(off_ribbon),
            move |s: &mut AppState, ctx| {
                let get = |k: &str| ctx.get(k).unwrap_or_default().to_string();
                run(s, &get).map_err(ActionError::Failed)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    /// The configurator open on a model with a component F (map parameters PartsData and
    /// PartsDataFilter), and a parts database of two SIE parts and one PXC part.
    fn setup(s: &mut AppState, dir: &std::path::Path) -> ObjectId {
        s.create_parts_database(&dir.join("Parts")).unwrap();
        {
            let db = s.parts.as_mut().unwrap();
            for short in ["SIE", "PXC"] {
                let (_, c) = seized_core::parts::new_address(
                    &db.session.doc,
                    db.root,
                    seized_core::parts::AddressKind::ManufacturerSupplier,
                    short,
                    short,
                )
                .unwrap();
                db.session.commit("a", vec![c]).unwrap();
            }
            for (number, maker) in [("SIE.1", "SIE"), ("PXC.2", "PXC"), ("SIE.3", "SIE")] {
                let (id, c) =
                    seized_core::parts::new_part(&db.session.doc, db.root, number, "").unwrap();
                db.session.commit("p", vec![c]).unwrap();
                db.session
                    .commit(
                        "m",
                        vec![seized_core::command::Change::set(
                            id,
                            seized_core::parts::MANUFACTURER_KEY,
                            Value::Text(maker.into()),
                        )],
                    )
                    .unwrap();
            }
        }
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let f = s.new_config_class(l, "Feeder", cc::MECHATRONIC).unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(f, &[], true);
        for (n, ty, v) in [
            ("PartsData", "Map", ""),
            (
                "PartsDataFilter",
                "Map",
                "=Map{Pair{'manufacturer', 'SIE'}}",
            ),
        ] {
            cs.push(cc::add_parameter(&doc, f, n, ty, "", v).unwrap().1);
        }
        s.config_commit("setup", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        s.drop_config_class(root, "L.Feeder").unwrap()
    }

    #[test]
    fn parts_data_is_read_filtered_and_mirrored_into_a_data_source() {
        // ECM-050 AC: the manufacturer filter keeps only its parts; ECU-049 AC: get then sync
        // leaves the data source's table matching the parts database; ECA-043 AC: with the
        // variables empty the application's parts database is used.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let f = setup(&mut s, tmp.path());
        assert!(s.config_parts_db().is_ok());
        let name = cm::absolute_name(s.config_doc().unwrap(), f);
        s.run_config_command("customizing.get_parts_data", &[Datum::Str(name.clone())])
            .unwrap();
        let Datum::Map(_, m) = cc::value(s.config_doc().unwrap(), f, "PartsData").unwrap() else {
            panic!("no map");
        };
        let numbers: Vec<String> = m
            .iter()
            .map(|(k, _)| seized_core::config_discipline::text_of(s.config_doc().unwrap(), k))
            .collect();
        assert_eq!(numbers, ["SIE.1", "SIE.3"]);
        // The SQLite data source the parts go into.
        let l = cc::class_named(s.config_doc().unwrap(), "L.Feeder")
            .unwrap()
            .parent
            .unwrap();
        let (src, c) = seized_core::config_source::add_source(
            s.config_doc().unwrap(),
            l,
            "PartsDb",
            seized_core::config_source::Kind::Sqlite,
        )
        .unwrap();
        s.config_commit("source", vec![c]).unwrap();
        s.config_commit(
            "file",
            vec![seized_core::command::Change::set(
                src,
                seized_core::config_source::FILE_KEY,
                Value::Text("parts.sqlite".into()),
            )],
        )
        .unwrap();
        s.set_model_variable("config_model.parts_data_source", "L.PartsDb")
            .unwrap();
        s.run_config_command("customizing.sync_parts_xml_to_db", &[Datum::Str(name)])
            .unwrap();
        let rows = s
            .evaluate_config_formula(f, "=type('L.PartsDb').perform('SELECT part_number, manufacturer FROM parts ORDER BY part_number')")
            .unwrap();
        let shown = seized_core::config_formula::render(s.config_doc().unwrap(), &rows);
        assert!(
            shown.contains("SIE.1") && shown.contains("SIE.3") && !shown.contains("PXC"),
            "{shown}"
        );
        // ECA-043: a parts database named in the variables is not opened from here.
        s.set_model_variable("config_model.parts_db_server", "srv")
            .unwrap();
        assert!(s.config_parts_db().is_err());
    }

    #[test]
    fn archives_instructions_and_the_typical_definition() {
        // ECU-054 AC: the archive keeps the path below partxml; ECU-056 AC: without a target
        // the instruction file goes to the temporary EcExport folder; ECU-052: the typical
        // definition is refused and creates nothing; ECA-044 AC: only the bundled template.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        setup(&mut s, tmp.path());
        let p = cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Project)[0].id;
        let xml = tmp
            .path()
            .join("edz")
            .join("data")
            .join("partxml")
            .join("myParts");
        std::fs::create_dir_all(&xml).unwrap();
        std::fs::write(xml.join("part.xml"), "<part/>").unwrap();
        let out = s
            .generate_parts_archive(
                p,
                &xml.join("part.xml").display().to_string(),
                "",
                "ACME",
                "archives",
            )
            .unwrap();
        assert_eq!(out, tmp.path().join("archives").join("P.zip"));
        let bytes = std::fs::read(&out).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        assert!(
            text.contains("ACME/partxml/myParts/part.xml"),
            "the stored path"
        );
        assert!(
            s.generate_parts_archive(p, "x.xml", "", "a/b", "archives")
                .is_err(),
            "bad code"
        );
        // No schematic pages: the macro archive needs exactly one.
        let e = s.generate_macro_archive(p, "archives").unwrap_err();
        assert!(e.contains("exactly one page"), "{e}");
        s.set_model_variable("config_model.archive_template", "Mine")
            .unwrap();
        assert!(
            s.generate_macro_archive(p, "archives")
                .unwrap_err()
                .contains("bundled")
        );
        let x = s.generate_instructions(p, "").unwrap();
        assert!(x.starts_with(std::env::temp_dir().join("EcExport")));
        assert!(
            std::fs::read_to_string(&x)
                .unwrap()
                .contains("<instructions project=\"P\">")
        );
        let before = s.config_doc().unwrap().iter().count();
        let e = s
            .run_config_command(
                "config.generate_from_typical",
                &[Datum::Str("plant.xml".into())],
            )
            .unwrap_err();
        assert!(
            e.contains("typical-definition") && e.contains("KNOWN-GAPS"),
            "{e}"
        );
        assert_eq!(
            s.config_doc().unwrap().iter().count(),
            before,
            "nothing created"
        );
    }
}
