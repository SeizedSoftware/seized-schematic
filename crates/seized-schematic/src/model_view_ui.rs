//! Model views in the application (T8.15, ADR-0124; spec P3D-049…053, AUTO-045): inserting a
//! view into a frame, updating, freezing and numbering views, the out-of-date notice, and the
//! `InsertModelView` and `UpdateModelViews` actions.

use std::sync::Arc;

use eframe::egui;
use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::command::Change;
use seized_core::model_view::{self as mv, ScaleMode, Settings, Style};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;
use seized_core::view_schemes::ViewSchemes;
use seized_geom::model3d::Model;
use seized_geom::view3d::Viewpoint;
use seized_geom::{Rect, pt};

use crate::i18n::I18n;
use crate::state::AppState;

mod dialog;
mod manager;
mod objects;
mod schemes;
mod templates;

pub use dialog::ViewDialog;
pub use manager::Manager;
pub use objects::{Objects, Purpose};

/// The open windows of model views.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Windows {
    pub manager: Option<Manager>,
    pub view: Option<ViewDialog>,
    /// Show/hide 3D objects for a view selected on the page.
    pub toggle: Option<(ObjectId, Objects)>,
}

impl AppState {
    /// The model of item `o`: the loaded one, else the project's stored one.
    pub(crate) fn view_model(&self, o: &Object) -> Option<Arc<Model>> {
        self.model_by_hash(o.text(seized_core::placement3d::MODEL_KEY))
    }

    /// The model stored under `hash`: the loaded one, else read from the project's models
    /// (ADR-0120).
    pub(crate) fn model_by_hash(&self, hash: &str) -> Option<Arc<Model>> {
        if hash.is_empty() {
            return None;
        }
        if let Some(m) = self.models3d.get(hash) {
            return Some(m.clone());
        }
        let path = &self.project.as_ref()?.path;
        seized_store::models::load(path, hash).ok().map(Arc::new)
    }

    fn commit_views(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// `f` with what views are generated with.
    fn with_view_context<R>(&self, f: impl FnOnce(&mv::Context<'_>) -> R) -> R {
        f(&mv::Context {
            models: &|o| self.view_model(o),
            outline: &|name| self.outline_shape(name),
            fmt: &self.display_format(),
            lang: &self.lang,
            look: mv::Look::of(&self.settings),
            schemes: &ViewSchemes::of(&self.settings),
        })
    }

    /// Whether view `o` no longer shows its layout space (P3D-052); a frozen one never asks.
    pub(crate) fn model_view_outdated(&self, o: &Object) -> bool {
        !mv::frozen(o)
            && self
                .session()
                .is_some_and(|s| self.with_view_context(|c| mv::outdated(&s.doc, o, c)))
    }

    /// Insert model view (P3D-050): a view of `settings` in `frame` on `page`, generated at
    /// once.
    pub fn insert_model_view(
        &mut self,
        page: ObjectId,
        frame: Rect,
        settings: &Settings,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        mv::check_name(doc, None, &settings.name)?;
        let (id, insert) = mv::new(doc, page, frame, settings);
        self.commit_views("Insert model view", vec![insert])?;
        self.update_model_view(id)?;
        Ok(id)
    }

    /// Update (P3D-052) of view `id`.
    pub fn update_model_view(&mut self, id: ObjectId) -> Result<(), String> {
        let changes = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            self.with_view_context(|c| mv::update(doc, id, c))?
        };
        self.commit_views("Update model view", changes)?;
        if let Some(told) = self.missing_in_view(id) {
            self.status = self.i18n.tr(told).to_string();
        }
        Ok(())
    }

    /// Why view `id` shows less than was asked of it.
    fn missing_in_view(&self, id: ObjectId) -> Option<&'static str> {
        let doc = &self.session()?.doc;
        let o = doc.get(id)?;
        if seized_core::drilling_view::is(o)
            && seized_core::drilling_view::fields(doc, &Settings::of(o)?).is_empty()
        {
            return Some("The drilling view is empty: nothing is drilled or cut out in its items");
        }
        mv::undimensioned(doc, o, &ViewSchemes::of(&self.settings))
            .then_some(seized_core::view_dimensions::MISSED)
    }

