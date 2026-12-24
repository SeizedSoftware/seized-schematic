//! The 3D module in the application (T11.39, ADR-0186; spec ECM-052, ECM-055, ECA-047):
//! the model's angle unit, and the layout spaces generated into the schematic project from a
//! configurator project's layout space components, each exported as a 3D macro when it
//! names a path.

use std::collections::HashMap;
use std::path::PathBuf;

use seized_core::action::{ActionDef, ActionError, Channels, Param};
use seized_core::command::Change;
use seized_core::config_component as cc;
use seized_core::config_layout3d::{self as l3, Class3d};
use seized_core::config_layout3d_gen::{self as generator, MacroFile, Sources};
use seized_core::config_model as cm;
use seized_core::layout_space;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_geom::model3d::Rigid;

use crate::config_generate_ui::CONFIG_PAGE_KEY;
use crate::macro3d_ui::DeviceBody;
use crate::state::AppState;

/// The component this module logs as (ECA-032).
const LOG_COMPONENT: &str = "Layout3dGenerator";

impl AppState {
    /// The layout spaces of configurator project `project` generated into the open project
    /// (ECM-052): those generated before removed, one per layout space component of the 3D
    /// structure, named after it and marked with it, then their contents placed (T11.40).
    pub fn generate_layout_spaces(&mut self, project: ObjectId) -> Result<(), String> {
        let cdoc = self.config_doc().ok_or("Choose a model file")?.clone();
        let root = cm::mechatronic_root_of(&cdoc, project).ok_or("The project has no root")?;
        let s = l3::structure(&cdoc, root);
        for m in &s.messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        let components: Vec<ObjectId> = s
            .all()
            .into_iter()
            .filter(|c| l3::class_of(&cdoc, *c) == Some(Class3d::LayoutSpace))
            .collect();
        let stale: Vec<Change> = {
            let doc = self.project_doc()?;
            doc.of_class(layout_space::CLASS)
                .filter(|o| !o.text(CONFIG_PAGE_KEY).is_empty())
                .flat_map(|o| layout_space::delete(doc, o.id))
                .collect()
        };
        if components.is_empty() && stale.is_empty() {
            return Ok(());
        }
        let mut cs = stale;
        let mut work = self.project_doc()?.clone();
        seized_core::command::apply_raw(&mut work, cs.clone());
        let proot = self.project.as_ref().ok_or("no project is open")?.root;
        for c in &components {
            let name = cdoc.get(*c).map(cm::name).unwrap_or_default().to_string();
            let description = l3::export_of(&cdoc, *c)
                .map_err(|e| format!("{}: {e}", cm::absolute_name(&cdoc, *c)))?
                .map(|e| self.in_source_language(&e.description))
                .unwrap_or_default();
            let (id, ch) = layout_space::create(&work, proot, &name, &description)?;
            let mark = Change::set(
                id,
                CONFIG_PAGE_KEY,
                Value::Text(cm::absolute_name(&cdoc, *c)),
            );
            seized_core::command::apply_raw(&mut work, vec![ch.clone(), mark.clone()]);
            cs.extend([ch, mark]);
        }
        self.harness_project_commit("Generate layout spaces", cs)?;
        self.progress.expect(1);
        self.place_layout3d(&cdoc, &s)?;
        self.progress.step("layout3d")
    }

    /// Description `d`, one text or a `lang@text;` list, in the project's source language, or
    /// in the first language it has.
    fn in_source_language(&self, d: &str) -> String {
        let lang = self.source_lang();
        let all = crate::config_generate_ui::localized(d, &lang);
        all.get(&lang, &lang)
            .or_else(|| all.0.values().next().map(String::as_str))
            .unwrap_or_default()
            .trim()
            .to_string()
    }

