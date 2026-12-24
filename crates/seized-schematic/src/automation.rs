//! The automation actions of the settings, property and selection API (T6.25, ADR-0100;
//! spec API-024, API-029, API-030, AUTO-047…049), named as AUTO-017's matrix names them and
//! offered on the channels it gives them.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Channels, Param};
use seized_core::object::ObjectId;

use crate::action_params::invalid;
use crate::property_panel::GridDoc;
use crate::state::AppState;

/// AUTO-017: scripts only.
const SCRIPT: Channels = Channels::new(false, true, false);
/// AUTO-017: ribbon customization only.
const RIBBON: Channels = Channels::new(false, false, true);

const PROPERTY_GET: &[Param] = &[
    Param::optional("PropertyId", "The property's key, e.g. function_text", ""),
    Param::optional(
        "PropertyIdentName",
        "A user-defined property's identifying name (instead of PropertyId)",
        "",
    ),
    Param::optional("PropertyIndex", "The index of a multi-valued property", "0"),
];

const PROPERTY_SET: &[Param] = &[
    Param::optional("PropertyId", "The property's key, e.g. function_text", ""),
    Param::optional(
        "PropertyIdentName",
        "A user-defined property's identifying name (instead of PropertyId)",
        "",
    ),
    Param::optional("PropertyIndex", "The index of a multi-valued property", "0"),
    Param::required(
        "PropertyValue",
        "The new value, as the property grid takes it",
    ),
];

const SELECTION_SET: &[Param] = &[Param::required("TYPE", "What to return").one_of(&[
    "PROJECT",
    "PROJECTS",
    "PAGES",
    "LAYOUTSPACES",
])];

const SET_SETTING: &[Param] = &[
    Param::required("set", "The setting's path, e.g. user.gui.language"),
    Param::optional("Index", "The value's index in an indexed setting", "0"),
    Param::required("value", "The new value, as text"),
];

const SET_PROJECT_SETTING: &[Param] = &[
    Param::optional("Project", "The project; empty for the current one", ""),
    Param::required(
        "set",
        "The setting's path without the project prefix, e.g. numbering.online.new_mode",
    ),
    Param::optional("Index", "The value's index in an indexed setting", "0"),
    Param::required("value", "The new value, as text"),
];

const EXPORT_SETTINGS: &[Param] = &[
    Param::optional(
        "Node",
        "USER, STATION, COMPANY or PROJECT, or a settings block such as user.gui (a project block without its category); empty for all user, workstation and company settings",
        "",
    ),
    Param::required("XMLFile", "The file written; path variables allowed"),
    Param::optional("prj", "The open project whose settings are exported", ""),
];

const IMPORT_SETTINGS: &[Param] = &[
    Param::optional(
        "XMLFile",
        "A file ExportSettings wrote; empty to choose one",
        "",
    ),
    Param::optional(
        "Node",
        "USER, STATION or COMPANY, or a settings block; a project block without its category; empty for all user, workstation and company settings",
        "",
    ),
    Param::optional("Project", "The open project project settings go to", ""),
    Param::optional("Option", "What the file's settings replace", "UPDATE").one_of(&[
        "INSERT",
        "UPDATE",
        "OVERWRITE",
    ]),
];

/// AUTO-017: the command line and scripts.
const COMMAND_LINE_AND_SCRIPT: Channels = Channels::new(true, true, false);

/// What a settings exchange covers (AUTO-049): layers and a node within them.
struct Scope {
    layers: Vec<seized_core::settings::Layer>,
    node: String,
}

/// The scope `node` names (AUTO-049): empty for the user, workstation and company settings;
/// a category; a block with its category; else a project block (without `project.`).
fn scope_of(node: &str) -> Scope {
    use seized_core::settings::Layer;
    let personal = vec![Layer::User, Layer::Station, Layer::Company];
    let node = node.trim();
    if node.is_empty() {
        return Scope {
            layers: personal,
            node: String::new(),
        };
    }
    let first = node.split('.').next().unwrap_or("").to_ascii_lowercase();
    let layer = match first.as_str() {
        "user" => Layer::User,
        "station" | "install" => Layer::Station,
        "company" => Layer::Company,
        "project" => Layer::Project,
        _ => {
            return Scope {
                layers: vec![Layer::Project],
                node: format!("project.{node}"),
            };
        }
    };
    let rest = node.split_once('.').map(|(_, r)| r);
    Scope {
        layers: vec![layer],
        node: match rest {
            Some(r) => format!("{}.{r}", layer.key()),
            None => layer.key().to_string(),
        },
    }
}

