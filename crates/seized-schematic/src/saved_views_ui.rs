//! Saved views of a layout space (T8.13, ADR-0129; spec P3D-010, P3D-059) and of a harness
//! document (HPRJ-066).

use std::sync::Arc;

use eframe::egui;
use seized_core::object::{Object, ObjectId};
use seized_core::placement3d as p3;
use seized_core::saved_views3d as sv;
use seized_core::value::Value;
use seized_core::view3d_settings as vs;

use crate::harness_library_ui::Ask;
use crate::render3d::{Frame3d, Scene};
use crate::state::AppState;
use crate::widgets;

impl AppState {
    /// Add current view (P3D-010): the open layout space's camera and hidden items onto
    /// tile `n`.
    pub fn save_layout_view(&mut self, n: i64) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (_, changes) = sv::save(doc, space, n, &self.view3d.camera)?;
        let label = self.i18n.tr("Add current view").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Use view (P3D-010): tile `n` of the open layout space applied, its camera when its
    /// angle is on, its visibility when that is on and the project may be changed
    /// (P3D-059: a read-only session only looks).
    pub fn use_layout_view(&mut self, n: i64) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let view = sv::on_tile(doc, space, n).ok_or("The tile holds no view")?;
        let camera = sv::camera(view).filter(|_| sv::uses_angle(view));
        // HPRJ-066: a harness document's view restores its highlights too, when asked.
        let changes = if self.can_edit() {
            let mut cs = sv::visibility_changes(doc, view);
            cs.extend(sv::highlight_changes(doc, view));
            cs.extend(seized_core::harness_cutting::view_changes(view));
            cs
        } else {
            Vec::new()
        };
        if let Some(c) = camera {
            self.view3d.animation = None;
            self.view3d.camera = c;
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Use view").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    /// Delete view (P3D-010) on tile `n` of the open layout space.
    pub fn delete_layout_view(&mut self, n: i64) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let id = sv::on_tile(doc, space, n)
            .ok_or("The tile holds no view")?
            .id;
        let label = self.i18n.tr("Delete view").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, vec![seized_core::command::Change::Remove(id)])
            .map_err(|e| e.to_string())
    }

    /// Sets a property of the view on tile `n` (rename, the angle and visibility toggles).
    pub fn set_layout_view(&mut self, n: i64, key: &str, value: Value) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let id = sv::on_tile(doc, space, n)
            .ok_or("The tile holds no view")?
            .id;
        let label = self.i18n.tr("Layout space view").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(
                &label,
                vec![seized_core::command::Change::set(id, key, value)],
            )
            .map_err(|e| e.to_string())
    }
}

/// The preview images of the open layout space's saved views (P3D-010): scenes with the items
/// each view shows, drawn by the graphics card like the 3D view itself.
#[derive(Debug, Default)]
pub struct Previews {
    /// The layout space the scenes show, and the project's last change they include.
    made_for: Option<(ObjectId, u64)>,
    /// Counts the scenes made, so the renderer never takes a new one for an old one.
    revision: u64,
    scenes: Vec<(i64, Arc<Scene>)>,
}

impl AppState {
    /// Makes the scenes of the tiles anew after a change of the project. A harness document has
    /// none: its tiles show the document as it stands, seen by the view's camera.
    fn sync_view_previews(&mut self) {
        let space = self.view3d.layout_space;
        let (Some(space), Some(s)) = (space, self.session()) else {
            return;
        };
        let now = Some((space, s.feed.position()));
        if self.view3d.previews.made_for == now || self.open_harness_document_id() == Some(space) {
            return;
        }
        let shown: Vec<(i64, Vec<_>)> = sv::views(&s.doc, space)
            .into_iter()
            .map(|v| (sv::tile(v), sv::shown_items(&s.doc, v)))
            .map(|(n, items)| {
                let placed = |o: &&Object| {
                    let model = o.text(p3::MODEL_KEY).to_string();
                    (!model.is_empty()).then(|| (model, p3::world(&s.doc, o)))
                };
                (n, items.iter().filter_map(placed).collect())
            })
            .collect();
        let mut scenes = Vec::new();
        for (n, items) in shown {
            let models = items
                .into_iter()
                .filter_map(|(hash, at)| self.placed3d(&hash, at).ok())
                .collect();
            self.view3d.previews.revision += 1;
            let scene = Scene::new(Vec::new(), models, self.view3d.previews.revision);
            scenes.push((n, Arc::new(scene)));
        }
        self.view3d.previews.scenes = scenes;
        self.view3d.previews.made_for = now;
    }
}

/// The size of a tile, in points.
const TILE: egui::Vec2 = egui::vec2(92.0, 69.0);

