//! Model views in the application (T8.15, ADR-0124; spec P3D-049…053, AUTO-045): inserting a
//! view into a frame, updating, freezing and numbering views, the out-of-date notice, and the
//! `InsertModelView` and `UpdateModelViews` actions.

use std::sync::Arc;

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param};
use seized_core::command::Change;
use seized_core::model_view::{self as mv, ScaleMode, Settings, Style};
use seized_core::object::{Object, ObjectId};
use seized_core::value::Value;
use seized_geom::model3d::Model;
use seized_geom::view3d::Viewpoint;
use seized_geom::{Rect, pt};

use crate::state::AppState;

/// The Model views dialog (P3D-053) with the View tab of a new view (P3D-050).
#[derive(Debug, Clone, PartialEq)]
pub struct ModelViewsDialog {
    /// The new view's settings; its layout space is chosen from the list.
    pub settings: Settings,
    /// The frame on the open page: two corners, mm.
    pub frame: (f64, f64, f64, f64),
    /// The Display tab: one property key per line.
    pub labels: String,
    pub start: u64,
    pub digits: usize,
    /// Move contents: the content's offset from the frame centre, mm; also the step of Move
    /// property text.
    pub offset: (f64, f64),
    /// The view whose details are shown: visibility, labels, legend.
    pub selected: Option<ObjectId>,
    /// The Templates tab (P3D-054): name, filter and start page; the view settings and frame
    /// come from the View fields.
    pub template_name: String,
    pub template_filter: String,
    pub template_start: u32,
}

impl ModelViewsDialog {
    pub fn new(space: ObjectId) -> ModelViewsDialog {
        ModelViewsDialog {
            settings: Settings::new(space),
            frame: (20.0, 20.0, 200.0, 200.0),
            labels: String::new(),
            start: 1,
            digits: 0,
            offset: (0.0, 0.0),
            selected: None,
            template_name: String::new(),
            template_filter: String::new(),
            template_start: 1,
        }
    }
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

