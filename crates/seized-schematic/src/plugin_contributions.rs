//! What a plugin's manifest adds to the program besides actions, menu items and events
//! (ADR-0220; API-002): verifications of a check run, interactions of the graphical editor,
//! ribbon commands and processors of the XML files the program writes and reads. Each names
//! an action, which the program runs with the parameters `docs/plugins.md` lists.
//!
//! The ribbon commands, and the menu items of plugins and scripts, form the Extensions tab.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Channel};
use seized_core::check::{self, Issue};
use seized_core::object::ObjectId;
use seized_core::ribbon::{Entry, Group, Item, Tab};
use seized_core::value::Value;
use seized_geom::Point;
use seized_store::system_log::{Severity, modules};
use serde::Deserialize;

use crate::plugins::{ActionDecl, Manifest, PluginRef, leak};
use crate::state::AppState;
use crate::tools::Tool;

/// A check of the plugin's own: every offline check run runs `action` over the same scope.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct VerificationDecl {
    /// What its messages begin with.
    pub label: String,
    pub action: String,
}

/// An interaction of the graphical editor: an action `id` that asks for `points`, then runs
/// `action` with them.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct InteractionDecl {
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub description: String,
    /// The prompt of each point it asks for, at least one.
    pub points: Vec<String>,
    pub action: String,
}

/// A control of the Extensions tab (UI-054, NEWS-028): a button; with `items` a split
/// button, whose arrow lists them; with `items` and no action a drop-down button.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RibbonDecl {
    /// The command group; the plugin's name when empty.
    #[serde(default)]
    pub group: String,
    pub label: String,
    #[serde(default)]
    pub action: String,
    /// Over the height of the group, not for a drop-down button.
    #[serde(default)]
    pub large: bool,
    #[serde(default)]
    pub items: Vec<RibbonItemDecl>,
}

/// A command in the list of a split or drop-down button.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct RibbonItemDecl {
    pub label: String,
    pub action: String,
}

impl RibbonDecl {
    fn control(&self) -> Item {
        let entry = |label: &str, action: &str, large| {
            let mut e = Entry::new(action);
            e.label = Some(label.to_string());
            e.look.large = large;
            e
        };
        let main = entry(&self.label, &self.action, self.large);
        let items = self.items.iter().map(|i| entry(&i.label, &i.action, false));
        match (self.items.is_empty(), self.action.is_empty()) {
            (true, _) => Item::Button(main),
            (false, false) => Item::Split {
                main,
                more: items.collect(),
            },
            (false, true) => Item::Dropdown {
                label: self.label.clone(),
                items: items.collect(),
            },
        }
    }
}

/// The XML files plugins process.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum XmlFile {
    /// Read by the parts import, before it is.
    #[serde(rename = "parts.import")]
    PartsImport,
    /// Written by the parts export.
    #[serde(rename = "parts.export")]
    PartsExport,
}

/// A processor of XML files: `action` gets the document as `xml` and returns it as `xml`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct XmlDecl {
    pub file: XmlFile,
    pub action: String,
}

/// An interaction as the editor's command runs it. It lives as long as the program, like
/// the action that starts it.
#[derive(Debug, PartialEq)]
pub struct Interaction {
    pub label: &'static str,
    pub prompts: Vec<&'static str>,
    pub action: String,
}

/// One message a verification returns in `messages`.
#[derive(Debug, Deserialize)]
struct Found {
    /// The object it is about; the project when left out.
    object: Option<String>,
    text: String,
}

