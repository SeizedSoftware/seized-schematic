//! Form UI pages in the workbench (T11.7, T11.43, ADR-0177; spec ECC-024, ECU-002,
//! ECU-006 to ECU-012, ECU-025, ECU-039, ECU-045): a project component's pages listed and
//! opened as editor tabs, rendered with egui from the element tree; inputs write the bound
//! parameter into the model's unit of work, action buttons run commands, Save writes the unit
//! of work. Tabbed panes with static and generated tabs, pages' colours and lazy formulas, and
//! the pop-ups (message forms, file selection forms, content areas) a page opens.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use seized_core::config_component::{self as cc, Datum};
use seized_core::config_extension::placeholder_classes;
use seized_core::config_form::{
    self as cfm, Button, Element, Event, Form, InputKind, Look, MessageIcon, Popup, Scope, Tabs,
};
use seized_core::config_formula as cf;
use seized_core::config_model as cm;
use seized_core::object::{Document, ObjectId};

#[cfg(test)]
mod attribute_tests;
mod look;
mod tables;

use look::{Press, icon, picture, pressable, sized, styled};

use crate::dock::{self, Tab};
use crate::state::AppState;

type Ask = Box<dyn FnOnce(&mut AppState) -> Result<(), String>>;

/// The pages of project component `instance` (ECU-040), read from its class and superclasses.
pub fn pages(doc: &Document, instance: ObjectId) -> Result<Vec<Form>, String> {
    cfm::pages(doc, instance, seized_io::config_form_ui::parse)
}

/// The pages listed for `instance` (ECU-006): the visible ones, in document order.
pub fn listed(doc: &Document, instance: ObjectId) -> Result<Vec<Form>, String> {
    let vars = BTreeMap::new();
    let s = Scope {
        doc,
        this: instance,
        vars: &vars,
    };
    Ok(pages(doc, instance)?
        .into_iter()
        .filter(|f| cfm::flag(&s, &f.visible, true).unwrap_or(true))
        .collect())
}

fn page(doc: &Document, instance: ObjectId, key: u64) -> Result<Form, String> {
    pages(doc, instance)?
        .into_iter()
        .find(|f| cfm::page_key(&f.id) == key)
        .ok_or_else(|| "The page is no longer in the form UI".to_string())
}

/// The form UI perspective (ECU-003): page `key` of `instance` shown alone, full screen,
/// while `shown`.
#[derive(Debug, Clone, PartialEq)]
pub struct Kiosk {
    pub instance: ObjectId,
    pub key: u64,
    pub shown: bool,
    /// Whether the window was last made full screen.
    pub fullscreen: bool,
}

/// A pop-up open over the pages of a component (ECU-008, ECU-010).
#[derive(Debug, Clone, PartialEq)]
pub struct OpenPopup {
    pub instance: ObjectId,
    pub id: String,
}

/// What the form pages keep between frames.
#[derive(Debug, Clone, Default)]
pub struct FormState {
    /// Text typed into an input and not yet entered, by (component, parameter).
    pub edits: BTreeMap<(ObjectId, String), String>,
    /// Formula texts kept per page (component, page key) and element path: a lazy page's
    /// (ECU-006) and every tab title (ECU-007: evaluated once).
    pub kept: BTreeMap<(ObjectId, u64), BTreeMap<String, String>>,
    /// The chosen tab of each pane, by (component, page key) and the pane's path.
    pub tabs: BTreeMap<(ObjectId, u64, String), usize>,
    pub popup: Option<OpenPopup>,
    /// The progress the running action last reported, 0 to 1 (ECU-017).
    pub progress: f32,
    /// The selected cells of each data table, by its layout id (ECU-020): (item, column) in
    /// the receiver's order, and the cell a Shift+click ranges from.
    pub selected: BTreeMap<String, Selection>,
    /// The open selection dialog of an instantiation (ECU-029).
    pub instantiate: Option<InstantiateDialog>,
    /// What the lists of `combo link` and `combo button` instantiations hold, by element.
    pub choices: BTreeMap<String, String>,
    /// The modal dialog an `open` showed (ECU-034).
    pub dialog: Option<OpenDialog>,
    /// The open window of a page tooltip (ECU-038).
    pub tip: Option<TipWindow>,
    /// The fields an editable list shows a value for that is not in the list (ECU-014), as
    /// last drawn: they are marked wherever they are shown.
    pub unlisted: BTreeSet<(ObjectId, String)>,
    /// The font families the pages ask for that egui has.
    faces: BTreeMap<look::Face, egui::FontFamily>,
}

/// The modal dialog an `open` showed (ECU-034): over the page (component, page key) `from`,
/// page `key` of `instance`; its commands run on the opener `this` with `vars`.
#[derive(Debug, Clone, PartialEq)]
pub struct OpenDialog {
    pub from: (ObjectId, u64),
    pub this: ObjectId,
    pub vars: BTreeMap<String, Datum>,
    pub instance: ObjectId,
    pub key: u64,
    pub title: String,
    pub buttons: Vec<Button>,
    pub commands: Vec<cfm::Command>,
    pub size: cfm::Size,
}

/// The window of a page tooltip (ECU-038): over page `from`, page `key` of `instance`, at
/// `at`; `mark` is how many steps the model's undo history held when it opened.
#[derive(Debug, Clone, PartialEq)]
pub struct TipWindow {
    pub from: (ObjectId, u64),
    pub instance: ObjectId,
    pub key: u64,
    pub mark: usize,
    pub at: [f32; 2],
    pub frame: cfm::TipFrame,
    /// What the window's menu is doing: the window follows the pointer until a click.
    pub following: Option<Follow>,
    /// The size the user gave it.
    pub size: Option<[f32; 2]>,
}

/// What of a tooltip's window follows the pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follow {
    Position,
    Size,
}

/// The selection dialog of an instantiation (ECU-029).
#[derive(Debug, Clone, PartialEq)]
pub struct InstantiateDialog {
    pub owner: ObjectId,
    pub placeholder: String,
    /// The instantiation's name formula.
    pub name: Option<String>,
    /// The candidates by absolute name, and the one marked.
    pub classes: Vec<String>,
    pub chosen: usize,
    pub count: u32,
}

/// A data table's selected cells and the cell a Shift+click ranges from (ECU-020).
pub type Selection = (Vec<(usize, usize)>, Option<(usize, usize)>);

/// The texture of image file `path` for a page list (ECU-006), loaded once per file and kept
/// in the context's memory; none when it cannot be read.
pub fn page_image(ui: &egui::Ui, path: &std::path::Path) -> Option<egui::TextureId> {
    image_texture(ui, ("config_form_page_image", path), false, || {
        image::open(path).ok()
    })
    .map(|(t, _)| t)
}

/// The texture of the image `load` gives and its size in points, in shades of grey with
/// `grey` (ECF-039); loaded once per `key` and kept in the context's memory. None when it
/// cannot be read.
fn image_texture(
    ui: &egui::Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    grey: bool,
    load: impl FnOnce() -> Option<image::DynamicImage>,
) -> Option<(egui::TextureId, egui::Vec2)> {
    let key = egui::Id::unique((key, grey));
    if let Some(t) = ui.data(|d| d.get_temp::<Option<egui::TextureHandle>>(key)) {
        return t.map(|t| (t.id(), t.size_vec2()));
    }
    let loaded = load().map(|i| {
        let rgba = if grey {
            i.grayscale().to_rgba8()
        } else {
            i.to_rgba8()
        };
        let size = [rgba.width() as usize, rgba.height() as usize];
        ui.ctx().load_texture(
            format!("{key:?}"),
            egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()),
            egui::TextureOptions::LINEAR,
        )
    });
    let id = loaded.as_ref().map(|t| (t.id(), t.size_vec2()));
    ui.data_mut(|d| d.insert_temp(key, loaded));
    id
}

/// The colour attribute `text`, if it is one.
fn color32(text: &str) -> Result<egui::Color32, String> {
    let (r, g, b) = cfm::color(text)?;
    Ok(egui::Color32::from_rgb(r, g, b))
}

impl AppState {
    /// Opens page `id` of project component `instance` (ECU-002): as an editor tab, or, with
    /// the HTML renderer chosen in the preferences, in the system browser, without asking.
    pub fn open_config_form(&mut self, instance: ObjectId, id: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        if !pages(doc, instance)?.iter().any(|f| f.id == id) {
            return Err(format!("There is no page {id}"));
        }
        if self.settings.text(crate::web_config::RENDERER_SETTING) == "html" {
            let url = self.local_form_url(instance, id)?;
            self.launch = Some(url);
            return Ok(());
        }
        dock::open_editor_tab(&mut self.dock, Tab::ConfigForm(instance, cfm::page_key(id)));
        Ok(())
    }

    /// Writes `text` typed into an input bound to parameter `name` of `component`.
    pub fn write_form_value(
        &mut self,
        component: ObjectId,
        name: &str,
        text: &str,
    ) -> Result<(), String> {
        if let Some(w) = self.config_workbench.as_mut() {
            w.forms.edits.remove(&(component, name.to_string()));
        }
        self.set_config_value(component, name, text)
    }

    /// Runs action element `name` with `arguments` on `this` (ECU-025): a command with the
    /// argument list evaluated on the page's component with the variables bound where the
    /// action is (ECU-027: a loop's item, a data table's row, a tree's node), `extra`
    /// appended (ECU-009: a chosen file's path).
    pub fn run_form_action_with(
        &mut self,
        this: ObjectId,
        name: &str,
        arguments: &str,
        vars: &BTreeMap<String, Datum>,
        extra: Option<Datum>,
    ) -> Result<(), String> {
        let mut args = cf::parse_list(arguments)?
            .iter()
            .map(|e| self.evaluate_config_expr_with(this, e, vars.clone()))
            .collect::<Result<Vec<Datum>, String>>()?;
        args.extend(extra);
        // ECU-025, ADR-0181: `:name` is a method of the component's class.
        if let Some(method) = name.strip_prefix(':') {
            return self.run_component_method(this, method, args).map(drop);
        }
        self.run_config_command(name, &args)
    }

    /// Writes value `d` into parameter `name` of `component` (ECU-015: a choice's stored
    /// value, a reference to a component included).
    pub fn write_form_datum(
        &mut self,
        component: ObjectId,
        name: &str,
        d: &Datum,
    ) -> Result<(), String> {
        if let Some(w) = self.config_workbench.as_mut() {
            w.forms.edits.remove(&(component, name.to_string()));
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let c = cc::set_value(doc, component, name, d)?;
        self.config_commit(&format!("Set {name}"), vec![c])
    }

    /// The progress of the running action (ECU-017), in percent; progress bars show it.
    pub fn set_form_progress(&mut self, percent: f64) -> Result<(), String> {
        self.workbench()?.forms.progress = (percent / 100.0).clamp(0.0, 1.0) as f32;
        Ok(())
    }

    /// Runs `performEvent`s `events` on `this` in document order (ECU-026), with the
    /// variables `vars` bound (ECU-024: the clicked node).
    pub fn run_form_events(
        &mut self,
        this: ObjectId,
        events: &[Event],
        vars: &BTreeMap<String, Datum>,
    ) -> Result<(), String> {
        for e in events {
            self.run_form_action_with(this, &e.name, &e.arguments, vars, None)?;
        }
        Ok(())
    }

    /// Inserts `count` instances of class `class` onto placeholder `placeholder` of `owner`
    /// (ECU-029), named by formula `name` evaluated on the owner (else after the class), a
    /// running number appended to a name taken; their extension points filled as on a drop.
    pub fn instantiate_on_placeholder(
        &mut self,
        owner: ObjectId,
        placeholder: &str,
        class: &str,
        name: Option<&str>,
        count: u32,
    ) -> Result<Vec<ObjectId>, String> {
        let base = match name {
            Some(f) => {
                let d = self.evaluate_config_expr(owner, &cf::parse(f)?)?;
                let doc = self.config_doc().ok_or("Choose a model file")?;
                seized_core::config_discipline::text_of(doc, &d)
            }
            None => class.rsplit('.').next().unwrap_or(class).to_string(),
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let mut work = doc.clone();
        let mut changes = Vec::new();
        let mut ids = Vec::new();
        for _ in 0..count.max(1) {
            let n = cfm::unique_name(&work, owner, &base);
            let (id, cs) = cc::instantiate(&work, owner, class, &n, Some(placeholder))?;
            seized_core::command::apply_raw(&mut work, cs.clone());
            changes.extend(cs);
            let u = seized_core::config_extension::update(
                &work,
                id,
                None,
                seized_core::config_extension::Levels::All,
                false,
            )?;
            seized_core::command::apply_raw(&mut work, u.changes.clone());
            changes.extend(u.changes);
            ids.push(id);
        }
        self.config_commit("Instantiate", changes)?;
        self.after_instantiation(&ids);
        Ok(ids)
    }

    /// Opens the form page the start settings name (ECU-003, ECA-060): the editor setting
    /// `path#Page:id`, else the component and form settings; with the form UI perspective,
    /// that page alone. Nothing when none is set.
    pub fn start_form_ui(&mut self) -> Result<(), String> {
        let editor = self.settings.text("user.configurator.start_editor");
        let (path, form) = match editor.split_once("#Page:") {
            Some((p, f)) => (p.trim().to_string(), f.trim().to_string()),
            None => (
                self.settings
                    .text("user.configurator.start_component")
                    .trim()
                    .to_string(),
                self.settings
                    .text("user.configurator.start_form")
                    .trim()
                    .to_string(),
            ),
        };
        if path.is_empty() || form.is_empty() {
            return Ok(());
        }
        if self.config_workbench.is_none() {
            self.open_configurator()?;
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let instance = cf::by_absolute_name(doc, &path, true)
            .ok_or_else(|| format!("There is no component {path}"))?;
        self.open_config_form(instance, &form)?;
        if self.settings.bool("user.configurator.form_perspective") {
            self.form_kiosk = Some(Kiosk {
                instance,
                key: cfm::page_key(&form),
                shown: true,
                fullscreen: false,
            });
        }
        Ok(())
    }

    /// Runs the commands of `commands` for `event` on `this` with `vars` (ECU-034).
    fn run_form_commands(
        &mut self,
        this: ObjectId,
        vars: &BTreeMap<String, Datum>,
        commands: &[cfm::Command],
        event: cfm::CommandEvent,
    ) -> Result<(), String> {
        let events: Vec<Event> = commands
            .iter()
            .filter(|c| c.event == event)
            .map(|c| c.action.clone())
            .collect();
        self.run_form_events(this, &events, vars)
    }

    /// Follows `open` `o` of the page `from` (ECU-032, ECU-034): its receiver's page `ref` in
    /// an editor tab, or in its modal dialog; a web page in the browser. Its commands run
    /// before; a `ref` the receiver has no page for is an error.
    pub fn form_open(
        &mut self,
        from: (ObjectId, u64),
        this: ObjectId,
        vars: &BTreeMap<String, Datum>,
        o: &cfm::Open,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?.clone();
        let s = Scope {
            doc: &doc,
            this,
            vars,
        };
        let reference = cfm::text_attr(&s, &o.reference)?;
        if cfm::is_url(&reference) {
            self.run_form_commands(this, vars, &o.commands, cfm::CommandEvent::Before)?;
            self.launch = Some(if reference.contains("://") {
                reference
            } else {
                format!("https://{reference}")
            });
            return Ok(());
        }
        let target = match s.eval(&o.receiver)? {
            Datum::Component(c) => c,
            other => {
                return Err(format!(
                    "An open goes to a component, not a {}",
                    cf::type_name(&other)
                ));
            }
        };
        if !pages(&doc, target)?.iter().any(|f| f.id == reference) {
            return Err(format!(
                "{} has no page {reference}",
                doc.get(target)
                    .map(seized_core::config_model::name)
                    .unwrap_or("?")
            ));
        }
        let dialog = match &o.dialog {
            Some(d) if cfm::flag(&s, &d.visible, true)? => Some(d),
            _ => None,
        };
        let Some(d) = dialog else {
            self.run_form_commands(this, vars, &o.commands, cfm::CommandEvent::Before)?;
            self.open_config_form(target, &reference)?;
            // ECU-032: another page of the same component takes the place of the page it is
            // opened from.
            let left = Tab::ConfigForm(from.0, from.1);
            if target == from.0
                && dock::contains(
                    &self.dock,
                    Tab::ConfigForm(target, cfm::page_key(&reference)),
                )
                && from.1 != cfm::page_key(&reference)
                && let Some(path) = self.dock.find_tab(&left)
            {
                self.dock.remove_tab(path);
            }
            return Ok(());
        };
        use cfm::CommandEvent as E;
        self.run_form_commands(this, vars, &d.commands, E::Before)?;
        self.run_form_commands(this, vars, &d.commands, E::BeforeBuild)?;
        let title = match &d.title {
            Some(t) => cfm::text_attr(&s, t)?,
            None => reference.clone(),
        };
        self.workbench()?.forms.dialog = Some(OpenDialog {
            from,
            this,
            vars: vars.clone(),
            instance: target,
            key: cfm::page_key(&reference),
            title,
            buttons: d.buttons.clone(),
            commands: d.commands.clone(),
            size: d.size,
        });
        self.run_form_commands(this, vars, &d.commands, E::After)
    }

    /// Presses button `b` of the open dialog (ECU-034): closes it, runs the button's
    /// commands, then those for its closing.
    pub fn press_form_dialog(&mut self, b: Button) -> Result<(), String> {
        let Some(d) = self.workbench()?.forms.dialog.take() else {
            return Ok(());
        };
        self.run_form_commands(
            d.this,
            &d.vars,
            &d.commands,
            cfm::CommandEvent::of_button(b),
        )?;
        self.run_form_commands(d.this, &d.vars, &d.commands, cfm::CommandEvent::Closed)
    }

    /// How many steps the model's undo history holds.
    fn config_undo_count(&mut self) -> Result<usize, String> {
        Ok(self.model_mut()?.session.history.undo_labels().count())
    }

    /// Opens page `page` of the component with absolute name `component` (else `this`) as
    /// the page tooltip of page `from` at `at` (ECU-038); one at a time.
    pub fn open_form_tip(
        &mut self,
        from: (ObjectId, u64),
        this: ObjectId,
        component: Option<&str>,
        page: &str,
        at: [f32; 2],
        frame: cfm::TipFrame,
    ) -> Result<(), String> {
        if self.workbench()?.forms.tip.is_some() {
            return Ok(());
        }
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let instance = match component {
            Some(path) => cf::by_absolute_name(doc, path, true)
                .ok_or_else(|| format!("There is no component {path}"))?,
            None => this,
        };
        if !pages(doc, instance)?.iter().any(|f| f.id == page) {
            return Err(format!("There is no page {page} for the tooltip"));
        }
        let mark = self.config_undo_count()?;
        self.workbench()?.forms.tip = Some(TipWindow {
            from,
            instance,
            key: cfm::page_key(page),
            mark,
            at,
            frame,
            following: None,
            size: None,
        });
        Ok(())
    }

    /// Closes the page tooltip (ECU-038); with `discard` (Esc), what was changed in it is
    /// undone.
    pub fn close_form_tip(&mut self, discard: bool) -> Result<(), String> {
        let Some(t) = self.workbench()?.forms.tip.take() else {
            return Ok(());
        };
        if discard {
            let n = self.config_undo_count()?.saturating_sub(t.mark);
            self.model_mut()?
                .session
                .undo_many(n)
                .map_err(|e| e.to_string())?;
            self.workbench()?.forms.edits.clear();
        }
        Ok(())
    }

    /// Moves `component` onto placeholder `placeholder` of its owner (ECU-030: MOVE).
    pub fn move_to_placeholder(
        &mut self,
        component: ObjectId,
        placeholder: &str,
    ) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let target = doc
            .get(component)
            .and_then(|o| o.parent)
            .map(|owner| format!("{}.{placeholder}", cm::absolute_name(doc, owner)))
            .ok_or("The component is gone")?;
        let changes = seized_core::config_placement::move_to(
            doc,
            &cm::absolute_name(doc, component),
            &target,
        )
        .map_err(|e| e.message)?;
        self.config_commit("Move", changes)
    }

    /// Opens pop-up `id` of `instance` (ECU-008 to ECU-010): a message or content area as a
    /// window over its pages; a file selection form asks for the file at once, in its folder
    /// with its masks, and runs OK with the absolute path appended, or Cancel.
    pub fn open_form_popup(&mut self, instance: ObjectId, id: &str) -> Result<(), String> {
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (p, _) = cfm::popup(doc, instance, id, seized_io::config_form_ui::parse)?;
        if let Popup::FileSelection {
            folder,
            masks,
            ok,
            cancel,
            ..
        } = p
        {
            let vars = BTreeMap::new();
            let s = Scope {
                doc,
                this: instance,
                vars: &vars,
            };
            let start = match folder {
                Some(f) => {
                    let f = std::path::PathBuf::from(cfm::text_attr(&s, &f)?);
                    if f.is_absolute() {
                        f
                    } else {
                        self.config_base_dir().join(f)
                    }
                }
                None => self.config_base_dir(),
            };
            return match self.picker.open_file_masks(&start, &masks) {
                Some(file) => match ok {
                    Some(e) => {
                        let path = std::path::absolute(&file).unwrap_or(file);
                        let path = Datum::Str(path.to_string_lossy().to_string());
                        self.run_form_action_with(
                            instance,
                            &e.name,
                            &e.arguments,
                            &BTreeMap::new(),
                            Some(path),
                        )
                    }
                    None => Ok(()),
                },
                None => cancel.map_or(Ok(()), |e| {
                    self.run_form_events(instance, &[e], &BTreeMap::new())
                }),
            };
        }
        if let Popup::Content(form) = &p {
            let vars = BTreeMap::new();
            let s = Scope {
                doc,
                this: instance,
                vars: &vars,
            };
            if !cfm::flag(&s, &form.visible, true)? {
                return Err(format!("{id} is not shown now"));
            }
        }
        self.workbench()?.forms.popup = Some(OpenPopup {
            instance,
            id: id.to_string(),
        });
        Ok(())
    }

    /// Clicks button `b` of the open message form (ECU-008): runs its event, if any, and
    /// closes the window.
    pub fn press_form_button(&mut self, b: Button) -> Result<(), String> {
        let Some(open) = self.workbench()?.forms.popup.take() else {
            return Ok(());
        };
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let (p, _) = cfm::popup(
            doc,
            open.instance,
            &open.id,
            seized_io::config_form_ui::parse,
        )?;
        if let Popup::Message { buttons, .. } = p
            && let Some((_, Some(e))) = buttons.into_iter().find(|(x, _)| *x == b)
        {
            return self.run_form_events(open.instance, &[e], &BTreeMap::new());
        }
        Ok(())
    }

    /// F5 (ECU-002): drops text typed into page `key` of `instance` and the formula texts it
    /// keeps, so it shows the model again.
    pub fn refresh_form(&mut self, instance: ObjectId, key: u64) {
        if let Some(w) = self.config_workbench.as_mut() {
            w.forms.edits.retain(|(c, _), _| *c != instance);
            w.forms.kept.remove(&(instance, key));
        }
    }
}

/// The tab's title: the component, the page, `*` while the model has unsaved changes.
pub fn title(state: &mut AppState, instance: ObjectId, key: u64) -> Option<String> {
    let dirty = state.config_model_dirty();
    let doc = state.config_doc()?;
    let f = page(doc, instance, key).ok()?;
    let vars = BTreeMap::new();
    let s = Scope {
        doc,
        this: instance,
        vars: &vars,
    };
    let t = cfm::text_attr(&s, &f.title).unwrap_or(f.title);
    Some(format!(
        "{} – {t}{}",
        seized_core::config_model::name(doc.get(instance)?),
        if dirty { " *" } else { "" }
    ))
}

/// What a page needs while it is drawn.
struct Page<'a> {
    doc: &'a Document,
    this: ObjectId,
    i: &'a crate::i18n::I18n,
    edits: &'a BTreeMap<(ObjectId, String), String>,
    asks: Vec<Ask>,
    /// Typed text to keep for the next frame.
    typed: Vec<((ObjectId, String), String)>,
    /// The class whose document defines the page, and whether its elements show the arrows
    /// to their source lines (ECU-004).
    class: Option<ObjectId>,
    arrows: bool,
    /// The loop variables bound here (ECU-027).
    vars: BTreeMap<String, Datum>,
    /// Whether formula texts are kept until the page is refreshed (ECU-006), the texts kept,
    /// and the panes' chosen tabs.
    lazy: bool,
    kept: BTreeMap<String, String>,
    tabs: BTreeMap<String, usize>,
    /// The progress shown by progress bars (ECU-017).
    progress: f32,
    /// The page's key, for the layout ids of its data tables.
    key: u64,
    /// The data tables' selections, changed while drawing.
    selected: BTreeMap<String, Selection>,
    /// The data tables' remembered layouts (ECU-020), read when drawn.
    memories: BTreeMap<String, crate::table::TableMemory>,
    /// The folder relative image files are in (ECU-023): the model's.
    images: crate::prefs_ui::ImageFolders,
    /// How many includes deep the drawing is (ECU-030).
    depth: usize,
    /// The instantiations' chosen list entries, changed while drawing.
    choices: BTreeMap<String, String>,
    /// The page drawn (component, page key), which dialogs and tooltips open over.
    from: (ObjectId, u64),
    /// The font families egui has, by what the font attributes name, and those it lacks.
    faces: BTreeMap<look::Face, egui::FontFamily>,
    wanted_faces: BTreeSet<look::Face>,
    /// The fields an editable list marked in the last frame (ECU-014), and in this one.
    unlisted: BTreeSet<(ObjectId, String)>,
    unlisted_now: BTreeSet<(ObjectId, String)>,
    /// The room the page has, which tables may fill (ECU-020).
    room: egui::Vec2,
    /// Whether a page tooltip is open (ECU-038): one at a time.
    tip_open: bool,
    /// The validation colours of the preferences (ECA-022): an entry failing its validators,
    /// and a value outside its list.
    invalid: egui::Color32,
    warning: egui::Color32,
    /// When data tables fit their columns, and the preferred width (ECA-021).
    sizing: seized_core::config_prefs::ColumnSizing,
    preferred: f32,
}

impl Page<'_> {
    fn scope(&self) -> Scope<'_> {
        Scope {
            doc: self.doc,
            this: self.this,
            vars: &self.vars,
        }
    }

    /// A text that a lazy page keeps (`keep`: whatever the page is) under `path`.
    fn kept_text(
        &mut self,
        path: &str,
        keep: bool,
        compute: impl FnOnce(&Scope) -> Result<String, String>,
    ) -> Result<String, String> {
        if (self.lazy || keep)
            && let Some(t) = self.kept.get(path)
        {
            return Ok(t.clone());
        }
        let t = compute(&self.scope())?;
        if self.lazy || keep {
            self.kept.insert(path.to_string(), t.clone());
        }
        Ok(t)
    }
}