/// Which objects a property action works on (AUTO-047).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The objects selected in the graphical editor.
    Objects,
    /// The selected pages (get: the first).
    Pages,
    /// The current project.
    Project,
}

/// A scheme group as code reads it (API-027): its schemes and, where the group has one,
/// the scheme in use.
#[derive(Debug, Clone)]
pub struct SchemeGroup<'a> {
    pub set: &'a seized_core::scheme::SchemeSet,
    pub active: Option<String>,
}

/// What the user has selected (API-023): the current project, the selected pages and the
/// objects selected in the focused panel, each in display order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SelectionSet {
    pub project: Option<std::path::PathBuf>,
    pub pages: Vec<ObjectId>,
    pub objects: Vec<ObjectId>,
}

impl AppState {
    /// The selection set (API-023). With a page focused in the graphical editor, the pages
    /// are that page and the objects its selected elements; otherwise the pages are those
    /// selected in the page navigator and the objects those selected in the focused
    /// navigator. Panels without objects (the insert center, layers, …) select none.
    pub fn selection_set(&self) -> SelectionSet {
        use crate::dock::Tab;
        let mut set = SelectionSet {
            project: self.project.as_ref().map(|p| p.path.clone()),
            ..SelectionSet::default()
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return set;
        };
        let is_page = |id: &ObjectId| {
            doc.get(*id)
                .is_some_and(|o| o.class == seized_core::props::class::PAGE)
        };
        let navigator_pages = || {
            let selected = self.selection();
            let order = self
                .page_index()
                .map(|i| i.order().to_vec())
                .unwrap_or_default();
            order
                .into_iter()
                .filter(|id| selected.contains(id))
                .collect::<Vec<_>>()
        };
        let editor = |page: ObjectId| -> Vec<ObjectId> {
            if self.element_selection.page == Some(page) {
                self.element_selection.ids.iter().copied().collect()
            } else {
                Vec::new()
            }
        };
        let (pages, objects) = match self.focused_tab {
            Some(Tab::Page(page)) => (vec![page], editor(page)),
            Some(Tab::Pages | Tab::Navigator(_) | Tab::Preview) => {
                let pages = navigator_pages();
                (pages.clone(), pages)
            }
            focused => {
                let objects = match focused {
                    Some(Tab::Devices) => self.device_nav.selected.clone(),
                    Some(Tab::Connections) => self.connection_nav.selected.clone(),
                    Some(Tab::InterruptionPoints) => self.interruption_nav.selected.clone(),
                    Some(Tab::TerminalStrips) => self.strip_nav.selected.clone(),
                    Some(Tab::Plugs) => self.plug_nav.selected.clone(),
                    Some(Tab::Cables) => self.cable_nav.selected.clone(),
                    Some(Tab::Plc) => self.plc_nav.selected.clone(),
                    Some(Tab::Bom) => self.bom_nav.selected.clone(),
                    Some(Tab::Macros) => self.macro_nav.selected.clone(),
                    Some(Tab::Placeholders) => self.placeholder_nav.selected.clone(),
                    Some(Tab::ProjectOptions) => self.options_nav.selected.clone(),
                    Some(Tab::Comments) => self.comments_nav.selected.clone(),
                    Some(Tab::Messages) => self.messages_panel.selected.into_iter().collect(),
                    // Nothing focused yet (scripts, tests): the editor's selection.
                    None => self.element_selection.page.map(editor).unwrap_or_default(),
                    _ => Vec::new(),
                };
                (navigator_pages(), objects)
            }
        };
        set.pages = pages.into_iter().filter(is_page).collect();
        set.objects = objects
            .into_iter()
            .filter(|id| doc.get(*id).is_some())
            .collect();
        set
    }