impl Manifest {
    /// Whether what it contributes can work: a verification and an XML processor run an
    /// action the manifest declares, an interaction asks for points under an id of its own.
    pub fn check_contributions(&self) -> Result<(), String> {
        let declares = |action: &str| self.actions.iter().any(|a: &ActionDecl| a.id == action);
        let named = self
            .verifications
            .iter()
            .map(|v| ("verification", &v.label, &v.action))
            .chain(
                self.tasks
                    .iter()
                    .map(|t| ("task check", &t.label, &t.action)),
            )
            .chain(
                self.interactions
                    .iter()
                    .map(|i| ("interaction", &i.id, &i.action)),
            )
            .chain(
                self.xml_processors
                    .iter()
                    .map(|x| ("XML processor", &x.action, &x.action)),
            );
        for (what, name, action) in named {
            if !declares(action) {
                return Err(format!(
                    "the {what} {name} names the action {action}, which the manifest does not \
                     declare"
                ));
            }
        }
        for i in &self.interactions {
            if i.points.is_empty() {
                return Err(format!("the interaction {} asks for no point", i.id));
            }
            if declares(&i.id) {
                return Err(format!("the interaction {} is also an action", i.id));
            }
        }
        for r in &self.ribbon {
            if r.action.is_empty() && r.items.is_empty() {
                return Err(format!("the ribbon button {} has nothing to run", r.label));
            }
            if r.large && r.action.is_empty() {
                return Err(format!("the drop-down button {} cannot be large", r.label));
            }
            if let Some(i) = r.items.iter().find(|i| i.action.is_empty()) {
                return Err(format!("the ribbon command {} names no action", i.label));
            }
        }
        Ok(())
    }
}

/// Registers the interactions of `plugin` as actions that start them.
pub(crate) fn register_interactions(registry: &mut ActionRegistry<AppState>, plugin: &PluginRef) {
    let p = plugin.borrow();
    for i in &p.manifest.interactions {
        let label = leak(if i.label.is_empty() { &i.id } else { &i.label });
        let description = if i.description.is_empty() {
            format!("Declared by plugin {}", p.manifest.name)
        } else {
            i.description.clone()
        };
        let interaction: &'static Interaction = Box::leak(Box::new(Interaction {
            label,
            prompts: i.points.iter().map(|t| leak(t)).collect(),
            action: i.action.clone(),
        }));
        registry.register_overload(
            ActionDef::new(leak(&i.id), label, leak(&description)),
            crate::scripting::PRIORITY,
            move |s: &mut AppState, _| {
                if s.open_pages().is_empty() {
                    return Err(ActionError::Failed("Open a page first".into()));
                }
                s.start_tool(Tool::Contributed {
                    interaction,
                    points: Vec::new(),
                });
                Ok(())
            },
        );
    }
}

impl AppState {
    /// A point picked on `page` for the running interaction. With the last one its action
    /// runs, given `page` and `X1`, `Y1`, … in millimetres, and the interaction starts over.
    pub(crate) fn pick_for_interaction(&mut self, page: ObjectId, p: Point) -> Result<(), String> {
        let Tool::Contributed {
            interaction,
            points,
        } = &mut self.tools.active
        else {
            return Ok(());
        };
        points.push(p);
        if points.len() < interaction.prompts.len() {
            return Ok(());
        }
        let (interaction, points) = (*interaction, std::mem::take(points));
        let mut c = ActionContext::new();
        c.set("page", page.to_string());
        for (k, p) in points.iter().enumerate() {
            c.set(&format!("X{}", k + 1), p.x.to_string());
            c.set(&format!("Y{}", k + 1), p.y.to_string());
        }
        self.run_action(Some(Channel::Script), &interaction.action, &mut c)
            .map_err(|e| e.to_string())
    }

    /// What the plugins' task checks find in harness document `document` (HWS-037): the object
    /// and the text, which begins with the check's label.
    pub(crate) fn plugin_tasks(&mut self, document: ObjectId) -> Vec<(Option<ObjectId>, String)> {
        let scope = |c: &mut ActionContext| c.set("document", document.to_string());
        self.plugin_findings(|m| &m.tasks, scope)
            .into_iter()
            .map(|(label, object, text)| (object, format!("{label}: {text}")))
            .collect()
    }