/// Draws form page `key` of `instance` (ECU-002), with Save and Close above it.
pub fn show(state: &mut AppState, ui: &mut egui::Ui, instance: ObjectId, key: u64) {
    let i = state.i18n.clone();
    let Some(doc) = state.config_doc().cloned() else {
        ui.label(i.tr("Choose a model file"));
        return;
    };
    let dirty = state.config_model_dirty();
    let mut asks: Vec<Ask> = Vec::new();
    // ECU-002: F5 reads the page's data from the model again, dropping text typed but not
    // entered; ECU-004: Ctrl+Alt shows or hides the arrows to the source.
    let (refresh, chord) = ui.input(|inp| {
        (
            inp.key_pressed(egui::Key::F5),
            inp.modifiers.ctrl && inp.modifiers.alt,
        )
    });
    if refresh {
        state.refresh_form(instance, key);
    }
    if let Some(w) = state.config_workbench.as_mut() {
        if chord && !w.form_arrows_held {
            w.form_arrows = !w.form_arrows;
        }
        w.form_arrows_held = chord;
    }
    let arrows = state
        .config_workbench
        .as_ref()
        .is_some_and(|w| w.form_arrows);
    ui.horizontal(|ui| {
        if ui
            .add_enabled(dirty, egui::Button::new(i.tr("Save")))
            .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| s.save_model()));
        }
        if ui.button(i.tr("Close")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                if let Some(p) = s.dock.find_tab(&Tab::ConfigForm(instance, key)) {
                    s.dock.remove_tab(p);
                }
                Ok(())
            }));
        }
        if ui
            .selectable_label(arrows, i.tr("Show the source arrows"))
            .clicked()
        {
            asks.push(Box::new(|s: &mut AppState| {
                let w = s.workbench()?;
                w.form_arrows = !w.form_arrows;
                Ok(())
            }));
        }
    });
    ui.separator();
    let form = match page(&doc, instance, key) {
        Ok(f) => f,
        Err(e) => {
            error(ui, &e);
            report(state, asks);
            return;
        }
    };
    let forms = state
        .config_workbench
        .as_ref()
        .map(|w| w.forms.clone())
        .unwrap_or_default();
    let mut p = Page {
        doc: &doc,
        this: instance,
        i: &i,
        edits: &forms.edits,
        asks,
        typed: Vec::new(),
        class: form.class,
        arrows,
        vars: BTreeMap::new(),
        lazy: form.lazy,
        kept: forms
            .kept
            .get(&(instance, key))
            .cloned()
            .unwrap_or_default(),
        tabs: forms
            .tabs
            .iter()
            .filter(|((c, k, _), _)| *c == instance && *k == key)
            .map(|((_, _, path), n)| (path.clone(), *n))
            .collect(),
        progress: forms.progress,
        key,
        selected: forms.selected.clone(),
        memories: state.tables.clone(),
        images: state.image_folders(),
        depth: 0,
        choices: forms.choices.clone(),
        from: (instance, key),
        room: ui.available_size(),
        faces: forms.faces.clone(),
        wanted_faces: BTreeSet::new(),
        unlisted: forms.unlisted.clone(),
        unlisted_now: BTreeSet::new(),
        tip_open: forms.tip.is_some(),
        invalid: state.config_error_colour(),
        warning: state.config_warning_colour(),
        sizing: seized_core::config_prefs::ColumnSizing::of(
            &state
                .settings
                .text(seized_core::config_prefs::COLUMN_SIZING_SETTING),
        ),
        preferred: state
            .settings
            .int(seized_core::config_prefs::PREFERRED_WIDTH_SETTING) as f32,
    };
    body(ui, &mut p, &form, "f");
    // The pop-up this component opened (ECU-008, ECU-010).
    if let Some(open) = forms.popup.as_ref().filter(|o| o.instance == instance) {
        popup(ui, &mut p, open);
    }
    // ECU-034, ECU-038: the dialog and the page tooltip over the page that opened them.
    if let Some(d) = forms.dialog.as_ref().filter(|d| d.from == (instance, key)) {
        form_dialog(ui, &mut p, d);
    }
    if let Some(t) = forms.tip.as_ref().filter(|t| t.from == (instance, key)) {
        form_tip(ui, &mut p, t);
    }
    let (mut asks, typed, kept, tabs, selected, choices) =
        (p.asks, p.typed, p.kept, p.tabs, p.selected, p.choices);
    let (wanted_faces, unlisted) = (p.wanted_faces, p.unlisted_now);
    if unlisted != forms.unlisted {
        ui.ctx().request_repaint();
    }
    let faces: Vec<_> = wanted_faces
        .into_iter()
        .filter_map(|(name, bold, italic)| {
            let (family, _) = state.fonts.family(ui.ctx(), &name, bold, italic)?;
            Some(((name, bold, italic), family))
        })
        .collect();
    // ECU-029: the selection dialog, over the page that opened it.
    let mut dialog = forms.instantiate.clone();
    if let Some(d) = dialog.as_mut() {
        match instantiate_dialog(ui, &i, d) {
            Some(true) => {
                let d = d.clone();
                asks.push(Box::new(move |s: &mut AppState| {
                    s.workbench()?.forms.instantiate = None;
                    let class = d.classes.get(d.chosen).ok_or("Choose a component")?;
                    s.instantiate_on_placeholder(
                        d.owner,
                        &d.placeholder,
                        class,
                        d.name.as_deref(),
                        d.count,
                    )
                    .map(|_| ())
                }));
                dialog = None;
            }
            Some(false) => dialog = None,
            None => {}
        }
    }
    if let Some(w) = state.config_workbench.as_mut() {
        w.forms.faces.extend(faces);
        w.forms.unlisted = unlisted;
        w.forms.selected = selected;
        w.forms.choices = choices;
        if w.forms.instantiate.is_some() {
            w.forms.instantiate = dialog;
        }
        for (k, v) in typed {
            w.forms.edits.insert(k, v);
        }
        w.forms.kept.insert((instance, key), kept);
        for (path, n) in tabs {
            w.forms.tabs.insert((instance, key, path), n);
        }
    }
    report(state, asks);
}

/// A page's or content area's elements in its colour (ECU-006, ECU-010).
fn body(ui: &mut egui::Ui, p: &mut Page, form: &Form, path: &str) {
    let fill = match form.bcolor.as_deref().map(color32) {
        Some(Ok(c)) => Some(c),
        Some(Err(e)) => {
            error(ui, &e);
            None
        }
        None => None,
    };
    let ro = cfm::readonly(&p.scope(), form.readonly.as_deref(), false);
    let mut frame = egui::Frame::NONE;
    if let Some(c) = fill {
        frame = frame.fill(c);
    }
    frame.show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt(("config_form_body", path))
            .show(ui, |ui| match ro {
                Ok(ro) => elements(ui, p, &form.children, ro, path),
                Err(e) => error(ui, &e),
            });
    });
}

/// The open pop-up's window (ECU-008, ECU-010).
fn popup(ui: &mut egui::Ui, p: &mut Page, open: &OpenPopup) {
    let found = cfm::popup(
        p.doc,
        open.instance,
        &open.id,
        seized_io::config_form_ui::parse,
    );
    let (pop, _) = match found {
        Ok(x) => x,
        Err(e) => {
            error(ui, &e);
            return;
        }
    };
    let i = p.i;
    let mut close = false;
    match pop {
        Popup::Message {
            title,
            icon,
            text,
            buttons,
            ..
        } => {
            let title = cfm::text_attr(&p.scope(), &title).unwrap_or(title);
            let message = cfm::text_attr(&p.scope(), &text).unwrap_or_else(|e| e);
            egui::Window::new(title)
                .id(egui::Id::unique("config_form_message"))
                .collapsible(false)
                .resizable(false)
                .show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        if let Some(icon) = icon {
                            let (glyph, color) = match icon {
                                MessageIcon::Question => {
                                    ("?", egui::Color32::from_rgb(40, 90, 200))
                                }
                                MessageIcon::Information => {
                                    ("i", egui::Color32::from_rgb(40, 90, 200))
                                }
                                MessageIcon::Warning => ("!", egui::Color32::from_rgb(220, 170, 0)),
                                MessageIcon::Error => ("x", egui::Color32::from_rgb(200, 40, 40)),
                            };
                            ui.label(egui::RichText::new(glyph).strong().size(24.0).color(color));
                        }
                        ui.label(message.replace("\\n", "\n"));
                    });
                    ui.horizontal(|ui| {
                        for (b, _) in &buttons {
                            let label = match b {
                                Button::Yes => i.tr("Yes"),
                                Button::No => i.tr("No"),
                                Button::Ok => i.tr("OK"),
                                Button::Cancel => i.tr("Cancel"),
                            };
                            if ui.button(label).clicked() {
                                let b = *b;
                                p.asks
                                    .push(Box::new(move |s: &mut AppState| s.press_form_button(b)));
                            }
                        }
                        if buttons.is_empty() && ui.button(i.tr("Close")).clicked() {
                            close = true;
                        }
                    });
                });
        }
        Popup::Content(form) => {
            let title = cfm::text_attr(&p.scope(), &form.title).unwrap_or(form.title.clone());
            let mut open_window = true;
            let lazy = std::mem::replace(&mut p.lazy, form.lazy);
            egui::Window::new(title)
                .id(egui::Id::unique("config_form_content"))
                .open(&mut open_window)
                .show(ui.ctx(), |ui| {
                    if let Some(img) = form.img.as_deref()
                        && let Err(e) = area_image(ui, p, img)
                    {
                        error(ui, &e);
                    }
                    body(ui, p, &form, &format!("popup.{}", form.id))
                });
            p.lazy = lazy;
            close = !open_window;
        }
        // Asked for when opened; never a window.
        Popup::FileSelection { .. } => close = true,
    }
    if close {
        p.asks.push(Box::new(|s: &mut AppState| {
            s.workbench()?.forms.popup = None;
            Ok(())
        }));
    }
}

/// The image of a content area (ECU-010), above its elements: a file name, or an image
/// formula with a leading `=`.
fn area_image(ui: &mut egui::Ui, p: &Page, img: &str) -> Result<(), String> {
    let spec = match img.strip_prefix('=') {
        Some(f) => cfm::image(p.doc, &p.scope().eval(f)?)?,
        None => cfm::image(p.doc, &Datum::Str(img.to_string()))?,
    };
    draw_image(ui, p.doc, &p.images, &spec, &spec.file).map(drop)
}

fn report(state: &mut AppState, asks: Vec<Ask>) {
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
}

/// An error decorator (ECU-046): the message in the error colour.
/// The decorator of an element that could not be built (ECU-046): a red mark with the error
/// on hover.
fn error(ui: &mut egui::Ui, e: &str) {
    let size = ui.spacing().interact_size.y;
    let (rect, r) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    let color = ui.visuals().error_fg_color;
    ui.painter().circle_filled(rect.center(), size * 0.4, color);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        "!",
        egui::FontId::proportional(size * 0.6),
        egui::Color32::WHITE,
    );
    let message = e.to_string();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &message));
    r.on_hover_text(e);
}

/// The height of a web page without a size of its own.
const WEB_PAGE_HEIGHT: f32 = 300.0;

fn elements(ui: &mut egui::Ui, p: &mut Page, els: &[Element], ro: bool, path: &str) {
    for (k, e) in els.iter().enumerate() {
        let path = format!("{path}.{k}");
        if let Err(msg) = element(ui, p, e, ro, &path) {
            error(ui, &msg);
        }
    }
}