    /// Every scheme group the application holds. The `scheme_groups_are_complete` test
    /// keeps this list in step with the state's fields.
    pub fn scheme_groups(&self) -> Vec<SchemeGroup<'_>> {
        let plain = [
            &self.workspaces,
            &self.prop_schemes,
            &self.page_schemes,
            &self.device_schemes,
            &self.preselections,
            &self.verification_schemes,
            &self.external_edit_schemes,
            &self.list_columns,
            &self.pdf_schemes,
            &self.image_schemes,
            &self.dxf_schemes,
            &self.macro_update_schemes,
            &self.comparison_schemes,
            &self.component_table_schemes,
            &self.plug_column_schemes,
            &self.pattern_column_schemes,
            &self.point_column_schemes,
            &self.parts_trees,
            &self.part_property_schemes,
            &self.assignment_schemes,
            &self.eclass_schemes,
            &self.delete_property_schemes,
            &self.find_schemes,
        ]
        .into_iter()
        .map(|set| SchemeGroup { set, active: None });
        // The dialogs that remember the scheme in use, by the setting they keep it in.
        let remembered = [
            (
                &self.automation_schemes,
                seized_core::automated::LAST_SCHEME_SETTING,
            ),
            (&self.check_schemes, seized_core::check::SCHEME_SETTING),
            (
                &self.compress_schemes,
                seized_core::compress::LAST_SCHEME_SETTING,
            ),
            (
                &self.cleanup_schemes,
                seized_core::cleanup::LAST_SCHEME_SETTING,
            ),
            (&self.insert_schemes, crate::insert_center::SCHEME_SETTING),
            (&self.table_schemes, crate::table_edit_ui::SCHEME_SETTING),
            (&self.labeling_schemes, crate::labeling_ui::LAST_SETTING),
            (
                &self.directory_schemes,
                seized_core::master_data::DIRECTORY_SCHEME_SETTING,
            ),
        ]
        .into_iter()
        .map(|(set, setting)| SchemeGroup {
            set,
            active: Some(self.settings.text(setting)).filter(|n| !n.is_empty()),
        });
        let filters = [
            &self.parts_filter,
            &self.page_filter,
            &self.identifier_filter,
            &self.project_filter,
            &self.symbol_filter,
            &self.function_filter,
        ]
        .into_iter()
        .chain(self.nav_filters.values())
        .map(|f| SchemeGroup {
            set: &f.schemes,
            active: f.active.as_ref().map(|(name, _)| name.clone()),
        });
        plain.chain(remembered).chain(filters).collect()
    }

    /// Scheme group `group` (API-027), e.g. `filter.pages`.
    pub fn scheme_group(&self, group: &str) -> Option<SchemeGroup<'_>> {
        self.scheme_groups()
            .into_iter()
            .find(|g| g.set.group == group)
    }

    /// The objects a property action of `target` works on.
    fn property_targets(&self, target: Target) -> Result<Vec<ObjectId>, ActionError> {
        let set = self.selection_set();
        let ids: Vec<ObjectId> = match target {
            Target::Objects => set.objects,
            Target::Pages => set.pages,
            Target::Project => self.project.as_ref().map(|p| p.root).into_iter().collect(),
        };
        if ids.is_empty() {
            return Err(ActionError::Failed(match target {
                Target::Objects => "Select objects in the graphical editor".into(),
                Target::Pages => "Select pages".into(),
                Target::Project => "No project is open".into(),
            }));
        }
        Ok(ids)
    }

    /// The property a property action names (AUTO-047): `PropertyId`, else the user-defined
    /// property `PropertyIdentName`; with its index.
    fn named_property(
        &self,
        c: &ActionContext,
        ids: &[ObjectId],
    ) -> Result<(seized_core::props::PropertyDef, u16), ActionError> {
        let key = c
            .get("PropertyId")
            .filter(|k| !k.is_empty())
            .or_else(|| c.get("PropertyIdentName").filter(|k| !k.is_empty()))
            .ok_or_else(|| invalid("PropertyId or PropertyIdentName is needed"))?;
        let mut slot = 0u16;
        if c.get("PropertyIndex").is_some() && !c.read("PropertyIndex", &mut slot) {
            return Err(invalid("PropertyIndex is a number"));
        }
        let def = self.property_def(ids, key).map_err(ActionError::Failed)?;
        Ok((def, slot))
    }

    /// Property `key` (a registry key or a user-defined property's name) of the objects
    /// `ids`, by the class of the first (API-030): unknown there, a failure.
    pub(crate) fn property_def(
        &self,
        ids: &[ObjectId],
        key: &str,
    ) -> Result<seized_core::props::PropertyDef, String> {
        let s = self.session().ok_or("No project is open")?;
        let class = ids
            .first()
            .and_then(|id| s.doc.get(*id))
            .map(|o| o.class.clone())
            .unwrap_or_default();
        s.registry
            .get(&class, key)
            .cloned()
            .ok_or_else(|| format!("'{key}' is no property of a {class}"))
    }

    /// Value `slot` of property `def` of the first of `ids`, as the property grid shows it.
    pub(crate) fn property_text(
        &self,
        ids: &[ObjectId],
        def: &seized_core::props::PropertyDef,
        slot: u16,
    ) -> String {
        let fmt = self.display_format();
        let first = &ids[..ids.len().min(1)];
        let v = crate::property_panel::common_value(self, GridDoc::Project, first, &def.key, slot)
            .ok()
            .flatten();
        crate::property_panel::edit_text(v.as_ref(), &fmt)
    }

    /// Sets value `slot` of property `def` of every one of `ids` to `text`, parsed as the
    /// property grid parses it (API-030); one step.
    pub(crate) fn set_property_text(
        &mut self,
        ids: &[ObjectId],
        def: &seized_core::props::PropertyDef,
        slot: u16,
        text: &str,
    ) -> Result<(), String> {
        let fmt = self.display_format();
        let current =
            crate::property_panel::common_value(self, GridDoc::Project, ids, &def.key, slot)
                .ok()
                .flatten();
        let v = seized_core::props::parse_typed(def, text, current.as_ref(), &fmt)?;
        self.set_property(ids, &def.key, slot, v)
    }

    /// GetProperty, GetPageProperty, GetProjectProperty (AUTO-047): `PropertyValue` is the
    /// value of the first object, as the property grid shows it.
    fn get_property_action(
        &self,
        c: &mut ActionContext,
        target: Target,
    ) -> Result<(), ActionError> {
        let ids = self.property_targets(target)?;
        let (def, slot) = self.named_property(c, &ids[..1])?;
        c.set("PropertyValue", self.property_text(&ids, &def, slot));
        Ok(())
    }

    /// SetProperty, SetPageProperty, SetProjectProperty (AUTO-047, API-030): every target
    /// object takes `PropertyValue`; one step.
    fn set_property_action(
        &mut self,
        c: &ActionContext,
        target: Target,
    ) -> Result<(), ActionError> {
        let ids = self.property_targets(target)?;
        let (def, slot) = self.named_property(c, &ids)?;
        let text = c
            .get("PropertyValue")
            .ok_or_else(|| invalid("PropertyValue is needed"))?;
        self.set_property_text(&ids, &def, slot, text)
            .map_err(ActionError::Failed)
    }

    /// selectionset (AUTO-048, API-024): the current project, the projects selected in
    /// project management, the selected pages or the layout spaces, `;` between several,
    /// under the parameter its type names.
    fn selection_set_action(&self, c: &mut ActionContext) -> Result<(), ActionError> {
        let ty = c
            .get("TYPE")
            .ok_or_else(|| invalid("TYPE is needed"))?
            .to_string();
        let value = match ty.as_str() {
            "PROJECT" => self
                .project
                .as_ref()
                .map(|p| p.path.display().to_string())
                .unwrap_or_default(),
            "PROJECTS" => self
                .management_ui
                .selected
                .iter()
                .map(|p| p.display().to_string())
                .collect::<Vec<_>>()
                .join(";"),
            "PAGES" => {
                let s = self
                    .session()
                    .ok_or_else(|| ActionError::Failed("No project is open".into()))?;
                self.selection_set()
                    .pages
                    .iter()
                    .filter_map(|id| s.doc.get(*id))
                    .map(|o| seized_core::page::PageRef(o).full_name(&self.page_structure))
                    .collect::<Vec<_>>()
                    .join(";")
            }
            // Those marked in the layout space navigator, else the open one.
            "LAYOUTSPACES" => {
                let s = self
                    .session()
                    .ok_or_else(|| ActionError::Failed("No project is open".into()))?;
                let spaces = seized_core::layout_space::layout_spaces(&s.doc);
                let marked =
                    |o: &&seized_core::object::Object| self.layout_space_selection.contains(&o.id);
                let any = spaces.iter().any(marked);
                spaces
                    .iter()
                    .copied()
                    .filter(|o| {
                        if any {
                            marked(o)
                        } else {
                            self.view3d.layout_space == Some(o.id)
                        }
                    })
                    .map(|o| o.text(seized_core::layout_space::NAME_KEY))
                    .collect::<Vec<_>>()
                    .join(";")
            }
            other => return Err(invalid(format!("unknown TYPE '{other}'"))),
        };
        c.set(&ty, value);
        Ok(())
    }

    /// SetSetting and SetProjectSetting (AUTO-049): `set` names the setting (a project
    /// setting without its `project.` prefix), `value` is parsed as the settings dialog
    /// parses it.
    fn set_setting_action(&mut self, c: &ActionContext, project: bool) -> Result<(), ActionError> {
        let name = c.get("set").ok_or_else(|| invalid("set is needed"))?;
        let path = if project {
            self.current_project(c.get("Project"))?;
            format!("project.{name}")
        } else {
            if name.starts_with("project.") {
                return Err(invalid("Set project settings with SetProjectSetting"));
            }
            name.to_string()
        };
        let mut index = 0u32;
        if c.get("Index").is_some() && !c.read("Index", &mut index) {
            return Err(invalid("Index is a number"));
        }
        if index != 0 {
            return Err(invalid(format!("'{path}' has one value")));
        }
        let text = c.get("value").ok_or_else(|| invalid("value is needed"))?;
        let d = self
            .settings
            .registry
            .get(&path)
            .ok_or_else(|| ActionError::Failed(format!("unknown setting '{path}'")))?;
        let v = d.parse_text(text).map_err(|e| invalid(e.to_string()))?;
        self.set_setting(&path, v).map_err(ActionError::Failed)
    }
}

