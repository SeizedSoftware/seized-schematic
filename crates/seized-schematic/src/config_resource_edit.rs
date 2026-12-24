//! Editing a component's resource in place (spec ECM-010, ECM-046; ADR-0291): the file opens
//! in the editor its type is given in the preferences, and what was changed comes back into
//! the component: an internal resource is stored in the model again, and when the interface
//! changed the synchronization view opens.
//!
//! - A macro opens in a project of its own, a page per variant; closing the project saves it.
//! - A text opens in the workbench's text view; its Save saves it.
//! - A program of the preferences, or the one the system opens the type with, saves the file
//!   itself. Only the first is a child process whose end shows; for both the file is watched.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use seized_core::config_component as cc;
use seized_core::config_log::Severity;
use seized_core::config_prefs::{EDITORS_SETTING, TEXT_TYPES_SETTING};
use seized_core::config_resource as cr;
use seized_core::macros::{self, Kind, Variant};
use seized_core::object::ObjectId;
use seized_store::macro_file;

use crate::config_generate_ui::CONFIG_PAGE_KEY;
use crate::config_text_ui::TextView;
use crate::state::AppState;

const LOG_COMPONENT: &str = "ResourceEditor";

/// How long a file must stay as it is before it is read: a program may still be writing it.
const SETTLE: Duration = Duration::from_millis(500);

/// What edits a file type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Editor {
    /// The macro project or the text view.
    Internal,
    /// What the system opens the type with.
    System,
    Program(String),
}

/// The editor of files with extension `ext` by the preferences `associations`
/// (`ext=internal|system|program`, separated by `;` or lines); internal when none is given and
/// the file is one the program edits itself.
pub fn editor(associations: &str, ext: &str, own: bool) -> Editor {
    associations
        .split([';', '\n'])
        .filter_map(|a| a.split_once('='))
        .find(|(e, _)| e.trim().trim_start_matches('.').eq_ignore_ascii_case(ext))
        .map(|(_, by)| match by.trim() {
            "internal" => Editor::Internal,
            "system" | "" => Editor::System,
            p => Editor::Program(p.to_string()),
        })
        .unwrap_or(if own {
            Editor::Internal
        } else {
            Editor::System
        })
}

/// A file's date and size: a change of either means it was written.
type Stamp = Option<(SystemTime, u64)>;