fn element(
    ui: &mut egui::Ui,
    p: &mut Page,
    e: &Element,
    ro: bool,
    path: &str,
) -> Result<(), String> {
    // ECU-004: an arrow before the element opens its definition in the XML editor.
    if p.arrows
        && let Some(class) = p.class
    {
        let line = e.line();
        let r = ui
            .small_button("▶")
            .on_hover_text(p.i.tr("Show the definition"));
        r.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Source line {line}"))
        });
        if r.clicked() {
            p.asks.push(Box::new(move |s: &mut AppState| {
                s.open_form_source(class, Some(line))
            }));
        }
    }
    match e {
        Element::Group {
            title,
            twistie,
            expanded,
            readonly,
            visible,
            look,
            children,
            ..
        } => {
            if !cfm::flag(&p.scope(), visible, true)? {
                return Ok(());
            }
            let ro = cfm::readonly(&p.scope(), readonly.as_deref(), ro)?;
            let title = p.kept_text(path, false, |s| cfm::text_attr(s, title))?;
            // The colour fills the group, not only its title.
            let title = styled(
                p,
                &title,
                &Look {
                    bcolor: None,
                    ..look.clone()
                },
            )?;
            let mut frame = if *twistie {
                egui::Frame::NONE
            } else {
                egui::Frame::group(ui.style())
            };
            if let Some(c) = look.bcolor.as_deref() {
                frame = frame.fill(color32(c)?);
            }
            sized(ui, &look.size, |ui| {
                frame.show(ui, |ui| {
                    if *twistie {
                        egui::CollapsingHeader::new(title)
                            .id_salt(("config_form_group", p.this, path))
                            .default_open(*expanded)
                            .show(ui, |ui| {
                                limited(ui, &look.size, path, |ui| {
                                    elements(ui, p, children, ro, path)
                                })
                            });
                    } else {
                        ui.label(title.strong());
                        limited(ui, &look.size, path, |ui| {
                            elements(ui, p, children, ro, path)
                        });
                    }
                })
            });
        }
        Element::TabbedPane { readonly, tabs, .. } => {
            let ro = cfm::readonly(&p.scope(), readonly.as_deref(), ro)?;
            tabbed_pane(ui, p, tabs, ro, path)?;
        }
        Element::Line {
            readonly,
            visible,
            children,
            ..
        } => {
            if !cfm::flag(&p.scope(), visible, true)? {
                return Ok(());
            }
            let ro = cfm::readonly(&p.scope(), readonly.as_deref(), ro)?;
            ui.horizontal(|ui| elements(ui, p, children, ro, path));
        }
        Element::Gap { px, .. } => ui.add_space(*px),
        Element::Label {
            text,
            visible,
            style,
            link,
            nav,
            tooltip,
            look,
            ..
        } => {
            if cfm::flag(&p.scope(), visible, true)? {
                let shown = p.kept_text(path, false, |s| cfm::text(s, text))?;
                let r = label(
                    ui,
                    p,
                    &shown,
                    style.as_deref(),
                    link.as_deref(),
                    nav.is_some(),
                    look,
                    path,
                )?;
                show_tooltip(p, &r, tooltip.as_ref())?;
                // ECU-033: a `link` child opens its page on a plain click.
                if let Some(nav) = nav
                    && r.clicked()
                    && !ui.input(|i| i.modifiers.alt)
                {
                    let o = cfm::Open {
                        reference: nav.reference.clone(),
                        receiver: nav.receiver.clone(),
                        kind: cfm::OpenKind::Link,
                        text: None,
                        content: String::new(),
                        img: None,
                        look: Look::default(),
                        readonly: None,
                        visible: "true".into(),
                        tooltip: None,
                        dialog: None,
                        commands: Vec::new(),
                        line: 0,
                    };
                    let (this, vars, from) = (p.this, p.vars.clone(), p.from);
                    p.asks.push(Box::new(move |s: &mut AppState| {
                        s.form_open(from, this, &vars, &o)
                    }));
                }
            }
        }
        Element::Input {
            id,
            kind,
            receiver,
            values,
            key,
            write,
            editable,
            autoselect,
            style,
            text,
            img,
            visible_items,
            link,
            readonly,
            visible,
            look,
            tooltip,
            validators,
            ..
        } => {
            if !cfm::flag(&p.scope(), visible, true)? {
                return Ok(());
            }
            let ro = cfm::readonly(&p.scope(), readonly.as_deref(), ro)?;
            let field = field(p, receiver, key.as_deref(), write.as_deref())?;
            let shown = field.read(p.doc)?;
            let label = if id.is_empty() {
                field.label()
            } else {
                id.clone()
            };
            let spec = InputSpec {
                kind: *kind,
                values: values.as_deref(),
                editable: *editable,
                autoselect: *autoselect,
                style: style.as_deref(),
                text: text.as_deref(),
                img: img.as_deref(),
                visible_items: *visible_items,
                ro,
                label: &label,
                look,
                validators: validators.as_ref(),
            };
            let r = input(ui, p, &spec, &field, shown)?;
            if let Some(r) = &r {
                show_tooltip(p, r, tooltip.as_ref())?;
            }
            // ECU-014: Alt+click on an input follows its link too.
            if let (Some(link), Some(r)) = (link, r) {
                alt_link(ui, p, &r, link)?;
            }
        }
        Element::Table(t) => {
            if cfm::flag(&p.scope(), &t.visible, true)? {
                let ro = cfm::readonly(&p.scope(), t.readonly.as_deref(), ro)?;
                tables::static_table(ui, p, t, ro, path)?;
            }
        }
        Element::PureTable(t) => {
            if cfm::flag(&p.scope(), &t.visible, true)? {
                let ro = cfm::readonly(&p.scope(), t.readonly.as_deref(), ro)?;
                tables::data_table(ui, p, t, ro, path)?;
            }
        }
        Element::ProgressBar {
            kind,
            visible,
            look,
            ..
        } => {
            if cfm::flag(&p.scope(), visible, true)? {
                progress_bar(ui, p, *kind, look)?;
            }
        }
        Element::Action {
            name,
            arguments,
            button,
            text,
            img,
            show_icon,
            refresh,
            readonly,
            visible,
            tooltip,
            look,
            ..
        } => {
            if !cfm::flag(&p.scope(), visible, true)? {
                return Ok(());
            }
            let enabled = !cfm::readonly(&p.scope(), readonly.as_deref(), false)?;
            let mut caption = p.kept_text(path, !refresh, |s| cfm::text(s, text))?;
            if caption.is_empty() {
                caption.clone_from(name);
            }
            // ECU-035: an `&` marks the Alt mnemonic.
            let (caption, key) = mnemonic_caption(ui, p, &caption, look)?;
            let press = if *button { Press::Button } else { Press::Link };
            let before = if *show_icon {
                Some(icon(ui, p, img.as_deref())?.unwrap_or(look::Icon::Action))
            } else {
                None
            };
            let r = pressable(ui, press, caption, before, look, enabled);
            show_tooltip(p, &r, tooltip.as_ref())?;
            if r.clicked() || (enabled && mnemonic_pressed(ui, key)) {
                let (name, arguments, this) = (name.clone(), arguments.clone(), p.this);
                let vars = p.vars.clone();
                p.asks.push(Box::new(move |s: &mut AppState| {
                    s.run_form_action_with(this, &name, &arguments, &vars, None)
                }));
            }
        }
        Element::Open(o) => {
            if cfm::flag(&p.scope(), &o.visible, true)? {
                open(ui, p, o, ro)?;
            }
        }
        // ECU-036: the page itself, where the system has a web view for it.
        Element::Browser {
            url,
            readonly,
            visible,
            look,
            ..
        } => {
            if cfm::flag(&p.scope(), visible, true)? {
                let url = cfm::text_attr(&p.scope(), url)?;
                let ro = cfm::readonly(&p.scope(), readonly.as_deref(), ro)?;
                let unit = look::character(ui);
                let size = egui::vec2(
                    look.size.width.of(ui.available_width(), unit.x),
                    look.size.height.of(WEB_PAGE_HEIGHT, unit.y),
                );
                if crate::web_page::show(ui, p.i, &url, size, ro) {
                    p.asks.push(Box::new(move |s: &mut AppState| {
                        s.launch = Some(url);
                        Ok(())
                    }));
                }
            }
        }
        Element::Mailto(m) => {
            if cfm::flag(&p.scope(), &m.visible, true)? {
                mailto(ui, p, m, ro)?;
            }
        }
        Element::Img {
            src,
            tooltip,
            visible,
            ..
        } => {
            if cfm::flag(&p.scope(), visible, true)? {
                img(ui, p, src, tooltip.as_ref())?;
            }
        }
        Element::Tree(t) => {
            if cfm::flag(&p.scope(), &t.visible, true)? {
                tree(ui, p, t, path)?;
            }
        }
        Element::Loop {
            receiver,
            variable,
            children,
            ..
        } => {
            let items = p.scope().list(receiver)?;
            for (k, item) in items.into_iter().enumerate() {
                let outer = p.vars.clone();
                if let Some(name) = variable {
                    p.vars.insert(name.clone(), item);
                }
                elements(ui, p, children, ro, &format!("{path}.{k}"));
                p.vars = outer;
            }
        }
        Element::Switch(sw) => {
            if let Some(e) = cfm::switch_case(&p.scope(), sw)? {
                element(ui, p, e, ro, path)?;
            }
        }
        Element::Instantiation(inst) => {
            if cfm::flag(&p.scope(), &inst.visible, true)? {
                let ro = cfm::readonly(&p.scope(), inst.readonly.as_deref(), ro)?;
                let r = ui.scope(|ui| instantiation(ui, p, inst, ro, path));
                r.inner?;
                if !ro {
                    instantiation_drop(ui, p, inst, &r.response)?;
                }
            }
        }
        Element::Include {
            reference,
            receiver,
            buttons,
            readonly,
            visible,
            ..
        } => {
            if cfm::flag(&p.scope(), visible, true)? {
                let ro = cfm::readonly(&p.scope(), readonly.as_deref(), ro)?;
                include(ui, p, reference, receiver, buttons, ro, path)?;
            }
        }
    }
    Ok(())
}

/// Draws `add` scrolling where `size` limits its height, so that what has no room can still be
/// reached.
fn limited(ui: &mut egui::Ui, size: &cfm::Size, path: &str, add: impl FnOnce(&mut egui::Ui)) {
    if size.height.size.is_none() && size.height.max.is_none() {
        add(ui);
        return;
    }
    egui::ScrollArea::vertical()
        .id_salt(("config_form_limited", path))
        .auto_shrink([false, true])
        // The limit holds below the least height egui gives a scroll area by itself.
        .min_scrolled_height(0.0)
        .show(ui, add);
}

/// A number attribute (a constant or a formula), if it has one.
fn number_attr(s: &Scope, text: Option<&str>) -> Result<Option<f32>, String> {
    match text {
        None => Ok(None),
        Some(t) => {
            let v = cfm::text_attr(s, t)?;
            v.trim()
                .parse::<f32>()
                .map(Some)
                .map_err(|_| format!("{v} is no number"))
        }
    }
}

/// How deep pages may include pages (ECU-030): deeper nesting is refused, a page including
/// itself among them.
const MAX_INCLUDE_DEPTH: usize = 8;

/// How deep a tree is drawn (ECU-024), so that a children formula going round in circles
/// stops.
const MAX_TREE_DEPTH: usize = 32;

/// Draws image `spec` (ECU-023) from its file in `images`: scaled, flipped, then
/// turned clockwise, greyed when disabled; `label` names it for assistive technology.
pub(crate) fn draw_image(
    ui: &mut egui::Ui,
    doc: &Document,
    images: &crate::prefs_ui::ImageFolders,
    spec: &cfm::ImageSpec,
    label: &str,
) -> Result<egui::Response, String> {
    let pic = picture(ui, doc, images, spec)?;
    let (rect, r) = ui.allocate_exact_size(pic.size, egui::Sense::hover());
    pic.paint(ui, rect);
    let label = label.to_string();
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &label));
    Ok(r)
}

/// An `img` (ECU-023).
fn img(
    ui: &mut egui::Ui,
    p: &mut Page,
    src: &str,
    tip: Option<&cfm::Tooltip>,
) -> Result<(), String> {
    let spec = cfm::image(p.doc, &p.scope().eval(src)?)?;
    let label = match tip {
        Some(cfm::Tooltip::Text(t)) => cfm::text_attr(&p.scope(), t)?,
        _ => spec.file.clone(),
    };
    let r = draw_image(ui, p.doc, &p.images, &spec, &label)?;
    show_tooltip(p, &r, tip)
}

/// A project tree (ECU-024).
fn tree(ui: &mut egui::Ui, p: &mut Page, t: &cfm::Tree, path: &str) -> Result<(), String> {
    let root = match p.scope().eval(&t.root)? {
        Datum::Component(c) => c,
        other => {
            return Err(format!(
                "A tree's root is a component, not a {}",
                cf::type_name(&other)
            ));
        }
    };
    let fill = match t.look.bcolor.as_deref() {
        Some(c) => color32(c)?,
        None => egui::Color32::TRANSPARENT,
    };
    let mut result = Ok(());
    sized(ui, &t.look.size, |ui| {
        egui::Frame::new().fill(fill).show(ui, |ui| {
            limited(ui, &t.look.size, path, |ui| {
                result = tree_node(ui, p, t, root, &format!("{path}.n"), 0);
            });
        });
    });
    result
}

/// Node `node` of tree `t` with what is below it, `node` bound in its formulas.
fn tree_node(
    ui: &mut egui::Ui,
    p: &mut Page,
    t: &cfm::Tree,
    node: ObjectId,
    path: &str,
    depth: usize,
) -> Result<(), String> {
    let outer = p.vars.clone();
    p.vars.insert("node".into(), Datum::Component(node));
    let r = (|| {
        let label = match &t.name {
            Some(f) => seized_core::config_discipline::text_of(p.doc, &p.scope().eval(f)?),
            None => p
                .doc
                .get(node)
                .map(|o| seized_core::config_model::name(o).to_string())
                .unwrap_or_default(),
        };
        let icon = match &t.icon {
            Some(f) => Some(cfm::image(p.doc, &p.scope().eval(f)?)?),
            None => None,
        };
        let children: Vec<ObjectId> = match &t.children {
            Some(f) => p
                .scope()
                .list(f)?
                .into_iter()
                .filter_map(|d| match d {
                    Datum::Component(c) => Some(c),
                    _ => None,
                })
                .collect(),
            None => p
                .doc
                .children(node)
                .filter(|o| o.class == cc::INSTANCE_CLASS)
                .map(|o| o.id)
                .collect(),
        };
        let text = styled(
            p,
            &label,
            &Look {
                bcolor: None,
                ..t.look.clone()
            },
        )?;
        let mut clicked = false;
        let mut failed = None;
        let mut header = |ui: &mut egui::Ui, p: &Page| {
            if let Some(spec) = &icon
                && let Err(e) = draw_image(ui, p.doc, &p.images, spec, &format!("{label} icon"))
            {
                failed = Some(e);
            }
            clicked |= ui
                .add(egui::Label::new(text.clone()).sense(egui::Sense::click()))
                .clicked();
        };
        if children.is_empty() || depth >= MAX_TREE_DEPTH {
            ui.horizontal(|ui| header(ui, p));
        } else {
            let id = ui.make_persistent_id(("config_form_tree", path));
            let state = egui::collapsing_header::CollapsingState::load_with_default_open(
                ui.ctx(),
                id,
                depth == 0,
            );
            let (_, _, body) =
                state
                    .show_header(ui, |ui| header(ui, p))
                    .body(|ui| -> Result<(), String> {
                        for (k, c) in children.iter().enumerate() {
                            tree_node(ui, p, t, *c, &format!("{path}.{k}"), depth + 1)?;
                        }
                        Ok(())
                    });
            if let Some(b) = body {
                b.inner?;
            }
        }
        if let Some(e) = failed {
            return Err(e);
        }
        if clicked && !t.on_click.is_empty() {
            let (this, events, vars) = (p.this, t.on_click.clone(), p.vars.clone());
            p.asks.push(Box::new(move |s: &mut AppState| {
                s.run_form_events(this, &events, &vars)
            }));
        }
        Ok(())
    })();
    p.vars = outer;
    r
}

/// An instantiation (ECU-029): a link or button inserting the placeholder's only candidate
/// or asking with the selection dialog, or a list of the candidates inserting the chosen one
/// at once (`combo`) or by the link or button beside it.
fn instantiation(
    ui: &mut egui::Ui,
    p: &mut Page,
    inst: &cfm::Instantiation,
    ro: bool,
    path: &str,
) -> Result<(), String> {
    use cfm::InstantiationKind as K;
    let (owner, placeholder) = cfm::placeholder_of(&p.scope(), &inst.receiver)?;
    // The candidates are found when they are asked for; with `prefetch`, once with the page.
    let doc = p.doc;
    let prefetched = if inst.prefetch {
        let found = p.kept_text(&format!("{path}.candidates"), true, |_| {
            placeholder_classes(doc, owner, &placeholder).map(|c| c.join("\n"))
        })?;
        Some(found.lines().map(str::to_string).collect::<Vec<_>>())
    } else {
        None
    };
    let candidates = || match &prefetched {
        Some(c) => Ok(c.clone()),
        None => placeholder_classes(doc, owner, &placeholder),
    };
    let enabled = !ro;
    let caption = match &inst.text {
        Some(t) => cfm::text_attr(&p.scope(), t)?,
        None => placeholder.clone(),
    };
    let before = icon(ui, p, inst.img.as_deref())?;
    let (text, key) = mnemonic_caption(ui, p, &caption, &inst.look)?;
    let caption = cfm::mnemonic(&caption).0;
    let insert = |class: String| -> Ask {
        let (placeholder, name) = (placeholder.clone(), inst.name.clone());
        Box::new(move |s: &mut AppState| {
            s.instantiate_on_placeholder(owner, &placeholder, &class, name.as_deref(), 1)
                .map(|_| ())
        })
    };
    let press = match inst.kind {
        K::Button | K::ComboButton => Press::Button,
        _ => Press::Link,
    };
    match inst.kind {
        K::Link | K::Button => {
            let r = pressable(ui, press, text, before, &inst.look, enabled);
            show_tooltip(p, &r, inst.tooltip.as_ref())?;
            if r.clicked() || (enabled && mnemonic_pressed(ui, key)) {
                let classes = candidates()?;
                match classes.as_slice() {
                    [] => {
                        return Err(format!("No component fits {placeholder}"));
                    }
                    [only] if !inst.always_show_dialog => p.asks.push(insert(only.clone())),
                    _ => {
                        let dialog = InstantiateDialog {
                            owner,
                            placeholder: placeholder.clone(),
                            name: inst.name.clone(),
                            classes,
                            chosen: 0,
                            count: 1,
                        };
                        p.asks.push(Box::new(move |s: &mut AppState| {
                            s.workbench()?.forms.instantiate = Some(dialog);
                            Ok(())
                        }));
                    }
                }
            }
        }
        K::Combo | K::ComboLink | K::ComboButton => {
            let mut chosen = p.choices.get(path).cloned();
            // ECU-029: a list filled with the page starts on its first entry.
            if chosen.is_none() {
                chosen = prefetched.as_ref().and_then(|c| c.first().cloned());
            }
            let mut chosen = chosen.unwrap_or_default();
            let mut picked = false;
            let mut failed = None;
            let list = sized(ui, &inst.look.size, |ui| {
                ui.add_enabled_ui(enabled, |ui| {
                    let mut combo =
                        egui::ComboBox::from_id_salt(("config_form_instantiation", path))
                            .selected_text(chosen.clone());
                    if inst.look.size.width.is_set() {
                        combo = combo.width(ui.available_width());
                    }
                    if let Some(n) = inst.visible_items {
                        combo = combo.height(list_height(ui, n));
                    }
                    let r = combo.show_ui(ui, |ui| match candidates() {
                        Ok(classes) => {
                            for c in &classes {
                                if ui.selectable_label(*c == chosen, c).clicked() {
                                    chosen.clone_from(c);
                                    picked = true;
                                }
                            }
                        }
                        Err(e) => failed = Some(e),
                    });
                    r.response.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::Role::ComboBox, enabled, &caption)
                    });
                    r.response
                })
                .inner
            });
            show_tooltip(p, &list, inst.tooltip.as_ref())?;
            let go = if inst.kind == K::Combo {
                picked
            } else {
                let r = pressable(ui, press, text, before, &Look::default(), enabled);
                r.clicked() || (enabled && mnemonic_pressed(ui, key))
            };
            if go && !chosen.is_empty() {
                p.asks.push(insert(chosen.clone()));
                chosen = prefetched
                    .as_ref()
                    .and_then(|c| c.first().cloned())
                    .unwrap_or_default();
            }
            p.choices.insert(path.to_string(), chosen);
            if let Some(e) = failed {
                return Err(e);
            }
        }
    }
    Ok(())
}

/// A component dragged from the component selector or the library catalog onto an
/// instantiation goes onto its placeholder (ECM-017).
fn instantiation_drop(
    ui: &egui::Ui,
    p: &mut Page,
    inst: &cfm::Instantiation,
    drawn: &egui::Response,
) -> Result<(), String> {
    use crate::config_workbench_ui::DraggedClass;
    if drawn.dnd_hover_payload::<DraggedClass>().is_some() {
        let stroke = ui.visuals().selection.stroke;
        ui.painter()
            .rect_stroke(drawn.rect, 2.0, stroke, egui::StrokeKind::Outside);
    }
    if let Some(class) = crate::widgets::dropped::<DraggedClass>(drawn) {
        let (owner, placeholder) = cfm::placeholder_of(&p.scope(), &inst.receiver)?;
        let name = inst.name.clone();
        p.asks.push(Box::new(move |s: &mut AppState| {
            s.instantiate_on_placeholder(owner, &placeholder, &class.0, name.as_deref(), 1)
                .map(drop)
        }));
    }
    Ok(())
}

/// The entries a list shows before it scrolls when `visibleItemCount` does not say.
const LIST_ROWS: u32 = 10;