/// The panel with the open layout space's views (P3D-010), docked or a flyout at a margin.
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    let Some(space) = state.view3d.layout_space else {
        ui.weak(i.tr("Open a layout space in the layout space navigator"));
        return;
    };
    state.sync_view_previews();
    let mut asks = Vec::new();
    egui::ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| tiles(state, ui, &i, space, &mut asks));
    for ask in asks {
        if let Err(e) = ask(state) {
            state.status = i.tr(&e).to_string();
        }
    }
}

/// The saved views of harness document `document` (HPRJ-066), a section of its panel.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    document: ObjectId,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Views"))
        .id_salt(("saved_views", document))
        .show(ui, |ui| tiles(state, ui, i, document, asks));
}

/// The tiles of `space`, a layout space (P3D-010) or a harness document (HPRJ-066), with a
/// picture of their view. A click selects one, a double click uses its view or adds the
/// current one to an empty tile; below stand the commands of the one selected. Replacing and
/// deleting a view ask first. A harness document's views are also added after the last.
fn tiles(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    space: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let harness = state.open_harness_document_id() == Some(space);
    ui.horizontal_wrapped(|ui| {
        for n in sv::tiles(doc, space) {
            tile(state, ui, i, harness, n, sv::on_tile(doc, space, n), asks);
        }
    });
    if harness
        && let Some(free) = sv::free_tile(doc, space)
        && ui
            .add_enabled(
                state.can_edit(),
                egui::Button::new(i.tr("Add view")).small(),
            )
            .clicked()
    {
        asks.push(Box::new(move |s: &mut AppState| {
            s.view3d.view_tile = free;
            s.view3d.confirm_view = None;
            s.save_layout_view(free)
        }));
    }
    let n = state.view3d.view_tile;
    ui.horizontal_wrapped(|ui| {
        commands(state, ui, i, harness, n, sv::on_tile(doc, space, n), asks);
    });
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "view.layout_space_views",
            "Layout space views",
            "Show or hide the ten saved views of the open layout space",
        )
        .ui_only(),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::LayoutViews);
            Ok(())
        },
    );
}

/// Tile `n`: the picture of view `v`, the tile's number or key and the view's name.
fn tile(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    harness: bool,
    n: i64,
    v: Option<&Object>,
    asks: &mut Vec<Ask>,
) {
    let (rect, resp) = ui.allocate_exact_size(TILE, egui::Sense::click());
    // HPRJ-066: the first eight have keys over a harness document.
    let place = if harness && n <= sv::KEYED_TILES {
        format!("F{}", n + 1)
    } else {
        n.to_string()
    };
    let name = v.map_or(i.tr("empty"), |v| v.text(sv::NAME_KEY));
    let selected = state.view3d.view_tile == n;
    let label = format!("{place} {name}");
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &label));
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect_filled(rect, 3.0, visuals.extreme_bg_color);
    if let Some(v) = v
        && let Some(frame) = preview(state, ui, rect, n, v)
    {
        painter.add(eframe::egui_wgpu::Callback::new_paint_callback(rect, frame));
    }
    let font = egui::TextStyle::Small.resolve(ui.style());
    // Over a picture of any brightness: on a bar of the panel's own colour.
    let bar = rect.with_min_y(rect.bottom() - font.size - 4.0);
    painter.rect_filled(bar, 0.0, visuals.panel_fill);
    let mut text = egui::text::LayoutJob::simple_singleline(label, font, visuals.text_color());
    text.wrap = egui::text::TextWrapping::truncate_at_width(bar.width() - 6.0);
    let text = painter.layout_job(text);
    painter.galley(bar.min + egui::vec2(3.0, 2.0), text, visuals.text_color());
    let stroke = if selected {
        egui::Stroke::new(2.0, visuals.selection.bg_fill)
    } else if resp.hovered() {
        visuals.widgets.hovered.bg_stroke
    } else {
        visuals.widgets.noninteractive.bg_stroke
    };
    painter.rect_stroke(rect, 3.0, stroke, egui::StrokeKind::Inside);
    let resp = match v.map(|v| v.text(sv::DESCRIPTION_KEY)) {
        Some(d) if !d.is_empty() => resp.on_hover_text(d),
        _ => resp,
    };
    resp.context_menu(|ui| tile_menu(state, ui, i, n, v.is_some(), asks));
    if !resp.clicked() {
        return;
    }
    let use_it = resp.double_clicked() && v.is_some();
    let add = resp.double_clicked() && v.is_none() && state.can_edit();
    asks.push(Box::new(move |s: &mut AppState| {
        s.view3d.view_tile = n;
        s.view3d.confirm_view = None;
        match (use_it, add) {
            (true, _) => s.use_layout_view(n),
            (_, true) => s.save_layout_view(n),
            _ => Ok(()),
        }
    }));
}