fn stamp(p: &Path) -> Stamp {
    let m = std::fs::metadata(p).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// A macro open in a project of its own.
#[derive(Debug)]
struct MacroProject {
    path: PathBuf,
    kind: Kind,
    /// Each page with the variant it shows; a page macro's pages are one variant.
    pages: Vec<(ObjectId, Variant)>,
    /// The project's change counter when it was opened: unchanged, nothing is written.
    position: u64,
}

/// A resource being edited.
#[derive(Debug)]
pub struct ResourceEdit {
    class: ObjectId,
    file: PathBuf,
    /// The model holds the content; the file is a copy to edit.
    internal: bool,
    content: Vec<u8>,
    seen: Stamp,
    changed: Option<Instant>,
    macro_project: Option<MacroProject>,
    program: Option<std::process::Child>,
}

impl AppState {
    /// ECM-010: the resource of component or class `id` opened in the editor of its file type.
    /// Returns the file edited.
    pub fn edit_resource(&mut self, id: ObjectId) -> Result<PathBuf, String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let class = crate::config_resource_ui::holder(doc, id)
            .ok_or("The component references no resource")?;
        let path = cr::path(doc, class);
        let internal = cr::internal(doc, class).transpose()?;
        let own = crate::config_resource_ui::is_macro(Path::new(&path));
        // Open already: shown again, not opened afresh over what was changed.
        if let Some(p) = self.config_edits.iter().find_map(|e| {
            (e.class == class)
                .then_some(e.macro_project.as_ref())?
                .map(|m| m.path.clone())
        }) {
            self.make_current(&p)?;
            return Ok(p);
        }
        let ext = Path::new(&path)
            .extension()
            .map(|e| e.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        let by = editor(
            &self.settings.text(EDITORS_SETTING),
            &ext,
            own || self.is_text(class, &ext),
        );
        let by_macro = own && by == Editor::Internal;
        if by_macro && self.model_flag("config_model.edit_macros_externally") {
            return Err("Macros are edited only in the external program".into());
        }
        let (file, content) = match &internal {
            Some(bytes) => {
                let name = Path::new(&path)
                    .file_name()
                    .map_or_else(|| "resource".into(), |n| n.to_os_string());
                // Not the copy that generation reads: that one is written over whenever it
                // differs from the model.
                let dir = self
                    .config_temp_dir()
                    .join("seized-resource-edit")
                    .join(class.to_string());
                std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
                let file = dir.join(name);
                std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
                (file, bytes.clone())
            }
            None => {
                let file = self.resource_file(class, &path)?;
                let bytes = std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?;
                (file, bytes)
            }
        };
        let mut edit = ResourceEdit {
            class,
            seen: stamp(&file),
            file: file.clone(),
            internal: internal.is_some(),
            content,
            changed: None,
            macro_project: None,
            program: None,
        };
        match by {
            Editor::Internal if own => {
                if internal.is_none() {
                    self.check_master_data_right()?;
                }
                edit.macro_project = Some(self.open_macro_project(class, &file)?);
                self.status = self
                    .i18n
                    .tr("Close the project to save the macro into its component")
                    .to_string();
            }
            Editor::Internal => {
                let text = std::str::from_utf8(&edit.content)
                    .map_err(|_| format!("{path} is no text; choose another editor for .{ext}"))?
                    .to_string();
                self.workbench()?.resources.text = Some(TextView {
                    path: file.clone(),
                    text,
                });
                self.show_resource(class)?;
            }
            Editor::System => crate::session::open_with_system(&file)?,
            Editor::Program(p) => {
                edit.program = Some(
                    std::process::Command::new(&p)
                        .arg(&file)
                        .spawn()
                        .map_err(|e| format!("{p}: {e}"))?,
                );
            }
        }
        self.config_edits.retain(|e| e.class != class);
        self.config_edits.push(edit);
        Ok(file)
    }

    /// The resources section of `class` in view.
    fn show_resource(&mut self, class: ObjectId) -> Result<(), String> {
        self.select_config(class)?;
        crate::dock::show_panel(
            &mut self.dock,
            &mut self.flyouts,
            crate::dock::Tab::ConfigProperties,
        );
        Ok(())
    }

    /// Whether the resource of `class`, of type `ext`, is a text: a text discipline's component
    /// (a PLC program's block too), a template or one of the preferences' text types.
    fn is_text(&self, class: ObjectId, ext: &str) -> bool {
        let module = self.config_doc().is_some_and(|doc| {
            doc.get(class)
                .is_some_and(|c| seized_core::config_text_discipline::is_text_class(doc, c))
        });
        module
            || ext == "tpl"
            || self
                .settings
                .text(TEXT_TYPES_SETTING)
                .split([' ', ',', ';'])
                .any(|t| t.trim().trim_start_matches('.').eq_ignore_ascii_case(ext))
    }

    /// The macro `file` of `class` in a new project: each variant of a window macro on a page
    /// of its own with its handle where it was drawn, a page macro's pages as they are.
    fn open_macro_project(&mut self, class: ObjectId, file: &Path) -> Result<MacroProject, String> {
        let doc = macro_file::read(file)?;
        let (_, kind) =
            macros::header(&doc).ok_or_else(|| format!("{} is no macro file", file.display()))?;
        let variants = macros::variants(&doc);
        if variants.is_empty() {
            return Err(format!("{} holds no variant", file.display()));
        }
        let dir = self
            .config_temp_dir()
            .join("seized-macro-edit")
            .join(class.to_string());
        if dir.exists() {
            std::fs::remove_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        }
        let name = file
            .file_stem()
            .map_or_else(|| "Macro".into(), |n| n.to_string_lossy().into_owned());
        self.create_project(&dir, &name)?;
        let keep = seized_core::numbering::CopyMode::Keep;
        let mut pages = Vec::new();
        if kind == Kind::Page {
            let mut d = self.page_macro_paste(file, Some(variants[0].letter))?;
            d.overwrite = true;
            d.mode = Some(keep);
            self.unattended(|s| s.paste_pages(&d))?;
            pages.extend(
                self.page_ids()
                    .into_iter()
                    .map(|p| (p, variants[0].clone())),
            );
        } else {
            for v in variants {
                let ty = macros::load_variant(&doc, v.letter)
                    .and_then(|l| l.page)
                    .map_or(seized_core::PageType::SchematicMultiLine, |p| {
                        seized_core::page::PageRef(&p).page_type()
                    });
                let st = self.structure_of(None);
                let n = self.suggest_page_name(&st);
                let title = format!("{} {}", self.i18n.tr("Variant"), v.letter);
                let page = self.create_page_in(&n, ty, &title, &st)?;
                let at = v.origin.unwrap_or(HANDLE);
                self.unattended(|s| {
                    // The device tags as the macro has them, not numbered on.
                    s.paste_mode = Some(keep);
                    s.place_macro(file, v.letter, page, at)
                })?;
                pages.push((page, v));
            }
        }
        let path = self
            .project
            .as_ref()
            .ok_or("no project is open")?
            .path
            .clone();
        let position = self.session().map_or(0, |s| s.feed.position());
        Ok(MacroProject {
            path,
            kind,
            pages,
            position,
        })
    }

    /// Whether the project at `path` is a macro being edited.
    pub(crate) fn edits_macro_in(&self, path: &Path) -> bool {
        self.config_edits
            .iter()
            .any(|e| e.macro_project.as_ref().is_some_and(|m| m.path == path))
    }

    /// The current project closes: when it is a macro being edited, what was drawn becomes the
    /// macro, and the macro its component's resource (ECM-046).
    pub(crate) fn save_edited_macro(&mut self) -> Result<(), String> {
        let Some(path) = self.project.as_ref().map(|p| p.path.clone()) else {
            return Ok(());
        };
        let Some(k) = self
            .config_edits
            .iter()
            .position(|e| e.macro_project.as_ref().is_some_and(|m| m.path == path))
        else {
            return Ok(());
        };
        let mut e = self.config_edits.remove(k);
        let Some(m) = e.macro_project.take() else {
            return Ok(());
        };
        if self.session().map_or(0, |s| s.feed.position()) == m.position {
            return Ok(());
        }
        self.write_edited_macro(&e.file, &m)
            .and_then(|()| self.take_edited(&mut e))
            .map_err(|x| {
                format!(
                    "{} {}: {x}",
                    self.i18n.tr("The macro is not saved; its project stays in"),
                    path.display()
                )
            })
    }

    /// The current project's pages written over macro `file`: a page without a variant is a
    /// new one, a variant without its page is gone.
    fn write_edited_macro(&mut self, file: &Path, m: &MacroProject) -> Result<(), String> {
        let read = macro_file::read(file)?;
        let (name, _) =
            macros::header(&read).ok_or_else(|| format!("{} is no macro file", file.display()))?;
        let there = self.page_ids();
        if there.is_empty() {
            return Err("The project holds no page".into());
        }
        // Written beside it first: a macro half written helps nobody.
        let work = file.with_extension("edited");
        std::fs::copy(file, &work).map_err(|e| format!("{}: {e}", work.display()))?;
        let done = self.write_variants(&work, &name, m, &there, &read);
        let done = done.and_then(|()| {
            std::fs::copy(&work, file)
                .map(drop)
                .map_err(|e| format!("{}: {e}", file.display()))
        });
        let _ = std::fs::remove_file(&work);
        done
    }

    fn write_variants(
        &mut self,
        work: &Path,
        name: &str,
        m: &MacroProject,
        there: &[ObjectId],
        read: &seized_core::object::Document,
    ) -> Result<(), String> {
        let failed = |e: macro_file::SaveError| e.to_string();
        if m.kind == Kind::Page {
            let v = m
                .pages
                .first()
                .map_or_else(|| Variant::new('A'), |(_, v)| v.clone());
            return self
                .write_page_macro(there, work, name, v, true)
                .map_err(failed);
        }
        let mut letters: Vec<char> = macros::variants(read).iter().map(|v| v.letter).collect();
        for page in there {
            let variant = match m.pages.iter().find(|(p, _)| p == page) {
                Some((_, v)) => v.clone(),
                None => {
                    let free = macros::LETTERS
                        .into_iter()
                        .find(|l| !letters.contains(l))
                        .ok_or("The macro has no letter left for another variant")?;
                    letters.push(free);
                    Variant::new(free)
                }
            };
            let elements: Vec<_> = self
                .session()
                .ok_or("no project is open")?
                .doc
                .children(*page)
                .filter(|o| seized_core::graphics::is_element(o))
                .cloned()
                .collect();
            let handle = variant.origin.unwrap_or(HANDLE);
            self.write_macro(*page, &elements, work, name, m.kind, variant, handle, true)
                .map_err(failed)?;
        }
        let gone: Vec<char> = m
            .pages
            .iter()
            .filter(|(p, _)| !there.contains(p))
            .map(|(_, v)| v.letter)
            .collect();
        macro_file::remove_variants(work, &gone)
    }

    /// The text view saved `file`: when it is a resource being edited, it is taken over.
    pub(crate) fn resource_saved(&mut self, file: &Path) -> Result<(), String> {
        let Some(k) = self.config_edits.iter().position(|e| e.file == file) else {
            return Ok(());
        };
        let mut e = self.config_edits.remove(k);
        let done = self.take_edited(&mut e);
        self.config_edits.push(e);
        done
    }

    /// The edited file of `e` taken over when its content is another one: an internal resource
    /// stored in the model, and the synchronization view opened when the interface changed.
    fn take_edited(&mut self, e: &mut ResourceEdit) -> Result<(), String> {
        let bytes = std::fs::read(&e.file).map_err(|x| format!("{}: {x}", e.file.display()))?;
        if bytes == e.content {
            return Ok(());
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        if doc.get(e.class).is_none() {
            return Err(format!(
                "The component is not in the open model; its edited resource is {}",
                e.file.display()
            ));
        }
        if e.internal {
            let cs = vec![cr::internalize(e.class, &bytes)];
            self.config_commit("Edit resource", cs)?;
        }
        e.content = bytes;
        self.synchronize_edited(e.class, &e.file)
    }

    /// ECM-010: the synchronization view of `class`, whose resource `file` was edited.
    fn synchronize_edited(&mut self, class: ObjectId, file: &Path) -> Result<(), String> {
        let iface = match self.resource_interface(Some(class), file) {
            Ok(i) => i,
            Err(e) => {
                // A file whose placeholders the program cannot read, such as a picture.
                self.log_config(
                    LOG_COMPONENT,
                    Severity::Error,
                    &format!("No synchronization: {e}"),
                    Some(class),
                );
                return Ok(());
            }
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let d = cr::diff(doc, class, &iface)?;
        let w = self.workbench()?;
        w.resources.diffs.retain(|x| x.class != class);
        if d.is_empty() {
            return Ok(());
        }
        w.resources.diffs.push(d);
        self.report_filter_conflict(&[class]);
        self.show_resource(class)
    }

    /// Looks at the files edited in other programs; run between frames. Whether any is open.
    pub(crate) fn poll_resource_edits(&mut self) -> bool {
        if self.config_edits.is_empty() {
            return false;
        }
        for mut e in std::mem::take(&mut self.config_edits) {
            // A macro and a text are saved here, and say so themselves.
            if e.macro_project.is_some() {
                self.config_edits.push(e);
                continue;
            }
            let ended = e
                .program
                .as_mut()
                .is_some_and(|c| !matches!(c.try_wait(), Ok(None)));
            let now = stamp(&e.file);
            if now != e.seen {
                e.seen = now;
                e.changed = Some(Instant::now());
            }
            if e.changed.is_some_and(|t| ended || t.elapsed() >= SETTLE) && now.is_some() {
                e.changed = None;
                if let Err(x) = self.take_edited(&mut e) {
                    self.log_config(LOG_COMPONENT, Severity::Error, &x, Some(e.class));
                }
            }
            // Many programs hand the file to one running already and end at once, so an end
            // stops only what waits on it, not the watching.
            if ended {
                e.program = None;
            }
            self.config_edits.push(e);
        }
        true
    }

    /// Exit: the macros being edited are saved into their components first, so that the
    /// question about the unsaved model covers them.
    pub(crate) fn finish_macro_edits(&mut self) -> Result<(), String> {
        let open: Vec<PathBuf> = self
            .config_edits
            .iter()
            .filter_map(|e| e.macro_project.as_ref().map(|m| m.path.clone()))
            .collect();
        for p in open {
            self.make_current(&p)?;
            self.save_edited_macro()?;
            self.close_project();
        }
        Ok(())
    }

    /// ECM-046: the component the selected object of a generated page came from, else the
    /// page's, selected in the configurator, where the properties show its parameters.
    pub fn open_generated_component(&mut self) -> Result<(), String> {
        let name = self
            .generated_component()
            .ok_or("Neither the selection nor its page was generated by the configurator")?;
        if self.config_workbench.is_none() {
            self.open_configurator()?;
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let id = seized_core::config_action::named(doc, &name)
            .map(|o| o.id)
            .ok_or_else(|| format!("The open model has no component {name}"))?;
        self.select_config(id)
    }

    /// The component named by the selection: an object's own mark, that of the placeholder of
    /// the macro it was placed with, then the page's.
    fn generated_component(&self) -> Option<String> {
        let doc = &self.session()?.doc;
        let page = self.element_selection.page.or(self.selected_page)?;
        let mark = |o: &seized_core::object::Object| {
            Some(o.text(CONFIG_PAGE_KEY).to_string()).filter(|t| !t.is_empty())
        };
        self.selected_elements(page)
            .iter()
            .find_map(|o| {
                mark(o).or_else(|| {
                    macros::placed_of(doc, o)?
                        .objects
                        .iter()
                        .filter_map(|id| doc.get(*id))
                        .find_map(mark)
                })
            })
            .or_else(|| doc.get(page).and_then(mark))
    }
}

/// Where a macro's handle is put when the macro does not say where it was drawn.
const HANDLE: seized_geom::Point = seized_geom::Point { x: 100.0, y: 100.0 };

/// The commands of this module.
pub(crate) fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Channels, Effect, Param};
    const COMPONENT: &[Param] = &[Param::required(
        "Component",
        "The component whose resource is edited, by absolute name",
    )];
    r.register(
        ActionDef::new(
            "config.edit_resource",
            "Edit resource",
            "Open a component's resource in the editor of its file type (ECM-010, ECM-046)",
        )
        .params(COMPONENT)
        .channels(Channels::new(true, true, false))
        .effect(Effect::External),
        |s: &mut AppState, ctx| {
            let name = ctx.get("Component").unwrap_or_default().trim().to_string();
            let id = s
                .config_doc()
                .ok_or("Open the configurator first".to_string())
                .and_then(|d| {
                    seized_core::config_action::named(d, &name)
                        .or_else(|| cc::class_named(d, &name))
                        .map(|o| o.id)
                        .ok_or_else(|| format!("There is no component {name}"))
                })
                .map_err(ActionError::Failed)?;
            s.edit_resource(id).map(drop).map_err(ActionError::Failed)
        },
    );
    r.register(
        ActionDef::new(
            "config.open_component",
            "Open component in configurator",
            "Open the component the selected generated object or its page came from (ECM-046)",
        )
        .ui_only(),
        |s: &mut AppState, _| s.open_generated_component().map_err(ActionError::Failed),
    );
    r.enabled_when("config.open_component", |s| {
        s.generated_component().is_some()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_generate_ui::tests::machine_line;
    use seized_core::command::Change;
    use seized_core::config_discipline as cd;
    use seized_core::text;
    use seized_core::value::Value;
    use seized_geom::pt;

    fn class_id(s: &AppState, name: &str) -> ObjectId {
        cc::class_named(s.config_doc().unwrap(), name).unwrap().id
    }

    fn parameters(s: &AppState, class: ObjectId) -> Vec<String> {
        let doc = s.config_doc().unwrap();
        cc::parameters(doc, doc.get(class).unwrap())
            .iter()
            .map(|p| seized_core::config_model::name(p).to_string())
            .collect()
    }

    #[test]
    fn the_preferences_choose_the_editor_of_a_file_type() {
        let a = "sschwm=system; .TXT = /usr/bin/ed;docx=internal";
        assert_eq!(editor(a, "sschwm", true), Editor::System);
        assert_eq!(
            editor(a, "txt", true),
            Editor::Program("/usr/bin/ed".into())
        );
        assert_eq!(editor(a, "docx", false), Editor::Internal);
        assert_eq!(editor(a, "sschpm", true), Editor::Internal);
        assert_eq!(editor(a, "png", false), Editor::System);
    }

    #[test]
    fn a_window_macro_is_edited_and_returns_into_its_component() {
        // ECM-046: the project closes, the internal resource holds what was drawn, and the
        // synchronization view shows the new parameter, which its button transfers.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        machine_line(&mut s, tmp.path());
        let starter = class_id(&s, "L.Starter");
        s.internalize_resources(starter).unwrap();
        let before = cr::internal(s.config_doc().unwrap(), starter)
            .unwrap()
            .unwrap();
        // Closed as it was: nothing is written.
        s.edit_resource(starter).unwrap();
        s.close_project();
        let same = |s: &AppState| {
            cr::internal(s.config_doc().unwrap(), starter)
                .unwrap()
                .unwrap()
                == before
        };
        assert!(same(&s));
        s.edit_resource(starter).unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.edit_resource(starter).unwrap();
        assert_eq!(s.project.as_ref().unwrap().path, path, "shown again");
        let page = s.page_ids()[0];
        let (_, c) = text::new_text(
            page,
            pt(60.0, 60.0),
            [(text::CONTENT_KEY, Value::Text(cd::plug_token("Second")))],
        );
        s.commit_generated(vec![c]).unwrap();
        // A page more is a variant more.
        let st = s.structure_of(None);
        let n = s.suggest_page_name(&st);
        s.create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
            .unwrap();
        s.close_project();
        assert!(!same(&s), "{}", s.status);
        assert!(s.config_edits.is_empty());
        let file = s.resource_file(starter, "Starter.sschwm").unwrap();
        let doc = macro_file::read(&file).unwrap();
        assert_eq!(
            macros::variants(&doc)
                .iter()
                .map(|v| v.letter)
                .collect::<Vec<_>>(),
            ['A', 'B']
        );
        let d = &s.workbench().unwrap().resources.diffs;
        assert_eq!(d.len(), 1);
        assert!(d[0].added.iter().any(|p| p.name == "Second"), "{:?}", d[0]);
        assert!(d[0].removed.is_empty(), "{:?}", d[0]);
        s.transfer_parameter(starter, "Second").unwrap();
        assert!(parameters(&s, starter).contains(&"Second".to_string()));

        // The page of variant B deleted: the variant goes.
        s.edit_resource(starter).unwrap();
        let b = s.page_ids()[1];
        s.commit_generated(vec![Change::Remove(b)]).unwrap();
        s.close_project();
        let file = s.resource_file(starter, "Starter.sschwm").unwrap();
        assert_eq!(macro_file::variants(&file).unwrap().len(), 1);
    }

    #[test]
    fn exit_saves_the_page_macro_being_edited() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        machine_line(&mut s, tmp.path());
        let page_class = class_id(&s, "L.MotorPage");
        s.edit_resource(page_class).unwrap();
        let page = s.page_ids()[0];
        let (_, c) = text::new_text(
            page,
            pt(60.0, 60.0),
            [(text::CONTENT_KEY, Value::Text(cd::socket_token("S2")))],
        );
        s.commit_generated(vec![c]).unwrap();
        s.exit_requested = true;
        s.close_now();
        assert!(s.config_edits.is_empty());
        let d = &s.workbench().unwrap().resources.diffs;
        assert!(d[0].added.iter().any(|p| p.name == "S2"), "{d:?}");
        // The external macro itself has it.
        let file = s
            .resource_file(page_class, &cr::path(s.config_doc().unwrap(), page_class))
            .unwrap();
        let i = s.resource_interface(Some(page_class), &file).unwrap();
        assert!(i.parameters.iter().any(|p| p.name == "S2"));
        assert!(i.parameters.iter().any(|p| p.name == "S1"));
    }

    #[test]
    fn a_text_resource_saved_in_the_text_view_is_synchronized() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        machine_line(&mut s, tmp.path());
        let class = class_id(&s, "L.Starter");
        let f = tmp.path().join("code.txt");
        std::fs::write(&f, "x").unwrap();
        s.config_commit("r", vec![cd::set_resource(class, &f.display().to_string())])
            .unwrap();
        s.edit_resource(class).unwrap();
        let v = s.workbench().unwrap().resources.text.clone().unwrap();
        assert_eq!((v.path.as_path(), v.text.as_str()), (f.as_path(), "x"));
        std::fs::write(&f, "#{Integer:Speed=3}").unwrap();
        s.resource_saved(&f).unwrap();
        let d = s.workbench().unwrap().resources.diffs.clone();
        assert!(d[0].added.iter().any(|p| p.name == "Speed"), "{d:?}");
    }

    #[test]
    fn a_program_blocks_text_opens_in_the_text_view() {
        // Its file type is in no preference; that it is a text discipline's says enough.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        crate::config_text_ui::tests::plc_program(&mut s, tmp.path());
        let axis = class_id(&s, "L.Axis");
        s.edit_resource(axis).unwrap();
        let v = s.workbench().unwrap().resources.text.clone().unwrap();
        assert!(v.path.ends_with("axis.scl"));
    }

    #[cfg(unix)]
    #[test]
    fn a_program_of_the_preferences_edits_the_file() {
        // ECM-010: the program is a child process; when it ends, its result is taken over.
        use std::os::unix::fs::PermissionsExt;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        machine_line(&mut s, tmp.path());
        let class = class_id(&s, "L.Starter");
        let program = tmp.path().join("editor.sh");
        std::fs::write(&program, "#!/bin/sh\necho '#{Integer:Speed=3}' > \"$1\"\n").unwrap();
        std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
        s.settings
            .set(
                EDITORS_SETTING,
                Value::Text(format!("txt={}", program.display())),
            )
            .unwrap();
        let f = tmp.path().join("code.txt");
        std::fs::write(&f, "x").unwrap();
        s.config_commit("r", vec![cd::set_resource(class, &f.display().to_string())])
            .unwrap();
        s.internalize_resources(class).unwrap();
        s.edit_resource(class).unwrap();
        let until = Instant::now() + Duration::from_secs(20);
        while s.workbench().unwrap().resources.diffs.is_empty() && Instant::now() < until {
            s.poll_resource_edits();
            std::thread::sleep(Duration::from_millis(20));
        }
        let d = s.workbench().unwrap().resources.diffs.clone();
        assert!(d[0].added.iter().any(|p| p.name == "Speed"), "{d:?}");
        assert_eq!(std::fs::read(&f).unwrap(), b"x", "the file outside stays");
    }

    #[test]
    fn a_generated_object_leads_to_its_component() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (line, _) = machine_line(&mut s, tmp.path());
        let done = s
            .generate_schematic_project(line, None, crate::config_generate_ui::Reuse::Preference)
            .unwrap();
        assert!(done.messages.is_empty(), "{:?}", done.messages);
        s.element_selection = Default::default();
        let of_page = s.generated_component().unwrap();
        assert!(!of_page.contains(".F"), "{of_page}");
        let page = s.page_ids()[0];
        let label = s
            .project_doc()
            .unwrap()
            .children(page)
            .find(|o| text::content_of(o, &seized_core::value::Lang::new("en")) == "M2")
            .unwrap()
            .id;
        s.element_selection.page = Some(page);
        s.element_selection.ids = [label].into_iter().collect();
        s.open_generated_component().unwrap();
        let sel = s.workbench().unwrap().selected.unwrap();
        assert_eq!(
            seized_core::config_model::absolute_name(s.config_doc().unwrap(), sel),
            "Line.Machine1.F2"
        );
    }
}
