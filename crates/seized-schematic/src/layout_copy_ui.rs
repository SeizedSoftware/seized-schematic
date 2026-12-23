//! Copying layout spaces and saved layout space views in the application (T8.13, ADR-0129;
//! spec P3D-007, P3D-010, P3D-059).

use std::sync::Arc;

use eframe::egui;
use seized_core::layout_space::{self as ls, LayoutSpaceCopy, Paste};
use seized_core::object::{Object, ObjectId};
use seized_core::saved_views3d as sv;
use seized_core::value::Value;
use seized_geom::model3d::Model;

use crate::harness_library_ui::Ask;
use crate::state::AppState;

/// A cut or copied layout space with the models it draws, so it pastes into another project
/// too (ADR-0129).
#[derive(Debug, Clone)]
pub struct LayoutClipboard {
    pub copy: LayoutSpaceCopy,
    pub models: Vec<(String, Arc<Model>)>,
}

/// The navigator's inputs for pasting and saved views.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutCopyUi {
    /// The target name; with `automatic` the next number is used instead.
    pub target: String,
    pub automatic: bool,
    pub overwrite: bool,
    pub number: bool,
    /// The navigator's items as a sorted list rather than the tree (P3D-003), with its
    /// preselection (P3D-004).
    pub mode: crate::nav_commands::ListMode,
}

impl Default for LayoutCopyUi {
    fn default() -> Self {
        LayoutCopyUi {
            target: String::new(),
            automatic: true,
            overwrite: false,
            number: true,
            mode: Default::default(),
        }
    }
}

impl AppState {
    fn layout_clipboard_of(&self, id: ObjectId) -> Result<LayoutClipboard, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let copy = ls::copy(&p.session.doc, id).ok_or("the layout space no longer exists")?;
        let mut models = Vec::new();
        for hash in copy.models() {
            let m = match self.models3d.get(&hash) {
                Some(m) => m.clone(),
                None => Arc::new(seized_store::models::load(&p.path, &hash)?),
            };
            models.push((hash, m));
        }
        Ok(LayoutClipboard { copy, models })
    }

    /// Copy (P3D-007): layout space `id` onto the layout space clipboard.
    pub fn copy_layout_space(&mut self, id: ObjectId) -> Result<(), String> {
        self.layout_clipboard = Some(self.layout_clipboard_of(id)?);
        Ok(())
    }

    /// Cut (P3D-007): copied, then deleted.
    pub fn cut_layout_space(&mut self, id: ObjectId) -> Result<(), String> {
        let clip = self.layout_clipboard_of(id)?;
        self.delete_layout_space(id)?;
        self.layout_clipboard = Some(clip);
        Ok(())
    }

    /// Paste (P3D-007): the clipboard's layout space into the open project as the navigator's
    /// options say, its models stored there first.
    pub fn paste_layout_space(&mut self) -> Result<ObjectId, String> {
        let clip = self
            .layout_clipboard
            .clone()
            .ok_or("Copy a layout space first")?;
        let ui = &self.layout_copy_ui;
        let how = Paste {
            name: (!ui.automatic).then(|| ui.target.clone()),
            overwrite: ui.overwrite,
            number: ui.number,
        };
        let p = self.project.as_ref().ok_or("no project is open")?;
        for (hash, m) in &clip.models {
            seized_store::models::store(&p.path, m)?;
            self.models3d.insert(hash.clone(), m.clone());
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let (id, changes) = ls::paste(&p.session.doc, p.root, &clip.copy, &how)?;
        let label = self.i18n.tr("Paste layout space").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        // Overwriting may have replaced the layout space the view showed.
        if let Some(open) = self.view3d.layout_space
            && self.session().is_some_and(|s| s.doc.get(open).is_none())
        {
            self.view3d.close();
        }
        Ok(id)
    }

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
pub fn views_section(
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
    use seized_core::layout_space as ls;
    use seized_core::mechanics3d::EnclosureType;
    use seized_core::placement3d as p3;

    #[test]
    fn a_layout_space_copied_into_another_project_draws_there() {
        // P3D-007 through the application: copied with its models, pasted as the next number.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let a = tmp.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        s.create_project(&a, "A").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
            .unwrap();
        s.copy_layout_space(space).unwrap();
        // Pasted into the same project: "2".
        let same = s.paste_layout_space().unwrap();
        assert_eq!(
            s.session()
                .unwrap()
                .doc
                .get(same)
                .unwrap()
                .text(ls::NAME_KEY),
            "2"
        );
        let b = tmp.path().join("b");
        std::fs::create_dir_all(&b).unwrap();
        s.create_project(&b, "B").unwrap();
        s.models3d.clear();
        s.layout_copy_ui.automatic = false;
        s.layout_copy_ui.target = "Cabinet".into();
        let other = s.paste_layout_space().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(other).unwrap().text(ls::NAME_KEY), "Cabinet");
        let project = s.project.as_ref().unwrap().path.clone();
        let hashes: Vec<&str> = p3::items_in(doc, other)
            .iter()
            .map(|o| o.text(p3::MODEL_KEY))
            .filter(|h| !h.is_empty())
            .collect();
        assert!(!hashes.is_empty());
        for h in hashes {
            let r = seized_store::models::load(&project, h);
            assert!(r.is_ok(), "{h} stored in B: {r:?}");
        }
        s.open_layout_space(other).unwrap();
        s.sync_view3d();
        // Body, door, panel.
        assert_eq!(s.view3d.scene.models.len(), 3);
        // Cut: gone from the project, still pasteable.
        s.cut_layout_space(other).unwrap();
        assert!(s.session().unwrap().doc.get(other).is_none());
        s.paste_layout_space().unwrap();
    }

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