impl AppState {
    /// Makes the open project `name` (a project file path) current, when given.
    fn current_project(&mut self, name: Option<&str>) -> Result<(), ActionError> {
        if let Some(p) = name.filter(|p| !p.is_empty()) {
            let current = self.project.as_ref().map(|x| x.path.display().to_string());
            if current.as_deref() != Some(p) {
                self.make_current(std::path::Path::new(p))
                    .map_err(ActionError::Failed)?;
            }
        }
        if self.project.is_none() {
            return Err(ActionError::Failed("No project is open".into()));
        }
        Ok(())
    }

    /// `text` with its path variables expanded (UI-038).
    pub(crate) fn expanded(&self, text: &str) -> Result<String, ActionError> {
        seized_store::settings_store::program_path_vars(
            &self.config,
            &self.settings,
            self.env.as_ref(),
        )
        .expand(text)
        .map_err(|e| invalid(e.to_string()))
    }

    /// ExportSettings (AUTO-049, API-029): the settings `Node` names, as an exchange file.
    fn export_settings_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let file = c
            .get("XMLFile")
            .filter(|f| !f.is_empty())
            .ok_or_else(|| invalid("XMLFile is needed"))?;
        let file = self.expanded(file)?;
        let scope = scope_of(c.get("Node").unwrap_or(""));
        if scope
            .layers
            .contains(&seized_core::settings::Layer::Project)
        {
            self.current_project(c.get("prj"))?;
        }
        let xml = seized_store::settings_xml::export(&self.settings, &scope.layers, &scope.node)
            .map_err(ActionError::Failed)?;
        std::fs::write(&file, xml).map_err(|e| ActionError::Failed(format!("{file}: {e}")))
    }

    /// ImportSettings (AUTO-049, API-029): the settings of an exchange file under `Node`,
    /// with `Option`; project settings only into a project.
    fn import_settings_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let file = match c.get("XMLFile").filter(|f| !f.is_empty()) {
            Some(f) => std::path::PathBuf::from(self.expanded(f)?),
            None => self
                .picker
                .open_file(&self.projects_dir, crate::picker::FileKind::SettingsXml)
                .ok_or_else(|| ActionError::Failed("No settings file chosen".into()))?,
        };
        let option = match c.get("Option").filter(|o| !o.is_empty()) {
            None => seized_store::settings_xml::ImportOption::Update,
            Some(o) => seized_store::settings_xml::ImportOption::from_key(o)
                .ok_or_else(|| invalid(format!("unknown Option '{o}'")))?,
        };
        let scope = scope_of(c.get("Node").unwrap_or(""));
        let project = scope
            .layers
            .contains(&seized_core::settings::Layer::Project);
        if project {
            if scope.node == "project" {
                return Err(invalid(
                    "Import project settings by block, with the project",
                ));
            }
            self.current_project(c.get("Project"))?;
        }
        let text = std::fs::read_to_string(&file)
            .map_err(|e| ActionError::Failed(format!("{}: {e}", file.display())))?;
        let entries = seized_store::settings_xml::read(&text).map_err(ActionError::Failed)?;
        let done = seized_store::settings_xml::apply(
            &mut self.settings,
            &entries,
            &scope.node,
            option,
            project,
        );
        self.persist_settings(project)
            .map_err(ActionError::Failed)?;
        for r in &done.rejected {
            self.report_action_error(format!("ImportSettings: {r}"));
        }
        self.status = format!("{} setting(s) imported", done.applied);
        Ok(())
    }
}