    /// Insert model view (P3D-050): a view of `settings` in `frame` on `page`, generated at
    /// once.
    pub fn insert_model_view(
        &mut self,
        page: ObjectId,
        frame: Rect,
        settings: &Settings,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, insert) = mv::new(doc, page, frame, settings);
        self.commit_views("Insert model view", vec![insert])?;
        self.update_model_view(id)?;
        Ok(id)
    }

    /// Update (P3D-052) of view `id`.
    pub fn update_model_view(&mut self, id: ObjectId) -> Result<(), String> {
        let changes = {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let look = mv::Look::of(&self.settings);
            let from = mv::Sources {
                models: &|o| self.view_model(o),
                outline: &|name| self.outline_shape(name),
            };
            mv::update(doc, id, from, &self.display_format(), &self.lang, &look)?
        };
        self.commit_views("Update model view", changes)
    }

    /// The views of `page` that no longer show their layout space (P3D-052), by name.
    pub fn outdated_model_views(&self, page: ObjectId) -> Vec<String> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let from = mv::Sources {
            models: &|o| self.view_model(o),
            outline: &|name| self.outline_shape(name),
        };
        let fmt = self.display_format();
        s.doc
            .children(page)
            .filter(|o| o.class == mv::CLASS && !mv::frozen(o))
            .filter(|o| mv::outdated(&s.doc, o, from, &fmt))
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

    /// Move property text (P3D-058): `item`'s labels in view `id` moved by `delta` mm.
    pub fn move_model_view_label(
        &mut self,
        id: ObjectId,
        item: ObjectId,
        delta: (f64, f64),
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = mv::move_label(doc, id, item, delta)?;
        self.commit_views("Move property text", changes)?;
        self.update_model_view(id)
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

    /// The view page templates (P3D-054).
    pub fn model_view_templates(&self) -> seized_core::numbering::Schemes<mv::Template> {
        seized_core::numbering::read_schemes(&self.settings.text(mv::TEMPLATES_SETTING))
    }

    /// Saves `template` under `name` in the project settings.
    pub fn save_model_view_template(
        &mut self,
        name: &str,
        template: &mv::Template,
    ) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Enter a template name".into());
        }
        let mut all = self.model_view_templates();
        all.insert(
            name.to_string(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: template.clone(),
            },
        );
        self.set_setting(
            mv::TEMPLATES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&all)),
        )
    }

    /// Generate report (P3D-054): a panel layout page per basic item `template` matches,
    /// numbered from its start page past the names taken, each with a model view. With
    /// `replace`, an item the project already has such views of gets no new page: those views
    /// take the template's settings. Returns the pages generated or changed.
    pub fn generate_view_pages(
        &mut self,
        template: &mv::Template,
        replace: bool,
    ) -> Result<Vec<ObjectId>, String> {
        let matches = template.matches(&self.session().ok_or("no project is open")?.doc);
        if matches.is_empty() {
            return Err("The template's filter matches no item".into());
        }
        let mut pages = Vec::new();
        let mut number = template.start_page.max(1);
        for (space, item) in matches {
            let settings = template.settings(space, item);
            let existing: Vec<(ObjectId, ObjectId, String)> = if replace {
                let doc = &self.session().ok_or("no project is open")?.doc;
                template
                    .existing(doc, space, item)
                    .into_iter()
                    .filter_map(|o| Some((o.id, o.parent?, o.text(mv::NAME_KEY).to_string())))
                    .collect()
            } else {
                Vec::new()
            };
            if !existing.is_empty() {
                for (id, page, name) in existing {
                    let named = Settings {
                        name,
                        ..settings.clone()
                    };
                    self.apply_model_view_settings(id, &named)?;
                    pages.push(page);
                }
                continue;
            }
            let page = loop {
                match self.create_page(
                    &number.to_string(),
                    seized_core::page::PageType::PanelLayout,
                    &template.description,
                    "",
                    "",
                ) {
                    Ok(p) => break p,
                    // The name is taken: the next number.
                    Err(_) if number < template.start_page.max(1) + 10_000 => number += 1,
                    Err(e) => return Err(e),
                }
            };
            number += 1;
            self.insert_model_view(page, template.frame(), &settings)?;
            pages.push(page);
        }
        Ok(pages)
    }

    /// Number views (P3D-053).
    pub fn number_model_views(&mut self, start: u64, digits: usize) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = mv::number(doc, start, digits);
        self.commit_views("Number views", changes)
    }

    /// Deletes view `id` with its content.
    pub fn delete_model_view(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = mv::delete(doc, id);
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
        // ROOTELEMENTS: basic items by their navigator label, separated by ;.
        let roots = c.get("ROOTELEMENTS").unwrap_or("").to_string();
        for name in roots.split(';').map(str::trim).filter(|n| !n.is_empty()) {
            let item = seized_core::placement3d::items_in(doc, space)
                .into_iter()
                .find(|o| seized_core::devices3d::label(doc, o) == name)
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
        let id = self
            .insert_model_view(page, frame, &s)
            .map_err(ActionError::Failed)?;
        if !description.is_empty() {
            self.commit_views(
                "Insert model view",
                vec![Change::set(
                    id,
                    mv::DESCRIPTION_KEY,
                    Value::Text(description),
                )],
            )
            .map_err(ActionError::Failed)?;
        }
        let name = self
            .session()
            .and_then(|s| s.doc.get(id))
            .map(|o| o.text(mv::NAME_KEY).to_string())
            .unwrap_or_default();
        c.set(seized_core::action::RESULT, name);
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

/// The selected view: its id, settings and the items of its layout space with labels.
type Details = (ObjectId, Settings, Vec<(ObjectId, String)>);

/// What the dialog asks for.
enum Ask {
    Insert,
    Update(ObjectId),
    Freeze(ObjectId, bool),
    Delete(ObjectId),
    Open(ObjectId),
    Number,
    Center(ObjectId),
    Move(ObjectId),
    Select(ObjectId),
    Apply(ObjectId, Box<Settings>),
    MoveLabel(ObjectId, ObjectId),
    ResetLabel(ObjectId, ObjectId),
    SaveTemplate,
    Generate,
    LoadTemplate(String),
}

/// The Model views window (P3D-053): views by layout space with their pages, Update, Freeze,
/// Delete and Open page; Number views; and inserting a view on the open page (P3D-050).
pub fn window(state: &mut AppState, ctx: &eframe::egui::Context) {
    use eframe::egui;
    let Some(mut d) = state.model_views.take() else {
        return;
    };
    let i = state.i18n.clone();
    let edit = state.can_edit();
    let mut ask = None;
    let mut open = true;
    let rows: Vec<(ObjectId, String, String, String, bool, bool)> = {
        let Some(s) = state.session() else {
            return;
        };
        let from = mv::Sources {
            models: &|o| state.view_model(o),
            outline: &|name| state.outline_shape(name),
        };
        let fmt = state.display_format();
        mv::views(&s.doc)
            .into_iter()
            .map(|o| {
                let space = Settings::of(o)
                    .and_then(|x| s.doc.get(x.space))
                    .map(seized_core::layout_space::label)
                    .unwrap_or_default();
                let page = o
                    .parent
                    .and_then(|p| s.doc.get(p))
                    .map(|p| seized_core::page::PageRef(p).full_name(&state.page_structure))
                    .unwrap_or_default();
                (
                    o.id,
                    o.text(mv::NAME_KEY).to_string(),
                    space,
                    page,
                    mv::frozen(o),
                    mv::outdated(&s.doc, o, from, &fmt),
                )
            })
            .collect()
    };
    let spaces: Vec<(ObjectId, String)> = state
        .session()
        .map(|s| {
            seized_core::layout_space::layout_spaces(&s.doc)
                .into_iter()
                .map(|o| (o.id, seized_core::layout_space::label(o)))
                .collect()
        })
        .unwrap_or_default();
    let templates: Vec<String> = state.model_view_templates().into_keys().collect();
    let details: Option<Details> = d.selected.and_then(|view| {
        let s = state.session()?;
        let o = s.doc.get(view)?;
        let settings = Settings::of(o)?;
        let items = seized_core::placement3d::items_in(&s.doc, settings.space)
            .into_iter()
            .map(|x| (x.id, seized_core::devices3d::label(&s.doc, x)))
            .collect();
        Some((view, settings, items))
    });
    egui::Window::new(i.tr("Model views"))
        .open(&mut open)
        .default_width(640.0)
        .show(ctx, |ui| {
            egui::Grid::new("model_views").striped(true).show(ui, |ui| {
                for h in ["View name", "Layout space", "Page", "Frozen", ""] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (id, name, space, page, frozen, outdated) in &rows {
                    if *outdated {
                        ui.label(format!("{name} *"))
                            .on_hover_text(i.tr("Model view not up to date"));
                    } else {
                        ui.label(name);
                    }
                    ui.label(space);
                    ui.label(page);
                    let mut f = *frozen;
                    if ui
                        .add_enabled(edit, egui::Checkbox::without_text(&mut f))
                        .changed()
                    {
                        ask = Some(Ask::Freeze(*id, f));
                    }
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(edit && !frozen, egui::Button::new(i.tr("Update")))
                            .clicked()
                        {
                            ask = Some(Ask::Update(*id));
                        }
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr("Delete")))
                            .clicked()
                        {
                            ask = Some(Ask::Delete(*id));
                        }
                        if ui.button(i.tr("Open page")).clicked() {
                            ask = Some(Ask::Open(*id));
                        }
                        if ui.button(i.tr("Details")).clicked() {
                            ask = Some(Ask::Select(*id));
                        }
                        if ui
                            .add_enabled(
                                edit && !frozen,
                                egui::Button::new(i.tr("Center contents")),
                            )
                            .clicked()
                        {
                            ask = Some(Ask::Center(*id));
                        }
                        if ui
                            .add_enabled(edit && !frozen, egui::Button::new(i.tr("Move contents")))
                            .clicked()
                        {
                            ask = Some(Ask::Move(*id));
                        }
                    });
                    ui.end_row();
                }
            });
            // P3D-055, P3D-057, P3D-058: the selected view's legend, labels and visibility.
            if let Some((view, settings, items)) = &details {
                ui.separator();
                ui.strong(format!("{} {}", i.tr("View"), settings.name));
                let mut s2 = settings.clone();
                let mut changed = ui
                    .add_enabled(
                        edit,
                        egui::Checkbox::new(
                            &mut s2.suppress_legend,
                            i.tr(if s2.drilling {
                                "Suppress generation of the cut-out legend"
                            } else {
                                "Suppress generation of enclosure legend"
                            }),
                        ),
                    )
                    .changed();
                changed |= ui
                    .add_enabled(
                        edit,
                        egui::Checkbox::new(
                            &mut s2.labels_from_space,
                            i.tr("Labeling from layout space"),
                        ),
                    )
                    .changed();
                changed |= ui
                    .add_enabled(
                        edit,
                        egui::Checkbox::new(&mut s2.auto_dimension, i.tr("Automatic dimensioning")),
                    )
                    .changed();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Hide all")))
                        .clicked()
                    {
                        s2.hidden = items.iter().map(|(id, _)| *id).collect();
                        changed = true;
                    }
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("Show all")))
                        .clicked()
                    {
                        s2.hidden.clear();
                        changed = true;
                    }
                });
                egui::ScrollArea::vertical()
                    .id_salt("mv_items")
                    .max_height(180.0)
                    .show(ui, |ui| {
                        for (item, label) in items {
                            ui.horizontal(|ui| {
                                let mut on = !s2.hidden.contains(item);
                                if ui
                                    .add_enabled(edit, egui::Checkbox::new(&mut on, label))
                                    .changed()
                                {
                                    if on {
                                        s2.hidden.retain(|x| x != item);
                                    } else {
                                        s2.hidden.push(*item);
                                    }
                                    changed = true;
                                }
                                if ui
                                    .add_enabled(
                                        edit,
                                        egui::Button::new(i.tr("Move property text")),
                                    )
                                    .clicked()
                                {
                                    ask = Some(Ask::MoveLabel(*view, *item));
                                }
                                if ui
                                    .add_enabled(
                                        edit && settings.moved.iter().any(|(x, _)| x == item),
                                        egui::Button::new(i.tr("Reset moved property text")),
                                    )
                                    .clicked()
                                {
                                    ask = Some(Ask::ResetLabel(*view, *item));
                                }
                            });
                        }
                    });
                if changed {
                    ask = Some(Ask::Apply(*view, Box::new(s2)));
                }
            }
            ui.horizontal(|ui| {
                ui.label(i.tr("Move contents"));
                ui.add(egui::DragValue::new(&mut d.offset.0).suffix(" mm"));
                ui.add(egui::DragValue::new(&mut d.offset.1).suffix(" mm"));
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Start value"));
                ui.add(egui::DragValue::new(&mut d.start));
                ui.label(i.tr("Number of digits"));
                ui.add(egui::DragValue::new(&mut d.digits).range(0..=9));
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Number views")))
                    .clicked()
                {
                    ask = Some(Ask::Number);
                }
            });
            ui.separator();
            ui.strong(i.tr("View"));
            let s = &mut d.settings;
            egui::Grid::new("model_view_new")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.label(i.tr("View name"));
                    ui.text_edit_singleline(&mut s.name);
                    ui.end_row();
                    ui.label(i.tr("Layout space"));
                    egui::ComboBox::from_id_salt("mv_space")
                        .selected_text(
                            spaces
                                .iter()
                                .find(|(id, _)| *id == s.space)
                                .map(|(_, l)| l.clone())
                                .unwrap_or_default(),
                        )
                        .show_ui(ui, |ui| {
                            for (id, l) in &spaces {
                                ui.selectable_value(&mut s.space, *id, l);
                            }
                        });
                    ui.end_row();
                    ui.label(i.tr("Viewpoint"));
                    egui::ComboBox::from_id_salt("mv_viewpoint")
                        .selected_text(i.tr(s.viewpoint.label()))
                        .show_ui(ui, |ui| {
                            for v in Viewpoint::ALL {
                                ui.selectable_value(&mut s.viewpoint, v, i.tr(v.label()));
                            }
                        });
                    ui.end_row();
                    ui.label(i.tr("Style"));
                    egui::ComboBox::from_id_salt("mv_style")
                        .selected_text(i.tr(s.style.label()))
                        .show_ui(ui, |ui| {
                            for v in Style::ALL {
                                ui.selectable_value(&mut s.style, v, i.tr(v.label()));
                            }
                        });
                    ui.end_row();
                    ui.label(i.tr("Scale setting"));
                    ui.horizontal(|ui| {
                        for m in ScaleMode::ALL {
                            ui.selectable_value(&mut s.scale_mode, m, i.tr(m.label()));
                        }
                        ui.add_enabled(
                            s.scale_mode == ScaleMode::Manual,
                            egui::DragValue::new(&mut s.scale)
                                .prefix("1:")
                                .range(0.01..=10000.0),
                        );
                    });
                    ui.end_row();
                    ui.label(i.tr("Rotation"));
                    ui.horizontal(|ui| {
                        for q in 0..4u8 {
                            ui.selectable_value(
                                &mut s.rotation,
                                q,
                                format!("{}°", u32::from(q) * 90),
                            );
                        }
                        ui.checkbox(&mut s.upright, i.tr("Do not rotate texts"));
                    });
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut s.align, i.tr("Apply viewpoint to mounting surface"));
                ui.end_row();
                ui.label("");
                ui.checkbox(&mut s.auto_dimension, i.tr("Automatic dimensioning"));
                    ui.end_row();
                    ui.label("");
                    let mut unfold = s.unfold.is_some();
                    if ui
                        .checkbox(&mut unfold, i.tr("Copper unfold"))
                        .on_hover_text(i.tr(
                            "Draw the basic busbars or copper bundles laid flat with their bending lines",
                        ))
                        .changed()
                    {
                        s.unfold = unfold.then(seized_core::copper_unfold::Show::default);
                    }
                    ui.end_row();
                    ui.label("");
                    ui.checkbox(&mut s.drilling, i.tr("2D drilling view"))
                        .on_hover_text(i.tr(
                            "Draw the basic items' drill holes, cut-outs and outlines instead of the items",
                        ));
                    ui.end_row();
                    ui.label(i.tr("Labels"));
                    ui.add(crate::widgets::multiline(&mut d.labels).desired_rows(2))
                        .on_hover_text(i.tr("One property per line"));
                    ui.end_row();
                    ui.label(i.tr("Frame"));
                    ui.horizontal(|ui| {
                        ui.add(egui::DragValue::new(&mut d.frame.0));
                        ui.add(egui::DragValue::new(&mut d.frame.1));
                        ui.add(egui::DragValue::new(&mut d.frame.2));
                        ui.add(egui::DragValue::new(&mut d.frame.3));
                    });
                    ui.end_row();
                });
            if ui
                .add_enabled(
                    edit && state.selected_page.is_some() && !spaces.is_empty(),
                    egui::Button::new(i.tr("Insert model view")),
                )
                .clicked()
            {
                ask = Some(Ask::Insert);
            }
            // P3D-054: templates of view pages, with the View fields above.
            ui.separator();
            ui.strong(i.tr("Templates"));
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("mv_templates")
                    .selected_text(&d.template_name)
                    .show_ui(ui, |ui| {
                        for n in &templates {
                            if ui.selectable_label(*n == d.template_name, n).clicked() {
                                ask = Some(Ask::LoadTemplate(n.clone()));
                            }
                        }
                    });
                ui.add(egui::TextEdit::singleline(&mut d.template_name).desired_width(100.0));
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Filter"));
                ui.add(egui::TextEdit::singleline(&mut d.template_filter).desired_width(160.0))
                    .on_hover_text(i.tr("Part of the basic items' function definition; empty: one view per layout space"));
                ui.label(i.tr("Start page"));
                ui.add(egui::DragValue::new(&mut d.template_start).range(1..=99_999));
            });
            ui.horizontal(|ui| {
                if ui.add_enabled(edit, egui::Button::new(i.tr("Save"))).clicked() {
                    ask = Some(Ask::SaveTemplate);
                }
                if ui.add_enabled(edit, egui::Button::new(i.tr("Generate report"))).clicked() {
                    ask = Some(Ask::Generate);
                }
            });
        });
    if !open {
        return;
    }
    let r = match ask {
        Some(Ask::Insert) => {
            let mut s = d.settings.clone();
            s.labels = d
                .labels
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
            let (x1, y1, x2, y2) = d.frame;
            let frame = Rect {
                min: pt(x1.min(x2), y1.min(y2)),
                max: pt(x1.max(x2), y1.max(y2)),
            };
            match state.selected_page {
                Some(page) => state.insert_model_view(page, frame, &s).map(|_| ()),
                None => Err("Select a page first".into()),
            }
        }
        Some(Ask::Update(id)) => state.update_model_view(id),
        Some(Ask::Freeze(id, on)) => state.freeze_model_view(id, on),
        Some(Ask::Delete(id)) => state.delete_model_view(id),
        Some(Ask::Open(id)) => {
            if let Some(page) = state
                .session()
                .and_then(|s| s.doc.get(id))
                .and_then(|o| o.parent)
            {
                state.open_page(page);
            }
            Ok(())
        }
        Some(Ask::Number) => state.number_model_views(d.start, d.digits),
        Some(Ask::Center(id)) => state.center_model_view(id),
        Some(Ask::Move(id)) => state.move_model_view(id, d.offset),
        Some(Ask::Select(id)) => {
            d.selected = Some(id);
            Ok(())
        }
        Some(Ask::Apply(id, settings)) => state.apply_model_view_settings(id, &settings),
        Some(Ask::MoveLabel(view, item)) => state.move_model_view_label(view, item, d.offset),
        Some(Ask::ResetLabel(view, item)) => state.reset_model_view_labels(view, &[item]),
        Some(Ask::SaveTemplate) => {
            let t = template_of(&d);
            state.save_model_view_template(&d.template_name, &t)
        }
        Some(Ask::Generate) => state
            .generate_view_pages(&template_of(&d), false)
            .map(|_| ()),
        Some(Ask::LoadTemplate(name)) => {
            if let Some(t) = state.model_view_templates().remove(&name) {
                let t = t.value;
                d.template_name = name;
                d.template_filter = t.filter.clone();
                d.settings.drilling = t.kind == mv::Kind::DrillingView;
                d.settings.unfold = (t.kind == mv::Kind::CopperUnfold)
                    .then(seized_core::copper_unfold::Show::default);
                d.template_start = t.start_page;
                d.settings.viewpoint =
                    Viewpoint::from_code(&t.viewpoint).unwrap_or(Viewpoint::Front);
                d.settings.style = Style::from_code(t.style).unwrap_or(Style::HiddenLines);
                d.labels = t.labels.join("\n");
                let (x, y, dx, dy) = t.frame;
                d.frame = (x, y, x + dx, y + dy);
            }
            Ok(())
        }
        None => Ok(()),
    };
    if let Err(e) = r {
        state.status = e;
    }
    state.model_views = Some(d);
}