/// The height of a list showing `rows` entries before it scrolls.
fn list_height(ui: &egui::Ui, rows: u32) -> f32 {
    let entry = ui.spacing().interact_size.y + ui.spacing().item_spacing.y;
    rows.max(1) as f32 * entry
}

/// The selection dialog of an instantiation (ECU-029): the candidates, one marked, and how
/// many to insert.
fn instantiate_dialog(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut InstantiateDialog,
) -> Option<bool> {
    let mut answer = None;
    egui::Window::new(i.tr("Insert components"))
        .collapsible(false)
        .resizable(false)
        .show(ui.ctx(), |ui| {
            ui.label(format!("{}: {}", i.tr("Placeholder"), d.placeholder));
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for (k, c) in d.classes.iter().enumerate() {
                        if ui.selectable_label(k == d.chosen, c).clicked() {
                            d.chosen = k;
                        }
                    }
                });
            ui.horizontal(|ui| {
                ui.label(i.tr("Number of project components"));
                ui.add(egui::DragValue::new(&mut d.count).range(1..=999));
            });
            ui.horizontal(|ui| {
                if ui.button(i.tr("OK")).clicked() {
                    answer = Some(true);
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    answer = Some(false);
                }
            });
        });
    answer
}

/// The component `receiver` gives and its page `reference`, for an include (ECU-030).
fn included(p: &Page, reference: &str, receiver: &str) -> Result<(ObjectId, Form), String> {
    if p.depth >= MAX_INCLUDE_DEPTH {
        return Err(format!(
            "Pages are included more than {MAX_INCLUDE_DEPTH} deep"
        ));
    }
    let target = match p.scope().eval(receiver)? {
        Datum::Component(c) => c,
        other => {
            return Err(format!(
                "An include is drawn for a component, not a {}",
                cf::type_name(&other)
            ));
        }
    };
    Ok((target, page(p.doc, target, cfm::page_key(reference))?))
}

/// An embedded page (ECU-030): page `reference` of the component `receiver` gives, drawn
/// for it, with its management buttons.
fn include(
    ui: &mut egui::Ui,
    p: &mut Page,
    reference: &str,
    receiver: &str,
    buttons: &[cfm::IncludeButton],
    ro: bool,
    path: &str,
) -> Result<(), String> {
    let (target, form) = included(p, reference, receiver)?;
    let i = p.i;
    let mut result = Ok(());
    ui.group(|ui| {
        if !buttons.is_empty() {
            ui.horizontal(|ui| {
                for b in buttons {
                    match b {
                        cfm::IncludeButton::Delete => {
                            if ui
                                .add_enabled(!ro, egui::Button::new(i.tr("Delete")))
                                .clicked()
                            {
                                p.asks.push(Box::new(move |s: &mut AppState| {
                                    s.delete_config_objects(&[target])
                                }));
                            }
                        }
                        cfm::IncludeButton::Move => {
                            let places = move_targets(p.doc, target);
                            ui.add_enabled_ui(!ro && !places.is_empty(), |ui| {
                                ui.menu_button(i.tr("Move"), |ui| {
                                    for place in places {
                                        if ui.button(&place).clicked() {
                                            p.asks.push(Box::new(move |s: &mut AppState| {
                                                s.move_to_placeholder(target, &place)
                                            }));
                                            ui.close();
                                        }
                                    }
                                });
                            });
                        }
                    }
                }
            });
        }
        let saved = (p.this, p.class, p.depth);
        p.this = target;
        p.class = form.class;
        p.depth += 1;
        let ro = match cfm::readonly(&p.scope(), form.readonly.as_deref(), ro) {
            Ok(ro) => ro,
            Err(e) => {
                result = Err(e);
                ro
            }
        };
        elements(ui, p, &form.children, ro, &format!("{path}.inc"));
        (p.this, p.class, p.depth) = saved;
    });
    result
}

/// The other placeholders of `component`'s owner that take its class (ECU-030: MOVE).
fn move_targets(doc: &Document, component: ObjectId) -> Vec<String> {
    let Some(o) = doc.get(component) else {
        return Vec::new();
    };
    let (Some(owner), current) = (o.parent, o.text(cc::PLACEHOLDER_KEY)) else {
        return Vec::new();
    };
    let Some(class) = doc
        .get(owner)
        .and_then(|w| cc::class_named(doc, w.text(cc::OF_KEY)))
    else {
        return Vec::new();
    };
    let path = cm::absolute_name(doc, component);
    let to = cm::absolute_name(doc, owner);
    cc::placeholders(doc, class)
        .into_iter()
        .map(|ph| cm::name(ph).to_string())
        .filter(|n| n != current)
        .filter(|n| {
            seized_core::config_placement::move_to(doc, &path, &format!("{to}.{n}")).is_ok()
        })
        .collect()
}

/// A caption with its Alt mnemonic (ECU-035): the text without the marking `&`, the marked
/// character underlined, and the key that triggers it.
fn mnemonic_caption(
    ui: &egui::Ui,
    p: &mut Page,
    caption: &str,
    look: &Look,
) -> Result<(egui::WidgetText, Option<egui::Key>), String> {
    let (text, at) = cfm::mnemonic(caption);
    let rich = styled(p, &text, look)?;
    let Some(at) = at else {
        return Ok((rich.into(), None));
    };
    let Some((start, ch)) = text.char_indices().nth(at) else {
        return Ok((rich.into(), None));
    };
    let key = egui::Key::from_name(&ch.to_uppercase().to_string());
    let mut job = egui::text::LayoutJob::default();
    rich.append_to(
        &mut job,
        ui.style(),
        egui::FontSelection::Default,
        egui::Align::Center,
    );
    // Split the one section into before, the marked character underlined, and after.
    if let Some(section) = job.sections.first().cloned() {
        let end = start + ch.len_utf8();
        let mut marked = section.format.clone();
        marked.underline = egui::Stroke::new(1.0, marked.color);
        job.sections = [
            (0..start, section.format.clone()),
            (start..end, marked),
            (end..text.len(), section.format),
        ]
        .into_iter()
        .filter(|(r, _)| !r.is_empty())
        .map(|(byte_range, format)| egui::text::LayoutSection {
            leading_space: 0.0,
            byte_range: egui::epaint::text::ByteIndex(byte_range.start)
                ..egui::epaint::text::ByteIndex(byte_range.end),
            format,
        })
        .collect();
    }
    Ok((job.into(), key))
}

/// Whether Alt and the mnemonic `key` were pressed (ECU-035); the key press is used up.
fn mnemonic_pressed(ui: &egui::Ui, key: Option<egui::Key>) -> bool {
    key.is_some_and(|k| ui.input_mut(|i| i.consume_key(egui::Modifiers::ALT, k)))
}

/// Where the pointer was when the last page tooltip closed (ECU-038).
fn tip_shut_id() -> egui::Id {
    egui::Id::unique("config_form_tip_shut")
}

/// Shows tooltip `t` for `r` (ECU-038): text on hover; a page in a window of its own once the
/// pointer is on the element.
fn show_tooltip(p: &mut Page, r: &egui::Response, t: Option<&cfm::Tooltip>) -> Result<(), String> {
    match t {
        None => {}
        Some(cfm::Tooltip::Text(text)) => {
            let text = cfm::text_attr(&p.scope(), text)?;
            r.clone().on_hover_text(text);
        }
        Some(cfm::Tooltip::Page {
            component,
            page,
            window,
        }) if !p.tip_open => {
            // A window closed with the pointer still on the element stays closed until the
            // pointer has left it.
            let shut = r
                .ctx
                .data(|d| d.get_temp::<egui::Pos2>(tip_shut_id()))
                .is_some_and(|at| r.rect.contains(at));
            if !r.hovered() {
                if shut {
                    r.ctx.data_mut(|d| d.remove::<egui::Pos2>(tip_shut_id()));
                }
                return Ok(());
            }
            if shut {
                return Ok(());
            }
            p.tip_open = true;
            let (this, component, page, from) = (p.this, component.clone(), page.clone(), p.from);
            let (at, window) = (r.rect.right_bottom(), *window);
            p.asks.push(Box::new(move |s: &mut AppState| {
                s.open_form_tip(
                    from,
                    this,
                    component.as_deref(),
                    &page,
                    [at.x, at.y],
                    window,
                )
            }));
        }
        Some(cfm::Tooltip::Page { .. }) => {}
    }
    Ok(())
}

/// An `open` (ECU-032): a link, button or double-click label opening its page, or its dialog,
/// after its commands; Alt and its mnemonic open it too.
fn open(ui: &mut egui::Ui, p: &mut Page, o: &cfm::Open, ro: bool) -> Result<(), String> {
    let mut caption = match &o.text {
        Some(t) => cfm::text_attr(&p.scope(), t)?,
        None => String::new(),
    };
    if !o.content.is_empty() {
        if !caption.is_empty() {
            caption.push(' ');
        }
        caption.push_str(&o.content);
    }
    if caption.is_empty() {
        caption = cfm::text_attr(&p.scope(), &o.reference)?;
    }
    let enabled = !cfm::readonly(&p.scope(), o.readonly.as_deref(), ro)?;
    let (text, key) = mnemonic_caption(ui, p, &caption, &o.look)?;
    let press = match o.kind {
        cfm::OpenKind::Link => Press::Link,
        cfm::OpenKind::Button => Press::Button,
        cfm::OpenKind::DoubleClick => Press::Text,
    };
    let before = icon(ui, p, o.img.as_deref())?;
    let r = pressable(ui, press, text, before, &o.look, enabled);
    let activated = match o.kind {
        cfm::OpenKind::DoubleClick => r.double_clicked(),
        _ => r.clicked(),
    } || (enabled && mnemonic_pressed(ui, key));
    show_tooltip(p, &r, o.tooltip.as_ref())?;
    if activated {
        let (this, vars, o, from) = (p.this, p.vars.clone(), o.clone(), p.from);
        p.asks.push(Box::new(move |s: &mut AppState| {
            s.form_open(from, this, &vars, &o)
        }));
    }
    Ok(())
}

/// A `mailto` (ECU-037): a link or button opening a new mail with its fields filled in.
fn mailto(ui: &mut egui::Ui, p: &mut Page, m: &cfm::Mailto, ro: bool) -> Result<(), String> {
    let s = p.scope();
    let field = |f: &Option<String>| -> Result<String, String> {
        match f {
            Some(t) => cfm::text_attr(&s, t),
            None => Ok(String::new()),
        }
    };
    let (to, cc, bcc, subject, body) = (
        field(&m.to)?,
        field(&m.cc)?,
        field(&m.bcc)?,
        field(&m.subject)?,
        field(&m.body)?,
    );
    let mut caption = field(&m.text)?;
    if caption.is_empty() {
        caption.clone_from(&to);
    }
    let enabled = !cfm::readonly(&s, m.readonly.as_deref(), ro)?;
    let (text, key) = mnemonic_caption(ui, p, &caption, &m.look)?;
    let press = if m.button { Press::Button } else { Press::Link };
    let before = icon(ui, p, m.img.as_deref())?;
    let r = pressable(ui, press, text, before, &m.look, enabled);
    show_tooltip(p, &r, m.tooltip.as_ref())?;
    if r.clicked() || (enabled && mnemonic_pressed(ui, key)) {
        let url = cfm::mailto_url(&to, &cc, &bcc, &subject, &body.replace("\\n", "\n"));
        p.asks.push(Box::new(move |s: &mut AppState| {
            s.launch = Some(url);
            Ok(())
        }));
    }
    Ok(())
}

/// The modal dialog an `open` showed (ECU-034): its page, then its buttons; Esc cancels.
fn form_dialog(ui: &mut egui::Ui, p: &mut Page, d: &OpenDialog) {
    let i = p.i;
    let form = match page(p.doc, d.instance, d.key) {
        Ok(f) => f,
        Err(e) => {
            error(ui, &e);
            return;
        }
    };
    let mut pressed = None;
    let id = egui::Id::unique(("config_form_dialog", d.instance, d.key));
    crate::help::name_dialog(ui.ctx(), id, "config_form_dialog");
    let modal = egui::Modal::new(id).show(ui.ctx(), |ui| {
        ui.heading(&d.title);
        ui.separator();
        let saved = (p.this, p.class, p.vars.clone());
        p.this = d.instance;
        p.class = form.class;
        p.vars = d.vars.clone();
        match cfm::readonly(&p.scope(), form.readonly.as_deref(), false) {
            Ok(ro) => sized(ui, &d.size, |ui| {
                limited(ui, &d.size, "dialog", |ui| {
                    elements(ui, p, &form.children, ro, "dialog")
                })
            }),
            Err(e) => error(ui, &e),
        }
        (p.this, p.class, p.vars) = saved;
        ui.separator();
        ui.horizontal(|ui| {
            for b in &d.buttons {
                let label = match b {
                    Button::Yes => i.tr("Yes"),
                    Button::No => i.tr("No"),
                    Button::Ok => i.tr("OK"),
                    Button::Cancel => i.tr("Cancel"),
                };
                if ui.button(label).clicked() {
                    pressed = Some(*b);
                }
            }
        });
    });
    if pressed.is_none() && modal.should_close() {
        pressed = Some(Button::Cancel);
    }
    if let Some(b) = pressed {
        p.asks
            .push(Box::new(move |s: &mut AppState| s.press_form_dialog(b)));
    }
}

/// The window of a page tooltip (ECU-038): the page, fully usable; closing it keeps what was
/// changed in it, Esc undoes that.
fn form_tip(ui: &mut egui::Ui, p: &mut Page, t: &TipWindow) {
    let form = match page(p.doc, t.instance, t.key) {
        Ok(f) => f,
        Err(e) => {
            error(ui, &e);
            return;
        }
    };
    let title = {
        let s = Scope {
            doc: p.doc,
            this: t.instance,
            vars: &p.vars,
        };
        cfm::text_attr(&s, &form.title).unwrap_or_else(|_| form.title.clone())
    };
    let i = p.i;
    let id = egui::Id::unique(("config_form_tip", t.instance, t.key));
    crate::help::name_dialog(ui.ctx(), id, "config_form_tip");
    let mut open = true;
    let mut now = t.clone();
    let unit = look::character(ui);
    let (width, height) = (t.frame.size.width, t.frame.size.height);
    let mut window = egui::Window::new(title)
        .id(id)
        .open(&mut open)
        .collapsible(false)
        .movable(t.frame.movable)
        .resizable(t.frame.resizable)
        .default_pos(egui::pos2(t.at[0], t.at[1]))
        .default_size([width.of(320.0, unit.x), height.of(120.0, unit.y)])
        .min_size([
            width.min.map_or(0.0, |l| l.px(unit.x)),
            height.min.map_or(0.0, |l| l.px(unit.y)),
        ])
        .max_size([
            width.max.map_or(f32::INFINITY, |l| l.px(unit.x)),
            height.max.map_or(f32::INFINITY, |l| l.px(unit.y)),
        ]);
    // The menu's Move and Resize: the window follows the pointer until a click.
    let pointer = ui.input(|i| i.pointer.latest_pos());
    if let Some(at) = pointer {
        match t.following {
            Some(Follow::Position) => {
                now.at = [at.x, at.y];
                window = window.current_pos(at);
            }
            Some(Follow::Size) => {
                now.size = Some([
                    width.of(at.x - t.at[0], unit.x).max(80.0),
                    height.of(at.y - t.at[1], unit.y).max(40.0),
                ]);
            }
            None => {}
        }
    }
    if let Some(size) = now.size {
        window = window.fixed_size(size);
    }
    let shown = window.show(ui.ctx(), |ui| {
        if t.frame.menu && (t.frame.movable || t.frame.resizable) {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                ui.menu_button(i.tr("Window"), |ui| {
                    if t.frame.movable && ui.button(i.tr("Move")).clicked() {
                        now.following = Some(Follow::Position);
                        ui.close();
                    }
                    if t.frame.resizable && ui.button(i.tr("Resize")).clicked() {
                        now.following = Some(Follow::Size);
                        ui.close();
                    }
                });
            });
        }
        let saved = (p.this, p.class);
        p.this = t.instance;
        p.class = form.class;
        match cfm::readonly(&p.scope(), form.readonly.as_deref(), false) {
            // The window is as high as asked for, not as its content.
            Ok(ro) => {
                egui::ScrollArea::vertical()
                    .auto_shrink([false, !height.is_set() && now.size.is_none()])
                    .min_scrolled_height(0.0)
                    .show(ui, |ui| elements(ui, p, &form.children, ro, "tip"));
            }
            Err(e) => error(ui, &e),
        }
        (p.this, p.class) = saved;
    });
    let (escape, pressed) =
        ui.input(|i| (i.key_pressed(egui::Key::Escape), i.pointer.any_pressed()));
    if t.following.is_some() && pressed {
        now.following = None;
    } else if let (true, Some(at), Some(shown)) = (pressed, pointer, &shown) {
        // A click on the page beside the window accepts what was changed and closes it, so
        // that Esc never undoes a step made elsewhere.
        let layer = ui.ctx().layer_id_at(at);
        if layer.is_none_or(|l| l.order == egui::Order::Background) {
            open = false;
        }
        now.at = shown.response.rect.min.into();
    }
    if escape || !open {
        if let Some(at) = pointer {
            ui.data_mut(|d| d.insert_temp(tip_shut_id(), at));
        }
        p.asks
            .push(Box::new(move |s: &mut AppState| s.close_form_tip(escape)));
    } else if now != *t {
        p.asks.push(Box::new(move |s: &mut AppState| {
            s.workbench()?.forms.tip = Some(now);
            Ok(())
        }));
    }
}

/// A tabbed pane (ECU-007): its tabs (a loop's one per item, its variable bound), titles
/// evaluated once, the chosen tab's content; choosing another tab runs its onEnter events.
fn tabbed_pane(
    ui: &mut egui::Ui,
    p: &mut Page,
    tabs: &[Tabs],
    ro: bool,
    path: &str,
) -> Result<(), String> {
    // Every tab with the variables it is built with.
    let mut built: Vec<(&cfm::Tab, BTreeMap<String, Datum>)> = Vec::new();
    for t in tabs {
        match t {
            Tabs::Static(tab) => built.push((tab, p.vars.clone())),
            Tabs::Loop {
                receiver,
                variable,
                tabs,
            } => {
                for item in p.scope().list(receiver)? {
                    let mut vars = p.vars.clone();
                    if let Some(v) = variable {
                        vars.insert(v.clone(), item.clone());
                    }
                    for tab in tabs {
                        built.push((tab, vars.clone()));
                    }
                }
            }
        }
    }
    if built.is_empty() {
        return Ok(());
    }
    let mut titles = Vec::new();
    for (k, (tab, vars)) in built.iter().enumerate() {
        let outer = std::mem::replace(&mut p.vars, vars.clone());
        let t = p.kept_text(&format!("{path}.tab{k}"), true, |s| {
            cfm::text_attr(s, &tab.title)
        });
        p.vars = outer;
        titles.push(t?);
    }
    let chosen = p.tabs.get(path).copied().unwrap_or(0).min(built.len() - 1);
    let mut now = chosen;
    ui.horizontal(|ui| {
        for (k, t) in titles.iter().enumerate() {
            if ui.selectable_label(k == chosen, t).clicked() {
                now = k;
            }
        }
    });
    if now != chosen {
        p.tabs.insert(path.to_string(), now);
        let (this, events) = (p.this, built[now].0.on_enter.clone());
        let vars = built[now].1.clone();
        if !events.is_empty() {
            p.asks.push(Box::new(move |s: &mut AppState| {
                s.run_form_events(this, &events, &vars)
            }));
        }
    }
    let (tab, vars) = &built[now];
    let outer = std::mem::replace(&mut p.vars, vars.clone());
    let r = cfm::readonly(&p.scope(), tab.readonly.as_deref(), ro);
    let tab_path = format!("{path}.t{now}");
    ui.group(|ui| match r {
        Ok(ro) => elements(ui, p, &tab.children, ro, &tab_path),
        Err(e) => error(ui, &e),
    });
    p.vars = outer;
    Ok(())
}