    /// Runs the checks `of` every plugin with the parameters `scope` sets, and returns the
    /// label, object and text of all they find. One that fails goes to the system messages.
    fn plugin_findings(
        &mut self,
        of: fn(&Manifest) -> &Vec<VerificationDecl>,
        scope: impl Fn(&mut ActionContext),
    ) -> Vec<(String, Option<ObjectId>, String)> {
        let mut out = Vec::new();
        for plugin in self.plugins.clone() {
            // A check the plugin itself started does not call it again.
            let Ok(checks) = plugin.try_borrow_mut().map(|p| of(&p.manifest).clone()) else {
                continue;
            };
            for v in checks {
                let mut c = ActionContext::new();
                scope(&mut c);
                let found = self
                    .run_plugin_action(&plugin, &v.action, &mut c)
                    .and_then(|()| messages_of(&c));
                match found {
                    Ok(found) => out.extend(
                        found
                            .into_iter()
                            .map(|(object, text)| (v.label.clone(), object, text)),
                    ),
                    Err(e) => {
                        let e = format!("{}: {e}", v.label);
                        self.log_message(modules::PLUGINS, 8, Severity::Warning, &e, None);
                    }
                }
            }
        }
        out
    }

    /// What the plugins' verifications find in `pages` and `objects` (none: everything),
    /// for a check run with the scheme `values`. A verification that fails goes to the
    /// system messages; the others and the program's own checks still run.
    pub(crate) fn plugin_verifications(
        &mut self,
        values: &std::collections::BTreeMap<String, Value>,
        pages: Option<&[ObjectId]>,
        objects: Option<&[ObjectId]>,
    ) -> Result<Vec<Issue>, String> {
        let on = check::rules()
            .iter()
            .find(|r| r.number() == check::numbers::PLUGIN)
            .is_some_and(|r| check::settings_of(values, *r).check_type.offline());
        if !on {
            return Ok(Vec::new());
        }
        let root = self.project.as_ref().ok_or("no project is open")?.root;
        let ids = |ids: &[ObjectId]| {
            ids.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(";")
        };
        let scope = |c: &mut ActionContext| {
            if let Some(pages) = pages {
                c.set("pages", ids(pages));
            }
            if let Some(objects) = objects {
                c.set("objects", ids(objects));
            }
        };
        let found = self.plugin_findings(|m| &m.verifications, scope);
        Ok(found
            .into_iter()
            .map(|(label, object, text)| {
                Issue::new(
                    object.unwrap_or(root),
                    check::numbers::PLUGIN,
                    [label, text],
                )
            })
            .collect())
    }

    /// `xml` after the plugins that process `file`, in the order they were loaded. One that
    /// fails stops the import or export: the file would not be what the plugin promises.
    pub(crate) fn process_xml(&mut self, file: XmlFile, mut xml: String) -> Result<String, String> {
        for plugin in self.plugins.clone() {
            let processors: Vec<String> = plugin.try_borrow().map_or_else(
                |_| Vec::new(),
                |p| {
                    p.manifest
                        .xml_processors
                        .iter()
                        .filter(|x| x.file == file)
                        .map(|x| x.action.clone())
                        .collect()
                },
            );
            for action in processors {
                let mut c = ActionContext::new();
                c.set("xml", std::mem::take(&mut xml));
                self.run_plugin_action(&plugin, &action, &mut c)
                    .map_err(|e| format!("{action}: {e}"))?;
                xml = c.get("xml").unwrap_or_default().to_string();
            }
        }
        Ok(xml)
    }

