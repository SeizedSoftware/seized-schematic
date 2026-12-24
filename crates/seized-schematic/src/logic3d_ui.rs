//! Device logic in the application (T8.4, ADR-0128; spec P3D-027…033): generating mounting
//! surfaces, defining and editing placement areas, adding base points with the duplicate
//! warning, and showing the mounting aids in their colours.

use eframe::egui;
use seized_core::action::ActionRegistry;
use seized_core::command::Change;
use seized_core::edit3d as e3;
use seized_core::logic3d::{self as lg, Kind};
use seized_core::object::ObjectId;
use seized_core::placement3d as p3;
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::state::AppState;

/// How big a point-like aid is drawn, and how thick bars and slabs are (mm).
const AID_SIZE: f64 = 6.0;
const AID_THICKNESS: f64 = 1.0;
/// Grid intersections drawn at most, so a huge unlimited grid cannot stall the view.
const MAX_GRID_MARKS: usize = 2000;

/// The inputs of the device logic commands.
#[derive(Debug, Default)]
pub struct LogicUi {
    pub move_by: f64,
    pub rotate_by: f64,
    pub base_point_name: String,
    /// The mounting point to add to a handle's list that the project does not have yet.
    pub new_point: String,
    /// The duplicate warning of a base point waiting for "Place anyway" (P3D-032): its item,
    /// name and frame, and the warning.
    pub warning: Option<(ObjectId, String, Rigid, String)>,
    /// Placing enclosures, panels, rails and ducts (T8.5).
    pub mechanics: crate::mechanics3d_ui::MechanicsUi,
}

/// A box `min..max` in frame `f` as a mesh.
fn boxed(
    f: &Rigid,
    min: seized_geom::view3d::Vec3,
    max: seized_geom::view3d::Vec3,
    color: [f32; 4],
) -> Mesh {
    let mut m = Mesh::cuboid(min, max, color);
    for p in &mut m.positions {
        *p = f.apply(*p);
    }
    m
}

/// The meshes showing the mounting aids of layout space `space` (P3D-033).
pub fn aid_meshes(doc: &seized_core::object::Document, space: ObjectId) -> Vec<Mesh> {
    let h = AID_SIZE / 2.0;
    let t = AID_THICKNESS / 2.0;
    let mut out = Vec::new();
    for item in p3::items_in(doc, space) {
        for o in lg::of_item(doc, item.id) {
            let Some(kind) = lg::kind(o) else {
                continue;
            };
            let f = lg::world(doc, o);
            let color = kind.color();
            let num = |k: &str| match o.get(k) {
                Some(seized_core::value::Value::Dec(x)) => *x,
                _ => 0.0,
            };
            match kind {
                Kind::Handle | Kind::MountingPoint | Kind::BasePoint => {
                    out.push(boxed(&f, v3(-h, -h, -h), v3(h, h, h), color));
                }
                Kind::MountingLine => {
                    out.push(boxed(
                        &f,
                        v3(0.0, -t, -t),
                        v3(num(lg::WIDTH_KEY), t, t),
                        color,
                    ));
                }
                Kind::MountingGrid => {
                    for (x, y) in lg::grid_points(doc, o).into_iter().take(MAX_GRID_MARKS) {
                        out.push(boxed(
                            &f,
                            v3(x - h / 2.0, y - h / 2.0, 0.0),
                            v3(x + h / 2.0, y + h / 2.0, AID_THICKNESS),
                            color,
                        ));
                    }
                }
                // Slabs just off the face, so the part does not hide them; it shows through.
                Kind::MountingSurface | Kind::PlacementArea => {
                    let [r, g, b, _] = color;
                    out.push(boxed(
                        &f,
                        v3(0.0, 0.0, 0.2),
                        v3(num(lg::WIDTH_KEY), num(lg::HEIGHT_KEY), 0.2 + AID_THICKNESS),
                        [r, g, b, 0.5],
                    ));
                }
            }
        }
    }
    out
}

