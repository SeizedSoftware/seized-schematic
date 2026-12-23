//! The project wrapper actions of the command line (AUTO-018): `edit`, `ProjectOpen` and
//! `ProjectAction`, with the shared rules that find a project and a page.

use std::path::{Path, PathBuf};

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Channel, Param};
use seized_core::object::ObjectId;
use seized_geom::Point;
use seized_store::project_file::OpenMode;

use crate::action_params::invalid;
use crate::state::AppState;

/// The actions whose `PROJECTNAME` is not simply the project they work on: `edit` refuses one
/// that is open already, `import` and `restore` may create it.
const READS_OWN_PROJECT: [&str; 3] = ["edit", "import", "restore"];

/// The open mode AUTO-018 names: STANDARD, READONLY or EXCLUSIVE.
fn open_mode(c: &ActionContext) -> Result<OpenMode, ActionError> {
    match c
        .get("OpenMode")
        .unwrap_or("STANDARD")
        .to_ascii_uppercase()
        .as_str()
    {
        "STANDARD" | "" => Ok(OpenMode::Default),
        "READONLY" => Ok(OpenMode::ReadOnly),
        "EXCLUSIVE" => Ok(OpenMode::Exclusive),
        other => Err(invalid(format!("unknown OpenMode '{other}'"))),
    }
}

impl AppState {
    /// The open project `name` names (AUTO-018): its file, or its name.
    pub(crate) fn open_project_named(&self, name: &str) -> Option<PathBuf> {
        let path = Path::new(name);
        self.project
            .iter()
            .chain(self.others.iter().map(|o| &o.project))
            .find(|p| p.path == path || p.name() == name)
            .map(|p| p.path.clone())
    }

    /// Makes project `name` current (AUTO-018): an open one by file or name, else the file
    /// opened in `mode`. Returns whether it was opened here. Without a name the current
    /// project is meant.
    pub(crate) fn resolve_project(
        &mut self,
        name: Option<&str>,
        mode: OpenMode,
    ) -> Result<bool, String> {
        let Some(name) = name.filter(|n| !n.is_empty()) else {
            return match self.project {
                Some(_) => Ok(false),
                None => Err("No project is open".into()),
            };
        };
        if let Some(path) = self.open_project_named(name) {
            self.make_current(&path)?;
            return Ok(false);
        }
        let path = seized_store::settings_store::program_path_vars(
            &self.config,
            &self.settings,
            self.env.as_ref(),
        )
        .expand(name)
        .map_err(|e| e.to_string())?;
        self.open_project_confirmed(Path::new(&path), mode)?;
        Ok(true)
    }