    /// The Extensions tab (UI-054): a group per plugin and script with its ribbon commands
    /// and menu items; none when nothing loaded offers any. Generated from what is loaded,
    /// so the ribbon's customization does not list it.
    pub(crate) fn extension_tab(&self) -> Option<Tab> {
        let mut groups: Vec<Group> = Vec::new();
        for (title, control) in self.extension_controls() {
            match groups.iter_mut().find(|g| g.title == title) {
                Some(g) => g.items.push(control),
                None => groups.push(Group {
                    id: format!("extensions.{title}"),
                    title,
                    items: vec![control],
                }),
            }
        }
        (!groups.is_empty()).then(|| Tab {
            id: EXTENSIONS_TAB.into(),
            title: "Extensions".into(),
            context: false,
            hidden: false,
            groups,
        })
    }

    /// The controls of the Extensions tab with their groups. A menu item that runs what a
    /// ribbon command of the same plugin does is left to that command.
    fn extension_controls(&self) -> Vec<(String, Item)> {
        let button = |label: String, action: &str| {
            let mut e = Entry::new(action);
            e.label = Some(label);
            Item::Button(e)
        };
        let mut out = Vec::new();
        for p in &self.plugins {
            let Ok(p) = p.try_borrow() else { continue };
            let m = &p.manifest;
            let group = |r: &RibbonDecl| match r.group.as_str() {
                "" => m.name.clone(),
                g => g.to_string(),
            };
            let controls: Vec<Item> = m.ribbon.iter().map(RibbonDecl::control).collect();
            let run = |action: &str| {
                let mut entries = controls.iter().flat_map(Item::entries);
                entries.any(|e| e.command.id == action)
            };
            let menu: Vec<(String, Item)> = m
                .menu
                .iter()
                .filter(|i| !run(&i.action))
                .map(|i| (m.name.clone(), button(i.label.clone(), &i.action)))
                .collect();
            out.extend(m.ribbon.iter().map(group).zip(controls));
            out.extend(menu);
        }
        let scripts = self.script_menu();
        out.extend(scripts.map(|(script, label, action)| (script, button(label, &action))));
        out
    }

    /// The menu items of the loaded scripts (AUTO-014) as script, text and action.
    fn script_menu(&self) -> impl Iterator<Item = (String, String, String)> {
        self.scripts.iter().flat_map(|s| {
            crate::scripting::menu_items(s)
                .map(|(_, text, id)| (s.name.clone(), text.to_string(), id))
        })
    }

    /// Runs action `id` of a menu item; what goes wrong is reported.
    pub(crate) fn run_extension(&mut self, id: &str) {
        if let Err(e) = self.run_action(Some(Channel::Script), id, &mut ActionContext::new()) {
            self.report_action_error(e.to_string());
        }
    }

    /// Raises event `name` of a script or plugin (API-002) in the loaded ones. The
    /// program's own events are raised by the program only.
    pub fn raise_event(&mut self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("name the event".into());
        }
        if crate::scripting::EVENTS.contains(&name) {
            return Err(format!("{name} is an event of the program"));
        }
        self.fire_event(name);
        Ok(())
    }
}

/// The id of the generated tab.
pub const EXTENSIONS_TAB: &str = "extensions";

/// The messages in result parameter `messages` of `c`: a JSON array; none without it.
fn messages_of(c: &ActionContext) -> Result<Vec<(Option<ObjectId>, String)>, String> {
    let Some(json) = c.get("messages").filter(|t| !t.trim().is_empty()) else {
        return Ok(Vec::new());
    };
    let found: Vec<Found> =
        serde_json::from_str(json).map_err(|e| format!("malformed messages: {e}"))?;
    found
        .into_iter()
        .map(|f| {
            let object = f
                .object
                .map(|o| {
                    o.parse()
                        .map(ObjectId)
                        .map_err(|_| format!("{o} is no object id"))
                })
                .transpose()?;
            Ok((object, f.text))
        })
        .collect()
}