/// Registers the automation actions of the settings, property and selection API.
pub fn register(r: &mut ActionRegistry<AppState>) {
    for (id, label, description, target) in [
        (
            "GetProperty",
            "Get property",
            "A property of the first object selected in the graphical editor, as PropertyValue",
            Target::Objects,
        ),
        (
            "GetPageProperty",
            "Get page property",
            "A property of the first selected page, as PropertyValue",
            Target::Pages,
        ),
        (
            "GetProjectProperty",
            "Get project property",
            "A property of the current project, as PropertyValue",
            Target::Project,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(PROPERTY_GET)
                .channels(SCRIPT),
            move |s: &mut AppState, c| s.get_property_action(c, target),
        );
        r.enabled_when(id, AppState::has_project);
    }
    for (id, label, description, target) in [
        (
            "SetProperty",
            "Set component property",
            "Set a property of every object selected in the graphical editor",
            Target::Objects,
        ),
        (
            "SetPageProperty",
            "Set page property",
            "Set a property of every selected page",
            Target::Pages,
        ),
        (
            "SetProjectProperty",
            "Set project property",
            "Set a property of the current project",
            Target::Project,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description)
                .params(PROPERTY_SET)
                .channels(RIBBON),
            move |s: &mut AppState, c| s.set_property_action(c, target),
        );
        r.enabled_when(id, AppState::can_edit);
    }
    r.register(
        ActionDef::new(
            "selectionset",
            "Selection set",
            "The current project, the selected projects, pages or layout spaces, under the parameter TYPE names",
        )
        .params(SELECTION_SET)
        .channels(SCRIPT),
        |s: &mut AppState, c| s.selection_set_action(c),
    );
    r.register(
        ActionDef::new(
            "ExportSettings",
            "Export settings",
            "Write settings to an exchange file",
        )
        .params(EXPORT_SETTINGS)
        .channels(COMMAND_LINE_AND_SCRIPT),
        |s: &mut AppState, c| s.export_settings_action(c),
    );
    r.register(
        ActionDef::new(
            "ImportSettings",
            "Import settings",
            "Read settings from an exchange file",
        )
        .params(IMPORT_SETTINGS),
        |s: &mut AppState, c| s.import_settings_action(c),
    );
    r.register(
        ActionDef::new(
            "SetSetting",
            "Define setting",
            "Set a user, workstation or company setting",
        )
        .params(SET_SETTING),
        |s: &mut AppState, c| s.set_setting_action(c, false),
    );
    r.register(
        ActionDef::new(
            "SetProjectSetting",
            "Set project setting",
            "Set a setting of the current or a named open project",
        )
        .params(SET_PROJECT_SETTING),
        |s: &mut AppState, c| s.set_setting_action(c, true),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::build_registry;
    use crate::actions::tests::test_state;
    use seized_core::PageType;
    use seized_core::action::Channel;
    use seized_core::value::Value;

    #[test]
    fn a_project_property_set_by_name_reads_back() {
        // T6.25 acceptance (API-030): a project property set by name reads back the same
        // text; AUTO-017: the get action is for scripts, the set action for the ribbon.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut set = ActionContext::from([
            ("PropertyId", "project_description"),
            ("PropertyValue", "Water treatment"),
        ]);
        reg.execute_via(Channel::Ribbon, &mut s, "SetProjectProperty", &mut set)
            .unwrap();
        let mut get = ActionContext::from([("PropertyId", "project_description")]);
        reg.execute_via(Channel::Script, &mut s, "GetProjectProperty", &mut get)
            .unwrap();
        assert_eq!(get.get("PropertyValue"), Some("Water treatment"));
        assert!(matches!(
            reg.execute_via(
                Channel::CommandLine,
                &mut s,
                "GetProjectProperty",
                &mut ActionContext::from([("PropertyId", "project_description")])
            ),
            Err(ActionError::Unsupported(..))
        ));
        // A property that does not exist fails.
        assert!(matches!(
            reg.execute(
                &mut s,
                "SetProjectProperty",
                &mut ActionContext::from([("PropertyId", "no_such"), ("PropertyValue", "x")])
            ),
            Err(ActionError::Failed(_))
        ));
    }

    #[test]
    fn page_properties_and_the_selection_set() {
        // AUTO-047 acceptance: SetPageProperty changes the selected page; T6.25 acceptance
        // (AUTO-048): with three pages selected, selectionset PAGES gives them by name.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let pages: Vec<ObjectId> = ["1", "2", "3"]
            .iter()
            .map(|n| {
                s.create_page(n, PageType::SchematicMultiLine, "", "", "")
                    .unwrap()
            })
            .collect();
        crate::navigator::select_pages(&mut s, &pages);
        let mut c = ActionContext::from([("TYPE", "PAGES")]);
        reg.execute(&mut s, "selectionset", &mut c).unwrap();
        let names: Vec<String> = pages
            .iter()
            .map(|id| {
                seized_core::page::PageRef(s.session().unwrap().doc.get(*id).unwrap())
                    .full_name(&s.page_structure)
            })
            .collect();
        assert_eq!(c.get("PAGES"), Some(names.join(";").as_str()));
        let mut c = ActionContext::from([("TYPE", "PROJECT")]);
        reg.execute(&mut s, "selectionset", &mut c).unwrap();
        assert!(c.get("PROJECT").unwrap().ends_with(".ssch"));
        crate::navigator::select_pages(&mut s, &pages[1..2]);
        reg.execute(
            &mut s,
            "SetPageProperty",
            &mut ActionContext::from([("PropertyId", "page_type"), ("PropertyValue", "graphics")]),
        )
        .unwrap();
        let mut get = ActionContext::from([("PropertyId", "page_type")]);
        reg.execute(&mut s, "GetPageProperty", &mut get).unwrap();
        assert_eq!(get.get("PropertyValue"), Some("graphics"));
        // AUTO-048: the open layout space, or those marked in the navigator.
        let spaces = [(); 3].map(|()| s.new_layout_space().unwrap());
        let names = |s: &AppState, ids: &[ObjectId]| {
            ids.iter()
                .map(|id| {
                    s.session()
                        .unwrap()
                        .doc
                        .get(*id)
                        .unwrap()
                        .text(seized_core::layout_space::NAME_KEY)
                        .to_string()
                })
                .collect::<Vec<_>>()
                .join(";")
        };
        let mut c = ActionContext::from([("TYPE", "LAYOUTSPACES")]);
        reg.execute(&mut s, "selectionset", &mut c).unwrap();
        assert_eq!(
            c.get("LAYOUTSPACES"),
            Some(names(&s, &spaces[2..]).as_str())
        );
        s.layout_space_selection = spaces[..2].to_vec();
        reg.execute(&mut s, "selectionset", &mut c).unwrap();
        assert_eq!(
            c.get("LAYOUTSPACES"),
            Some(names(&s, &spaces[..2]).as_str())
        );
    }

    #[test]
    fn the_selection_set_follows_the_focused_panel() {
        // API-023 acceptance: two functions selected in a navigator give two function
        // objects; with nothing selected the set is empty.
        use crate::dock::Tab;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let ids: Vec<ObjectId> = [100.0, 200.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(
                    page,
                    seized_geom::Point::new(x, 200.0),
                    "IEC_Symbol",
                    1,
                    seized_core::symbol::VariantName::A,
                )
                .unwrap()
            })
            .collect();
        s.focused_tab = Some(Tab::Devices);
        assert!(s.selection_set().objects.is_empty());
        s.device_nav.selected = ids.clone();
        let set = s.selection_set();
        assert_eq!(set.objects, ids);
        let doc = &s.session().unwrap().doc;
        assert!(
            set.objects
                .iter()
                .all(|id| doc.get(*id).unwrap().class == seized_core::function::CLASS)
        );
        assert!(set.project.is_some());
        // The page focused in the editor is the selected page; its elements the objects.
        s.focused_tab = Some(Tab::Page(page));
        let set = s.selection_set();
        assert_eq!(set.pages, [page]);
        assert!(set.objects.is_empty());
        // A panel without objects selects none.
        s.focused_tab = Some(Tab::InsertCenter);
        assert!(s.selection_set().objects.is_empty());
    }

    #[test]
    fn scheme_groups_are_complete() {
        // Every scheme set the state holds is readable by group: a new field must be added
        // to `scheme_groups`.
        let state = include_str!("state.rs");
        let this = include_str!("automation.rs");
        let listed = &this
            [this.find("fn scheme_groups(").unwrap()..this.find("pub fn scheme_group(").unwrap()];
        for line in state.lines().map(str::trim) {
            let Some(field) = line
                .strip_prefix("pub ")
                .and_then(|l| l.split_once(':'))
                .filter(|(_, ty)| {
                    matches!(ty.trim(), "SchemeSet," | "crate::filter_ui::FilterChoice,")
                })
                .map(|(f, _)| f)
            else {
                continue;
            };
            assert!(
                listed.contains(&format!("&self.{field}")),
                "{field} is not in scheme_groups"
            );
        }
    }

    #[test]
    fn a_scheme_group_reads_its_schemes_and_the_active_one() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let g = s.scheme_group("filter.pages").unwrap();
        assert!(g.set.names().count() >= 1);
        assert_eq!(g.active, None);
        let name = g.set.names().next().unwrap().to_string();
        s.page_filter.activate(Some(&name)).unwrap();
        assert_eq!(s.scheme_group("filter.pages").unwrap().active, Some(name));
        assert!(s.scheme_group("no.such.group").is_none());
        // A dialog's remembered scheme counts as well.
        let labeling = s.labeling_schemes.group.clone();
        s.set_setting(
            crate::labeling_ui::LAST_SETTING,
            Value::Text("Wires".into()),
        )
        .unwrap();
        assert_eq!(
            s.scheme_group(&labeling).unwrap().active.as_deref(),
            Some("Wires")
        );
        // Scripts and plugins ask for both.
        use crate::host_api::{Reply, Request};
        let asked = s.serve_request(1, Request::Schemes(labeling));
        let Reply::Schemes(Ok((names, Some(active)))) = asked else {
            panic!("{asked:?}");
        };
        assert!(!names.is_empty() && active == "Wires");
    }

    #[test]
    fn settings_are_set_by_action() {
        // AUTO-049: SetSetting for user settings, SetProjectSetting for the project's.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        reg.execute_via(
            Channel::CommandLine,
            &mut s,
            "SetSetting",
            &mut ActionContext::from([("set", "user.gui.command_bar"), ("value", "menu")]),
        )
        .unwrap();
        assert_eq!(s.settings.text("user.gui.command_bar"), "menu");
        reg.execute(
            &mut s,
            "SetProjectSetting",
            &mut ActionContext::from([("set", "numbering.online.new_mode"), ("value", "flag")]),
        )
        .unwrap();
        assert_eq!(
            s.settings.text(seized_core::numbering::NEW_MODE_SETTING),
            "flag"
        );
        assert!(matches!(
            reg.execute(
                &mut s,
                "SetSetting",
                &mut ActionContext::from([
                    ("set", "project.numbering.online.new_mode"),
                    ("value", "x")
                ])
            ),
            Err(ActionError::InvalidArgument(_))
        ));
    }

    #[test]
    fn user_settings_are_exported_and_imported() {
        // API-029 acceptance: export the user settings, change one, import: it is restored.
        let tmp = tempfile::tempdir().unwrap();
        let reg = build_registry();
        let mut s = test_state(tmp.path());
        let file = tmp.path().join("user.xml");
        s.set_setting("user.gui.command_bar", Value::Text("menu".into()))
            .unwrap();
        reg.execute_via(
            Channel::CommandLine,
            &mut s,
            "ExportSettings",
            &mut ActionContext::from([("Node", "USER"), ("XMLFile", file.to_str().unwrap())]),
        )
        .unwrap();
        s.set_setting("user.gui.command_bar", Value::Text("ribbon".into()))
            .unwrap();
        reg.execute(
            &mut s,
            "ImportSettings",
            &mut ActionContext::from([("XMLFile", file.to_str().unwrap()), ("Node", "USER")]),
        )
        .unwrap();
        assert_eq!(s.settings.text("user.gui.command_bar"), "menu");
        // A project block goes to the project only.
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            seized_core::numbering::NEW_MODE_SETTING,
            Value::Text("flag".into()),
        )
        .unwrap();
        let pfile = tmp.path().join("numbering.xml");
        reg.execute(
            &mut s,
            "ExportSettings",
            &mut ActionContext::from([("Node", "numbering"), ("XMLFile", pfile.to_str().unwrap())]),
        )
        .unwrap();
        s.set_setting(
            seized_core::numbering::NEW_MODE_SETTING,
            Value::Text("number".into()),
        )
        .unwrap();
        reg.execute(
            &mut s,
            "ImportSettings",
            &mut ActionContext::from([("Node", "numbering"), ("XMLFile", pfile.to_str().unwrap())]),
        )
        .unwrap();
        assert_eq!(
            s.settings.text(seized_core::numbering::NEW_MODE_SETTING),
            "flag"
        );
    }
}