    /// The contents of the generated layout spaces (ADR-0186, T11.40): every component of
    /// 3D structure `s` placed through the generator, its models stored in the project; what
    /// could not be placed goes to the message log.
    fn place_layout3d(
        &mut self,
        cdoc: &seized_core::object::Document,
        s: &seized_core::config_discipline::Structure,
    ) -> Result<(), String> {
        let spaces: std::collections::HashMap<ObjectId, ObjectId> = {
            let doc = self.project_doc()?;
            s.all()
                .into_iter()
                .filter_map(|c| {
                    let label = cm::absolute_name(cdoc, c);
                    doc.of_class(layout_space::CLASS)
                        .find(|o| o.text(CONFIG_PAGE_KEY) == label)
                        .map(|o| (c, o.id))
                })
                .collect()
        };
        let path = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let mut stored: Vec<(String, seized_geom::model3d::Model)> = Vec::new();
        let mut store = |m: &seized_geom::model3d::Model| -> Result<String, String> {
            let hash = seized_store::models::store(&path, m)?;
            stored.push((hash.clone(), m.clone()));
            Ok(hash)
        };
        // The parts database is opened only for a model that names parts.
        let named = s.all().into_iter().any(|c| {
            cdoc.get(c)
                .and_then(|o| cc::class_named(cdoc, o.text(cc::OF_KEY)))
                .is_some_and(|k| {
                    cc::parameters(cdoc, k)
                        .into_iter()
                        .any(|p| cc::param_type(cdoc, p) == "PartNumber")
                })
        });
        let parts = if named {
            match self.config_parts_db() {
                Ok(d) => Some(d.clone()),
                Err(e) => {
                    self.log_config(
                        LOG_COMPONENT,
                        seized_core::config_log::Severity::Warning,
                        &e,
                        None,
                    );
                    None
                }
            }
        } else {
            None
        };
        // ECM-064: 3D macros by path (relative to the macro folder) or by part, their models
        // copied into the project.
        let mut read: HashMap<(PathBuf, Option<char>), DeviceBody> = HashMap::new();
        let mut macros = |file: MacroFile<'_>, letter: Option<char>| {
            let at = match file {
                MacroFile::Component(name) => (self.model_resource(name)?, letter),
                MacroFile::Part(m) => {
                    let (path, preset) = self.macro_location(m);
                    (path, letter.or(preset))
                }
            };
            if let Some(b) = read.get(&at) {
                return Ok((b.body.clone(), b.size));
            }
            let b = crate::macro3d_ui::read_body(&at.0, at.1)?;
            for (_, m) in &b.models {
                seized_store::models::store(&path, m)?;
            }
            let out = (b.body.clone(), b.size);
            read.insert(at, b);
            Ok(out)
        };
        let variant_param = self
            .model_var("config_model.variant_parameter")
            .trim()
            .to_string();
        let g = generator::generate(
            cdoc,
            s,
            self.project_doc()?,
            &spaces,
            Sources {
                variant_param: &variant_param,
                parts: parts.as_ref(),
                syntax: &self.completion().syntax,
                macros: &mut macros,
            },
            &mut store,
        );
        for (hash, m) in read.into_values().flat_map(|b| b.models) {
            self.models3d.insert(hash, m);
        }
        for (hash, m) in stored {
            self.models3d.insert(hash, std::sync::Arc::new(m));
        }
        for m in &g.messages {
            self.log_config(
                LOG_COMPONENT,
                seized_core::config_log::Severity::Warning,
                m,
                None,
            );
        }
        if !g.changes.is_empty() {
            self.harness_project_commit("Generate the 3D layout", g.changes)?;
        }
        // ECM-014: the properties each component sets on what it became.
        let names = self.schematic_names();
        for c in s.all() {
            let Some(id) = g.placed.get(&c).map(generator::Placed::id) else {
                continue;
            };
            let (mut props, mut messages) =
                seized_core::config_discipline::properties(cdoc, s, c, &names);
            if let Some(k) = l3::class_of(cdoc, c)
                && !k.indexed_properties()
                && props.iter().any(|(_, slot, _)| *slot > 0)
            {
                props.retain(|(_, slot, _)| *slot == 0);
                messages.push(format!("A {} has no indexed properties", k.name()));
            }
            if !props.is_empty() {
                messages.extend(self.set_generated_properties(id, &props)?);
            }
            for m in messages {
                self.log_config(
                    LOG_COMPONENT,
                    seized_core::config_log::Severity::Warning,
                    &format!("{}: {m}", cm::absolute_name(cdoc, c)),
                    Some(c),
                );
            }
        }
        Ok(())
    }

    /// The generated layout spaces of configurator project `project` whose component names an
    /// export path, each saved there as a 3D macro with all its contents (ECM-055); an empty
    /// one is reported and skipped. Returns the macro files written.
    pub fn export_layout_spaces(&mut self, project: ObjectId) -> Result<Vec<PathBuf>, String> {
        let cdoc = self.config_doc().ok_or("Choose a model file")?.clone();
        let root = cm::mechatronic_root_of(&cdoc, project).ok_or("The project has no root")?;
        let mut written = Vec::new();
        for c in l3::structure(&cdoc, root).all() {
            if l3::class_of(&cdoc, c) != Some(Class3d::LayoutSpace) {
                continue;
            }
            let label = cm::absolute_name(&cdoc, c);
            let Some(e) = l3::export_of(&cdoc, c).map_err(|e| format!("{label}: {e}"))? else {
                continue;
            };
            let (space, empty) = {
                let doc = self.project_doc()?;
                let space = doc
                    .of_class(layout_space::CLASS)
                    .find(|o| o.text(CONFIG_PAGE_KEY) == label)
                    .map(|o| o.id)
                    .ok_or_else(|| format!("{label}: generate its layout space first"))?;
                (
                    space,
                    !doc.children(space).any(seized_core::placement3d::is_item),
                )
            };
            if empty {
                self.log_config(
                    LOG_COMPONENT,
                    seized_core::config_log::Severity::Warning,
                    &format!("{label}: the layout space is empty, so no macro is exported"),
                    Some(c),
                );
                continue;
            }
            let path = PathBuf::from(&e.path);
            if !path.is_absolute() {
                return Err(format!(
                    "{label}: the export path {} is not absolute",
                    e.path
                ));
            }
            if let Some(dir) = path.parent() {
                std::fs::create_dir_all(dir).map_err(|err| format!("{}: {err}", dir.display()))?;
            }
            if !e.variables.is_empty() {
                let items: Vec<ObjectId> = self
                    .project_doc()?
                    .children(space)
                    .filter(|o| seized_core::placement3d::is_item(o))
                    .map(|o| o.id)
                    .collect();
                for id in items {
                    for m in self.set_generated_properties(id, &e.variables)? {
                        self.log_config(
                            LOG_COMPONENT,
                            seized_core::config_log::Severity::Warning,
                            &format!("{label}: {m}"),
                            Some(c),
                        );
                    }
                }
            }
            let description = self.in_source_language(&e.description);
            self.write_3d_macro(
                space,
                &[],
                &path,
                &Rigid::IDENTITY,
                (e.variant, &description),
                true,
            )
            .map_err(|e| e.to_string())?;
            written.push(path);
        }
        Ok(written)
    }
}