    /// The views of `page` that no longer show their layout space (P3D-052), by name.
    pub fn outdated_model_views(&self, page: ObjectId) -> Vec<String> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        s.doc
            .children(page)
            .filter(|o| o.class == mv::CLASS && self.model_view_outdated(o))
            .map(|o| o.text(mv::NAME_KEY).to_string())
            .collect()
    }

    /// The notice shown when a page with out-of-date views opens (P3D-052).
    pub fn model_view_notice(&mut self, page: ObjectId) {
        let names = self.outdated_model_views(page);
        if !names.is_empty() {
            self.status = format!(
                "{}: {}",
                self.i18n.tr("Model view not up to date"),
                names.join(", ")
            );
        }
    }

    /// Updates every unfrozen view of `page`; returns how many.
    pub fn update_model_views(&mut self, page: ObjectId) -> Result<usize, String> {
        let ids: Vec<ObjectId> = self
            .session()
            .ok_or("no project is open")?
            .doc
            .children(page)
            .filter(|o| o.class == mv::CLASS && !mv::frozen(o))
            .map(|o| o.id)
            .collect();
        for id in &ids {
            self.update_model_view(*id)?;
        }
        Ok(ids.len())
    }

    /// Freezes or unfreezes view `id` (P3D-052).
    pub fn freeze_model_view(&mut self, id: ObjectId, on: bool) -> Result<(), String> {
        self.commit_views(
            if on { "Freeze" } else { "Unfreeze" },
            vec![Change::set(id, mv::FROZEN_KEY, Value::Bool(on))],
        )
    }

    /// Center contents (P3D-052) of view `id`, updated.
    pub fn center_model_view(&mut self, id: ObjectId) -> Result<(), String> {
        self.commit_views("Center contents", vec![mv::center(id)])?;
        self.update_model_view(id)
    }

    /// Move contents (P3D-052): view `id`'s content `offset` mm from the frame centre.
    pub fn move_model_view(&mut self, id: ObjectId, offset: (f64, f64)) -> Result<(), String> {
        self.commit_views("Move contents", vec![mv::move_contents(id, offset)])?;
        self.update_model_view(id)
    }

    /// Move contents (P3D-052): the middle of view `id`'s content put at `to` on the page.
    pub(crate) fn place_view_contents(
        &mut self,
        id: ObjectId,
        to: seized_geom::Point,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mid = doc
            .get(id)
            .and_then(mv::frame)
            .ok_or("no such model view")?
            .center();
        self.move_model_view(id, (to.x - mid.x, to.y - mid.y))
    }

    /// The lines of view `id`'s content about its middle: what hangs on the cursor while it
    /// is moved.
    pub(crate) fn view_contents(&self, id: ObjectId) -> Vec<seized_geom::Shape> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let shapes: Vec<seized_geom::Shape> = mv::generated(doc, id)
            .into_iter()
            .filter(|o| o.class == seized_core::props::class::GRAPHICAL_ELEMENT)
            .filter_map(|o| seized_core::graphics::shape_of(o).cloned())
            .collect();
        let Some(all) = shapes.iter().map(|s| s.bounds()).reduce(Rect::union) else {
            return shapes;
        };
        let c = all.center();
        let t = seized_geom::Transform::translate(pt(-c.x, -c.y));
        shapes.iter().map(|s| s.transform(&t)).collect()
    }

    /// View `id` given `settings` (View and Display tabs, P3D-057) and updated.
    pub fn apply_model_view_settings(
        &mut self,
        id: ObjectId,
        settings: &Settings,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = mv::set(doc, id, settings)?;
        self.commit_views("Model view", changes)?;
        self.update_model_view(id)
    }

    /// Show/hide 3D objects (P3D-057) of view `id`: `hidden` is left out from now on,
    /// whatever its selection scheme said.
    pub fn apply_view_visibility(
        &mut self,
        id: ObjectId,
        hidden: Vec<ObjectId>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut s = doc
            .get(id)
            .and_then(Settings::of)
            .ok_or("no such model view")?;
        s.selection.clear();
        s.hidden = hidden;
        self.apply_model_view_settings(id, &s)
    }

    /// Opens Show/hide 3D objects for view `id`; not for a frozen one (P3D-057).
    pub fn open_view_visibility(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut s = doc
            .get(id)
            .and_then(Settings::of)
            .ok_or("no such model view")?;
        if s.frozen {
            return Err("Frozen model views are not changed".into());
        }
        s.hidden = mv::hidden(doc, &s, &ViewSchemes::of(&self.settings));
        self.model_views.toggle = Some((id, Objects::new(Purpose::Visibility, &s)));
        Ok(())
    }

    /// Reset moved property text (P3D-058): of the items selected in view `id`, of all of
    /// them when the view itself is selected.
    fn reset_selected_view_texts(&mut self, id: ObjectId) -> Result<(), String> {
        let page = self.element_selection.page.ok_or("Select a model view")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut items: Vec<ObjectId> = self
            .selected_elements(page)
            .into_iter()
            .filter_map(|o| mv::item_of(doc, &o))
            .collect();
        if items.is_empty() {
            let s = doc.get(id).and_then(Settings::of);
            items = s.map_or_else(Vec::new, |s| s.moved.iter().map(|(i, _)| *i).collect());
        }
        self.reset_model_view_labels(id, &items)
    }

    /// The model view the selection on the open page is, or belongs to.
    pub fn selected_model_view(&self) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let ids = self.element_selection.ids.iter();
        let mut found = ids
            .filter_map(|id| doc.get(*id))
            .map(|o| mv::view_of(doc, o));
        let first = found.next()??;
        found.all(|v| v == Some(first)).then_some(first)
    }

    /// The property texts of one model view the selection on `page` consists of, by item
    /// (P3D-058); none when anything else is selected too.
    pub(crate) fn selected_view_texts(&self, page: ObjectId) -> Vec<ObjectId> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let selected = self.selected_elements(page);
        let mut items: Vec<ObjectId> = selected
            .iter()
            .filter(|o| o.class == seized_core::props::class::TEXT)
            .filter_map(|o| mv::item_of(doc, o))
            .collect();
        let views: Vec<_> = selected.iter().map(|o| mv::view_of(doc, o)).collect();
        if items.len() != selected.len() || views.windows(2).any(|w| w[0] != w[1]) {
            return Vec::new();
        }
        items.sort();
        items.dedup();
        items
    }

    /// Moves the property texts of `items` in the selected view on `page` by `d`, each
    /// item's as one block, and keeps them selected.
    pub(crate) fn move_view_texts(
        &mut self,
        page: ObjectId,
        items: &[ObjectId],
        d: seized_geom::Point,
    ) -> Result<(), String> {
        let id = self.selected_model_view().ok_or("Select a model view")?;
        for item in items {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let changes = mv::move_label(doc, id, *item, (d.x, d.y))?;
            self.commit_views("Move property text", changes)?;
        }
        self.update_model_view(id)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let texts = mv::representation(doc, id, items)
            .into_iter()
            .filter(|t| {
                doc.get(*t)
                    .is_some_and(|o| o.class == seized_core::props::class::TEXT)
            })
            .collect();
        self.element_selection.page = Some(page);
        self.element_selection.ids = texts;
        Ok(())
    }

    /// `elements` with what the model views among them drew: it goes where they go.
    pub(crate) fn with_view_contents(&self, mut elements: Vec<Object>) -> Vec<Object> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return elements;
        };
        let known: std::collections::HashSet<ObjectId> = elements.iter().map(|o| o.id).collect();
        let drawn: Vec<Object> = elements
            .iter()
            .filter(|o| o.class == mv::CLASS)
            .flat_map(|o| mv::generated(doc, o.id))
            .filter(|o| !known.contains(&o.id))
            .cloned()
            .collect();
        elements.extend(drawn);
        elements
    }

    /// Reset moved property text (P3D-058) of `items` in view `id`.
    pub fn reset_model_view_labels(
        &mut self,
        id: ObjectId,
        items: &[ObjectId],
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = mv::reset_labels(doc, id, items)?;
        self.commit_views("Reset moved property text", changes)?;
        self.update_model_view(id)
    }

    /// Number views (P3D-053).
    pub fn number_model_views(&mut self, start: u64, digits: usize) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = mv::number(doc, start, digits);
        self.commit_views("Number views", changes)
    }

    /// Deletes views `ids` with their content.
    pub fn delete_model_views(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = ids.iter().flat_map(|id| mv::delete(doc, *id)).collect();
        self.commit_views("Delete model view", changes)
    }

    /// InsertModelView (AUTO-045).
    fn insert_model_view_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let invalid = |m: String| ActionError::InvalidArgument(m);
        let num = |k: &str, d: &str| -> Result<f64, ActionError> {
            c.get(k)
                .unwrap_or(d)
                .trim()
                .parse()
                .map_err(|_| invalid(format!("{k} is a number")))
        };
        let doc = &self
            .session()
            .ok_or_else(|| ActionError::Failed("no project is open".into()))?
            .doc;
        let page_name = c.get("PAGENAME").unwrap_or("").trim().to_string();
        let page =
            seized_core::page::find_by_full_name(doc, &page_name, None, &self.page_structure)
                .ok_or_else(|| invalid(format!("No page {page_name}")))?;
        let wanted = c.get("LAYOUTSPACE").unwrap_or("").trim().to_string();
        let structure = c.get("STRUCTURE").unwrap_or("").trim().to_string();
        let candidates: Vec<&Object> = seized_core::layout_space::layout_spaces(doc)
            .into_iter()
            .filter(|o| o.text(seized_core::layout_space::NAME_KEY) == wanted)
            .filter(|o| {
                let bare = structure.trim_start_matches(|ch: char| !ch.is_alphanumeric());
                structure.is_empty()
                    || seized_core::layout_space::structure_blocks()
                        .any(|b| o.text(b.key()) == bare)
            })
            .collect();
        let space = match candidates[..] {
            [one] => one.id,
            [] => return Err(invalid(format!("No layout space {wanted}"))),
            _ => {
                return Err(invalid(format!(
                    "Several layout spaces are named {wanted}: give STRUCTURE"
                )));
            }
        };
        let mut s = Settings::new(space);
        s.name = c.get("VIEWNAME").unwrap_or("").trim().to_string();
        let vp = c.get("VIEWPOINT").unwrap_or("0").trim().to_lowercase();
        // By number (0 default, below, above, left, right, front, back, SE, SW, NE, NW) or
        // by name.
        let by_number = [
            "front", "bottom", "top", "left", "right", "front", "rear", "se", "sw", "ne", "nw",
        ];
        let code = match vp.parse::<usize>() {
            Ok(n) => by_number
                .get(n)
                .copied()
                .ok_or_else(|| invalid(format!("No viewpoint {vp}")))?,
            Err(_) => match vp.as_str() {
                "below" => "bottom",
                "above" => "top",
                "back" => "rear",
                v => v,
            },
        };
        s.viewpoint =
            Viewpoint::from_code(code).ok_or_else(|| invalid(format!("No viewpoint {vp}")))?;
        let style = num("STYLE", "1")? as i64;
        s.style = Style::from_code(style).ok_or_else(|| invalid("STYLE is 0 to 4".into()))?;
        s.scale_mode = match num("SCALESETTING", "0")? as i64 {
            0 => ScaleMode::Automatic,
            1 => ScaleMode::Fit,
            2 => ScaleMode::Manual,
            _ => return Err(invalid("SCALESETTING is 0, 1 or 2".into())),
        };
        if s.scale_mode == ScaleMode::Manual {
            s.scale = c
                .get("SCALE")
                .and_then(|v| v.trim().trim_start_matches("1:").parse().ok())
                .filter(|n: &f64| *n > 0.0)
                .ok_or_else(|| invalid("SCALE is required for a manual scale".into()))?;
        }
        s.rotation = match num("ANGLE", "0")? as i64 {
            0 => 0,
            1 => 1,
            2 => 3,
            _ => return Err(invalid("ANGLE is 0, 1 or 2".into())),
        };
        s.set_kind(match num("VIEWTYPE", "0")? as i64 {
            0..=2 => mv::Kind::ModelView,
            3 => mv::Kind::CopperUnfold,
            4 => mv::Kind::DrillingView,
            _ => return Err(invalid("VIEWTYPE is 0 to 4".into())),
        });
        let labeling = seized_core::view_schemes::labeling_schemes(&self.settings);
        let selection = seized_core::view_schemes::selection_schemes(&self.settings);
        let dimensioning = seized_core::view_dimensions::schemes(&self.settings);
        let scheme = |key: &str, known: Vec<&String>| -> Result<String, ActionError> {
            let name = c.get(key).unwrap_or("").trim().to_string();
            match name.is_empty() || known.contains(&&name) {
                true => Ok(name),
                false => Err(invalid(format!("{key}: there is no scheme {name}"))),
            }
        };
        s.labeling = scheme("ITEMLABELING", labeling.keys().collect())?;
        if c.get("SELECTIONSCHEME")
            .is_some_and(|n| !n.trim().is_empty())
        {
            s.selection = scheme("SELECTIONSCHEME", selection.keys().collect())?;
        }
        s.dimensioning = scheme("DIMENSIONING", dimensioning.keys().collect())?;
        // ROOTELEMENTS: basic items by their navigator label or their id.
        let roots = c.get("ROOTELEMENTS").unwrap_or("").to_string();
        for name in roots
            .split([';', '#'])
            .map(str::trim)
            .filter(|n| !n.is_empty())
        {
            let item = seized_core::placement3d::items_in(doc, space)
                .into_iter()
                .find(|o| o.id.to_string() == name || seized_core::devices3d::label(doc, o) == name)
                .ok_or_else(|| invalid(format!("No item {name} in the layout space")))?;
            s.items.push(item.id);
        }
        let (x, y) = (num("X", "0")?, num("Y", "0")?);
        let (dx, dy) = (num("DX", "200")?, num("DY", "200")?);
        if dx <= 0.0 || dy <= 0.0 {
            return Err(invalid("DX and DY are positive".into()));
        }
        let frame = Rect {
            min: pt(x, y),
            max: pt(x + dx, y + dy),
        };
        let description = c.get("DESCRIPTION").unwrap_or("").trim().to_string();
        s.description = description;
        let id = self
            .insert_model_view(page, frame, &s)
            .map_err(ActionError::Failed)?;
        let name = self
            .session()
            .and_then(|s| s.doc.get(id))
            .map(|o| o.text(mv::NAME_KEY).to_string())
            .unwrap_or_default();
        c.set(seized_core::action::RESULT, name);
        c.set("OBJECTID", id.to_string());
        Ok(())
    }

    /// Preview (AUTO-045): the graphical preview opened on page `PAGENAME` or the macro file
    /// `MACRONAME` (a name without a folder is one of the macros folder) with SHOW 1, closed
    /// with SHOW 0.
    fn preview_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let show = c.get("SHOW").unwrap_or("1").trim() != "0";
        let open = crate::dock::contains(&self.dock, crate::dock::Tab::Preview);
        self.preview_macro = None;
        if show {
            let name = c.get("PAGENAME").unwrap_or("").trim().to_string();
            let file = c.get("MACRONAME").unwrap_or("").trim().to_string();
            if !name.is_empty() && !file.is_empty() {
                return Err(ActionError::InvalidArgument(
                    "give PAGENAME or MACRONAME".into(),
                ));
            }
            if !file.is_empty() {
                let path = self.macros_dir.join(&file);
                seized_store::macro_file::variants(&path)
                    .map_err(|e| ActionError::InvalidArgument(format!("{file}: {e}")))?;
                self.preview_macro = Some((path, self.selection()));
            }
            if !name.is_empty() {
                let doc = &self
                    .session()
                    .ok_or_else(|| ActionError::Failed("no project is open".into()))?
                    .doc;
                let page =
                    seized_core::page::find_by_full_name(doc, &name, None, &self.page_structure)
                        .ok_or_else(|| ActionError::InvalidArgument(format!("No page {name}")))?;
                self.selected_page = Some(page);
            }
        }
        if show != open {
            crate::dock::toggle_panel(&mut self.dock, &mut self.flyouts, crate::dock::Tab::Preview);
        }
        Ok(())
    }
}