/// A label (ECU-013): aligned, wrapped where `style` says, scrolled where it says; with a
/// link, Alt+click follows it and a plain click does nothing.
#[allow(clippy::too_many_arguments)]
fn label(
    ui: &mut egui::Ui,
    p: &mut Page,
    text: &str,
    style: Option<&str>,
    link: Option<&str>,
    clickable: bool,
    look: &Look,
    path: &str,
) -> Result<egui::Response, String> {
    let style = style.unwrap_or("left").to_ascii_lowercase();
    let words: Vec<&str> = style.split_whitespace().collect();
    let has = |w: &str| words.contains(&w);
    let rich = styled(p, text, look)?;
    let mut l = egui::Label::new(rich);
    // A label of limited width cuts its text off unless it wraps.
    let limit = look.size.width;
    l = if has("wrap") {
        l.wrap_mode(egui::TextWrapMode::Wrap)
    } else if limit.size.is_some() || limit.max.is_some() {
        l.wrap_mode(egui::TextWrapMode::Truncate)
    } else {
        l.wrap_mode(egui::TextWrapMode::Extend)
    };
    if link.is_some() || clickable {
        l = l.sense(egui::Sense::click());
    }
    let align = if has("center") {
        Some(egui::Align::Center)
    } else if has("right") {
        Some(egui::Align::Max)
    } else {
        None
    };
    let show = |ui: &mut egui::Ui| match align {
        Some(a) => {
            ui.with_layout(egui::Layout::top_down(a), |ui| ui.add(l))
                .inner
        }
        None => ui.add(l),
    };
    let scrolls = has("vertical") || has("horizontal");
    let r = sized(ui, &look.size, |ui| {
        if !scrolls {
            return show(ui);
        }
        let mut s = egui::ScrollArea::new([has("horizontal"), has("vertical")])
            .id_salt(("config_form_label", path));
        if !look.size.height.is_set() {
            s = s.max_height(120.0);
        }
        if has("horizontal") && !limit.is_set() {
            s = s.max_width(ui.available_width().min(400.0));
        }
        s.show(ui, show).inner
    });
    if let Some(link) = link {
        alt_link(ui, p, &r, link)?;
    }
    Ok(r)
}

/// ECU-013: Alt+click on `r` goes to what formula `link` gives (a component, or the
/// component of a parameter); a plain click does nothing.
fn alt_link(ui: &egui::Ui, p: &mut Page, r: &egui::Response, link: &str) -> Result<(), String> {
    if !(r.clicked() && ui.input(|i| i.modifiers.alt)) {
        return Ok(());
    }
    let target = match cf::receiver(p.doc, p.this, &p.vars, link) {
        Ok((c, _)) => c,
        Err(_) => match p.scope().eval(link)? {
            Datum::Component(c) => c,
            other => {
                return Err(format!(
                    "A link goes to a component or a parameter, not a {}",
                    cf::type_name(&other)
                ));
            }
        },
    };
    p.asks.push(Box::new(move |s: &mut AppState| {
        s.workbench()?.selected = Some(target);
        Ok(())
    }));
    Ok(())
}

/// A progress bar (ECU-017) of the progress the running action last reported.
fn progress_bar(
    ui: &mut egui::Ui,
    p: &mut Page,
    kind: cfm::ProgressKind,
    look: &Look,
) -> Result<(), String> {
    let v = p.progress.clamp(0.0, 1.0);
    let percent = format!("{:.0}%", v * 100.0);
    let unit = look::character(ui);
    let mut bar = egui::ProgressBar::new(v).desired_width(look.size.width.of(200.0, unit.x));
    if look.size.height.is_set() {
        bar = bar.desired_height(look.size.height.of(ui.spacing().interact_size.y, unit.y));
    }
    if let Some(c) = look.fcolor.as_deref() {
        bar = bar.fill(color32(c)?);
    }
    // The foreground colour is the bar's; its text takes it only when it stands alone.
    let text = styled(
        p,
        &percent,
        &Look {
            fcolor: look
                .fcolor
                .clone()
                .filter(|_| kind == cfm::ProgressKind::Text),
            bcolor: look
                .bcolor
                .clone()
                .filter(|_| kind == cfm::ProgressKind::Text),
            ..look.clone()
        },
    )?;
    let behind = look.bcolor.as_deref().map(color32).transpose()?;
    ui.scope(|ui| {
        if let Some(c) = behind {
            ui.visuals_mut().extreme_bg_color = c;
        }
        match kind {
            cfm::ProgressKind::Both => ui.add(bar.text(text)),
            cfm::ProgressKind::Graphic => ui.add(bar),
            cfm::ProgressKind::Text => ui.label(text),
        }
    });
    Ok(())
}

/// What an input reads and writes (ECU-014): a parameter of a component, or with `key` a
/// field of the receiver object (a parameter, its name or its comment), written into `write`.
#[derive(Debug, Clone)]
struct Field {
    component: ObjectId,
    read: FieldKind,
    write: FieldKind,
}

#[derive(Debug, Clone, PartialEq)]
enum FieldKind {
    Parameter(String),
    Name,
    Comment,
}

impl FieldKind {
    fn of(name: &str) -> FieldKind {
        match name.trim() {
            "name" => FieldKind::Name,
            "comment" => FieldKind::Comment,
            n => FieldKind::Parameter(n.to_string()),
        }
    }
}

impl Field {
    fn read(&self, doc: &Document) -> Result<Datum, String> {
        let o = doc.get(self.component).ok_or("The component is gone")?;
        Ok(match &self.read {
            FieldKind::Parameter(n) => cc::value(doc, self.component, n)?,
            FieldKind::Name => Datum::Str(seized_core::config_model::name(o).to_string()),
            FieldKind::Comment => {
                Datum::Str(o.text(seized_core::config_model::COMMENT_KEY).to_string())
            }
        })
    }

    fn label(&self) -> String {
        match &self.read {
            FieldKind::Parameter(n) => n.clone(),
            FieldKind::Name => "name".into(),
            FieldKind::Comment => "comment".into(),
        }
    }

    /// The parameter written, if the field is one (for its type and selection values).
    fn parameter(&self) -> Option<&str> {
        match &self.write {
            FieldKind::Parameter(n) => Some(n),
            _ => None,
        }
    }

    /// The edits key of the field.
    fn key(&self) -> (ObjectId, String) {
        (self.component, self.label())
    }

    /// Writes value `d` (as text for a typed value).
    fn writer(&self, d: Datum, typed: bool) -> Ask {
        let (component, write) = (self.component, self.write.clone());
        Box::new(move |s: &mut AppState| match write {
            FieldKind::Parameter(n) if typed => {
                let text = match &d {
                    Datum::Str(t) => t.clone(),
                    other => seized_core::config_discipline::text_of(
                        s.config_doc().ok_or("Choose a model file")?,
                        other,
                    ),
                };
                s.write_form_value(component, &n, &text)
            }
            FieldKind::Parameter(n) => s.write_form_datum(component, &n, &d),
            FieldKind::Comment => {
                let text = match d {
                    Datum::Str(t) => t,
                    other => format!("{other:?}"),
                };
                s.config_commit(
                    "Comment",
                    vec![seized_core::command::Change::set(
                        component,
                        seized_core::config_model::COMMENT_KEY,
                        seized_core::value::Value::Text(text),
                    )],
                )
            }
            FieldKind::Name => Err("A component's name is not written from a form".into()),
        })
    }
}

/// The field an input binds (ECU-014): its `receiver`'s parameter, or with `key` the field of
/// the object the receiver gives.
fn field(
    p: &Page,
    receiver: &str,
    key: Option<&str>,
    write: Option<&str>,
) -> Result<Field, String> {
    match key {
        None => {
            let (component, name) = cf::receiver(p.doc, p.this, &p.vars, receiver)?;
            let k = FieldKind::Parameter(name);
            Ok(Field {
                component,
                read: k.clone(),
                write: write.map_or(k, FieldKind::of),
            })
        }
        Some(key) => {
            let component = match p.scope().eval(receiver)? {
                Datum::Component(c) => c,
                other => {
                    return Err(format!(
                        "An input with a key reads a component, not a {}",
                        cf::type_name(&other)
                    ));
                }
            };
            Ok(Field {
                component,
                read: FieldKind::of(key),
                write: FieldKind::of(write.unwrap_or(key)),
            })
        }
    }
}

/// Typed `text` of a field: written on Enter or focus loss when it changed and passes its
/// validators (ECU-041), else kept as typed (and shown red).
#[allow(clippy::too_many_arguments)]
fn commit_typed(
    ui: &egui::Ui,
    p: &mut Page,
    r: &egui::Response,
    f: &Field,
    key: (ObjectId, String),
    text: String,
    shown: &str,
    validators: &cfm::Validators,
) -> Result<(), String> {
    let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
    if (r.lost_focus() || enter) && text != shown {
        if cfm::validate(&p.scope(), validators, &text)?.is_none() {
            p.asks.push(f.writer(Datum::Str(text), true));
        } else {
            p.typed.push((key, text));
        }
    } else if r.changed() {
        p.typed.push((key, text));
    }
    Ok(())
}

/// The size, font and colours of a field that is typed into.
struct Dress {
    width: Option<f32>,
    font: Option<egui::FontId>,
    fill: Option<egui::Color32>,
    ink: Option<egui::Color32>,
}

impl Dress {
    /// `edit` dressed; `mark`, the colour of a failed check or a value outside its list, wins
    /// over the element's own colours.
    fn on<'t>(
        &self,
        mut edit: egui::TextEdit<'t>,
        mark: Option<egui::Color32>,
    ) -> egui::TextEdit<'t> {
        if let Some(w) = self.width {
            edit = edit.desired_width(w).clip_text(true);
        }
        if let Some(f) = &self.font {
            edit = edit.font(f.clone());
        }
        match mark {
            Some(c) => edit.background_color(c).text_color(egui::Color32::BLACK),
            None => {
                if let Some(c) = self.fill {
                    edit = edit.background_color(c);
                }
                edit.text_color_opt(self.ink)
            }
        }
    }
}

/// What an input element asks for.
struct InputSpec<'a> {
    kind: InputKind,
    values: Option<&'a str>,
    editable: bool,
    autoselect: bool,
    style: Option<&'a str>,
    text: Option<&'a str>,
    img: Option<&'a str>,
    visible_items: Option<u32>,
    ro: bool,
    label: &'a str,
    look: &'a Look,
    validators: &'a cfm::Validators,
}

/// The choices of a combo or radio group (ECU-015): its `values`, else the selection values
/// of its parameter.
fn input_choices(p: &Page, spec: &InputSpec, f: &Field) -> Result<Vec<(String, Datum)>, String> {
    if let Some(v) = spec.values {
        return cfm::choices(&p.scope(), v);
    }
    let doc = p.doc;
    let Some(name) = f.parameter() else {
        return Err("A combo or radio group on a name or comment needs values".into());
    };
    let param = doc
        .get(f.component)
        .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
        .and_then(|c| {
            cc::parameters(doc, c)
                .into_iter()
                .find(|q| seized_core::config_model::name(q) == name)
        })
        .ok_or("The input's parameter is gone")?;
    let list: Vec<(String, Datum)> = seized_core::config_param_def::selection(doc, param)
        .into_iter()
        .map(|d| (seized_core::config_discipline::text_of(doc, &d), d))
        .collect();
    if list.is_empty() {
        return Err(
            "A combo or radio group needs values or a parameter with selection values".into(),
        );
    }
    Ok(list)
}

/// Typed `text` with what a parameter of type `ty` cannot hold left out (ECU-014: integers
/// take digits and a leading sign, reals a decimal point, an exponent and its sign too).
fn numeric_only(ty: &str, text: &str) -> String {
    match ty {
        "Integer" => text
            .chars()
            .enumerate()
            .filter(|(k, c)| c.is_ascii_digit() || (*k == 0 && (*c == '-' || *c == '+')))
            .map(|(_, c)| c)
            .collect(),
        "Real" => text
            .chars()
            .filter(|c| c.is_ascii_digit() || matches!(c, '-' | '+' | '.' | 'e' | 'E'))
            .collect(),
        _ => text.to_string(),
    }
}

/// Draws one input (ECU-014 to ECU-016); the response of its main widget, for its link.
fn input(
    ui: &mut egui::Ui,
    p: &mut Page,
    spec: &InputSpec,
    f: &Field,
    value: Datum,
) -> Result<Option<egui::Response>, String> {
    let doc = p.doc;
    let shown = seized_core::config_discipline::text_of(doc, &value);
    let ro = spec.ro;
    let key = f.key();
    let ty = f
        .parameter()
        .and_then(|n| {
            doc.get(f.component)
                .and_then(|o| cc::class_named(doc, o.text(cc::OF_KEY)))
                .and_then(|c| {
                    cc::parameters(doc, c)
                        .into_iter()
                        .find(|q| seized_core::config_model::name(q) == n)
                })
                .map(|q| cc::param_type(doc, q))
        })
        .unwrap_or_default();
    let fill = spec.look.bcolor.as_deref().map(color32).transpose()?;
    let ink = spec.look.fcolor.as_deref().map(color32).transpose()?;
    let font = look::field_font(ui, p, spec.look)?;
    // ECU-014: a value typed into an editable list and not in it is marked wherever it shows.
    let unlisted = p.unlisted.contains(&key).then_some(p.warning);
    let unit = look::character(ui);
    let size = spec.look.size;
    let width = size.width.of(ui.spacing().text_edit_width, unit.x);
    let words: Vec<&str> = spec.style.unwrap_or_default().split_whitespace().collect();
    let has = |w: &str| words.contains(&w);
    let dress = Dress {
        width: size.width.is_set().then_some(width),
        font: font.clone(),
        fill,
        ink,
    };
    Ok(Some(match spec.kind {
        InputKind::Text | InputKind::Password => {
            let mut text = p.edits.get(&key).cloned().unwrap_or(shown.clone());
            // ECU-042, ECU-043: an entry failing a check is red, its message on hover.
            let failed = cfm::validate(&p.scope(), spec.validators, &text)?;
            let mark = failed.is_some().then_some(p.invalid).or(unlisted);
            let multi = ["multi", "vertical", "wrap", "horizontal"]
                .into_iter()
                .any(has);
            let align = if has("center") {
                egui::Align::Center
            } else if has("right") {
                egui::Align::Max
            } else {
                egui::Align::Min
            };
            // With a horizontal scroll bar, lines break only where they are broken.
            let mut unwrapped = |ui: &egui::Ui, text: &dyn egui::TextBuffer, _: f32| {
                let font = font
                    .clone()
                    .unwrap_or_else(|| egui::TextStyle::Body.resolve(ui.style()));
                let colour = ink.unwrap_or(ui.visuals().text_color());
                ui.fonts_mut(|f| f.layout_no_wrap(text.as_str().to_string(), font, colour))
            };
            let height = size
                .height
                .is_set()
                .then(|| size.height.of(ui.spacing().interact_size.y, unit.y));
            let mut edit = if multi {
                let edit = crate::widgets::multiline(&mut text);
                match height {
                    Some(h) => edit.desired_rows((h / unit.y).round().max(1.0) as usize),
                    None => edit,
                }
            } else {
                egui::TextEdit::singleline(&mut text)
                    .min_size(egui::vec2(0.0, height.unwrap_or(0.0)))
            };
            if spec.kind == InputKind::Password {
                edit = edit.password(true);
            }
            if has("horizontal") {
                edit = edit.layouter(&mut unwrapped);
            }
            let edit = dress
                .on(edit, mark)
                .align(egui::Align2([align, egui::Align::Min]));
            let mut r = if has("vertical") || has("horizontal") {
                let mut area = egui::ScrollArea::new([has("horizontal"), has("vertical")])
                    .id_salt(("config_form_input", f.component, f.label()))
                    .max_height(height.unwrap_or(unit.y * 6.0));
                if has("horizontal") {
                    area = area.max_width(width);
                }
                area.show(ui, |ui| ui.add_enabled(!ro, edit)).inner
            } else {
                ui.add_enabled(!ro, edit)
            };
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, spec.label));
            if let Some(m) = failed {
                r = r.on_hover_text(m);
            }
            // ECU-014: a number field takes only what a number can hold; ECU-044: the key
            // validator drops the characters it does not take.
            if r.changed() {
                text = cfm::key_filter(spec.validators, &numeric_only(&ty, &text))?;
            }
            commit_typed(ui, p, &r, f, key, text, &shown, spec.validators)?;
            r
        }
        InputKind::Check | InputKind::Toggle => {
            let mut on = matches!(value, Datum::Bool(true)) || shown == "true";
            let r = if spec.kind == InputKind::Check {
                let label = styled(p, spec.label, spec.look)?;
                sized(ui, &size, |ui| {
                    ui.add_enabled(!ro, egui::Checkbox::new(&mut on, label))
                })
            } else {
                // ECU-015: a latching button, pressed while true.
                let caption = match spec.text {
                    Some(t) => cfm::text_attr(&p.scope(), t)?,
                    None if spec.img.is_some() => String::new(),
                    None => spec.label.to_string(),
                };
                let caption = styled(p, &caption, spec.look)?;
                let before = icon(ui, p, spec.img)?;
                let r = pressable(ui, Press::Latched(on), caption, before, spec.look, !ro);
                r.widget_info(|| {
                    egui::WidgetInfo::selected(egui::Role::Button, true, on, spec.label)
                });
                if r.clicked() {
                    on = !on;
                }
                r
            };
            if r.changed() || (spec.kind == InputKind::Toggle && r.clicked()) {
                p.asks.push(f.writer(Datum::Bool(on), false));
            }
            r
        }
        InputKind::Combo => {
            let choices = input_choices(p, spec, f)?;
            // ECU-016: a value outside the list shows as nothing in a list that cannot take it.
            let current = choices
                .iter()
                .find(|(_, s)| *s == value)
                .map(|(d, _)| d.clone());
            // ECU-014: the only value of a list nobody can type into, chosen at once.
            if spec.autoselect
                && !spec.editable
                && choices.len() == 1
                && value == Datum::Null
                && !ro
            {
                p.asks.push(f.writer(choices[0].1.clone(), false));
            }
            if spec.editable {
                // A text field with the list beside it; a typed value outside it is marked.
                let mut text = p.edits.get(&key).cloned().unwrap_or(shown.clone());
                let outside = !text.is_empty()
                    && !choices
                        .iter()
                        .any(|(_, s)| seized_core::config_discipline::text_of(doc, s) == text);
                let failed = cfm::validate(&p.scope(), spec.validators, &text)?;
                if outside {
                    p.unlisted_now.insert(key.clone());
                }
                let mark = if failed.is_some() {
                    Some(p.invalid)
                } else {
                    outside.then_some(p.warning)
                };
                let edit = dress.on(egui::TextEdit::singleline(&mut text), mark);
                let r = ui
                    .horizontal(|ui| {
                        let r = ui.add_enabled(!ro, edit);
                        r.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::TextInput, true, spec.label)
                        });
                        let mut chosen = None;
                        ui.add_enabled_ui(!ro, |ui| {
                            ui.menu_button(p.i.tr("Values"), |ui| {
                                let rows = spec.visible_items.unwrap_or(LIST_ROWS);
                                egui::ScrollArea::vertical()
                                    .max_height(list_height(ui, rows))
                                    .show(ui, |ui| {
                                        for (d, s) in &choices {
                                            if ui.button(d).clicked() {
                                                chosen = Some(s.clone());
                                                ui.close();
                                            }
                                        }
                                    });
                            });
                        });
                        (r, chosen)
                    })
                    .inner;
                let (mut r, chosen) = r;
                if let Some(m) = failed {
                    r = r.on_hover_text(m);
                }
                if let Some(s) = chosen {
                    p.asks.push(f.writer(s, false));
                } else {
                    if r.changed() {
                        text = cfm::key_filter(spec.validators, &text)?;
                    }
                    commit_typed(ui, p, &r, f, key, text, &shown, spec.validators)?;
                }
                r
            } else {
                let mut chosen = None;
                let shown_now = current.clone().unwrap_or_default();
                let mut selected = styled(p, &shown_now, spec.look)?;
                if spec.autoselect && choices.len() == 1 && current.is_some() {
                    selected = selected.italics();
                }
                let r = ui
                    .add_enabled_ui(!ro, |ui| {
                        if let Some(c) = fill {
                            let v = &mut ui.visuals_mut().widgets;
                            for w in [&mut v.inactive, &mut v.hovered, &mut v.active, &mut v.open] {
                                w.weak_bg_fill = c;
                            }
                        }
                        let mut combo = egui::ComboBox::from_id_salt((
                            "config_form_combo",
                            f.component,
                            f.label(),
                        ))
                        .selected_text(selected)
                        .height(list_height(ui, spec.visible_items.unwrap_or(LIST_ROWS)));
                        if size.width.is_set() {
                            combo = combo
                                .width(size.width.of(ui.spacing().combo_width, unit.x))
                                .truncate();
                        }
                        combo
                            .show_ui(ui, |ui| {
                                for (d, s) in &choices {
                                    if ui.selectable_label(*s == value, d).clicked() {
                                        chosen = Some(s.clone());
                                    }
                                }
                            })
                            .response
                    })
                    .inner;
                r.widget_info(|| {
                    let mut w = egui::WidgetInfo::labeled(egui::Role::ComboBox, true, spec.label);
                    w.current_text_value = Some(shown_now.clone());
                    w
                });
                if let Some(s) = chosen.filter(|s| *s != value) {
                    p.asks.push(f.writer(s, false));
                }
                r
            }
        }
        InputKind::Radio => {
            let choices = input_choices(p, spec, f)?;
            let vertical = has("vertical");
            let mut buttons = Vec::new();
            for (d, s) in &choices {
                buttons.push((styled(p, d, spec.look)?, s));
            }
            let mut chosen = None;
            let draw = |ui: &mut egui::Ui| {
                for (d, s) in buttons {
                    // ECU-016: no button is marked for a value outside the list.
                    let r = ui.add_enabled(!ro, egui::RadioButton::new(*s == value, d));
                    if r.clicked() {
                        chosen = Some(s.clone());
                    }
                }
            };
            let r = sized(ui, &size, |ui| {
                if vertical {
                    ui.vertical(draw).response
                } else {
                    ui.horizontal(draw).response
                }
            });
            if let Some(s) = chosen.filter(|s| *s != value) {
                p.asks.push(f.writer(s, false));
            }
            r
        }
    }))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    const FORM: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <form id="main" title="Main">
    <line>
      <label>Place</label>
      <input id="Place input" receiver="parameter('Place')"/>
    </line>
    <label text="'Shown: ' + $Place"/>
    <action name="config.set_value" type="button" readonly="true"
            arguments="this, 'Place', 'Locked'">Locked</action>
    <action name="config.set_value" type="button"
            arguments="this, 'Place', 'Hall ' + $Place">Prefix</action>
    <action name="config.save" type="button">Save model</action>
  </form>
  <form id="hidden" title="Hidden" visible="false"/>