/// The menu of tile `n`, which `holds` a view or is empty.
fn tile_menu(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    n: i64,
    holds: bool,
    asks: &mut Vec<Ask>,
) {
    let edit = state.can_edit();
    let mut item = |ui: &mut egui::Ui, on: bool, label: &str, ask: Ask| {
        if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.view3d.view_tile = n;
                ask(s)
            }));
            ui.close();
        }
    };
    let used = Box::new(move |s: &mut AppState| s.use_layout_view(n));
    item(ui, holds, "Use view", used);
    let replaced: Ask = if holds {
        ask_first(n, false)
    } else {
        Box::new(move |s: &mut AppState| s.save_layout_view(n))
    };
    item(ui, edit, "Replace with current view", replaced);
    item(ui, edit && holds, "Delete view", ask_first(n, true));
}

/// What view `v` shows, at the size of its tile.
fn preview(
    state: &AppState,
    ui: &egui::Ui,
    rect: egui::Rect,
    n: i64,
    v: &Object,
) -> Option<Frame3d> {
    let view = &state.view3d;
    let made = view.previews.made_for.map(|(space, _)| space) == v.parent;
    let mut own = view.previews.scenes.iter().filter(|_| made);
    let own = own.find(|(tile, _)| *tile == n);
    let scene = own.map_or(&view.scene, |(_, s)| s).clone();
    let size = rect.size() * ui.ctx().pixels_per_point();
    let mut camera = sv::camera(v)?;
    // The camera counts millimetres per pixel: as much is seen in fewer pixels.
    let (w, h) = view.size_px;
    camera.scale *= (f64::from(w) / f64::from(size.x)).max(f64::from(h) / f64::from(size.y));
    Some(Frame3d {
        key: egui::Id::unique(("saved_view", n)),
        size_px: [size.x.round() as u32, size.y.round() as u32],
        quality: vs::quality(&state.settings),
        depth: scene.depth(&camera),
        camera,
        background: crate::viewport3d::background(&state.settings),
        scene,
    })
}

/// The commands of tile `n`, which holds view `v`: Add current view, the name, Use view, what
/// applying it sets, and Delete.
fn commands(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    harness: bool,
    n: i64,
    v: Option<&Object>,
    asks: &mut Vec<Ask>,
) {
    let edit = state.can_edit();
    if let Some((_, delete)) = state.view3d.confirm_view.filter(|(tile, _)| *tile == n) {
        confirm(ui, i, n, delete, v, asks);
        return;
    }
    let add = ui.add_enabled(edit, egui::Button::new(i.tr("Add current view")).small());
    let Some(v) = v else {
        if add.clicked() {
            asks.push(Box::new(move |s: &mut AppState| s.save_layout_view(n)));
        }
        return;
    };
    if add.clicked() {
        asks.push(ask_first(n, false));
    }
    for (key, label) in [(sv::NAME_KEY, "Name"), (sv::DESCRIPTION_KEY, "Description")] {
        text_field(ui, i, edit, v, n, (key, label), asks);
    }
    if ui.small_button(i.tr("Use view")).clicked() {
        asks.push(Box::new(move |s: &mut AppState| s.use_layout_view(n)));
    }
    let layout = [
        (sv::USE_ANGLE_KEY, "Viewing angle", sv::uses_angle(v)),
        (sv::USE_VISIBILITY_KEY, "Visibility", sv::uses_visibility(v)),
    ];
    let document = [
        (sv::USE_ANGLE_KEY, "Set camera", sv::uses_angle(v)),
        (
            sv::USE_VISIBILITY_KEY,
            "Set visibility",
            sv::uses_visibility(v),
        ),
        (
            sv::USE_CUTTING_KEY,
            "Set cutting planes",
            sv::uses_cutting(v),
        ),
        (
            sv::USE_HIGHLIGHT_KEY,
            "Highlighted permanently",
            sv::uses_highlight(v),
        ),
    ];
    let toggles = if harness { &document[..] } else { &layout[..] };
    for &(key, label, on) in toggles {
        let mut x = on;
        if ui
            .add_enabled(edit, egui::Checkbox::new(&mut x, i.tr(label)))
            .changed()
        {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_layout_view(n, key, Value::Bool(x))
            }));
        }
    }
    if ui
        .add_enabled(edit, egui::Button::new(i.tr("Delete view")).small())
        .clicked()
    {
        asks.push(ask_first(n, true));
    }
}

/// Tile `n` asks before its view is deleted or replaced.
fn ask_first(n: i64, delete: bool) -> Ask {
    Box::new(move |s: &mut AppState| {
        s.view3d.confirm_view = Some((n, delete));
        Ok(())
    })
}