/// The window of object dialog `d`; whether OK or Cancel was chosen.
fn objects_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut Objects,
) -> Option<bool> {
    let title = match d.purpose {
        Purpose::Basic => "3D object selection",
        Purpose::Visibility => "Show/hide 3D objects",
    };
    let mut answer = None;
    egui::Window::new(i.tr(title))
        .id(egui::Id::unique("model_view_objects"))
        .collapsible(false)
        .order(egui::Order::Foreground)
        .default_size([460.0, 420.0])
        .show(ctx, |ui| answer = objects::ui(state, ui, i, d));
    answer
}

/// The pop-up menu of the selected model view.
pub fn menu(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    for id in [
        "edit.model_view_update",
        "edit.model_view_center",
        "edit.model_view_move",
        "edit.model_view_visibility",
        "edit.model_view_reset_texts",
        "edit.model_view_open_space",
        "edit.model_view_properties",
    ] {
        let label = state.actions.get(id).map_or("", |d| d.label);
        let button = egui::Button::new(i.tr(label));
        if ui.add_enabled(state.action_enabled(id), button).clicked() {
            state.pending_action = Some((id.into(), ActionContext::new()));
            ui.close();
        }
    }
}

/// The windows of model views.
pub fn windows(state: &mut AppState, ctx: &egui::Context) {
    manager::window(state, ctx);
    dialog::window(state, ctx);
    if let Some((id, mut d)) = state.model_views.toggle.take() {
        let i = state.i18n.clone();
        match objects_window(state, ctx, &i, &mut d) {
            None => state.model_views.toggle = Some((id, d)),
            Some(false) => {}
            Some(true) => {
                if let Err(e) = state.apply_view_visibility(id, d.hidden.into_iter().collect()) {
                    state.status = e;
                }
            }
        }
    }
}