</uis>"#;

    /// A model with class L.Motor (parameter Place, the form UI above) and instance P.M1.
    pub(crate) fn model(s: &mut AppState, dir: &std::path::Path) -> ObjectId {
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&dir.join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into()])
            .unwrap();
        let motor = s.new_config_class(l, "Motor", cc::MECHATRONIC).unwrap();
        s.open_config_editor(motor).unwrap();
        {
            let d = s.config_draft(motor).unwrap();
            d.parameters
                .push(crate::config_workbench_ui::ParameterDraft::new(
                    "Place", "String", "",
                ));
            d.form_ui = FORM.into();
        }
        s.save_config_editor(motor).unwrap();
        s.close_config_editor(motor);
        s.config_workbench
            .as_mut()
            .unwrap()
            .model
            .as_mut()
            .unwrap()
            .session
            .commit("top level", cc::set_levels(motor, &[], true))
            .unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let m1 = s.drop_config_class(root, "L.Motor").unwrap();
        s.save_model().unwrap();
        m1
    }

    fn place(s: &AppState, m1: ObjectId) -> Datum {
        cc::value(s.config_doc().unwrap(), m1, "Place").unwrap()
    }

    #[test]
    fn a_form_page_renders_writes_runs_and_saves() {
        // ECC-024 AC, ECU-039 AC, ECU-025 AC, ECU-045 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let doc = s.config_doc().unwrap();
        let titles: Vec<String> = listed(doc, m1)
            .unwrap()
            .into_iter()
            .map(|f| f.title)
            .collect();
        assert_eq!(titles, ["Main"], "the hidden page is not listed");
        s.open_config_form(m1, "main").unwrap();
        let key = cfm::page_key("main");
        assert!(dock::contains(&s.dock, Tab::ConfigForm(m1, key)));
        assert!(s.open_config_form(m1, "nope").is_err());

        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(700.0, 500.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| show(s, ui, m1, key),
                s,
            );
        h.run();
        // The input writes through parameter('Place'); the label reading $Place agrees.
        h.get_by_role_and_label(egui::Role::TextInput, "Place input")
            .focus();
        h.run();
        h.get_by_role_and_label(egui::Role::TextInput, "Place input")
            .type_text("Hall");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        h.run();
        assert_eq!(place(h.state(), m1), Datum::Str("Hall".into()));
        assert!(h.query_by_label("Shown: Hall").is_some());
        assert!(h.state_mut().config_model_dirty(), "edited, not saved");
        assert!(title(h.state_mut(), m1, key).unwrap().ends_with('*'));
        // A read-only action is disabled; the enabled one runs its command with its list.
        assert!(h.get_by_label("Locked").accesskit_node().is_disabled());
        h.get_by_label("Locked").click();
        h.run();
        assert_eq!(place(h.state(), m1), Datum::Str("Hall".into()));
        h.get_by_label("Prefix").click();
        h.run();
        assert_eq!(place(h.state(), m1), Datum::Str("Hall Hall".into()));
        // The form's save button writes the unit of work and clears the modified mark.
        h.get_by_label("Save model").click();
        h.run();
        assert!(!h.state_mut().config_model_dirty());
        assert!(!title(h.state_mut(), m1, key).unwrap().ends_with('*'));
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }

    #[test]
    fn an_arrow_opens_the_definition_and_the_xml_editor_assists() {
        // ECU-004 AC: with the arrows shown, a label's arrow opens the source at that tag.
        // ECC-029 AC: `<` then Ctrl+Space lists only the tags valid there. ECU-001 AC: the
        // built-in editor reports a col directly under table, and will not save it.
        use crate::config_form_source_ui as src;
        use seized_io::config_form_schema::Assist;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let motor = cc::class_named(s.config_doc().unwrap(), "L.Motor")
            .unwrap()
            .id;
        let key = cfm::page_key("main");
        s.open_config_form(m1, "main").unwrap();
        s.config_workbench
            .as_mut()
            .unwrap()
            .forms
            .edits
            .insert((m1, "Place".into()), "typed".into());
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(700.0, 500.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| show(s, ui, m1, key),
                s,
            );
        h.run();
        // F5 reads the page from the model again: typed text is dropped.
        h.key_press(egui::Key::F5);
        h.run();
        assert!(
            h.state()
                .config_workbench
                .as_ref()
                .unwrap()
                .forms
                .edits
                .is_empty()
        );
        assert!(
            h.query_by_label("Source line 5").is_none(),
            "hidden at first"
        );
        h.get_by_label("Show the source arrows").click();
        h.run();
        h.get_by_label("Source line 5").click();
        h.run();
        let s: &mut AppState = h.state_mut();
        assert!(dock::contains(&s.dock, Tab::ConfigFormSource(motor)));
        let f = s.form_source(motor).unwrap();
        assert!(
            f.text[f.cursor..].starts_with("<label>Place</label>"),
            "{}",
            &f.text[f.cursor..]
        );
        drop(h);

        let again = tmp.path().join("again");
        std::fs::create_dir_all(&again).unwrap();
        let mut s = test_state(&again);
        model(&mut s, &again);
        let motor = cc::class_named(s.config_doc().unwrap(), "L.Motor")
            .unwrap()
            .id;
        s.open_form_source(motor, None).unwrap();
        let typed = "<uis><form id='a' title='A'><table><";
        {
            let f = s.form_source(motor).unwrap();
            f.text = typed.into();
            f.cursor = typed.len();
        }
        assert_eq!(
            s.form_source_assist(motor),
            Some(src::Offer::Schema(Assist::Tags(vec![
                "colGroup", "include", "loop", "rowGroup", "td"
            ])))
        );
        s.accept_form_assist(motor, "td");
        let f = s.form_source(motor).unwrap();
        assert_eq!(f.text, "<uis><form id='a' title='A'><table><td></td>");
        assert_eq!(&f.text[f.cursor..], "</td>", "the cursor between the tags");
        f.text =
            "<uis>\n<form id='a' title='A'>\n<table>\n<col/>\n</table>\n</form>\n</uis>".into();
        let e = s.save_form_source(motor).unwrap_err();
        assert!(e.contains("line 4: col cannot be in table"), "{e}");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(700.0, 500.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| src::show(s, ui, motor),
                s,
            );
        h.run();
        assert!(h.query_by_label("Line 4: col cannot be in table").is_some());
        // The design view shows the tree; a fixed document saves into the class.
        h.get_by_label("Design").click();
        h.run();
        // Everything is done through a node's popup menu: add an attribute, type its value.
        h.get_by_label_contains("<> table").click_secondary();
        h.run();
        h.get_by_label("Add attribute").click();
        h.run();
        h.get_by_label("columns").click();
        h.run();
        h.get_by_label("Value").type_text("3");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        h.get_by_label_contains("<> col").click_secondary();
        h.run();
        h.get_by_label("Delete").click();
        h.run();
        let s: &mut AppState = h.state_mut();
        assert_eq!(
            s.form_source(motor).unwrap().text,
            "<uis>\n<form id='a' title='A'>\n<table columns=\"3\">\n</table>\n</form>\n</uis>"
        );
        // Ctrl+Space in a formula offers what may follow there.
        let f = s.form_source(motor).unwrap();
        f.text = "<uis><form id='a'><label visible=\"1 = $Pl\"/>".into();
        f.cursor = f.text.len() - 3;
        let Some(src::Offer::Formula(c)) = s.form_source_assist(motor) else {
            panic!("no completion")
        };
        assert_eq!(c.items[0].insert, "$Place");
        s.accept_form_assist(motor, "$Place");
        let f = s.form_source(motor).unwrap();
        assert_eq!(f.text, "<uis><form id='a'><label visible=\"1 = $Place\"/>");
        s.form_source(motor).unwrap().text = FORM.into();
        s.save_form_source(motor).unwrap();
        assert_eq!(
            seized_core::config_form::form_ui(s.config_doc().unwrap(), motor),
            FORM
        );
    }

    const PAGES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <form id="main" title="Main">
    <line><label>Gap label</label><gap hSizePx="100"/><input id="After gap" receiver="parameter('Place')"/></line>
    <group title="Closed" expanded="false"><label>Inside closed</label></group>
    <group title="Fixed" twistie="false"><label>Inside fixed</label></group>
    <tabbedPane>
      <tab title="One"><label>first</label></tab>
      <tab title="Two">
        <tabNotifications><onEnter>
          <performEvent name="config.set_value" arguments="this, 'Place', $Place + 'x'"/>
        </onEnter></tabNotifications>
        <label>second</label>
      </tab>
      <tab title="Three"/>
      <loop receiver="List{'S1', 'S2'}" variable="s">
        <tab title="='Station ' + s"><label text="'In ' + s"/></tab>
      </loop>
    </tabbedPane>
  </form>
  <form id="pic" title="Pictured" img="page.png"/>
  <form id="red" title="Red" bColor="255,100,100"><label>red</label></form>
  <form id="plain" title="Plain"/>
  <form id="hidden" title="Hidden" visible="false"/>
  <messageForm id="ask" title="Sure?">
    <messageIcon type="Question"/>
    <messageText text="Really?"/>
    <formButtonArea>
      <yesButton><performEvent name="config.set_value" arguments="this, 'Place', 'yes'"/></yesButton>
      <noButton/>
    </formButtonArea>
  </messageForm>
  <fileSelectionForm id="pick" title="Pick">
    <pathLocation text="imports"/>
    <fileFilters><ext name="*.csv"/><ext name="*.txt"/></fileFilters>
    <fileButtonArea><okButton><performEvent name="config.set_value" arguments="this, 'Place'"/></okButton></fileButtonArea>
  </fileSelectionForm>
  <formContentArea id="lazy" title="Lazy" lazy="true"><label text="'Lazy ' + $Place"/></formContentArea>
  <formContentArea id="eager" title="Eager"><label text="'Eager ' + $Place"/></formContentArea>
</uis>"#;

    #[test]
    fn pages_tabs_popups_and_containers() {
        // ECU-006 AC to ECU-012 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let motor = cc::class_named(s.config_doc().unwrap(), "L.Motor")
            .unwrap()
            .id;
        s.config_commit(
            "pages",
            vec![seized_core::config_form::set_form_ui(motor, PAGES)],
        )
        .unwrap();
        s.set_config_value(m1, "Place", "p").unwrap();
        // ECU-006: five forms, one hidden: four listed, one with its image, one coloured.
        let listed: Vec<Form> = listed(s.config_doc().unwrap(), m1).unwrap();
        let titles: Vec<&str> = listed.iter().map(|f| f.title.as_str()).collect();
        assert_eq!(titles, ["Main", "Pictured", "Red", "Plain"]);
        assert_eq!(listed[1].img.as_deref(), Some("page.png"));
        assert_eq!(
            color32(listed[2].bcolor.as_deref().unwrap()),
            Ok(egui::Color32::from_rgb(255, 100, 100))
        );
        // ECU-009 through a form action: the chooser starts in the folder with both masks;
        // OK gets the path last.
        let picked = tmp.path().join("imports").join("bom.csv");
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        s.picker = Box::new(crate::picker::NoPicker {
            file: Some(picked.clone()),
            asked: asked.clone(),
            ..Default::default()
        });
        s.run_form_action_with(
            m1,
            "config.open_popup",
            "this, 'pick'",
            &BTreeMap::new(),
            None,
        )
        .unwrap();
        assert_eq!(
            *asked.lock().unwrap(),
            [(
                s.config_base_dir().join("imports"),
                vec!["*.csv".to_string(), "*.txt".to_string()]
            )]
        );
        assert_eq!(place(&s, m1), Datum::Str(picked.to_string_lossy().into()));
        s.set_config_value(m1, "Place", "p").unwrap();
        s.open_config_form(m1, "main").unwrap();
        let key = cfm::page_key("main");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 700.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| show(s, ui, m1, key),
                s,
            );
        h.run();
        // ECU-011: collapsed at first; no triangle, always open.
        assert!(h.query_by_label("Inside closed").is_none());
        assert!(h.query_by_label("Inside fixed").is_some());
        h.get_by_label("Closed").click();
        h.run();
        assert!(h.query_by_label("Inside closed").is_some());
        // ECU-012: the input starts 100 px after the label (and the line's spacing).
        let label = h.get_by_label("Gap label").rect();
        let input = h
            .get_by_role_and_label(egui::Role::TextInput, "After gap")
            .rect();
        let gap = input.left() - label.right();
        assert!((100.0..=120.0).contains(&gap), "{gap}");
        // ECU-007: three static tabs and one per station; entering Two runs onEnter once.
        for t in ["One", "Two", "Three", "Station S1", "Station S2"] {
            assert!(h.query_by_label(t).is_some(), "{t}");
        }
        assert!(h.query_by_label("first").is_some());
        h.get_by_label("Two").click();
        h.run();
        h.run();
        assert_eq!(place(h.state(), m1), Datum::Str("px".into()));
        h.get_by_label("Two").click();
        h.run();
        assert_eq!(
            place(h.state(), m1),
            Datum::Str("px".into()),
            "already in it"
        );
        h.get_by_label("One").click();
        h.run();
        h.get_by_label("Two").click();
        h.run();
        assert_eq!(place(h.state(), m1), Datum::Str("pxx".into()));
        h.get_by_label("Station S2").click();
        h.run();
        assert!(h.query_by_label("In S2").is_some());
        // ECU-008: No closes without running anything; Yes runs the action.
        h.state_mut().open_form_popup(m1, "ask").unwrap();
        h.run();
        assert!(h.query_by_label("Really?").is_some());
        h.get_by_label("No").click();
        h.run();
        h.run();
        assert!(h.query_by_label("Really?").is_none());
        assert_eq!(place(h.state(), m1), Datum::Str("pxx".into()));
        h.state_mut().open_form_popup(m1, "ask").unwrap();
        h.run();
        h.get_by_label("Yes").click();
        h.run();
        assert_eq!(place(h.state(), m1), Datum::Str("yes".into()));
        // ECU-010: a lazy content area keeps its formulas until refreshed; an eager one
        // follows the model.
        h.state_mut().open_form_popup(m1, "lazy").unwrap();
        h.run();
        assert!(h.query_by_label("Lazy yes").is_some());
        h.state_mut()
            .set_config_value(m1, "Place", "later")
            .unwrap();
        h.run();
        assert!(h.query_by_label("Lazy yes").is_some(), "kept");
        h.state_mut().refresh_form(m1, key);
        h.run();
        assert!(h.query_by_label("Lazy later").is_some());
        h.state_mut().open_form_popup(m1, "eager").unwrap();
        h.run();
        assert!(h.query_by_label("Eager later").is_some());
        h.state_mut().set_config_value(m1, "Place", "now").unwrap();
        h.run();
        assert!(h.query_by_label("Eager now").is_some());
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }

    const FIELDS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis><form id="fields" title="Fields">
  <label link="parameter('Place')">Go to place</label>
  <label style="wrap">wrapped text</label>
  <input type="combo" id="Side combo" receiver="parameter('Side')"/>
  <input type="combo" id="Fixed combo" receiver="parameter('Dir')" values="North, East, South, West"/>
  <input type="combo" id="Free combo" editable="true" receiver="parameter('Dir')"
         values="North, East, South, West"/>
  <input type="radio" id="Dir radio" receiver="parameter('Dir')" values="North, East, South, West"/>
  <input type="radio" id="Pairs" receiver="parameter('Place')"
         values="Pair{'1', 'one'}, Pair{'2', 'two'}, Pair{'3', 'three'}"/>
  <input type="password" id="Secret" receiver="parameter('Place')"/>
  <input type="toggle" id="Power" text="Power" receiver="parameter('On')"/>
  <input id="Count field" receiver="parameter('Count')"/>
  <input id="Note" receiver="this" key="comment"/>
  <progressBar type="both"/>
  <label font="Arial-bold-14" fColor="200,0,0">a   b</label>
  <label>c&#32;&#32;&#32;d</label>