impl AppState {
    pub(crate) fn item_model(
        &mut self,
        item: ObjectId,
    ) -> Result<std::sync::Arc<seized_geom::model3d::Model>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let hash = doc
            .get(item)
            .filter(|o| p3::is_item(o))
            .ok_or("Select a 3D item")?
            .text(p3::MODEL_KEY)
            .to_string();
        if hash.is_empty() {
            return Err("The item has no 3D model".into());
        }
        self.model3d(&hash)
    }

    /// Generate mounting surfaces (P3D-027) on a door-type item; returns how many.
    pub fn generate_mounting_surfaces(&mut self, item: ObjectId) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let definition = doc
            .get(item)
            .map(|o| o.text(seized_core::function::DEFINITION_KEY).to_string())
            .unwrap_or_default();
        if !lg::generates_surfaces(&definition) {
            return Err("Set a body, mounting panel, door, panel, partition, floor sheet or flange plate function definition first".into());
        }
        let model = self.item_model(item)?;
        let surfaces = lg::generate_surfaces(item, &model);
        if surfaces.is_empty() {
            return Err("The item's model has no planar faces".into());
        }
        let n = surfaces.len();
        self.commit_3d(
            "Generate mounting surfaces",
            surfaces.into_iter().map(Change::Insert).collect(),
        )?;
        Ok(n)
    }

    /// Define placement area (P3D-031) on the item's bottom face, replacing one it has.
    pub fn define_placement_area(&mut self, item: ObjectId) -> Result<ObjectId, String> {
        let model = self.item_model(item)?;
        let area = lg::bottom_placement_area(item, &model)
            .ok_or("The item's model has no planar face facing down")?;
        self.replace_placement_area(item, area)
    }

    fn replace_placement_area(
        &mut self,
        item: ObjectId,
        area: seized_core::object::Object,
    ) -> Result<ObjectId, String> {
        let id = area.id;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes: Vec<Change> = lg::of_item(doc, item)
            .into_iter()
            .filter(|o| lg::kind(o) == Some(Kind::PlacementArea))
            .map(|o| Change::Remove(o.id))
            .collect();
        changes.push(Change::Insert(area));
        self.commit_3d("Define placement area", changes)?;
        Ok(id)
    }

    fn logic_element(
        &self,
        id: ObjectId,
        kind: Kind,
    ) -> Result<&seized_core::object::Object, String> {
        self.session()
            .ok_or("no project is open")?
            .doc
            .get(id)
            .filter(|o| lg::kind(o) == Some(kind))
            .ok_or_else(|| format!("Select a {}", kind.label().to_lowercase()))
    }

    /// Move placement area `id` by `v` along its normal (P3D-031).
    pub fn move_placement_area(&mut self, id: ObjectId, v: f64) -> Result<(), String> {
        let changes = lg::move_area(self.logic_element(id, Kind::PlacementArea)?, v);
        self.commit_3d("Move placement area", changes)
    }

    /// Rotate placement area `id` by `degrees` about its centre (P3D-031).
    pub fn rotate_placement_area(&mut self, id: ObjectId, degrees: f64) -> Result<(), String> {
        let changes = lg::rotate_area(self.logic_element(id, Kind::PlacementArea)?, degrees);
        self.commit_3d("Rotate placement area", changes)
    }

    /// Turn placement area `id` around (P3D-031).
    pub fn turn_placement_area(&mut self, id: ObjectId) -> Result<(), String> {
        let changes = lg::turn_area(self.logic_element(id, Kind::PlacementArea)?);
        self.commit_3d("Turn placement area around", changes)
    }

    /// Mounting surface (P3D-027) on `faces` of `item`'s model, which lie in one plane; its
    /// properties open unless something is being placed meanwhile.
    pub(crate) fn define_surface_3d(
        &mut self,
        item: ObjectId,
        faces: &[usize],
    ) -> Result<(), String> {
        let model = self.item_model(item)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = lg::surface_on_faces(doc, item, &model, faces)?;
        let id = o.id;
        self.commit_3d("Mounting surface", vec![Change::Insert(o)])?;
        if !self.placing_waits_3d() {
            self.layout_space_properties(id);
        }
        Ok(())
    }

    /// Define placement area (P3D-031) on face `face` of `item`'s model, replacing the one it
    /// has.
    pub fn placement_area_on(&mut self, item: ObjectId, face: usize) -> Result<ObjectId, String> {
        let model = self.item_model(item)?;
        let area = lg::area_on_face(item, &model, face)?;
        self.replace_placement_area(item, area)
    }

    /// A handle or mounting point (P3D-028) named `name` at `frame` of `item`.
    pub fn add_logic_point(
        &mut self,
        item: ObjectId,
        kind: Kind,
        name: &str,
        frame: &Rigid,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let grouped = doc
            .get(item)
            .filter(|o| kind == Kind::Handle && !o.text(e3::GROUP_KEY).is_empty());
        let changes = if let Some(o) = grouped {
            e3::set_group_handle(doc, o, name.trim(), frame)
        } else if kind == Kind::Handle {
            vec![Change::Insert(lg::handle(item, name.trim(), frame))]
        } else {
            vec![Change::Insert(lg::new(item, kind, name.trim(), frame))]
        };
        self.commit_3d(kind.label(), changes)
    }

    /// Mounting line (P3D-029) on `item` from `a` to `b` (layout space coordinates), what is
    /// placed on it facing `normal`.
    pub fn mounting_line_on(
        &mut self,
        item: ObjectId,
        a: Vec3,
        b: Vec3,
        normal: Vec3,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(item).ok_or("the item no longer exists")?;
        if (b - a).cross(normal).length() < 1e-6 {
            return Err("Pick two points apart on the face".into());
        }
        let local = p3::world(doc, o).inverse();
        let line = lg::mounting_line(
            item,
            "",
            local.apply(a),
            local.apply(b),
            local.apply_direction(normal),
        );
        self.commit_3d("Mounting line", vec![Change::Insert(line)])
    }

    /// Mounting grid (P3D-030) on `surface` from `at`.
    pub fn mounting_grid_on(
        &mut self,
        surface: ObjectId,
        at: (f64, f64),
        increments: (f64, f64),
        lines: (u32, u32),
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        let grid = lg::mounting_grid(s, "", at, increments, lines)?;
        self.commit_3d("Mounting grid", vec![Change::Insert(grid)])
    }

    /// Adjust X axis (P3D-027): `surface`'s X axis along the line from `a` to `b` (layout
    /// space coordinates). What stands on the surface stays where it is.
    pub fn adjust_surface_axis(
        &mut self,
        surface: ObjectId,
        a: Vec3,
        b: Vec3,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        let item = s.parent.and_then(|p| doc.get(p));
        let local = p3::world(doc, item.ok_or("The mounting surface is not on an item")?).inverse();
        let c = lg::adjust_x_axis(s, local.apply(a), local.apply(b))?;
        self.commit_3d("Adjust axis", c)
    }

    /// The rectangle Change size, or with `field` Field size, starts from (P3D-027).
    pub(crate) fn surface_limits(&self, surface: ObjectId, field: bool) -> Option<lg::Limits> {
        let doc = &self.session()?.doc;
        let o = doc.get(surface)?;
        let machined = seized_core::machining::field_rect(doc, o).filter(|_| field);
        Some(
            machined.map_or(lg::Limits::of(o), |(x, y, w, h)| lg::Limits {
                min: (x, y),
                max: (x + w, y + h),
            }),
        )
    }

    /// Change size, or with `field` Field size (P3D-027): `surface` reaches over `to`.
    pub(crate) fn limit_surface(
        &mut self,
        surface: ObjectId,
        to: lg::Limits,
        field: bool,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        if field {
            let c = lg::resize_field(o, to)?;
            return self.commit_sizes_3d("Field size", vec![c]);
        }
        let c = lg::resize_surface(doc, o, to)?;
        self.commit_sizes_3d("Change size of mounting surface", c)
    }

    /// Base point (P3D-032) named `name` at `frame` of `item`. A name another base point of
    /// the macro has gives the warning instead, unless `anyway`.
    pub fn add_base_point(
        &mut self,
        item: ObjectId,
        name: &str,
        frame: &Rigid,
        anyway: bool,
    ) -> Result<Option<String>, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("A base point needs a name".into());
        }
        let doc = &self.session().ok_or("no project is open")?.doc;
        if !doc.get(item).is_some_and(p3::is_item) {
            return Err("Select a 3D item".into());
        }
        if !anyway && let Some(w) = lg::base_point_duplicate(doc, item, name, None) {
            return Ok(Some(w));
        }
        let o = lg::new(item, Kind::BasePoint, name, frame);
        self.commit_3d("Base point", vec![Change::Insert(o)])?;
        Ok(None)
    }

    /// Deletes logic element `id`, with a surface also what lies on it, or a locked area or
    /// cut-out of a surface.
    pub fn delete_logic_element(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        doc.get(id)
            .filter(|o| {
                lg::kind(o).is_some()
                    || o.class == seized_core::collision3d::LOCKED_CLASS
                    || o.class == seized_core::drilling::CUTOUT_CLASS
                    || o.class == seized_core::routing_aids3d::CUTOUT_CLASS
                    || seized_core::placeholder::is(o)
            })
            .ok_or("Select a mounting aid")?;
        let changes = seized_core::command::remove_subtree(doc, id);
        self.commit_3d("Delete", changes)
    }
}