/// The Extensions submenu of a popup menu (AUTO-014): the menu items of the loaded scripts
/// and plugins. Nothing when there are none.
pub fn popup_menu(state: &mut AppState, ui: &mut eframe::egui::Ui, i: &crate::i18n::I18n) {
    let items: Vec<(String, String)> = state
        .plugins
        .iter()
        .filter_map(|p| p.try_borrow().ok())
        .flat_map(|p| p.manifest.menu.clone())
        .map(|m| (m.label, m.action))
        .chain(state.script_menu().map(|(_, text, id)| (text, id)))
        .collect();
    if items.is_empty() {
        return;
    }
    ui.menu_button(i.tr("Extensions"), |ui| {
        for (label, action) in items {
            if ui.button(label).clicked() {
                state.pending_action = Some((action, ActionContext::new()));
                ui.close();
            }
        }
    });
}

/// RaiseEvent (API-002).
pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::Param;
    const RAISE: &[Param] = &[Param::required(
        "Name",
        "The event's name; not one of the program's own events",
    )];
    r.register(
        ActionDef::new(
            "RaiseEvent",
            "Raise event",
            "Run the handlers loaded scripts and plug-ins have for an event of their own",
        )
        .params(RAISE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let name = c.get("Name").unwrap_or_default().to_string();
            s.raise_event(&name).map_err(ActionError::InvalidArgument)
        },
    );
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::actions::tests::test_state;
    use crate::plugins::tests::answering_plugin;

    const MANIFEST: &str = r#"{"name":"Acme","actions":[{"id":"AcmeCheck"},{"id":"AcmePlaces"},{"id":"AcmeXml"}],"verifications":[{"label":"Acme rules","action":"AcmeCheck"}],"tasks":[{"label":"Acme harness","action":"AcmeCheck"}],"interactions":[{"id":"AcmeLine","label":"Acme line","points":["Pick the first end","Pick the other end"],"action":"AcmePlaces"}],"menu":[{"label":"Check","action":"AcmeCheck"}],"ribbon":[{"label":"Line","action":"AcmeLine"},{"group":"Other","label":"XML","action":"AcmeXml"}],"xml_processors":[{"file":"parts.export","action":"AcmeXml"}]}"#;

    fn state(dir: &std::path::Path, messages: &str) -> crate::actions::tests::Checked {
        let mut s = test_state(dir);
        let messages = serde_json::json!({ "params": { "messages": messages } }).to_string();
        let plugin = answering_plugin(
            &dir.join("plugins"),
            MANIFEST,
            &[
                ("AcmeCheck", &messages),
                ("AcmeXml", r#"{"params":{"xml":"<changed/>"}}"#),
            ],
        );
        s.load_plugin(&plugin).unwrap();
        s
    }

    #[test]
    fn a_check_run_reports_what_a_plugin_finds() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path(), r#"[{"text":"No approval"}]"#);
        s.create_project(tmp.path(), "P").unwrap();
        let texts = |s: &AppState| -> Vec<String> {
            s.session()
                .unwrap()
                .doc
                .of_class(check::MESSAGE_CLASS)
                .filter(|o| {
                    o.get(check::NUMBER_KEY).and_then(Value::as_int)
                        == Some(i64::from(check::numbers::PLUGIN))
                })
                .map(|o| o.text(check::ARGS_KEY).to_string())
                .collect()
        };
        s.run_check(seized_core::scheme::DEFAULT_SCHEME, true)
            .unwrap();
        assert_eq!(texts(&s), ["Acme rules\u{1f}No approval"]);
        // Run again they are replaced; switched off in the scheme they are not run.
        s.run_check(seized_core::scheme::DEFAULT_SCHEME, true)
            .unwrap();
        assert_eq!(texts(&s).len(), 1);
        let off = std::collections::BTreeMap::from([(
            format!("{:06}", check::numbers::PLUGIN),
            Value::Text("1,0".into()),
        )]);
        assert!(s.plugin_verifications(&off, None, None).unwrap().is_empty());
        // HWS-037: the same finding as a task of a harness document.
        let document = ObjectId::new();
        assert_eq!(
            s.plugin_tasks(document),
            [(None, "Acme harness: No approval".to_string())]
        );
        // Without the plugin its messages go with the next run.
        s.unload_plugin("Acme", false).unwrap();
        s.run_check(seized_core::scheme::DEFAULT_SCHEME, true)
            .unwrap();
        assert!(texts(&s).is_empty());
    }

    #[test]
    fn a_failing_verification_is_logged_and_the_check_still_runs() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path(), "not json");
        s.create_project(tmp.path(), "P").unwrap();
        s.run_check(seized_core::scheme::DEFAULT_SCHEME, true)
            .unwrap();
        let none = std::collections::BTreeMap::new();
        assert!(
            s.plugin_verifications(&none, None, None)
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn an_interaction_runs_its_action_with_the_points_picked() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path(), "[]");
        // Stands in for the plugin's action, to see what it is given.
        Rc::get_mut(&mut s.actions).unwrap().register_overload(
            ActionDef::new("AcmePlaces", "Places", "Places"),
            crate::scripting::PRIORITY + 1,
            |s: &mut AppState, c| {
                s.status = ["X1", "Y1", "X2", "Y2"]
                    .map(|k| c.get(k).unwrap_or("-").to_string())
                    .join(" ");
                assert!(c.get("page").is_some());
                Ok(())
            },
        );
        let start = |s: &mut AppState| {
            s.run_action(Some(Channel::Ribbon), "AcmeLine", &mut ActionContext::new())
        };
        assert!(start(&mut s).is_err(), "no page is open");
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::Graphics, "", "", "")
            .unwrap();
        s.open_page(page);
        start(&mut s).unwrap();
        assert_eq!(s.tools.active.label(), "Acme line");
        assert_eq!(s.tools.active.prompt(), "Pick the first end");
        s.connection_symbol_pick(page, Point::new(10.0, 20.0), 1.0)
            .unwrap()
            .unwrap();
        assert_eq!(s.tools.active.prompt(), "Pick the other end");
        s.connection_symbol_pick(page, Point::new(30.0, 40.0), 1.0)
            .unwrap()
            .unwrap();
        assert_eq!(s.status, "10 20 30 40");
        assert_eq!(s.tools.active.prompt(), "Pick the first end", "again");
    }

    #[test]
    fn the_extensions_tab_shows_what_plugins_and_scripts_offer() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path(), "[]");
        let script = tmp.path().join("tools.rhai");
        std::fs::write(
            &script,
            "/// @menu \"Say it\"\nfn say() { set_string(\"user.identity.phone\", \"77\"); }\n",
        )
        .unwrap();
        s.load_script(&script, false).unwrap();
        let tab = s.extension_tab().unwrap();
        let shown: Vec<(String, Vec<String>)> = tab
            .groups
            .iter()
            .map(|g| {
                let labels = g.items.iter().map(|i| match i {
                    Item::Button(e) => e.label.clone().unwrap(),
                    _ => unreachable!(),
                });
                (g.title.clone(), labels.collect())
            })
            .collect();
        let expected = [
            ("Acme", vec!["Line", "Check"]),
            ("Other", vec!["XML"]),
            ("tools", vec!["Say it"]),
        ]
        .map(|(g, l)| (g.to_string(), l.into_iter().map(str::to_string).collect()));
        assert_eq!(shown, expected);
        s.run_extension("tools.say");
        assert_eq!(s.settings.text("user.identity.phone"), "77");
        s.unload_plugin("Acme", false).unwrap();
        s.unload_script(&script).unwrap();
        assert!(s.extension_tab().is_none());
        assert!(!s.knows_action("tools.say") && !s.knows_action("AcmeLine"));
    }

    #[test]
    fn a_plugin_changes_the_xml_of_the_parts_export() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = state(tmp.path(), "[]");
        assert_eq!(
            s.process_xml(XmlFile::PartsExport, "<parts/>".into()),
            Ok("<changed/>".into())
        );
        assert_eq!(
            s.process_xml(XmlFile::PartsImport, "<parts/>".into()),
            Ok("<parts/>".into())
        );
        s.create_parts_database(&tmp.path().join("parts")).unwrap();
        let file = tmp.path().join("out.xml");
        s.export_parts(&[], false, false, &file, &[], &[]).unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "<changed/>");
    }

    #[test]
    fn events_reach_scripts_once_and_the_programs_are_its_own() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let script = tmp.path().join("events.rhai");
        std::fs::write(
            &script,
            r#"
/// @event acme_done
fn done() {
    set_string("user.identity.phone", get_string("user.identity.phone") + "x");
    execute("RaiseEvent", #{ Name: "acme_done" });
}
/// @event project_opened
fn opened() { set_string("user.identity.code", "opened"); }
/// @event page_opened
fn page() { set_string("user.identity.email", "page"); }
/// @event project_closing
fn closing() { set_string("user.identity.code", "closing"); }
"#,
        )
        .unwrap();
        s.load_script(&script, false).unwrap();
        let raise = |s: &mut AppState, name: &str| {
            let mut c = ActionContext::from([("Name", name)]);
            s.run_action(Some(Channel::Script), "RaiseEvent", &mut c)
        };
        raise(&mut s, "acme_done").unwrap();
        assert_eq!(s.settings.text("user.identity.phone"), "x");
        assert!(raise(&mut s, "startup").is_err());
        s.create_project(tmp.path(), "P").unwrap();
        assert_eq!(s.settings.text("user.identity.code"), "opened");
        let page = s
            .create_page("1", seized_core::PageType::Graphics, "", "", "")
            .unwrap();
        s.open_page(page);
        assert_eq!(s.settings.text("user.identity.email"), "page");
        s.close_project();
        assert_eq!(s.settings.text("user.identity.code"), "closing");
    }

    #[test]
    fn a_plugin_has_large_split_and_drop_down_buttons() {
        // NEWS-028: the primary click runs the action, the arrow opens the list.
        let json = r#"{"name":"A","ribbon":[
            {"label":"Big","action":"page.new","large":true},
            {"label":"Split","action":"page.new","items":[{"label":"More","action":"project.close"}]},
            {"label":"List","items":[{"label":"One","action":"project.close"}]}]}"#;
        let m: Manifest = serde_json::from_str(json).unwrap();
        m.check_contributions().unwrap();
        let controls: Vec<Item> = m.ribbon.iter().map(RibbonDecl::control).collect();
        assert!(controls[0].is_large());
        assert!(matches!(&controls[1], Item::Split { main, more }
            if main.command.id == "page.new" && more[0].command.id == "project.close"));
        assert!(matches!(&controls[2], Item::Dropdown { label, items }
            if label == "List" && items.len() == 1));
    }

    #[test]
    fn a_manifest_contributing_what_cannot_work_is_refused() {
        let check = |json: &str| {
            serde_json::from_str::<Manifest>(json)
                .unwrap()
                .check_contributions()
        };
        assert!(check(MANIFEST).is_ok());
        for wrong in [
            r#"{"name":"A","verifications":[{"label":"L","action":"No"}]}"#,
            r#"{"name":"A","actions":[{"id":"A"}],"interactions":[{"id":"I","points":[],"action":"A"}]}"#,
            r#"{"name":"A","actions":[{"id":"A"}],"interactions":[{"id":"A","points":["p"],"action":"A"}]}"#,
            r#"{"name":"A","xml_processors":[{"file":"parts.import","action":"No"}]}"#,
            r#"{"name":"A","ribbon":[{"label":"Nothing"}]}"#,
            r#"{"name":"A","ribbon":[{"label":"L","large":true,"items":[{"label":"a","action":"page.new"}]}]}"#,
        ] {
            assert!(check(wrong).is_err(), "{wrong}");
        }
    }
}