/// The commands of the program's windows; the actions for scripts follow in [`register`].
fn register_commands(r: &mut ActionRegistry<AppState>) {
    for (id, label, description, kind) in [
        (
            "tools.model_views",
            "Model views…",
            "List, update, freeze and number the project's model views, and generate pages of them",
            mv::Kind::ModelView,
        ),
        (
            "tools.drilling_views",
            "2D drilling views…",
            "List, update, freeze and number the project's 2D drilling views, and generate pages of them",
            mv::Kind::DrillingView,
        ),
        (
            "tools.copper_unfolds",
            "Copper unfolds…",
            "List, update, freeze and number the project's copper unfolds, and generate pages of them",
            mv::Kind::CopperUnfold,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description).ui_only(),
            move |s: &mut AppState, _| {
                s.model_views.manager = Some(Manager::new(kind));
                Ok(())
            },
        );
        r.enabled_when(id, AppState::has_project);
    }
    type Run = fn(&mut AppState, ObjectId) -> Result<(), String>;
    let commands: [(&str, &str, &str, bool, Run); 6] = [
        (
            "edit.model_view_update",
            "Update model view",
            "Draw the selected model view anew from its layout space",
            true,
            |s, id| s.update_model_view(id),
        ),
        (
            "edit.model_view_center",
            "Center contents",
            "Put the selected model view's content in the middle of its frame",
            true,
            |s, id| s.center_model_view(id),
        ),
        (
            "edit.model_view_reset_texts",
            "Reset moved property text",
            "Put the moved property texts of the selected items of a model view back",
            true,
            |s, id| s.reset_selected_view_texts(id),
        ),
        (
            "edit.model_view_visibility",
            "Show/hide 3D objects…",
            "Choose which 3D objects the selected model view shows",
            false,
            |s, id| s.open_view_visibility(id),
        ),
        (
            "edit.model_view_properties",
            "Model view properties…",
            "Show and change the properties of the selected model view",
            false,
            |s, id| {
                s.open_model_view(id);
                Ok(())
            },
        ),
        (
            "edit.model_view_move",
            "Move contents",
            "Place the selected model view's content in its frame with a click",
            false,
            |s, id| {
                s.start_tool(crate::tools::Tool::MoveViewContents { view: id });
                Ok(())
            },
        ),
    ];
    for (id, label, description, changes, run) in commands {
        let def = ActionDef::new(id, label, description);
        let def = if changes {
            def.effect(seized_core::action::Effect::Edit)
        } else {
            def.ui_only()
        };
        r.register(def, move |s: &mut AppState, _| {
            let view = s
                .selected_model_view()
                .ok_or_else(|| ActionError::Failed("Select a model view".into()))?;
            run(s, view).map_err(ActionError::Failed)
        });
        r.enabled_when(id, |s| s.can_edit() && s.selected_model_view().is_some());
    }
    // P3D-044.
    r.register(
        ActionDef::new(
            "edit.model_view_open_space",
            "Open layout space",
            "Open the layout space the selected model view shows",
        )
        .ui_only()
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            let view = s.selected_model_view();
            let doc = s.session().map(|s| &s.doc);
            let space = doc.zip(view).and_then(|(d, v)| mv::Settings::of(d.get(v)?));
            let space = space.ok_or_else(|| ActionError::Failed("Select a model view".into()))?;
            s.open_layout_space(space.space)
                .map_err(ActionError::Failed)
        },
    );
    r.enabled_when("edit.model_view_open_space", |s| {
        s.selected_model_view().is_some()
    });
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    register_commands(r);
    const INSERT: &[Param] = &[
        Param::required("LAYOUTSPACE", "The layout space by name"),
        Param::optional(
            "STRUCTURE",
            "Its structure identifier when the name is ambiguous",
            "",
        ),
        Param::required("PAGENAME", "The page's full name"),
        Param::required("X", "Lower left corner, mm"),
        Param::required("Y", "Lower left corner, mm"),
        Param::required("DX", "Width, mm"),
        Param::required("DY", "Height, mm"),
        Param::required("VIEWNAME", "The view name; empty: the next number"),
        Param::optional("DESCRIPTION", "The view description", ""),
        Param::optional(
            "ANGLE",
            "0 none, 1 rotated 90 degrees counter-clockwise, 2 clockwise",
            "0",
        ),
        Param::optional(
            "STYLE",
            "0 wire frame, 1 hidden lines, 2 shaded, 3 hidden lines simplified, 4 shaded simplified",
            "1",
        ),
        Param::optional(
            "VIEWPOINT",
            "0 default, 1 below, 2 above, 3 left, 4 right, 5 front, 6 back, 7 SE, 8 SW, 9 NE, 10 NW, or the name",
            "0",
        ),
        Param::optional(
            "ROOTELEMENTS",
            "Basic items by their labels or ids, separated by ; or #",
            "",
        ),
        Param::optional("SCALESETTING", "0 automatic, 1 fit, 2 manual", "0"),
        Param::optional("SCALE", "With SCALESETTING 2: n of 1:n", ""),
        Param::optional(
            "VIEWTYPE",
            "0 undefined, 1 cabinet, 2 EMI (these three model views), 3 copper unfold, 4 2D drilling view",
            "0",
        ),
        Param::optional(
            "SELECTIONSCHEME",
            "The item selection scheme of a model view; empty: the default one",
            "",
        ),
        Param::optional("ITEMLABELING", "The item labeling scheme; empty: off", ""),
        Param::optional(
            "DIMENSIONING",
            "The scheme for automatic dimensioning; empty: off",
            "",
        ),
        Param::optional("OBJECTID", "Returned: the id of the new view", ""),
    ];
    const PREVIEW: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::optional("PAGENAME", "The page shown", ""),
        Param::optional(
            "MACRONAME",
            "The window or page macro shown instead: a file, by name or below the macros folder",
            "",
        ),
        Param::optional("SHOW", "1 open, 0 close", "1"),
    ];
    r.register(
        ActionDef::new(
            "Preview",
            "Preview",
            "Open or close the graphical preview, on a page or a macro",
        )
        .params(PREVIEW)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.preview_action(c),
    );
    r.register(
        ActionDef::new(
            "InsertModelView",
            "Insert model view",
            "Insert a model view of a layout space into a frame on the selected page",
        )
        .params(INSERT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.insert_model_view_action(c),
    );
    const GENERATE: &[Param] = &[
        Param::optional("PROJECTNAME", "The project; the open one when empty", ""),
        Param::required("TEMPLATE", "The model view template by name"),
    ];
    r.register(
        ActionDef::new(
            "GenerateModelViewPages",
            "Generate model view pages",
            "Generate a page with a model view per basic item a model view template matches",
        )
        .params(GENERATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let name = c.get("TEMPLATE").unwrap_or("").to_string();
            let t = s
                .model_view_templates()
                .remove(&name)
                .map(|t| t.value)
                .ok_or_else(|| ActionError::InvalidArgument(format!("No template {name}")))?;
            let pages = s
                .generate_view_pages(&name, &t, false)
                .map_err(ActionError::Failed)?;
            c.set(seized_core::action::RESULT, pages.len().to_string());
            Ok(())
        },
    );
    const UPDATE: &[Param] = &[Param::optional(
        "COMPLETEPROJECT",
        "1 the views of every page; 0 (default) those of the selected pages",
        "0",
    )
    .one_of(&["0", "1"])];
    r.register(
        ActionDef::new(
            "UpdateModelViews",
            "Update model views",
            "Update the unfrozen model views of the selected pages or the project from their layout spaces; result is how many changed",
        )
        .params(UPDATE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let pages = if c.get("COMPLETEPROJECT") == Some("1") {
                s.pages_in_order()
            } else {
                s.selection()
            };
            if pages.is_empty() {
                return Err(ActionError::Failed("Select a page first".into()));
            }
            let mut n = 0;
            // PRJ-076: the views on pages of the user's working section.
            for page in pages.into_iter().filter(|p| s.in_section(*p)).collect::<Vec<_>>() {
                n += s.update_model_views(page).map_err(ActionError::Failed)?;
            }
            c.set(seized_core::action::RESULT, n.to_string());
            Ok(())
        },
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::page::PageType;
    use seized_core::view_template as vt;

    #[test]
    fn a_dimension_in_a_view_shows_the_true_length() {
        // GED-065: 60 mm on paper in a view at 1:10, once from the middle of two points.
        use seized_geom::{DimKind, Shape};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let page = s
            .create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        let mut settings = Settings::new(space);
        settings.scale_mode = mv::ScaleMode::Manual;
        settings.scale = 10.0;
        let frame = Rect {
            min: pt(100.0, 100.0),
            max: pt(200.0, 250.0),
        };
        s.insert_model_view(page, frame, &settings).unwrap();
        let mut measure = |picks: [(f64, f64, bool); 4]| {
            let tool =
                crate::dimension_ui::DimTool::new(DimKind::Aligned, seized_geom::Chain::Single);
            s.tools.active = crate::tools::Tool::Dimension(tool);
            for (x, y, middle) in picks {
                s.dimension_pick(page, pt(x, y), 1.0, middle).unwrap();
            }
            let content = s.page_content(page).unwrap();
            let mut labels = content.items.iter().filter_map(|it| match &it.shape {
                Shape::Dimension(d) => Some((d.points[0], it.dim.as_ref()?.0.labels[0].0.clone())),
                _ => None,
            });
            labels.next_back().unwrap()
        };
        let from_middle = measure([
            (120.0, 120.0, true),
            (120.0, 140.0, true),
            (180.0, 130.0, false),
            (150.0, 150.0, false),
        ]);
        assert_eq!(from_middle, (pt(120.0, 130.0), "600".to_string()));
        let outside = measure([
            (20.0, 60.0, false),
            (80.0, 60.0, false),
            (50.0, 70.0, false),
            (50.0, 70.0, false),
        ]);
        assert_eq!(outside.1, "60", "beside the view paper counts");
    }

    #[test]
    fn insert_model_view_with_style_3_gives_a_simplified_hidden_line_front_view() {
        // AUTO-045 AC; P3D-052 AC through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let page = s
            .create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        let mut c = ActionContext::new();
        for (k, v) in [
            ("LAYOUTSPACE", "1"),
            ("PAGENAME", "/1"),
            ("X", "10"),
            ("Y", "10"),
            ("DX", "290"),
            ("DY", "290"),
            ("VIEWNAME", ""),
            ("STYLE", "3"),
            ("VIEWPOINT", "front"),
            ("ITEMLABELING", seized_core::view_schemes::DEFAULT),
            ("VIEWTYPE", "1"),
            ("ROOTELEMENTS", &panel.to_string()),
        ] {
            c.set(k, v);
        }
        s.insert_model_view_action(&mut c).unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("1"));
        let doc = &s.session().unwrap().doc;
        let view = mv::views(doc)[0];
        assert_eq!(c.get("OBJECTID"), Some(view.id.to_string().as_str()));
        assert_eq!(Settings::of(view).unwrap().items, [panel]);
        let set = Settings::of(view).unwrap();
        assert_eq!(set.style, Style::HiddenLinesSimplified);
        assert_eq!(set.viewpoint, Viewpoint::Front);
        assert!(!mv::generated(doc, view.id).is_empty());
        let id = view.id;
        assert!(s.outdated_model_views(page).is_empty());
        // Deleting the panel: the notice, then Update empties the view.
        s.delete_items_3d(&[panel]).unwrap();
        s.model_view_notice(page);
        assert!(s.status.contains("not up to date"), "{}", s.status);
        assert_eq!(s.update_model_views(page).unwrap(), 1);
        assert!(mv::generated(&s.session().unwrap().doc, id).is_empty());
        // Frozen views are left alone; numbering renames.
        s.freeze_model_view(id, true).unwrap();
        assert_eq!(s.update_model_views(page).unwrap(), 0);
        s.number_model_views(1, 3).unwrap();
        assert_eq!(
            s.session().unwrap().doc.get(id).unwrap().text(mv::NAME_KEY),
            "001"
        );
        c.set("ROOTELEMENTS", "");
        let mut bad = c.clone();
        bad.set("VIEWPOINT", "up");
        assert!(s.insert_model_view_action(&mut bad).is_err());
        let mut manual = c.clone();
        manual.set("SCALESETTING", "2");
        assert!(
            s.insert_model_view_action(&mut manual).is_err(),
            "SCALE is required"
        );
        manual.set("SCALE", "10");
        manual.set("VIEWPOINT", "5");
        manual.set("ANGLE", "2");
        s.insert_model_view_action(&mut manual).unwrap();
        let doc = &s.session().unwrap().doc;
        let v = Settings::of(mv::views(doc)[1]).unwrap();
        assert_eq!(
            (v.scale, v.rotation, v.viewpoint),
            (10.0, 3, Viewpoint::Front)
        );
        // Preview: opened and closed.
        let mut p = ActionContext::new();
        p.set("PAGENAME", "/1");
        s.preview_action(&mut p).unwrap();
        assert!(crate::dock::contains(&s.dock, crate::dock::Tab::Preview));
        // A macro that is none is refused; a page and a macro together too.
        let mut m = ActionContext::from([("MACRONAME", "none.sschwm")]);
        assert!(s.preview_action(&mut m).is_err());
        let file = s.macros_dir.join("a.sschwm");
        let empty = seized_core::macros::Variant::new('A');
        let new = seized_store::macro_file::NewVariant {
            name: "a",
            kind: seized_core::macros::Kind::Window,
            variant: &empty,
            elements: Vec::new(),
            dts: &Default::default(),
            page: None,
            preview: None,
        };
        seized_store::macro_file::save(&file, new, false).unwrap();
        m.set("MACRONAME", "a.sschwm");
        s.preview_action(&mut m).unwrap();
        assert_eq!(s.preview_macro.as_ref().map(|(f, _)| f), Some(&file));
        m.set("PAGENAME", "/1");
        assert!(s.preview_action(&mut m).is_err());
        p.set("SHOW", "0");
        s.preview_action(&mut p).unwrap();
        assert!(s.preview_macro.is_none());
        assert!(!crate::dock::contains(&s.dock, crate::dock::Tab::Preview));
    }

    #[test]
    fn a_views_items_are_hidden_its_labels_moved_and_reset_through_the_app() {
        // P3D-057, P3D-058 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let page = s
            .create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        let mut set = Settings::new(space);
        set.viewpoint = Viewpoint::Top;
        set.labeling = seized_core::view_schemes::DEFAULT.into();
        let frame = Rect {
            min: pt(0.0, 0.0),
            max: pt(200.0, 200.0),
        };
        let view = s.insert_model_view(page, frame, &set).unwrap();
        let count = |s: &AppState| mv::generated(&s.session().unwrap().doc, view).len();
        let all = count(&s);
        assert!(all > 0);
        let doc = &s.session().unwrap().doc;
        let texts = mv::representation(doc, view, &[panel]);
        s.element_selection.page = Some(page);
        s.element_selection.ids = texts.into_iter().collect();
        s.move_view_texts(page, &[panel], pt(4.0, 0.0)).unwrap();
        let o = s.session().unwrap().doc.get(view).unwrap().clone();
        assert_eq!(Settings::of(&o).unwrap().moved, [(panel, (4.0, 0.0))]);
        s.reset_model_view_labels(view, &[panel]).unwrap();
        let o = s.session().unwrap().doc.get(view).unwrap().clone();
        assert!(Settings::of(&o).unwrap().moved.is_empty());
        let mut hidden = Settings::of(&o).unwrap();
        hidden.hidden = vec![panel];
        hidden.selection.clear();
        s.apply_model_view_settings(view, &hidden).unwrap();
        assert_eq!(count(&s), 0, "nothing left to draw");
    }

    #[test]
    fn a_drilling_view_through_the_app() {
        // MFG-017: a 2D drilling view of a panel with a cut-out; MFG-018: its legend.
        use seized_core::drilling::{self as dr, Cutout, DrillType, Subtype};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let c = Cutout {
            kind: DrillType::Drill,
            subtype: Subtype::Square,
            at: (100.0, 100.0),
            angle: 0.0,
            dimensions: [8.0, 0.0, 0.0],
            outline: String::new(),
            always: false,
        };
        let o = dr::insert(doc, doc.get(surface).unwrap(), &c).unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("cut", vec![seized_core::command::Change::Insert(o)])
            .unwrap();
        let page = s
            .create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        let mut set = Settings::new(space);
        set.items = vec![panel];
        set.drilling = true;
        let frame = Rect {
            min: pt(0.0, 0.0),
            max: pt(200.0, 200.0),
        };
        let view = s.insert_model_view(page, frame, &set).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(seized_core::drilling_view::cut_outs(doc, view).len(), 1);
        assert_eq!(seized_core::drilling_view::records(doc).len(), 1);
        // MFG-018: its legend hangs on the cursor, once.
        s.selected_page = Some(page);
        s.start_cut_out_legends().unwrap();
        s.pick_with(page, pt(210.0, 200.0), 1.0, false).unwrap();
        assert_eq!(s.tools.active, crate::tools::Tool::Idle);
        let doc = &s.session().unwrap().doc;
        let legend = seized_core::report::report_blocks(doc)
            .into_iter()
            .find(|b| {
                b.text(seized_core::report::TYPE_KEY) == seized_core::drilling_view::CUT_OUT_LEGEND
            })
            .unwrap();
        assert_eq!(seized_core::report::embedded_page(legend), Some(page));
        assert!(s.start_cut_out_legends().is_err(), "the view has one");
    }

    /// Passes mounting panels.
    pub(crate) fn panels() -> seized_core::filter::Filter {
        use seized_core::filter::{Criterion, Filter, Operator, Row};
        let key = seized_core::function::DEFINITION_KEY;
        Filter {
            rows: vec![Row::Criterion(Criterion::new(
                key,
                Operator::Equal,
                "Mounting panel",
            ))],
        }
    }

    #[test]
    fn a_template_takes_its_pages_from_a_macro_and_project_reports_keep_them() {
        // P3D-054: the view, prepared by hand and saved in a macro, on a page per panel.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.macros_dir = tmp.path().to_path_buf();
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        for space in [space, s.new_layout_space().unwrap()] {
            s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        }
        let page = s
            .create_page("90", PageType::PanelLayout, "", "", "")
            .unwrap();
        let mut set = Settings::new(space);
        set.viewpoint = Viewpoint::Top;
        set.edge_width = 0.7;
        let frame = Rect {
            min: pt(30.0, 40.0),
            max: pt(230.0, 240.0),
        };
        let view = s.insert_model_view(page, frame, &set).unwrap();
        s.element_selection.page = Some(page);
        s.element_selection.ids = [view].into();
        let saved = |s: &mut AppState, name: &str| {
            let Some(crate::state::Dialog::SaveMacro(mut d)) = s.dialog.take() else {
                panic!("no dialog");
            };
            d.name = name.into();
            s.save_macro(&d, false).unwrap();
        };
        s.ask_save_macro().unwrap();
        saved(&mut s, "window");
        crate::navigator::select_pages(&mut s, &[page]);
        s.ask_save_page_macro().unwrap();
        saved(&mut s, "page");
        s.delete_model_views(&[view]).unwrap();
        let mut t = vt::Template {
            filter: Some(panels()),
            view_description: seized_core::view_template::Description {
                text: "Panel".into(),
                ..Default::default()
            },
            trade: Some(seized_core::trade::Trade::Hydraulics),
            ..vt::Template::default()
        };
        let views = |s: &AppState| -> Vec<(ObjectId, Settings)> {
            mv::views(&s.session().unwrap().doc)
                .into_iter()
                .map(|v| (v.id, Settings::of(v).unwrap()))
                .collect()
        };
        for (n, file) in ["window.sschwm", "page.sschpm"].into_iter().enumerate() {
            t.macro_file = file.into();
            let name = format!("Panels {file}");
            s.save_model_view_template(&name, &t).unwrap();
            let pages = s.generate_view_pages(&name, &t, false).unwrap();
            assert_eq!(pages.len(), 2, "{file}");
            for page in pages {
                let doc = &s.session().unwrap().doc;
                assert_eq!(
                    seized_core::trade::of_page(doc.get(page).unwrap()),
                    Some(seized_core::trade::Trade::Hydraulics)
                );
                let view = doc.children(page).find_map(Settings::of).unwrap();
                assert_eq!((view.viewpoint, view.edge_width), (Viewpoint::Top, 0.7));
                assert_eq!(view.description, "Panel");
                assert_eq!(view.items.len(), 1);
            }
            assert_eq!(views(&s).len(), 2 * (n + 1), "{file}");
        }
        let made = views(&s);
        for (id, _) in &made {
            assert!(!mv::generated(&s.session().unwrap().doc, *id).is_empty());
        }
        // Project reports update them instead of making more.
        s.generate_project_reports().unwrap();
        assert_eq!(views(&s), made);
        // A macro without a view of the kind is no use.
        t.kind = mv::Kind::DrillingView;
        assert!(s.generate_view_pages("Panels", &t, false).is_err());
    }

    #[test]
    fn a_template_filtering_three_panels_generates_three_pages() {
        // P3D-054 AC through the application and its action.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        for _ in 0..3 {
            let space = s.new_layout_space().unwrap();
            s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        }
        // Page 1 exists: generation starts past it.
        s.create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        let t = vt::Template {
            filter: Some(panels()),
            ..vt::Template::default()
        };
        s.save_model_view_template("Panels", &t).unwrap();
        let mut c = ActionContext::new();
        c.set("TEMPLATE", "Panels");
        let action = crate::actions::build_registry();
        action
            .execute(&mut s, "GenerateModelViewPages", &mut c)
            .unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("3"));
        let doc = &s.session().unwrap().doc;
        assert_eq!(mv::views(doc).len(), 3);
        let names: Vec<String> = mv::views(doc)
            .iter()
            .map(|v| {
                doc.get(v.parent.unwrap())
                    .unwrap()
                    .text("page_name")
                    .to_string()
            })
            .collect();
        assert_eq!(names, ["2", "3", "4"]);
        // UpdateModelViews: the selected pages' views, or every page's.
        let page = mv::views(doc)[0].parent.unwrap();
        crate::navigator::select_pages(&mut s, &[page]);
        for (complete, updated) in [("0", "1"), ("1", "3")] {
            let mut c = ActionContext::from([("COMPLETEPROJECT", complete)]);
            action.execute(&mut s, "UpdateModelViews", &mut c).unwrap();
            assert_eq!(c.get(seized_core::action::RESULT), Some(updated));
        }
        let mut none = ActionContext::new();
        none.set("TEMPLATE", "Nope");
        assert!(
            action
                .execute(&mut s, "GenerateModelViewPages", &mut none)
                .is_err()
        );
    }
}
