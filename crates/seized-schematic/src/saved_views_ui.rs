//! Saved views of a layout space (T8.13, ADR-0129; spec P3D-010, P3D-059) and of a harness
//! document (HPRJ-066).

use eframe::egui;
use seized_core::object::{Object, ObjectId};
use seized_core::saved_views3d as sv;
use seized_core::value::Value;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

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

/// The saved views of `space`, a layout space (P3D-010) or a harness document (HPRJ-066): one
/// row per tile with Add current view, the name, Use view, what applying it sets, and Delete.
/// Replacing and deleting a view ask first.
pub fn section(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    space: ObjectId,
    asks: &mut Vec<Ask>,
) {
    let Ok(doc) = state.project_doc() else { return };
    let harness = state.open_harness_document_id() == Some(space);
    let edit = state.can_edit();
    let title = if harness {
        "Views"
    } else {
        "Layout space views"
    };
    egui::CollapsingHeader::new(i.tr(title))
        .id_salt(("saved_views", space))
        .show(ui, |ui| {
            for n in 1..=sv::TILES {
                let view = sv::on_tile(doc, space, n);
                ui.horizontal_wrapped(|ui| {
                    // HPRJ-066: the first eight have keys over a harness document.
                    ui.label(if harness && n <= sv::KEYED_TILES {
                        format!("F{}", n + 1)
                    } else {
                        n.to_string()
                    });
                    if let Some((_, delete)) =
                        state.view3d.confirm_view.filter(|(tile, _)| *tile == n)
                    {
                        confirm(ui, i, n, delete, asks);
                        return;
                    }
                    let add =
                        ui.add_enabled(edit, egui::Button::new(i.tr("Add current view")).small());
                    let Some(v) = view else {
                        if add.clicked() {
                            asks.push(Box::new(move |s: &mut AppState| s.save_layout_view(n)));
                        }
                        ui.label(i.tr("empty"));
                        return;
                    };
                    if add.clicked() {
                        asks.push(ask_first(n, false));
                    }
                    name_field(ui, edit, v, n, asks);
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
                });
            }
        });
}

/// Tile `n`'s row asks before its view is deleted or replaced.
fn ask_first(n: i64, delete: bool) -> Ask {
    Box::new(move |s: &mut AppState| {
        s.view3d.confirm_view = Some((n, delete));
        Ok(())
    })
}

fn confirm(ui: &mut egui::Ui, i: &crate::i18n::I18n, n: i64, delete: bool, asks: &mut Vec<Ask>) {
    let (question, yes) = if delete {
        ("Delete this view?", "Delete")
    } else {
        ("Replace this view by the current one?", "Replace")
    };
    ui.label(i.tr(question));
    if ui.small_button(i.tr(yes)).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            s.view3d.confirm_view = None;
            if delete {
                s.delete_layout_view(n)
            } else {
                s.save_layout_view(n)
            }
        }));
    }
    if ui.small_button(i.tr("Cancel")).clicked() {
        asks.push(Box::new(|s: &mut AppState| {
            s.view3d.confirm_view = None;
            Ok(())
        }));
    }
}

/// The name of view `v`: stored when the field is left, kept as typed until then.
fn name_field(ui: &mut egui::Ui, edit: bool, v: &Object, n: i64, asks: &mut Vec<Ask>) {
    let id = egui::Id::unique(("view_name", v.id));
    let stored = v.text(sv::NAME_KEY);
    let mut name = ui
        .data(|d| d.get_temp::<String>(id))
        .unwrap_or_else(|| stored.to_string());
    let field = ui.add_enabled(
        edit,
        egui::TextEdit::singleline(&mut name).desired_width(80.0),
    );
    if field.lost_focus() {
        ui.data_mut(|d| d.remove::<String>(id));
        if name != stored && !ui.input(|x| x.key_pressed(egui::Key::Escape)) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.set_layout_view(n, sv::NAME_KEY, Value::Text(name))
            }));
        }
    } else if field.changed() {
        ui.data_mut(|d| d.insert_temp(id, name));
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
        let m = s.measure_3d(
            seized_geom::view3d::v3(0.0, 0.0, 0.0),
            seized_geom::view3d::v3(3.0, 4.0, 9.0),
            true,
        );
        assert_eq!(m.distance, 5.0);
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