/// The template the dialog's fields describe (P3D-054).
fn template_of(d: &ModelViewsDialog) -> mv::Template {
    let (x1, y1, x2, y2) = d.frame;
    mv::Template {
        kind: mv::Kind::of(&d.settings),
        start_page: d.template_start,
        filter: d.template_filter.trim().to_string(),
        viewpoint: d.settings.viewpoint.code().to_string(),
        style: d.settings.style.code(),
        frame: (x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()),
        labels: d
            .labels
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .map(String::from)
            .collect(),
        description: String::new(),
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "tools.model_views",
            "Model views…",
            "List, update, freeze, number and insert the project's model views",
        ),
        |s: &mut AppState, _| {
            let space = s
                .session()
                .and_then(|x| {
                    seized_core::layout_space::layout_spaces(&x.doc)
                        .first()
                        .map(|o| o.id)
                })
                .ok_or_else(|| ActionError::Failed("The project has no layout space".into()))?;
            s.model_views = Some(ModelViewsDialog::new(space));
            Ok(())
        },
    );
    r.enabled_when("tools.model_views", AppState::has_project);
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
            "Basic items by their labels, separated by ;",
            "",
        ),
        Param::optional("SCALESETTING", "0 automatic, 1 fit, 2 manual", "0"),
        Param::optional("SCALE", "With SCALESETTING 2: n of 1:n", ""),
        Param::optional(
            "OBJECTID",
            "Identifying name of the new view (not used)",
            "",
        ),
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
                .generate_view_pages(&t, false)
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
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::page::PageType;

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
        ] {
            c.set(k, v);
        }
        s.insert_model_view_action(&mut c).unwrap();
        assert_eq!(c.get(seized_core::action::RESULT), Some("1"));
        let doc = &s.session().unwrap().doc;
        let view = mv::views(doc)[0];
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
        set.labels = vec![seized_core::placement3d::NAME_KEY.into()];
        let frame = Rect {
            min: pt(0.0, 0.0),
            max: pt(200.0, 200.0),
        };
        let view = s.insert_model_view(page, frame, &set).unwrap();
        let count = |s: &AppState| mv::generated(&s.session().unwrap().doc, view).len();
        let all = count(&s);
        assert!(all > 0);
        s.move_model_view_label(view, panel, (4.0, 0.0)).unwrap();
        let o = s.session().unwrap().doc.get(view).unwrap().clone();
        assert_eq!(Settings::of(&o).unwrap().moved, [(panel, (4.0, 0.0))]);
        s.reset_model_view_labels(view, &[panel]).unwrap();
        let o = s.session().unwrap().doc.get(view).unwrap().clone();
        assert!(Settings::of(&o).unwrap().moved.is_empty());
        let mut hidden = Settings::of(&o).unwrap();
        hidden.hidden = vec![panel];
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
        let t = mv::Template {
            filter: "mounting_panel".into(),
            ..mv::Template::default()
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