</form></uis>"#;

    #[test]
    fn fields_links_lists_and_formatting() {
        // ECU-013 AC to ECU-018 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let doc = s.config_doc().unwrap().clone();
        let motor = cc::class_named(&doc, "L.Motor").unwrap().id;
        let lib = doc.get(motor).unwrap().parent.unwrap();
        let (def, c) =
            seized_core::config_param_def::add_definition(&doc, lib, "Side", "String", "").unwrap();
        let mut work = doc.clone();
        seized_core::command::apply_raw(&mut work, vec![c.clone()]);
        let sel = seized_core::config_param_def::set_selection(
            &work,
            def,
            &["North".into(), "East".into(), "South".into(), "West".into()],
        )
        .unwrap();
        seized_core::command::apply_raw(&mut work, vec![sel.clone()]);
        let (_, attach) =
            seized_core::config_param_def::attach(&work, motor, "L.Side", "").unwrap();
        seized_core::command::apply_raw(&mut work, vec![attach.clone()]);
        let mut cs = vec![c, sel, attach];
        for (n, ty) in [("On", "Boolean"), ("Count", "Integer"), ("Dir", "String")] {
            let (_, ch) = cc::add_parameter(&work, motor, n, ty, "", "").unwrap();
            seized_core::command::apply_raw(&mut work, vec![ch.clone()]);
            cs.push(ch);
        }
        cs.push(seized_core::config_form::set_form_ui(motor, FIELDS));
        s.config_commit("fields", cs).unwrap();
        s.set_config_value(m1, "Dir", "North").unwrap();
        s.set_config_value(m1, "Side", "North").unwrap();
        s.open_config_form(m1, "fields").unwrap();
        let key = cfm::page_key("fields");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 900.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| show(s, ui, m1, key),
                s,
            );
        h.run();
        let v = |h: &Harness<crate::actions::tests::Checked>, n: &str| {
            cc::value(h.state().config_doc().unwrap(), m1, n).unwrap()
        };
        let selected = |h: &Harness<crate::actions::tests::Checked>| {
            h.state().config_workbench.as_ref().unwrap().selected
        };
        // ECU-013: a plain click on a linked label does nothing; Alt+click goes there.
        h.state_mut().config_workbench.as_mut().unwrap().selected = None;
        h.get_by_label("Go to place").click();
        h.run();
        assert_eq!(selected(&h), None);
        h.get_by_label("Go to place")
            .click_modifiers(egui::Modifiers::ALT);
        h.run();
        assert_eq!(selected(&h), Some(m1));
        // ECU-014: the fixed combo lists the parameter's four values.
        let fixed = |h: &Harness<crate::actions::tests::Checked>| {
            h.get_by_role_and_label(egui::Role::ComboBox, "Fixed combo")
                .accesskit_node()
                .value()
        };
        assert_eq!(fixed(&h).as_deref(), Some("North"));
        let before =
            |h: &Harness<crate::actions::tests::Checked>, d: &str| h.query_all_by_label(d).count();
        let counts: Vec<usize> = ["East", "South", "West"]
            .iter()
            .map(|d| before(&h, d))
            .collect();
        h.get_by_role_and_label(egui::Role::ComboBox, "Side combo")
            .click();
        h.run();
        for (d, n) in ["East", "South", "West"].iter().zip(counts) {
            assert_eq!(before(&h, d), n + 1, "{d} listed");
        }
        // Pasting into the list takes nothing: it has no text to paste into.
        h.event(egui::Event::Paste("Nowhere".into()));
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        assert_eq!(v(&h, "Side"), Datum::Str("North".into()));
        // ECU-015: the radio pair 2 -> two stores "two".
        h.get_by_label("2").click();
        h.run();
        assert_eq!(v(&h, "Place"), Datum::Str("two".into()));
        // ECU-016: a value typed into the editable combo blanks the fixed combo and the
        // radio group.
        let free = h.get_by_role_and_label(egui::Role::TextInput, "Free combo");
        free.focus();
        h.run();
        h.get_by_role_and_label(egui::Role::TextInput, "Free combo")
            .type_text("ern");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        h.run();
        assert_eq!(v(&h, "Dir"), Datum::Str("Northern".into()));
        assert_eq!(fixed(&h).as_deref(), Some(""), "the fixed combo is blank");
        for d in ["North", "East", "South", "West"] {
            let radio = h.get_by_role_and_label(egui::Role::RadioButton, d);
            assert_ne!(
                radio.accesskit_node().toggled(),
                Some(egui::accesskit::Toggled::True),
                "{d} is not marked"
            );
        }
        // The toggle latches; a number field takes no letters.
        h.get_by_label("Power").click();
        h.run();
        assert_eq!(v(&h, "On"), Datum::Bool(true));
        h.get_by_label("Power").click();
        h.run();
        assert_eq!(v(&h, "On"), Datum::Bool(false));
        h.get_by_role_and_label(egui::Role::TextInput, "Count field")
            .focus();
        h.run();
        h.get_by_role_and_label(egui::Role::TextInput, "Count field")
            .type_text("4x");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(v(&h, "Count"), Datum::Int(4));
        // A key field reads and writes the component's comment.
        h.get_by_role_and_label(egui::Role::TextInput, "Note")
            .focus();
        h.run();
        h.get_by_role_and_label(egui::Role::TextInput, "Note")
            .type_text("noted");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(
            h.state()
                .config_doc()
                .unwrap()
                .get(m1)
                .unwrap()
                .text(seized_core::config_model::COMMENT_KEY),
            "noted"
        );
        // ECU-017: the bar with its percentage while an action reports progress.
        h.state_mut()
            .run_form_action_with(m1, "config.progress", "40", &Default::default(), None)
            .unwrap();
        h.run();
        assert!(h.query_by_label_contains("40%").is_some());
        // ECU-018: typed blanks collapse to one, blank references stay three.
        assert!(h.query_by_label("a b").is_some());
        assert!(h.query_by_label("c   d").is_some());
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }

    #[test]
    fn a_broken_document_is_refused_and_a_method_action_explains_itself() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let motor = cc::class_named(s.config_doc().unwrap(), "L.Motor")
            .unwrap()
            .id;
        s.open_config_editor(motor).unwrap();
        s.config_draft(motor).unwrap().form_ui = "<uis><form id='a'/></uis>".into();
        let e = s.save_config_editor(motor).unwrap_err();
        assert!(e.contains("form needs title"), "{e}");
        let e = s
            .run_form_action_with(m1, ":reset", "", &BTreeMap::new(), None)
            .unwrap_err();
        // ADR-0181: `:name` runs the class's method; Motor has none named so.
        assert!(e.contains("Motor has no method reset"), "{e}");
    }

    const TABLES: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <form id="tables" title="Tables">
    <table columns="5" width="500" cellSpacing="0" cellPadding="0">
      <colgroup><col/><col width="200" align="right"/><col/><col/><col/></colgroup>
      <td colSpan="2"><label>Wide</label></td>
      <td><label>c3</label></td><td><label>c4</label></td><td><label>c5</label></td>
      <td><label>f1</label></td><td><label>Right</label></td>
    </table>
    <pureTable id="parts" receiver="mos()" variable="x" selectionMode="cell" rows="12">
      <column heading="Name"><label text="x.name"/></column>
      <column heading="Place" selectionReceiver="parameter('Picked')" selectionValue="x.name">
        <input id="Part place" receiver="x.parameter('Place')"/>
      </column>
      <column heading="Hidden" visible="false"><label>secret</label></column>
      <filters>
        <columnFilter caseSensitive="false"/><columnFilter/><columnFilter/>
      </filters>
    </pureTable>
  </form>
</uis>"#;

    #[test]
    fn static_and_data_tables() {
        // ECU-019 AC to ECU-022 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let doc = s.config_doc().unwrap().clone();
        let motor = cc::class_named(&doc, "L.Motor").unwrap().id;
        let (_, picked) = cc::add_parameter(&doc, motor, "Picked", "List", "", "").unwrap();
        s.config_commit(
            "tables",
            [
                vec![picked, seized_core::config_form::set_form_ui(motor, TABLES)],
                cc::set_levels(motor, &["Motor".into()], true),
            ]
            .concat(),
        )
        .unwrap();
        let mut parts = Vec::new();
        for n in 1..=50 {
            let c = s.drop_config_class(m1, "L.Motor").unwrap();
            s.rename_config_object(c, &format!("St{n}")).unwrap();
            s.set_config_value(c, "Place", &format!("St{n}")).unwrap();
            parts.push(c);
        }
        let place_of = |s: &AppState, c: ObjectId| cc::value(s.config_doc().unwrap(), c, "Place");
        s.open_config_form(m1, "tables").unwrap();
        let key = cfm::page_key("tables");
        let build = |s: crate::actions::tests::Checked| {
            Harness::<crate::actions::tests::Checked>::builder()
                .with_size(egui::vec2(900.0, 900.0))
                .build_ui_state(
                    move |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                        show(s, ui, m1, key)
                    },
                    s,
                )
        };
        let mut h = build(s);
        h.run();
        // ECU-019: five columns, the first cell two wide; the second column 200 px wide
        // and right-aligned by its col, the others sharing the rest (75 px each).
        let r = |h: &Harness<crate::actions::tests::Checked>, l: &str| h.get_by_label(l).rect();
        let left = r(&h, "Wide").left();
        assert!(
            (r(&h, "c3").left() - left - 275.0).abs() < 1.5,
            "after two columns"
        );
        assert!((r(&h, "f1").left() - left).abs() < 1.5);
        assert!(
            (r(&h, "Right").right() - left - 275.0).abs() < 1.5,
            "right-aligned"
        );
        assert!(
            r(&h, "f1").top() > r(&h, "Wide").bottom() - 1.0,
            "second row"
        );
        // A column with visible=false is not shown.
        assert!(h.query_by_label("Hidden").is_none());
        assert!(h.query_by_label("secret").is_none());
        // ECU-020: sorted descending by Name with two header double-clicks.
        let names = |h: &Harness<crate::actions::tests::Checked>| -> Vec<String> {
            h.query_all_by(|n| {
                n.role() == egui::Role::Label
                    && n.value().is_some_and(|v| {
                        v.starts_with("St") && v[2..].chars().all(|c| c.is_ascii_digit())
                    })
            })
            .filter_map(|n| n.accesskit_node().value())
            .collect()
        };
        assert_eq!(
            names(&h)[..3],
            ["St1", "St10", "St11"],
            "the receiver's order"
        );
        let double_click = |h: &mut Harness<crate::actions::tests::Checked>, text: &str| {
            let t = h.ctx.input(|i| i.time) + 1.0;
            h.input_mut().time = Some(t);
            h.step();
            h.get_by(|n| n.value().as_deref() == Some(text)).click();
            h.step();
            h.get_by(|n| n.value().as_deref() == Some(text)).click();
            h.run();
        };
        double_click(&mut h, "Name");
        assert_eq!(names(&h)[..3], ["St1", "St2", "St3"], "ascending");
        double_click(&mut h, "Name ⏶");
        assert_eq!(names(&h)[..3], ["St50", "St49", "St48"], "descending");
        // The sort is kept for the user: a new window shows it again.
        let s = h.into_state();
        let mut h = build(s);
        h.run();
        assert_eq!(names(&h)[..3], ["St50", "St49", "St48"], "kept");
        // ECU-022: a case-insensitive filter; St4? anchored with < keeps St40 to St49.
        h.get_by_role_and_label(egui::Role::TextInput, "Filter Name")
            .focus();
        h.run();
        h.get_by_role_and_label(egui::Role::TextInput, "Filter Name")
            .type_text("st4?<");
        h.run();
        let expect: Vec<String> = (40..=49).rev().map(|n| format!("St{n}")).collect();
        assert_eq!(names(&h), expect);
        // ECU-020/021: three cells selected (click, Ctrl+click), one value pasted into all
        // three; the selection receiver holds the three names as a list.
        let click = |h: &mut Harness<crate::actions::tests::Checked>, v: &str, m| {
            h.get_by(|n| n.role() == egui::Role::TextInput && n.value().as_deref() == Some(v))
                .click_modifiers(m);
            h.run();
        };
        click(&mut h, "St49", egui::Modifiers::NONE);
        click(&mut h, "St47", egui::Modifiers::COMMAND);
        click(&mut h, "St45", egui::Modifiers::COMMAND);
        let picked = cc::value(h.state().config_doc().unwrap(), m1, "Picked").unwrap();
        assert_eq!(
            picked,
            Datum::List(vec![
                Datum::Str("St49".into()),
                Datum::Str("St47".into()),
                Datum::Str("St45".into())
            ])
        );
        h.event(egui::Event::Paste("Hall".into()));
        h.run();
        h.run();
        for n in [45, 47, 49] {
            assert_eq!(
                place_of(h.state(), parts[n - 1]).unwrap(),
                Datum::Str("Hall".into()),
                "St{n}"
            );
        }
        assert_eq!(
            place_of(h.state(), parts[45]).unwrap(),
            Datum::Str("St46".into()),
            "not selected"
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }

    const MORE: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <form id="more" title="More">
    <img src="type('L.Arrow').image.rotate90.scale(2)" tooltip="Arrow"/>
    <tree root="this">
      <treeNode name="'Node ' + node.name"/>
      <treeNotifications><onClickEvent>
        <performEvent name="config.set_value"
                      arguments="this, 'Place', 'clicked ' + node.parameter('Place').value"/>
      </onClickEvent></treeNotifications>
    </tree>
    <tabbedPane>
      <tab title="One"/>
      <tab title="Two">
        <tabNotifications><onEnter>
          <performEvent name="config.set_value" arguments="this, 'Place', 'a'"/>
          <performEvent name="config.set_value" arguments="this, 'Place', $Place + 'b'"/>
        </onEnter></tabNotifications>
      </tab>
    </tabbedPane>
    <table columns="6">
      <loop receiver="List{1, 2, 3, 4, 5, 6, 7, 8}" variable="i">
        <td><label text="i * 10 + 1"/></td><td><label text="i * 10 + 2"/></td>
        <td><label text="i * 10 + 3"/></td><td><label text="i * 10 + 4"/></td>
        <td><label text="i * 10 + 5"/></td><td><label text="i * 10 + 6"/></td>
      </loop>
    </table>
    <pureTable receiver="mos()" variable="x">
      <column heading="Where">
        <switch receiver="x.parameter('Place').value">
          <case on="''"><input id="Where input" receiver="x.parameter('Place')"/></case>
          <default><label text="'at ' + x.parameter('Place').value"/></default>
        </switch>
      </column>
    </pureTable>
    <instantiation receiver="'Slots'" type="combo button" text="Add"/>
    <instantiation receiver="'Slots'" type="combo" text="Quick"/>
    <loop receiver="mos()" variable="x">
      <include ref="child" receiver="x" showButtons="DELETE|MOVE"/>
    </loop>
  </form>
  <form id="child" title="Child"><label text="'Child ' + this.name"/></form>
</uis>"#;

    #[test]
    fn images_trees_events_loops_and_placement() {
        // ECU-023 AC, ECU-024 AC, ECU-026 AC to ECU-030 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        image::RgbaImage::from_pixel(4, 2, image::Rgba([200, 0, 0, 255]))
            .save(tmp.path().join("arrow.png"))
            .unwrap();
        let doc = s.config_doc().unwrap().clone();
        let motor = cc::class_named(&doc, "L.Motor").unwrap().id;
        let lib = doc.get(motor).unwrap().parent.unwrap();
        let mut arrow = seized_core::object::Object::new(seized_core::config_source::IMAGE_CLASS);
        arrow.parent = Some(lib);
        arrow
            .props
            .insert_raw(cm::NAME_KEY, 0, Value::Text("Arrow".into()));
        arrow.props.insert_raw(
            seized_core::config_source::IMAGE_FILE_KEY,
            0,
            Value::Text("arrow.png".into()),
        );
        let mut work = doc.clone();
        let mut cs = vec![seized_core::command::Change::Insert(arrow)];
        for ph in ["Slots", "Spares"] {
            let (_, c) = cc::add_placeholder(&work, motor, ph, "L.Motor", "0..9").unwrap();
            seized_core::command::apply_raw(&mut work, vec![c.clone()]);
            cs.push(c);
        }
        cs.push(seized_core::config_form::set_form_ui(motor, MORE));
        cs.extend(cc::set_levels(motor, &["Motor".into()], true));
        s.config_commit("more", cs).unwrap();
        let st1 = s.drop_config_class(m1, "L.Motor").unwrap();
        s.rename_config_object(st1, "St1").unwrap();
        let st2 = s.drop_config_class(m1, "L.Motor").unwrap();
        s.rename_config_object(st2, "St2").unwrap();
        s.set_config_value(st2, "Place", "Hall").unwrap();
        s.open_config_form(m1, "more").unwrap();
        let key = cfm::page_key("more");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 1600.0))
            .build_ui_state(
                move |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    show(s, ui, m1, key)
                },
                s,
            );
        h.run();
        type H = Harness<'static, crate::actions::tests::Checked>;
        let v =
            |h: &H, c: ObjectId| cc::value(h.state().config_doc().unwrap(), c, "Place").unwrap();
        let children = |h: &H| {
            let doc = h.state().config_doc().unwrap();
            doc.children(m1)
                .filter(|o| o.class == cc::INSTANCE_CLASS)
                .map(|o| {
                    (
                        cm::name(o).to_string(),
                        o.text(cc::PLACEHOLDER_KEY).to_string(),
                    )
                })
                .collect::<Vec<_>>()
        };
        // ECU-023: the 4 x 2 image turned a quarter and doubled is 4 wide and 8 high.
        let r = h.get_by_role_and_label(egui::Role::Image, "Arrow").rect();
        assert!(
            (r.width() - 4.0).abs() < 0.5 && (r.height() - 8.0).abs() < 0.5,
            "{r:?}"
        );
        // ECU-027: a loop of 8 items in a 6-column table gives 8 rows of 6 cells.
        let cells: Vec<egui::Rect> = (1..=8)
            .flat_map(|i| (1..=6).map(move |c| i * 10 + c))
            .map(|n| h.get_by_label(&n.to_string()).rect())
            .collect();
        let mut rows: Vec<i32> = cells.iter().map(|r| r.top().round() as i32).collect();
        rows.dedup();
        assert_eq!(rows.len(), 8, "{rows:?}");
        assert!(cells[..6].windows(2).all(|w| w[0].left() < w[1].left()));
        // ECU-028: the row without a place shows an input, the other a label.
        assert!(
            h.query_by_role_and_label(egui::Role::TextInput, "Where input")
                .is_some()
        );
        assert!(h.query_by_label("at Hall").is_some());
        assert_eq!(
            h.query_all_by_role_and_label(egui::Role::TextInput, "Where input")
                .count(),
            1
        );
        // ECU-024: clicking a node runs the action with the node's parameter.
        h.get_by_label("Node St2").click();
        h.run();
        assert_eq!(v(&h, m1), Datum::Str("clicked Hall".into()));
        // ECU-026: two performEvents in one onEnter run in order.
        h.get_by_label("Two").click();
        h.run();
        assert_eq!(v(&h, m1), Datum::Str("ab".into()));
        // ECU-030: two buttons per embedded component; MOVE puts it onto another
        // placeholder, DELETE removes it.
        assert!(h.query_by_label("Child St1").is_some());
        assert_eq!(h.query_all_by_label("Delete").count(), 2);
        assert_eq!(h.query_all_by_label("Move").count(), 2);
        h.get_all_by_label("Move").next().unwrap().click();
        h.run();
        h.get_by_label("Spares").click();
        h.run();
        assert_eq!(children(&h)[0], ("St1".into(), "Spares".into()));
        // ECU-029: combo button does nothing on selection and inserts on the button.
        h.get_by_role_and_label(egui::Role::ComboBox, "Add").click();
        h.run();
        h.get_by_label("L.Motor").click();
        h.run();
        assert_eq!(children(&h).len(), 2, "nothing inserted yet");
        h.get_by_role_and_label(egui::Role::Button, "Add").click();
        h.run();
        assert_eq!(children(&h).len(), 3);
        assert_eq!(children(&h)[2], ("Motor".into(), "Slots".into()));
        // A combo inserts on selection, a running number after the taken name.
        h.get_by_role_and_label(egui::Role::ComboBox, "Quick")
            .click();
        h.run();
        h.get_all_by_label("L.Motor").last().unwrap().click();
        h.run();
        assert_eq!(children(&h).len(), 4);
        assert_eq!(children(&h)[3], ("Motor1".into(), "Slots".into()));
        assert_eq!(h.query_all_by_label("Delete").count(), 4);
        h.get_all_by_label("Delete").next().unwrap().click();
        h.run();
        assert_eq!(children(&h).len(), 3);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        // ECM-017: a component dragged onto an instantiation goes onto its placeholder.
        let count = children(&h).len();
        let onto = h.get_all_by_label("Add").next().unwrap().rect().center();
        egui::DragAndDrop::set_payload(
            &h.ctx,
            crate::config_workbench_ui::DraggedClass("L.Motor".into()),
        );
        for pressed in [true, false] {
            h.event(egui::Event::PointerMoved(onto));
            if !pressed {
                h.event(egui::Event::PointerButton {
                    pos: onto,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                });
            }
            h.step();
        }
        h.run();
        let after = children(&h);
        assert_eq!(after.len(), count + 1);
        assert_eq!(after.last().unwrap().1, "Slots");
    }

    const NAV: &str = r##"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <form id="nav" title="Nav">
    <line>
      <input id="First" receiver="parameter('Place')"/>
      <input id="Second" receiver="parameter('Place')"/>
    </line>
    <input id="Third" receiver="parameter('Place')"/>
    <open ref="far" receiver="absRef('OTHER')">Other project</open>
    <open ref="nope" receiver="this" type="button">Bad</open>
    <open ref="far" receiver="this" type="doubleclick">Twice</open>
    <label>Linked<link receiver="this" ref="far"/></label>
    <open ref="far" receiver="this" type="button" text="Ask">
      <dialog title="=$Place + '?'" buttons="ok|cancel">
        <command event="ok" name="config.set_value" arguments="this, 'Place', 'ok'"/>
        <command event="cancel" name="config.set_value" arguments="this, 'Place', 'cancel'"/>
      </dialog>
    </open>
    <action name="config.set_value" type="button" arguments="this, 'Place', 'alt'">Go to &amp;Station</action>
    <browser url="='https://example.com/' + $Place"/>
    <mailto to="a@b.c" subject="Hi there" body="Line1&#10;Line2" text="Mail"/>
    <label tooltip="#Page:far">Hover me</label>
  </form>
  <form id="far" title="Far"><input id="Far place" receiver="parameter('Place')"/></form>