    /// Makes the project current that action `def` is called for (AUTO-018), when its
    /// `PROJECTNAME` is given.
    pub(crate) fn enter_project(
        &mut self,
        def: &ActionDef,
        c: &ActionContext,
    ) -> Result<(), ActionError> {
        if READS_OWN_PROJECT.contains(&def.id) {
            return Ok(());
        }
        let name = def
            .params
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case("PROJECTNAME"))
            .and_then(|p| c.get(p.name))
            .filter(|n| !n.is_empty());
        match name {
            Some(n) => self
                .resolve_project(Some(n), OpenMode::Default)
                .map(drop)
                .map_err(ActionError::Failed),
            None => Ok(()),
        }
    }

    /// Refuses an action that needs a project while none is open.
    pub(crate) fn require_project(&self) -> Result<(), ActionError> {
        match self.project {
            Some(_) => Ok(()),
            None => Err(ActionError::Failed("No project is open".into())),
        }
    }

    /// The page of the current project with full name `name` (`=A1+K1/3`, or `/3` in a
    /// project without structure identifiers).
    fn page_named(&self, name: &str) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        seized_core::page::find_by_full_name(doc, name, None, &self.page_structure)
            .ok_or_else(|| format!("There is no page {name}"))
    }

    /// The placed function whose device tag is `dt`, the main one first, with its page.
    fn device_named(&self, dt: &str) -> Result<(ObjectId, ObjectId), String> {
        let doc = &self.session().ok_or("No project is open")?.doc;
        let syntax = self.completion().syntax;
        let mut found: Vec<(bool, ObjectId, ObjectId)> = doc
            .of_class(seized_core::function::CLASS)
            .filter_map(|o| {
                let f = seized_core::function::Function(o);
                let page = o.parent.filter(|p| {
                    doc.get(*p)
                        .is_some_and(|p| p.class == seized_core::props::class::PAGE)
                })?;
                (f.device_tag(&syntax) == dt).then_some((!f.is_main(), o.id, page))
            })
            .collect();
        found.sort_by_key(|(not_main, ..)| *not_main);
        found
            .first()
            .map(|(_, id, page)| (*id, *page))
            .ok_or_else(|| format!("There is no placed device {dt}"))
    }

    /// The layout space part of `edit` (AUTO-018, API-047): opens layout space `space` (the one
    /// holding `item` without a name) and selects `item`, named by its device tag, its
    /// navigator label or its grouping sign.
    fn edit_layout_space(
        &mut self,
        space: Option<&str>,
        structure: &str,
        item: Option<&str>,
    ) -> Result<(), String> {
        use seized_core::{layout_space, placement3d as p3};
        let doc = &self.session().ok_or("No project is open")?.doc;
        let spaces = match space {
            None => layout_space::layout_spaces(doc)
                .iter()
                .map(|s| s.id)
                .collect(),
            Some(name) => {
                seized_core::export3d::spaces(doc, &[(name.to_string(), structure.to_string())])?
            }
        };
        let Some(wanted) = item else {
            let [one] = spaces[..] else {
                return Err(format!(
                    "Several layout spaces are named {}: give STRUCTURE",
                    space.unwrap_or_default()
                ));
            };
            return self.open_layout_space(one);
        };
        let completion = self.completion();
        let (at, id) = spaces
            .iter()
            .flat_map(|s| p3::items_in(doc, *s).into_iter().map(|o| (*s, o)))
            .find(|(_, o)| {
                seized_core::device_tag::shown(doc, o, &completion) == wanted
                    || seized_core::devices3d::label(doc, o) == wanted
                    || o.text(seized_core::mechanics3d::GROUPING_KEY) == wanted
            })
            .map(|(s, o)| (s, o.id))
            .ok_or_else(|| format!("There is no 3D item {wanted}"))?;
        self.open_layout_space(at)?;
        self.selection3d = vec![id];
        Ok(())
    }

    /// edit (AUTO-018): opens a project, a page, the page of a device, or a position on a
    /// page.
    fn edit_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let failed = ActionError::Failed;
        let given = |name: &str| c.get(name).filter(|v| !v.trim().is_empty());
        let (space, item) = (given("INSTALLATIONSPACE"), given("DEVICENAME3D"));
        if (space.is_some() || item.is_some()) && given("PAGENAME").is_some() {
            return Err(invalid(
                "INSTALLATIONSPACE and DEVICENAME3D do not go with PAGENAME",
            ));
        }
        let name = c.get("PROJECTNAME").filter(|n| !n.is_empty());
        if let Some(n) = name
            && self.open_project_named(n).is_some()
            && c.get("IGNOREWHENOPEN") != Some("1")
            && c.get("PAGENAME").is_none()
            && c.get("DEVICENAME").is_none()
            && space.is_none()
            && item.is_none()
        {
            return Err(failed(format!(
                "{n} is open already (IGNOREWHENOPEN:1 accepts that)"
            )));
        }
        self.resolve_project(name, OpenMode::Default)
            .map_err(failed)?;
        if space.is_some() || item.is_some() {
            return self
                .edit_layout_space(space, given("STRUCTURE").unwrap_or_default(), item)
                .map_err(failed);
        }
        let xy = match (c.get("X"), c.get("Y")) {
            (None, None) => None,
            (Some(x), Some(y)) => Some(Point::new(
                x.trim().parse().map_err(|_| invalid("X is a number"))?,
                y.trim().parse().map_err(|_| invalid("Y is a number"))?,
            )),
            _ => return Err(invalid("X and Y go together")),
        };
        // API-047: page and device first, then page with X, Y, the page, the device.
        let device = c.get("DEVICENAME").filter(|d| !d.is_empty());
        if let Some(page) = c.get("PAGENAME").filter(|p| !p.is_empty()) {
            let id = self.page_named(page).map_err(failed)?;
            self.open_page(id);
            if let Some(dt) = device {
                match self.device_named(dt) {
                    Ok((function, on)) if on == id => {
                        self.element_selection.page = Some(id);
                        self.element_selection.ids = [function].into_iter().collect();
                    }
                    _ => {
                        self.report_action_error(format!("There is no device {dt} on page {page}"))
                    }
                }
            } else if let Some(p) = xy {
                self.jump_to(id, p, false).map_err(failed)?;
            }
        } else if xy.is_some() {
            return Err(invalid("X and Y need PAGENAME"));
        } else if let Some(dt) = c.get("DEVICENAME").filter(|d| !d.is_empty()) {
            let (function, page) = self.device_named(dt).map_err(failed)?;
            self.open_page(page);
            self.element_selection.page = Some(page);
            self.element_selection.ids = [function].into_iter().collect();
        }
        Ok(())
    }

    /// print (AUTO-056): pages or the project to a printer or a file, without the dialog.
    /// An explicit PAGENAME wins; else the changed pages, the filtered pages or every page.
    fn print_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        use crate::print_ui::Which;
        let failed = ActionError::Failed;
        let flag = |name: &str, default: bool| match c.get(name) {
            None | Some("") => Ok(default),
            Some("1") => Ok(true),
            Some("0") => Ok(false),
            Some(other) => Err(invalid(format!("{name} is 0 or 1, not '{other}'"))),
        };
        self.require_project()?;
        let mut d = self.print_dialog();
        d.which = match c.get("PAGENAME").filter(|p| !p.is_empty()) {
            Some(page) => {
                let id = self.page_named(page).map_err(failed)?;
                crate::navigator::select_pages(self, &[id]);
                Which::Marked
            }
            None if flag("PRINTCHANGEDPAGES", false)? => Which::Changed,
            None if flag("USEPAGEFILTER", false)? => {
                let pages = self.print_pages(Which::Project).map_err(failed)?;
                crate::navigator::select_pages(self, &pages);
                Which::Marked
            }
            None => match c
                .get("TYPE")
                .unwrap_or("PROJECT")
                .to_ascii_uppercase()
                .as_str()
            {
                "PROJECT" => Which::Project,
                "PAGES" => Which::Marked,
                other => return Err(invalid(format!("unknown TYPE '{other}'"))),
            },
        };
        if let Some(p) = c.get("PRINTERNAME").filter(|p| !p.is_empty()) {
            d.printer = p.to_string();
        }
        if let Some(n) = c.get("NUMBER").filter(|n| !n.is_empty()) {
            d.copies = n
                .trim()
                .parse()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| invalid("NUMBER is a number of copies"))?;
        }
        d.collate = flag("PRINTCOLLATE", true)?;
        d.reverse = flag("PRINTREVERSE", false)?;
        if let Some(f) = c.get("DESTINATIONFILE").filter(|f| !f.is_empty()) {
            d.to_file = true;
            d.file = f.to_string();
        }
        self.print(&d).map(drop).map_err(failed)
    }

    /// ProjectAction (AUTO-018): runs `Action` with the other parameters for `Project`,
    /// then closes the project unless `NOCLOSE` is 1 or it was open before. The action's
    /// results come back.
    fn project_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let project = c
            .get("Project")
            .filter(|p| !p.is_empty())
            .ok_or_else(|| invalid("Project is needed"))?
            .to_string();
        let action = c
            .get("Action")
            .filter(|a| !a.is_empty())
            .ok_or_else(|| invalid("Action is needed"))?
            .to_string();
        let mode = open_mode(c)?;
        let keep = c.get("NOCLOSE") == Some("1");
        let opened = self
            .resolve_project(Some(&project), mode)
            .map_err(ActionError::Failed)?;
        let mut inner: ActionContext = c
            .params()
            .filter(|(k, _)| !matches!(*k, "Project" | "Action" | "NOCLOSE" | "OpenMode"))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        let result = self.run_action(Some(Channel::CommandLine), &action, &mut inner);
        if opened
            && !keep
            && let Some(path) = self.project.as_ref().map(|p| p.path.clone())
        {
            self.close_path(&path);
        }
        result?;
        for (k, v) in inner.params() {
            c.set(k, v);
        }
        Ok(())
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const EDIT: &[Param] = &[
        Param::optional(
            "PROJECTNAME",
            "The project: an open one by file or name, else the file opened",
            "",
        ),
        Param::optional("PAGENAME", "The page to open, by full name", ""),
        Param::optional("DEVICENAME", "Open the page of this device tag", ""),
        Param::optional("X", "With PAGENAME: the cursor's X position (mm)", ""),
        Param::optional("Y", "With PAGENAME: the cursor's Y position (mm)", ""),
        Param::optional("INSTALLATIONSPACE", "The layout space to open, by name", ""),
        Param::optional(
            "STRUCTURE",
            "INSTALLATIONSPACE: a structure identifier telling layout spaces of one name apart",
            "",
        ),
        Param::optional(
            "DEVICENAME3D",
            "The 3D item to select: its device tag, label or grouping sign",
            "",
        ),
        Param::optional(
            "IGNOREWHENOPEN",
            "1: no error when the project is open already",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "edit",
            "Edit",
            "Open a project, a page, the page of a device, a position on a page or a layout space",
        )
        .params(EDIT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.edit_action(c),
    );
    const OPEN: &[Param] = &[
        Param::required("Project", "The project file, with its full path"),
        Param::optional("OpenMode", "How the project is opened", "STANDARD").one_of(&[
            "STANDARD",
            "READONLY",
            "EXCLUSIVE",
        ]),
    ];
    r.register(
        ActionDef::new(
            "ProjectOpen",
            "Open project",
            "Open a project in an open mode",
        )
        .params(OPEN)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let project = c
                .get("Project")
                .filter(|p| !p.is_empty())
                .ok_or_else(|| invalid("Project is needed"))?
                .to_string();
            let mode = open_mode(c)?;
            s.resolve_project(Some(&project), mode)
                .map(drop)
                .map_err(ActionError::Failed)
        },
    );
    const PRINT: &[Param] = &[
        Param::optional(
            "TYPE",
            "PROJECT prints the project, PAGES the pages",
            "PROJECT",
        )
        .one_of(&["PROJECT", "PAGES"]),
        Param::optional("PROJECTNAME", "The project, as edit finds it", ""),
        Param::optional("PAGENAME", "The page to print, by full name", ""),
        Param::optional(
            "PRINTERNAME",
            "The printer; the system's default without",
            "",
        ),
        Param::optional("NUMBER", "Copies", "1"),
        Param::optional("PRINTCOLLATE", "1 collates the copies", "1").one_of(&["0", "1"]),
        Param::optional("PRINTREVERSE", "1 prints in reverse order", "0").one_of(&["0", "1"]),
        Param::optional("DESTINATIONFILE", "Print into this file instead", ""),
        Param::optional(
            "USEPAGEFILTER",
            "1 prints the pages the page filter lets through",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional("PRINTCHANGEDPAGES", "1 prints only the changed pages", "0")
            .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "print",
            "Print",
            "Print pages or the project without the dialog",
        )
        .params(PRINT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.print_action(c),
    );
    const PROJECT_ACTION: &[Param] = &[
        Param::required("Project", "The project file, with its full path"),
        Param::required(
            "Action",
            "The action to run; its parameters follow as further parameters",
        ),
        Param::optional("NOCLOSE", "1 keeps the project open afterwards", "0").one_of(&["0", "1"]),
        Param::optional("OpenMode", "How the project is opened", "STANDARD").one_of(&[
            "STANDARD",
            "READONLY",
            "EXCLUSIVE",
        ]),
    ];
    r.register(
        ActionDef::new(
            "ProjectAction",
            "Project action",
            "Run an action for a project, then close the project",
        )
        .params(PROJECT_ACTION)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.project_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn edit_opens_a_page_with_the_cursor_and_the_page_of_a_device() {
        // AUTO-018 acceptance: edit with PAGENAME and X, Y opens that page with the
        // cursor at the coordinates; DEVICENAME opens the device's page.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        let first = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let second = s
            .create_page("2", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                second,
                Point::new(60.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.set_property(
            &[k],
            seized_core::identifier::Block::Device.key(),
            0,
            Some(seized_core::value::Value::Text("K7".into())),
        )
        .unwrap();
        let full = |s: &AppState, id| {
            seized_core::page::PageRef(s.session().unwrap().doc.get(id).unwrap())
                .full_name(&s.page_structure)
        };
        let name = full(&s, first);
        let mut c = ActionContext::from([
            ("PROJECTNAME", path.to_str().unwrap()),
            ("PAGENAME", name.as_str()),
            ("X", "40"),
            ("Y", "80"),
        ]);
        s.run_action(Some(Channel::CommandLine), "edit", &mut c)
            .unwrap();
        assert_eq!(s.selected_page, Some(first));
        assert_eq!(s.canvas.key_cursor, Some(egui::pos2(40.0, 80.0)));
        let dt = seized_core::function::Function(s.session().unwrap().doc.get(k).unwrap())
            .device_tag(&s.completion().syntax);
        let mut c = ActionContext::from([("PROJECTNAME", "P"), ("DEVICENAME", dt.as_str())]);
        s.run_action(Some(Channel::CommandLine), "edit", &mut c)
            .unwrap();
        assert_eq!(s.selected_page, Some(second));
        assert!(s.element_selection.ids.contains(&k));
        // The open project alone: refused unless IGNOREWHENOPEN.
        let mut c = ActionContext::from([("PROJECTNAME", "P")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "edit", &mut c)
                .is_err()
        );
        c.set("IGNOREWHENOPEN", "1");
        s.run_action(Some(Channel::CommandLine), "edit", &mut c)
            .unwrap();
        let mut c = ActionContext::from([("PAGENAME", "/99")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "edit", &mut c)
                .is_err()
        );
        let mut c = ActionContext::from([("X", "1")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "edit", &mut c)
                .is_err()
        );
    }

    #[test]
    fn edit_opens_a_layout_space_and_selects_an_item_in_it() {
        // AUTO-018, API-047: INSTALLATIONSPACE opens the layout space, DEVICENAME3D selects
        // an item in it; neither goes with PAGENAME.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let first = s.new_layout_space().unwrap();
        let second = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(first, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let name = doc
            .get(first)
            .unwrap()
            .text(seized_core::layout_space::NAME_KEY)
            .to_string();
        let label = seized_core::devices3d::label(doc, doc.get(panel).unwrap());
        let run = |s: &mut AppState, params: &[(&str, &str)]| {
            let mut c: ActionContext = params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            s.run_action(Some(Channel::CommandLine), "edit", &mut c)
        };
        assert_eq!(s.view3d.layout_space, Some(second));
        // The project is open already: naming a layout space is a jump, not a second open.
        run(
            &mut s,
            &[("PROJECTNAME", "P"), ("INSTALLATIONSPACE", &name)],
        )
        .unwrap();
        assert_eq!(s.view3d.layout_space, Some(first));
        s.open_layout_space(second).unwrap();
        run(&mut s, &[("DEVICENAME3D", &label)]).unwrap();
        assert_eq!(s.view3d.layout_space, Some(first));
        assert_eq!(s.selection3d, [panel]);
        for bad in [
            &[("INSTALLATIONSPACE", "none")][..],
            &[("DEVICENAME3D", "none")][..],
            &[("INSTALLATIONSPACE", name.as_str()), ("PAGENAME", "/1")][..],
        ] {
            assert!(run(&mut s, bad).is_err(), "{bad:?}");
        }
    }

    /// Texts that still tell the user a feature comes later, by file: the harness portions of
    /// Phase 14 build them (T14.23, T14.24, T14.25). This list only shrinks.
    const PROMISES: [(&str, &str); 3] = [
        (
            "harness_workspace_ui.rs",
            "Filled by later tasks of phase 10.",
        ),
        (
            "harness_nailboard_ui.rs",
            "Nailboard templates come with a later task",
        ),
        (
            "harness_library_ui.rs",
            "Edited with the type's own fields (later tasks of phase 10).",
        ),
    ];

    #[test]
    fn no_text_gives_a_development_phase_as_its_reason() {
        // T14.3: phases are finished one by one, and a refusal naming one outlives it.
        let numbered_phase = |text: &str| {
            text.match_indices("phase ")
                .any(|(k, w)| text[k + w.len()..].starts_with(|c: char| c.is_ascii_digit()))
        };
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut dirs: Vec<PathBuf> = std::fs::read_dir(crates)
            .unwrap()
            .map(|e| e.unwrap().path().join("src"))
            .filter(|p| p.is_dir())
            .collect();
        let mut found = Vec::new();
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap() {
                let path = e.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let file = path.file_name().unwrap().to_string_lossy().into_owned();
                if !file.ends_with(".rs") {
                    continue;
                }
                // Only what the program says: a file's tests come last.
                let source = std::fs::read_to_string(&path).unwrap();
                let shipped = source.split("\n#[cfg(test)]\nmod tests {").next().unwrap();
                for line in shipped.lines() {
                    let code = line.trim_start();
                    if code.starts_with("//") {
                        continue;
                    }
                    for text in code.split('"').skip(1).step_by(2) {
                        let lower = text.to_lowercase();
                        if numbered_phase(&lower)
                            || ["3d phase", "later phase", "later task"]
                                .iter()
                                .any(|w| lower.contains(w))
                        {
                            found.push((file.clone(), text.to_string()));
                        }
                    }
                }
            }
        }
        found.sort();
        let mut known: Vec<(String, String)> = PROMISES
            .iter()
            .map(|(f, t)| (f.to_string(), t.to_string()))
            .collect();
        known.sort();
        assert_eq!(found, known);
    }

    #[test]
    fn an_action_with_a_project_parameter_works_on_that_project() {
        // AUTO-018: PROJECTNAME names the project of every action that declares it, so a
        // file that does not exist is an error naming it, with and without an open project.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let missing = tmp.path().join("missing.ssch").display().to_string();
        let registry = std::rc::Rc::clone(&s.actions);
        let mut ignored = Vec::new();
        for open in [false, true] {
            if open {
                s.create_project(tmp.path(), "P").unwrap();
            }
            for def in registry.defs() {
                let Some(p) = def
                    .params
                    .iter()
                    .find(|p| p.name.eq_ignore_ascii_case("PROJECTNAME"))
                else {
                    continue;
                };
                if READS_OWN_PROJECT.contains(&def.id) {
                    continue;
                }
                let mut c = ActionContext::from([(p.name, missing.as_str())]);
                if let Some(first) = def
                    .params
                    .iter()
                    .find(|p| p.name == "TYPE")
                    .and_then(|p| p.allowed.first())
                {
                    c.set("TYPE", *first);
                }
                match s.run_action(None, def.id, &mut c) {
                    Err(e) if e.to_string().contains("missing.ssch") => {}
                    other => ignored.push(format!("{} (open: {open}): {other:?}", def.id)),
                }
            }
        }
        assert!(ignored.is_empty(), "{}", ignored.join("\n"));
    }

    #[test]
    fn print_sends_copies_of_a_page_to_a_printer() {
        // AUTO-056 acceptance: print /TYPE:PAGES /PAGENAME:… /PRINTERNAME:x /NUMBER:2 sends
        // two copies of that page to printer x.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let spooler = std::rc::Rc::new(crate::spool::testing::Recording::default());
        s.spooler = spooler.clone();
        s.create_project(tmp.path(), "P").unwrap();
        let pages: Vec<ObjectId> = ["1", "2"]
            .iter()
            .map(|n| {
                s.create_page(n, seized_core::PageType::SchematicMultiLine, "", "", "")
                    .unwrap()
            })
            .collect();
        let name = seized_core::page::PageRef(s.session().unwrap().doc.get(pages[1]).unwrap())
            .full_name(&s.page_structure);
        let mut c = ActionContext::from([
            ("TYPE", "PAGES"),
            ("PAGENAME", name.as_str()),
            ("PRINTERNAME", "x"),
            ("NUMBER", "2"),
        ]);
        s.run_action(Some(Channel::CommandLine), "print", &mut c)
            .unwrap();
        let jobs = spooler.jobs.borrow().clone();
        assert_eq!(jobs.len(), 1);
        assert_eq!((jobs[0].0.as_str(), jobs[0].2), ("x", 2));
        assert!(s.dialog.is_none());
        // The whole project into a file.
        let file = tmp.path().join("all.pdf");
        let mut c = ActionContext::from([("DESTINATIONFILE", file.to_str().unwrap())]);
        s.run_action(Some(Channel::CommandLine), "print", &mut c)
            .unwrap();
        let bytes = std::fs::read(&file).unwrap();
        let count = |n: &[u8]| bytes.windows(n.len()).filter(|w| *w == n).count();
        assert_eq!(count(b"/Type/Page") - count(b"/Type/Pages"), 2);
    }

    #[test]
    fn project_action_runs_an_action_for_a_project_and_closes_it() {
        // AUTO-018: ProjectOpen opens in a mode; ProjectAction runs an action and closes
        // the project it opened, unless NOCLOSE.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        let file = path.to_str().unwrap();
        let mut c = ActionContext::from([("Project", file), ("OpenMode", "READONLY")]);
        s.run_action(Some(Channel::CommandLine), "ProjectOpen", &mut c)
            .unwrap();
        assert!(s.project.as_ref().unwrap().is_read_only());
        s.close_project();
        let mut c = ActionContext::from([
            ("Project", file),
            ("Action", "GetProjectProperty"),
            ("PropertyId", "project_name"),
        ]);
        // GetProjectProperty is offered to scripts only: refused, and the project closed.
        assert!(
            s.run_action(Some(Channel::CommandLine), "ProjectAction", &mut c)
                .is_err()
        );
        assert!(s.project.is_none());
        let mut c = ActionContext::from([("Project", file), ("Action", "tools.project_reports")]);
        s.run_action(Some(Channel::CommandLine), "ProjectAction", &mut c)
            .unwrap();
        assert!(s.project.is_none());
        c.set("NOCLOSE", "1");
        s.run_action(Some(Channel::CommandLine), "ProjectAction", &mut c)
            .unwrap();
        assert!(s.project.is_some());
        let mut c = ActionContext::from([("Project", file), ("OpenMode", "SOMETIMES")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "ProjectOpen", &mut c)
                .is_err()
        );
    }
}