/// The Logic tab of handle `id` (P3D-028, NEWS-017): the mounting points it may go to, with
/// their descriptions.
pub fn handle_logic_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    id: ObjectId,
) {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let Some(handle) = doc.get(id) else { return };
    let assigned = lg::permitted_points(handle);
    let known = lg::project_points(doc);
    // The list to store: none within for all points.
    let mut set: Option<Option<Vec<String>>> = None;
    let editable = state.can_edit();
    ui.add_enabled_ui(editable, |ui| {
        let mut all = assigned.is_none();
        if ui
            .checkbox(&mut all, i.tr("All mounting points permitted"))
            .changed()
        {
            set = Some((!all).then(Vec::new));
        }
        // Rows of a list; the name whose button was clicked.
        let list = |ui: &mut egui::Ui, title: &str, names: &[&String], button: Option<&str>| {
            let mut clicked = None;
            ui.vertical(|ui| {
                ui.set_min_width(220.0);
                ui.strong(i.tr(title));
                egui::ScrollArea::vertical()
                    .id_salt(title)
                    .max_height(260.0)
                    .show(ui, |ui| {
                        egui::Grid::new(title).striped(true).show(ui, |ui| {
                            ui.label(i.tr("Name"));
                            ui.label(i.tr("Description"));
                            ui.end_row();
                            for name in names {
                                ui.label(*name);
                                ui.label(known.get(*name).map_or("", String::as_str));
                                if let Some(b) = button
                                    && ui.button(i.tr(b)).clicked()
                                {
                                    clicked = Some(name.to_string());
                                }
                                ui.end_row();
                            }
                        });
                    });
            });
            clicked
        };
        let Some(assigned) = assigned else {
            let names: Vec<&String> = known.keys().collect();
            list(ui, "Mounting points of the project", &names, None);
            return;
        };
        ui.horizontal_top(|ui| {
            let free: Vec<&String> = known.keys().filter(|n| !assigned.contains(n)).collect();
            if let Some(name) = list(ui, "Mounting points of the project", &free, Some("Assign")) {
                set = Some(Some([&assigned[..], &[name]].concat()));
            }
            // No separator: it is as tall as the window, which would grow by it every frame.
            ui.add_space(12.0);
            let names: Vec<&String> = assigned.iter().collect();
            if let Some(name) = list(ui, "Assigned mounting points", &names, Some("Remove")) {
                let left = assigned.iter().filter(|n| **n != name);
                set = Some(Some(left.cloned().collect()));
            }
        });
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("New mounting point"));
            let field = &mut state.logic_ui.new_point;
            ui.add(egui::TextEdit::singleline(field).desired_width(140.0))
                .labelled_by(l.id);
            if ui.button(i.tr("New")).clicked() {
                let name = field.trim().to_string();
                if name.is_empty() || name.contains(';') {
                    state.status = i
                        .tr("A mounting point needs a name without a semicolon")
                        .to_string();
                } else if !assigned.contains(&name) {
                    field.clear();
                    set = Some(Some([&assigned[..], &[name]].concat()));
                }
            }
        });
    });
    if let Some(names) = set {
        let c = lg::set_permitted_points(id, names.as_deref());
        if let Err(e) = state.commit_3d("Handle logic", c) {
            state.status = e;
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "view.mounting_aids",
            "Mounting aids",
            "Show or hide placement areas, handles, mounting surfaces, points, lines, grids and base points in the 3D view",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.view3d.show_aids = !s.view3d.show_aids;
            Ok(())
        },
    );
    r.enabled_when("view.mounting_aids", |s| s.view3d.layout_space.is_some());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::macro_box as mb;
    use seized_core::value::Value;

    #[test]
    fn device_logic_through_the_app_and_aids_in_their_colours() {
        // P3D-031, P3D-032, P3D-033 AC: aids appear in their colours when toggled.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
        let file = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../seized-io/tests/data/step/cylinder.step");
        let space = s
            .import_3d(&file, crate::import3d_ui::Target::LayoutSpace, "")
            .unwrap();
        let item = p3::items_in(&s.session().unwrap().doc, space)[0].id;
        // Imported items are protected: logic is added once the protection is lifted.
        assert!(s.define_placement_area(item).is_err());
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system(
                "lift",
                vec![seized_core::protection::set_suspended(item, true)],
            )
            .unwrap();
        let area = s.define_placement_area(item).unwrap();
        s.move_placement_area(area, -100.0).unwrap();
        s.rotate_placement_area(area, 90.0).unwrap();
        s.turn_placement_area(area).unwrap();
        assert!(
            s.generate_mounting_surfaces(item).is_err(),
            "not a door-type item"
        );
        assert_eq!(
            s.add_base_point(item, "Start", &Rigid::IDENTITY, false)
                .unwrap(),
            None
        );
        let w = s
            .add_base_point(item, "Start", &Rigid::IDENTITY, false)
            .unwrap();
        assert!(w.unwrap().contains("already has a base point"));
        assert_eq!(
            s.add_base_point(item, "Start", &Rigid::IDENTITY, true)
                .unwrap(),
            None
        );
        // Aids: hidden until toggled, then drawn in their colours.
        s.sync_view3d();
        let plain = s.view3d.scene.meshes.len();
        s.view3d.show_aids = true;
        s.sync_view3d();
        let colours: Vec<[f32; 4]> = s.view3d.scene.meshes[plain..]
            .iter()
            .map(|m| m.color)
            .collect();
        assert!(colours.contains(&Kind::BasePoint.color()));
        // The face an area lies on shows through it.
        let [r, g, b, _] = Kind::PlacementArea.color();
        assert!(colours.contains(&[r, g, b, 0.5]));
        assert_eq!(colours.len(), 3, "an area and two base points");
        s.delete_logic_element(area).unwrap();
        s.sync_view3d();
        assert_eq!(s.view3d.scene.meshes.len(), plain + 2);
    }
}