/// The question before tile `n`'s view `v` goes; one that is replaced can be named anew.
fn confirm(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    n: i64,
    delete: bool,
    v: Option<&Object>,
    asks: &mut Vec<Ask>,
) {
    let (question, yes) = if delete {
        ("Delete this view?", "Delete")
    } else {
        ("Replace this view by the current one?", "Replace")
    };
    ui.label(i.tr(question));
    let old = v.map_or("", |v| v.text(sv::NAME_KEY)).to_string();
    let typed = egui::Id::unique(("view_new_name", v.map(|v| v.id)));
    let mut name = ui
        .data(|d| d.get_temp::<String>(typed))
        .unwrap_or_else(|| old.clone());
    if !delete {
        let label = i.tr("New name");
        let field = ui.add(widgets::text_field(&mut name, 80.0));
        if field.accessible_name(label).changed() {
            ui.data_mut(|d| d.insert_temp(typed, name.clone()));
        }
    }
    let go = ui.small_button(i.tr(yes)).clicked();
    let stop = ui.small_button(i.tr("Cancel")).clicked();
    if go || stop {
        ui.data_mut(|d| d.remove::<String>(typed));
    }
    if go {
        asks.push(Box::new(move |s: &mut AppState| {
            s.view3d.confirm_view = None;
            if delete {
                return s.delete_layout_view(n);
            }
            s.save_layout_view(n)?;
            if name == old {
                return Ok(());
            }
            s.set_layout_view(n, sv::NAME_KEY, Value::Text(name))
        }));
    }
    if stop {
        asks.push(Box::new(|s: &mut AppState| {
            s.view3d.confirm_view = None;
            Ok(())
        }));
    }
}

/// Text `key` of view `v`, named `label`: stored when the field is left, kept as typed until
/// then.
fn text_field(
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    edit: bool,
    v: &Object,
    n: i64,
    (key, label): (&'static str, &str),
    asks: &mut Vec<Ask>,
) {
    let mut text = v.text(key).to_string();
    let label = i.tr(label);
    if widgets::kept(ui, ("view", v.id, key), &mut text, |ui, t| {
        ui.add_enabled(edit, widgets::text_field(t, 80.0).hint_text(label))
            .accessible_name(label)
    }) {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_layout_view(n, key, Value::Text(text))
        }));
    }
}

#[cfg(test)]
mod tests {
    use crate::actions::tests::test_state;
    use seized_core::mechanics3d::EnclosureType;
    use seized_core::placement3d as p3;

    #[test]
    fn a_saved_view_restores_the_camera_and_hidden_items() {
        // P3D-010 AC through the application, and P3D-059: read-only only looks.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        s.view3d.camera.scale = 3.0;
        s.save_layout_view(3).unwrap();
        let doc = &s.session().unwrap().doc;
        let items: Vec<_> = p3::items_in(doc, space).iter().map(|o| o.id).collect();
        s.hide_3d(&items).unwrap();
        s.view3d.camera.scale = 1.0;
        s.use_layout_view(3).unwrap();
        assert_eq!(s.view3d.camera.scale, 3.0);
        let doc = &s.session().unwrap().doc;
        assert!(
            items
                .iter()
                .all(|i| !seized_core::devices3d::hidden(doc, doc.get(*i).unwrap()))
        );
        assert!(s.use_layout_view(4).is_err(), "an empty tile");
        s.delete_layout_view(3).unwrap();
        assert!(s.use_layout_view(3).is_err());
    }

    #[test]
    fn a_read_only_session_navigates_and_measures_but_does_not_change() {
        // P3D-059 AC.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        s.view3d.camera.scale = 3.0;
        s.save_layout_view(1).unwrap();
        let doc = &s.session().unwrap().doc;
        let items: Vec<_> = p3::items_in(doc, space).iter().map(|o| o.id).collect();
        s.hide_3d(&items).unwrap();
        let path = s.project.as_ref().unwrap().path.clone();
        s.close_project();
        s.open_project(&path, seized_store::project_file::OpenMode::ReadOnly)
            .unwrap();
        assert!(!s.can_edit(), "placement commands are disabled");
        s.open_layout_space(space).unwrap();
        let at = |x, y| crate::pick3d_ui::Pick::at(seized_geom::view3d::v3(x, y, 0.0));
        s.measure_3d(at(0.0, 0.0), at(3.0, 4.0));
        assert!(s.status.contains("5.0 mm"), "{}", s.status);
        // The saved view moves the camera only: visibility would change the project.
        s.view3d.camera.scale = 1.0;
        s.use_layout_view(1).unwrap();
        assert_eq!(s.view3d.camera.scale, 3.0);
        let doc = &s.session().unwrap().doc;
        assert!(
            items
                .iter()
                .all(|i| seized_core::devices3d::hidden(doc, doc.get(*i).unwrap()))
        );
    }
}