</uis>"##;

    #[test]
    fn navigation_dialogs_mnemonics_mail_and_tooltips() {
        // ECU-031 AC to ECU-038 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let q = s
            .new_config_assembly(AssemblyKind::Project, "Q", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), q).unwrap();
        let m2 = s.drop_config_class(root, "L.Motor").unwrap();
        let other = cm::absolute_name(s.config_doc().unwrap(), m2);
        let motor = cc::class_named(s.config_doc().unwrap(), "L.Motor")
            .unwrap()
            .id;
        s.config_commit(
            "nav",
            vec![seized_core::config_form::set_form_ui(
                motor,
                &NAV.replace("OTHER", &other),
            )],
        )
        .unwrap();
        s.set_config_value(m1, "Place", "start").unwrap();
        s.open_config_form(m1, "nav").unwrap();
        let key = cfm::page_key("nav");
        let far = cfm::page_key("far");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(900.0, 900.0))
            .build_ui_state(
                move |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    show(s, ui, m1, key)
                },
                s,
            );
        h.run();
        type H = Harness<'static, crate::actions::tests::Checked>;
        let place = |h: &H| cc::value(h.state().config_doc().unwrap(), m1, "Place").unwrap();
        let has_tab = |h: &H, c: ObjectId| dock::contains(&h.state().dock, Tab::ConfigForm(c, far));
        let close_tab = |h: &mut H, c: ObjectId| {
            let s: &mut AppState = h.state_mut();
            if let Some(p) = s.dock.find_tab(&Tab::ConfigForm(c, far)) {
                s.dock.remove_tab(p);
            }
        };
        // ECU-031: Tab goes left to right, then down.
        let focused = |h: &H, l: &str| {
            h.get_by_role_and_label(egui::Role::TextInput, l)
                .accesskit_node()
                .is_focused()
        };
        h.get_by_role_and_label(egui::Role::TextInput, "First")
            .focus();
        h.run();
        h.key_press(egui::Key::Tab);
        h.run();
        assert!(focused(&h, "Second"));
        h.key_press(egui::Key::Tab);
        h.run();
        assert!(focused(&h, "Third"));
        h.key_press(egui::Key::Escape);
        h.run();
        // An open through the path utility (absRef) opens another project's page.
        h.get_by_label("Other project").click();
        h.run();
        assert!(has_tab(&h, m2));
        // ECU-032: a page the receiver does not have is an error.
        h.get_by_label("Bad").click();
        h.run();
        assert!(
            h.state()
                .errors
                .iter()
                .any(|e| e.contains("has no page nope"))
        );
        h.state_mut().errors.clear();
        // ECU-033: a label's link child navigates.
        h.get_by_label("Linked").click();
        h.run();
        assert!(has_tab(&h, m1));
        close_tab(&mut h, m1);
        // type=doubleclick opens on a double click only.
        h.get_by_label("Twice").click();
        h.run();
        assert!(!has_tab(&h, m1), "one click does not open");
        let t = h.ctx.input(|i| i.time) + 1.0;
        h.input_mut().time = Some(t);
        h.step();
        h.get_by_label("Twice").click();
        h.step();
        h.get_by_label("Twice").click();
        h.run();
        assert!(has_tab(&h, m1), "a double click opens");
        // ECU-034: the dialog shows the page; OK runs the ok command, Cancel the cancel one.
        h.get_by_label("Ask").click();
        h.run();
        assert!(h.query_by_label("start?").is_some(), "the title formula");
        assert!(
            h.query_by_role_and_label(egui::Role::TextInput, "Far place")
                .is_some()
        );
        h.get_by_label("OK").click();
        h.run();
        assert_eq!(place(&h), Datum::Str("ok".into()));
        assert!(h.query_by_label("start?").is_none(), "closed");
        h.get_by_label("Ask").click();
        h.run();
        h.get_by_label("Cancel").click();
        h.run();
        assert_eq!(place(&h), Datum::Str("cancel".into()));
        // ECU-035: Alt+S presses "Go to &Station".
        assert!(h.query_by_label("Go to Station").is_some());
        h.key_press_modifiers(egui::Modifiers::ALT, egui::Key::S);
        h.run();
        assert_eq!(place(&h), Datum::Str("alt".into()));
        // ECU-036: where the page is not shown in the form, it opens in the browser.
        h.get_by_label("https://example.com/alt").click();
        h.run();
        assert_eq!(
            h.state_mut().launch.take().as_deref(),
            Some("https://example.com/alt")
        );
        // ECU-037: a draft with recipient, subject and body.
        h.get_by_label("Mail").click();
        h.run();
        assert_eq!(
            h.state_mut().launch.take().as_deref(),
            Some("mailto:a@b.c?subject=Hi%20there&body=Line1%0ALine2")
        );
        // ECU-038: hovering shows the page; an edit in it is undone by Esc.
        h.get_by_label("Hover me").hover();
        h.run();
        let tip = h.get_by_role_and_label(egui::Role::TextInput, "Far place");
        tip.focus();
        h.run();
        h.get_by_role_and_label(egui::Role::TextInput, "Far place")
            .type_text("x");
        h.run();
        h.key_press(egui::Key::Enter);
        h.run();
        assert_eq!(place(&h), Datum::Str("altx".into()), "applied while open");
        h.event(egui::Event::PointerMoved(egui::pos2(890.0, 890.0)));
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
        assert_eq!(place(&h), Datum::Str("alt".into()), "Esc discards it");
        assert!(
            h.query_by_role_and_label(egui::Role::TextInput, "Far place")
                .is_none()
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }

    const CHECKS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis>
  <form id="checks" title="Checks">
    <input id="Code" receiver="parameter('Code')">
      <inputValidators>
        <keyValidator javaRegEx="[0-9]"/>
        <contentValidator javaRegEx="[0-9]{5}" message="Five digits"/>
      </inputValidators>
    </input>
    <input id="Level" receiver="parameter('Level')">
      <inputValidators>
        <numberRangeValidator start="-10" end="20" message="Out of range"/>
      </inputValidators>
    </input>
    <input id="Side" receiver="parameter('Side')">
      <inputValidators>
        <contentValidator javaRegEx="North|East|South|West" message="A cardinal point"/>
      </inputValidators>
    </input>
    <input id="Broken" receiver="parameter('Nope')"/>
  </form>
</uis>"#;

    #[test]
    fn validators_decorators_inheritance_and_start_options() {
        // ECU-040 AC to ECU-044 AC, ECU-046 AC, ECU-003 AC, ECA-060 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let m1 = model(&mut s, tmp.path());
        let doc = s.config_doc().unwrap().clone();
        let motor = cc::class_named(&doc, "L.Motor").unwrap().id;
        let lib = doc.get(motor).unwrap().parent.unwrap();
        // ECU-040: Pump inherits Motor's pages, redefines main and adds extra.
        let mut work = doc.clone();
        let (pump, c) = cc::add_class(&work, lib, "Pump", "L.Motor", &[]).unwrap();
        seized_core::command::apply_raw(&mut work, vec![c.clone()]);
        let mut cs = vec![c];
        cs.extend(cc::set_levels(pump, &[], true));
        cs.push(seized_core::config_form::set_form_ui(
            pump,
            "<uis><form id='main' title='Pump main'/><form id='extra' title='Extra'/></uis>",
        ));
        for (n, ty) in [("Code", "String"), ("Level", "String"), ("Side", "String")] {
            let (_, c) = cc::add_parameter(&work, motor, n, ty, "", "").unwrap();
            seized_core::command::apply_raw(&mut work, vec![c.clone()]);
            cs.push(c);
        }
        s.config_commit("pump", cs).unwrap();
        let root = s.config_doc().unwrap().get(m1).unwrap().parent.unwrap();
        let p1 = s.drop_config_class(root, "L.Pump").unwrap();
        let titles = |s: &AppState, c: ObjectId| -> Vec<String> {
            listed(s.config_doc().unwrap(), c)
                .unwrap()
                .into_iter()
                .map(|f| f.title)
                .collect()
        };
        assert_eq!(titles(&s, m1), ["Main"]);
        assert_eq!(titles(&s, p1), ["Pump main", "Extra"]);

        // ECA-060, ECU-003: the start settings open the page, alone with the perspective.
        let path = cm::absolute_name(s.config_doc().unwrap(), m1);
        s.settings
            .set(
                "user.configurator.start_editor",
                Value::Text(format!("{path}#Page:main")),
            )
            .unwrap();
        s.start_form_ui().unwrap();
        let main = cfm::page_key("main");
        assert!(dock::contains(&s.dock, Tab::ConfigForm(m1, main)));
        assert!(s.form_kiosk.is_none());
        s.settings
            .set("user.configurator.form_perspective", Value::Bool(true))
            .unwrap();
        s.start_form_ui().unwrap();
        assert_eq!(
            s.form_kiosk.as_ref().map(|k| (k.instance, k.key, k.shown)),
            Some((m1, main, true))
        );
        s.form_kiosk = None;

        s.config_commit(
            "checks",
            vec![seized_core::config_form::set_form_ui(motor, CHECKS)],
        )
        .unwrap();
        s.open_config_form(m1, "checks").unwrap();
        let key = cfm::page_key("checks");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(700.0, 500.0))
            .build_ui_state(
                move |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    show(s, ui, m1, key)
                },
                s,
            );
        h.run();
        type H = Harness<'static, crate::actions::tests::Checked>;
        let v = |h: &H, n: &str| cc::value(h.state().config_doc().unwrap(), m1, n).unwrap();
        let shown = |h: &H, l: &str| {
            h.get_by_role_and_label(egui::Role::TextInput, l)
                .accesskit_node()
                .value()
                .unwrap_or_default()
        };
        let enter = |h: &mut H, l: &str, text: &str| {
            h.get_by_role_and_label(egui::Role::TextInput, l).focus();
            h.run();
            h.get_by_role_and_label(egui::Role::TextInput, l)
                .type_text(text);
            h.run();
            h.key_press(egui::Key::Enter);
            h.run();
            h.run();
        };
        // ECU-044, ECU-041: letters are refused while typing; four digits are not stored.
        enter(&mut h, "Code", "12a34");
        assert_eq!(shown(&h, "Code"), "1234");
        assert_eq!(v(&h, "Code"), Datum::Null, "four digits are refused");
        enter(&mut h, "Code", "5");
        assert_eq!(v(&h, "Code"), Datum::Str("12345".into()));
        // ECU-042: 25 is outside -10..20: kept as typed, red, the message on hover.
        enter(&mut h, "Level", "25");
        assert_eq!(v(&h, "Level"), Datum::Null);
        assert_eq!(shown(&h, "Level"), "25");
        h.get_by_role_and_label(egui::Role::TextInput, "Level")
            .hover();
        h.run();
        assert!(h.query_by_label_contains("Out of range").is_some());
        enter(&mut h, "Side", "Up");
        assert_eq!(v(&h, "Side"), Datum::Null, "Up is no cardinal point");
        // ECU-046: a broken receiver shows the decorator with its message.
        assert!(
            h.query_by(|n| n.role() == egui::Role::Image
                && n.label()
                    .is_some_and(|l| l.contains("There is no parameter Nope")))
                .is_some()
        );
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }

    #[test]
    fn form_buttons_import_a_library_and_fill_the_extension_points() {
        // ECT-028 AC: import, then update, fills the extension points.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let i = s
            .new_config_assembly(AssemblyKind::Library, "I", &["Base".into()])
            .unwrap();
        let b = s
            .new_config_assembly(AssemblyKind::Library, "B", &["Base".into(), "I".into()])
            .unwrap();
        let v = s
            .new_config_assembly(AssemblyKind::Library, "V", &["Base".into(), "I".into()])
            .unwrap();
        let mut work = s.config_doc().unwrap().clone();
        let mut cs = Vec::new();
        let add = |work: &mut seized_core::object::Document,
                   cs: &mut Vec<seized_core::command::Change>,
                   more: Vec<seized_core::command::Change>| {
            seized_core::command::apply_raw(work, more.clone());
            cs.extend(more);
        };
        let (ip, c) = cc::add_class(&work, i, "IPosition", cc::MECHATRONIC, &[]).unwrap();
        add(&mut work, &mut cs, vec![c, cc::set_interface(ip, true)]);
        let (feeder, c) = cc::add_class(&work, b, "Feeder", cc::MECHATRONIC, &[]).unwrap();
        add(&mut work, &mut cs, vec![c]);
        add(&mut work, &mut cs, cc::set_levels(feeder, &[], true));
        let (ph, c) = cc::add_placeholder(&work, feeder, "Sensors", "I.IPosition", "*").unwrap();
        add(&mut work, &mut cs, vec![c]);
        let o = cc::set_placeholder_options(&work, ph, true, "").unwrap();
        add(&mut work, &mut cs, o);
        let (_, c) = cc::add_class(
            &work,
            v,
            "Optical",
            cc::MECHATRONIC,
            &["I.IPosition".into()],
        )
        .unwrap();
        add(&mut work, &mut cs, vec![c]);
        add(
            &mut work,
            &mut cs,
            vec![seized_core::config_form::set_form_ui(
                feeder,
                r#"<uis><form id="setup" title="Feeder configuration">
  <action name="config.import_libraries" type="button" arguments="this, 'V'">Import sensors</action>
  <action name="config.update_extensions" type="button" arguments="this">Update extensions</action>
</form></uis>"#,
            )],
        );
        s.config_commit("feeder", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["B".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let f1 = s.drop_config_class(root, "B.Feeder").unwrap();
        s.save_model().unwrap();
        let held = |s: &AppState| -> Vec<String> {
            let doc = s.config_doc().unwrap();
            doc.children(f1)
                .filter(|o| o.text(cc::PLACEHOLDER_KEY) == "Sensors")
                .map(|o| o.text(cc::OF_KEY).to_string())
                .collect()
        };
        assert!(held(&s).is_empty(), "V is not imported yet");
        s.open_config_form(f1, "setup").unwrap();
        let key = cfm::page_key("setup");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(600.0, 300.0))
            .build_ui_state(
                move |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    show(s, ui, f1, key)
                },
                s,
            );
        h.run();
        h.get_by_label("Import sensors").click();
        h.run();
        let doc = h.state().config_doc().unwrap();
        assert!(cm::imports(doc.get(p).unwrap()).contains(&"V".to_string()));
        assert!(!h.state_mut().config_model_dirty(), "saved");
        h.get_by_label("Update extensions").click();
        h.run();
        assert_eq!(held(h.state()), ["V.Optical"]);
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
    }

    #[test]
    fn the_sample_models_form_holds_elements_to_copy() {
        // ECU-001: the feeder sample brings a form that saves and shows without a fault.
        use seized_core::config_examples as ex;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("feeder.sscm"), false)
            .unwrap();
        s.add_feeder_sample().unwrap();
        let name = ex::class_name(s.config_doc().unwrap(), "Feeder").unwrap();
        let class = cc::class_named(s.config_doc().unwrap(), &name).unwrap().id;
        assert_eq!(cfm::form_ui(s.config_doc().unwrap(), class), ex::DEMO_FORM);
        let faults = seized_io::config_form_schema::check(ex::DEMO_FORM);
        assert!(faults.is_empty(), "{faults:?}");
        let p = s
            .new_config_assembly(
                AssemblyKind::Project,
                "Plant",
                &[ex::ARCHITECTURE.into(), ex::MECHATRONIC.into()],
            )
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let feeder = s.drop_config_class(root, &name).unwrap();
        s.open_config_form(feeder, "elements").unwrap();
        let key = cfm::page_key("elements");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(700.0, 600.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    show(s, ui, feeder, key)
                },
                s,
            );
        h.run();
        assert!(
            h.query_all_by_label("Insert").count() > 0,
            "the table's rows"
        );
        h.get_by_label("Buttons").click();
        h.run();
        h.get_by_label("With inspection").click();
        h.run();
        assert!(h.state().errors.is_empty(), "{:?}", h.state().errors);
        let doc = h.state().config_doc().unwrap();
        assert!(
            cc::structure(doc, feeder)
                .iter()
                .any(|i| cm::name(doc.get(*i).unwrap()) == "Inspect")
        );
        h.state_mut().config_workbench = None;
    }

    #[test]
    fn the_feeder_slice_runs_its_form_and_its_job() {
        // T11.9: the sample model with the slice's form (an option check box) and a job.
        use seized_core::config_examples as ex;
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("feeder.sscm");
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&file, false).unwrap();
        s.add_feeder_sample().unwrap();
        let feeder_class = ex::class_name(s.config_doc().unwrap(), "Feeder").unwrap();
        let class_id = cc::class_named(s.config_doc().unwrap(), &feeder_class)
            .unwrap()
            .id;
        s.open_config_editor(class_id).unwrap();
        s.config_draft(class_id).unwrap().form_ui = r#"<?xml version="1.0" encoding="UTF-8"?>
<uis><form id="options" title="Options">
  <input type="check" id="Inspect option" receiver="parameter('InspectAvailable')"/>
</form></uis>"#
            .into();
        s.save_config_editor(class_id).unwrap();
        s.close_config_editor(class_id);
        let p = s
            .new_config_assembly(
                AssemblyKind::Project,
                "Plant",
                &[ex::ARCHITECTURE.into(), ex::MECHATRONIC.into()],
            )
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let feeder = s.drop_config_class(root, &feeder_class).unwrap();
        let groups = |s: &AppState| -> Vec<String> {
            let doc = s.config_doc().unwrap();
            cc::structure(doc, feeder)
                .into_iter()
                .filter(|i| doc.get(*i).and_then(|o| o.parent) == Some(feeder))
                .map(|i| cm::name(doc.get(i).unwrap()).to_string())
                .collect()
        };
        assert_eq!(groups(&s), ["Insert", "Move", "Store"]);
        s.open_config_form(feeder, "options").unwrap();
        let key = cfm::page_key("options");
        let mut h = Harness::<crate::actions::tests::Checked>::builder()
            .with_size(egui::vec2(600.0, 300.0))
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| {
                    show(s, ui, feeder, key)
                },
                s,
            );
        h.run();
        h.get_by_role_and_label(egui::Role::CheckBox, "Inspect option")
            .click();
        h.run();
        assert_eq!(
            groups(h.state()),
            ["Discard", "Insert", "Inspect", "Move", "Store"]
        );
        h.state_mut().save_model().unwrap();
        h.state_mut().config_workbench = None;
        drop(h);

        // The job switches the option off again and saves.
        let def = tmp.path().join("off.jmx");
        let feeder_name = "Plant.Feeder1";
        std::fs::write(
            &def,
            format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<jobdefinition name=\"Off\" model=\"feeder.sscm\"><actions>
  <action name=\"config.set_value\" arguments=\"List{{'{feeder_name}', 'InspectAvailable', 'false'}}\"/>
  <action name=\"config.save\" arguments=\"\"/>
</actions></jobdefinition>"
            ),
        )
        .unwrap();
        let mut s = test_state(tmp.path());
        let r = s
            .run_job(&def, None, None, crate::config_jobs::JobStart::default())
            .unwrap();
        assert!(r.ok, "{r:?}");
        s.open_config_model(&file).unwrap();
        assert_eq!(groups(&s), ["Insert", "Move", "Store"]);
        s.config_workbench = None;
    }
}