/// `config.generate_layout3d`: a project's layout spaces into its open schematic.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const PROJECT: &[Param] = &[Param::required(
        "Project",
        "The configurator project, by name",
    )];
    r.register(
        ActionDef::new(
            "config.generate_layout3d",
            "Generate layout spaces",
            "Generate the project's layout spaces into its schematic and export them (ECM-055)",
        )
        .params(PROJECT)
        .channels(Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let name = ctx.get("Project").unwrap_or_default().trim().to_string();
            let doc = s
                .config_doc()
                .ok_or_else(|| ActionError::Failed("Open the configurator first".into()))?;
            let p = cm::assemblies(doc, cm::AssemblyKind::Project)
                .into_iter()
                .find(|p| cm::name(p) == name)
                .map(|p| p.id)
                .ok_or_else(|| ActionError::Failed(format!("There is no project {name}")))?;
            s.open_schematic(p).map_err(ActionError::Failed)?;
            s.generate_layout_spaces(p).map_err(ActionError::Failed)?;
            s.export_layout_spaces(p)
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_component as cc;
    use seized_core::config_layout3d::{self as l3, AngleUnit, Class3d};
    use seized_core::config_model::{self as cm, AssemblyKind};
    use seized_core::layout_space;
    use seized_core::value::Value;

    /// Model `m.sscm` in `dir` whose project P has two layout spaces, the first with an
    /// enclosure: the project and that layout space's component.
    pub(crate) fn two_spaces(
        s: &mut crate::state::AppState,
        dir: &std::path::Path,
    ) -> (seized_core::object::ObjectId, seized_core::object::ObjectId) {
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(
                AssemblyKind::Library,
                "L",
                &["Base".into(), l3::LIBRARY.into()],
            )
            .unwrap();
        let space = s
            .new_config_class(l, "Space", &Class3d::LayoutSpace.system_type())
            .unwrap();
        let cab = s
            .new_config_class(l, "Cab", &Class3d::Enclosure.system_type())
            .unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = cc::set_levels(space, &["Cab".into()], true);
        cs.extend(cc::set_levels(cab, &[], false));
        for (c, n, ty, f) in [
            (space, l3::EXPORT_PATH, "String", ""),
            (space, l3::EXPORT_DESCRIPTION, "String", ""),
            (space, l3::EXPORT_VARIANT, "String", ""),
            (space, l3::EXPORT_VARIABLES, "PropertyMap", ""),
            (space, "S", "Socket", "Enclosure"),
            (cab, "P", "Plug", "Enclosure"),
            (cab, "Size", "Dimension", ""),
            (cab, "Part", "PartNumber", ""),
            (cab, "Prop_supplementary_field", "IndexedPropertyMap", ""),
        ] {
            let mut work = doc.clone();
            seized_core::command::apply_raw(&mut work, cs.clone());
            cs.push(cc::add_parameter(&work, c, n, ty, "", f).unwrap().1);
        }
        s.config_commit("classes", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let left = s.drop_config_class(root, "L.Space").unwrap();
        s.drop_config_class(root, "L.Space").unwrap();
        // The left one holds an enclosure, 2000 high, 800 wide, 600 deep (T11.40).
        let enclosure = s.drop_config_class(left, "L.Cab").unwrap();
        let doc = s.config_doc().unwrap();
        let size = cc::set_value(
            doc,
            enclosure,
            "Size",
            &cc::Datum::List(vec![
                cc::Datum::Int(2000),
                cc::Datum::Int(800),
                cc::Datum::Int(600),
            ]),
        )
        .unwrap();
        let list =
            |v: &[&str]| cc::Datum::List(v.iter().map(|t| cc::Datum::Str((*t).into())).collect());
        let fields = cc::set_value(
            doc,
            enclosure,
            "Prop_supplementary_field",
            &list(&["a", "b"]),
        );
        let part = cc::set_value(doc, enclosure, "Part", &cc::Datum::Str("CAB".into()));
        let exported = cc::Datum::Map(
            cc::MapKind::Map,
            vec![(
                cc::Datum::Str("supplementary_field".into()),
                cc::Datum::Map(
                    cc::MapKind::Map,
                    vec![(cc::Datum::Int(3), cc::Datum::Str("exported".into()))],
                ),
            )],
        );
        let exported = cc::set_value(doc, left, l3::EXPORT_VARIABLES, &exported);
        let values = vec![size, fields.unwrap(), part.unwrap(), exported.unwrap()];
        s.config_commit("size", values).unwrap();
        (p, left)
    }

    #[test]
    fn a_layout_space_with_a_path_exports_exactly_one_macro() {
        // ECM-055 AC: two layout spaces, one with a full path, write one macro file there;
        // a second run replaces the generated layout spaces. ECA-047 through the model.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (p, left) = two_spaces(&mut s, tmp.path());
        // Its part, in the open parts database.
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        s.parts_database().unwrap();
        let db = &mut s.parts.as_mut().unwrap().session;
        let db_root = db
            .doc
            .of_class(seized_core::parts::DATABASE_CLASS)
            .next()
            .unwrap()
            .id;
        let (_, c) = seized_core::parts::new_part(&db.doc, db_root, "CAB", "").unwrap();
        db.commit("part", vec![c]).unwrap();
        let file = tmp.path().join("out").join("Cabinet.sschlm");
        s.set_config_value(left, l3::EXPORT_PATH, file.to_str().unwrap())
            .unwrap();
        s.set_config_value(left, l3::EXPORT_DESCRIPTION, "en_US@Cabinet;de_DE@Schrank;")
            .unwrap();
        s.set_config_value(left, l3::EXPORT_VARIANT, "B").unwrap();
        s.set_model_variables(&std::collections::BTreeMap::from([(
            l3::ANGLE_UNIT_KEY.into(),
            "Radians".into(),
        )]))
        .unwrap();
        assert_eq!(l3::angle_unit(s.config_doc().unwrap()), AngleUnit::Radians);
        let sch = tmp.path().join("sch");
        std::fs::create_dir_all(&sch).unwrap();
        s.create_project(&sch, "S").unwrap();
        for _ in 0..2 {
            s.generate_layout_spaces(p).unwrap();
            assert_eq!(layout_space::count(s.project_doc().unwrap()), 2);
        }
        // The left layout space holds the enclosure; the right one has no path: one macro.
        let label = cm::absolute_name(s.config_doc().unwrap(), left);
        let doc = s.project_doc().unwrap();
        let generated = doc
            .of_class(layout_space::CLASS)
            .find(|o| o.text(crate::config_generate_ui::CONFIG_PAGE_KEY) == label)
            .unwrap()
            .id;
        assert_eq!(
            seized_core::placement3d::items_in(doc, generated).len(),
            4,
            "enclosure, body, door, mounting panel"
        );
        assert_eq!(s.export_layout_spaces(p), Ok(vec![file.clone()]));
        let exported: Vec<_> = std::fs::read_dir(tmp.path().join("out"))
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        assert_eq!(exported, std::slice::from_ref(&file));
        let macro_b = seized_store::macro_file::load(&file, 'B').unwrap();
        assert_eq!(
            macro_b.variant.description, "Schrank",
            "the source language"
        );
        let top = macro_b
            .objects
            .iter()
            .find(|o| seized_core::placement3d::is_item(o))
            .unwrap();
        let field = |slot: u16| match top.props.get("supplementary_field", slot) {
            Some(Value::MlText(m)) => m.0.values().next().cloned().unwrap_or_default(),
            Some(Value::Text(t)) => t.clone(),
            _ => String::new(),
        };
        assert_eq!(
            [field(1), field(2), field(3)],
            ["a", "b", "exported"],
            "the enclosure's own and the export's"
        );
        assert!(
            macro_b
                .objects
                .iter()
                .any(|o| o.text(seized_core::part_reference::NUMBER_KEY) == "CAB")
        );
        assert!(seized_store::macro_file::load(&file, 'A').is_err());
    }
}
