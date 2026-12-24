//! Collision checking in the application (T8.12, ADR-0123; spec P3D-037, P3D-038, P3D-041,
//! P3D-042): placing and editing commands refused where items would overlap, the colliding
//! pair coloured; updating part placements and exchanging mounting surfaces.

use eframe::egui;
use seized_core::collision3d as c3;
use seized_core::command::Change;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::logic3d as lg;
use seized_core::mechanics3d as m3;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::placement3d as p3;
use seized_geom::view3d::{Vec3, v3};

use crate::pick3d_ui::{Pick, box_marks, surface_marks};
use crate::state::AppState;
use crate::tools3d_ui::{Command, Running, has_structure};
use crate::viewport3d::Mark3d;

/// The surface exchanged first and what stands on it, and the second one with its items
/// (P3D-042).
const SOURCE_COLOR: egui::Color32 = egui::Color32::from_rgb(120, 225, 120);
const SOURCE_ITEMS_COLOR: egui::Color32 = egui::Color32::from_rgb(50, 170, 70);
const TARGET_COLOR: egui::Color32 = egui::Color32::from_rgb(240, 205, 0);

/// The size of a locked or restricted area as it is typed (P3D-020).
#[derive(Debug, Clone, PartialEq)]
pub struct AreaSize {
    id: ObjectId,
    limits: lg::Limits,
    error: Option<String>,
}

/// The dialog with the size of a locked area, in the user's unit. It grows and shrinks from
/// its left bottom corner.
pub fn area_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.tools3d.area_size.take() else {
        return;
    };
    let i = state.i18n.clone();
    let unit = state.length_unit();
    let edit = state.can_edit();
    let (mut answer, mut further) = (None, false);
    egui::Window::new(i.tr("Size of the locked area"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let (min, max) = (d.limits.min, &mut d.limits.max);
                for (label, from, to) in
                    [("Width", min.0, &mut max.0), ("Height", min.1, &mut max.1)]
                {
                    let l = ui.label(i.tr(label));
                    let mut shown = unit.from_base(*to - from);
                    let field = egui::DragValue::new(&mut shown)
                        .range(unit.from_base(0.1)..=f64::INFINITY)
                        .suffix(format!(" {}", unit.symbol));
                    if ui.add_enabled(edit, field).labelled_by(l.id).changed() {
                        *to = from + unit.to_base(shown);
                    }
                }
            });
            if ui.button(i.tr("Further properties…")).clicked() {
                further = true;
            }
            crate::backstage::show_error(ui, &d.error);
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    if further {
        state.block_properties(d.id);
        return;
    }
    match answer {
        Some(true) if edit => {
            if let Err(e) = state.resize_area_3d(d.id, d.limits) {
                d.error = Some(e);
                state.tools3d.area_size = Some(d);
            }
        }
        Some(_) => {}
        None => state.tools3d.area_size = Some(d),
    }
}

impl AppState {
    /// The local bounds of item `o` (ADR-0123): its loaded model's, else its stored
    /// dimensions'.
    pub(crate) fn item_bounds(&self, doc: &Document, o: &Object) -> Option<(Vec3, Vec3)> {
        self.models3d
            .get(o.text(seized_core::placement3d::MODEL_KEY))
            .and_then(|m| m.bounds())
            .or_else(|| c3::stored_bounds(doc, o))
    }

    /// Refuses `changes` when they would make items collide and collision checking is on
    /// (P3D-037): the pair is kept for colouring and named in the error.
    pub(crate) fn refuse_collisions(&mut self, changes: &[Change]) -> Result<(), String> {
        self.view3d.collisions.clear();
        if !self.settings.bool(c3::CHECK_SETTING) {
            return Ok(());
        }
        let s = &self.project.as_ref().ok_or("no project is open")?.session;
        let bounds = |o: &Object| self.item_bounds(&s.doc, o);
        let pairs = c3::check_changes(&s.doc, changes, &bounds, self.view3d.clearances);
        let Some(text) = c3::refusal(s, &pairs) else {
            return Ok(());
        };
        let ids: Vec<ObjectId> = pairs.iter().flat_map(|(a, b)| [*a, *b]).collect();
        self.view3d.collisions = ids;
        Err(text)
    }

    /// A locked area (P3D-020) on mounting surface `surface` between corners `a` and `b`.
    pub fn locked_area_3d(
        &mut self,
        surface: ObjectId,
        a: (f64, f64),
        b: (f64, f64),
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let s = doc
            .get(surface)
            .ok_or("the mounting surface no longer exists")?;
        let o = c3::locked_area(
            s,
            a.0.min(b.0),
            a.1.min(b.1),
            (a.0 - b.0).abs(),
            (a.1 - b.1).abs(),
        )?;
        let id = o.id;
        self.commit_3d("Locked area", vec![Change::Insert(o)])?;
        Ok(id)
    }

    /// Change size (P3D-020): locked or restricted area `id` reaches over `to`.
    pub(crate) fn resize_area_3d(
        &mut self,
        id: ObjectId,
        to: seized_core::logic3d::Limits,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the locked area no longer exists")?;
        let change = c3::resize_area(o, to)?;
        self.commit_3d("Change size of locked area", vec![change])
    }

    /// Opens the size of locked area `id`; false for other objects.
    pub(crate) fn open_area_size(&mut self, id: ObjectId) -> bool {
        let limits = self
            .session()
            .and_then(|s| s.doc.get(id))
            .filter(|o| o.class == c3::LOCKED_CLASS)
            .and_then(c3::area_limits);
        self.tools3d.area_size = limits.map(|limits| AreaSize {
            id,
            limits,
            error: None,
        });
        limits.is_some()
    }

    /// Update part placement (P3D-041) of the devices, rails, ducts and panels with parts
    /// among `ids` and all below them, once the user has agreed to the list of them.
    pub fn ask_update_placements(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut devices: Vec<ObjectId> = Vec::new();
        for id in ids.iter().flat_map(|id| doc.subtree(*id)) {
            let device = doc.get(id).is_some_and(|o| {
                p3::is_item(o)
                    && (!o.text(Block::Device.key()).is_empty() || drawn_by_size(o))
                    && p3::part_of(doc, o).is_some()
            });
            if device && !devices.contains(&id) {
                devices.push(id);
            }
        }
        if devices.is_empty() {
            return Err("No item with a part is selected".into());
        }
        if self.tools3d.update_unasked {
            return self.update_placements(&devices);
        }
        self.tools3d.updating = Some(devices);
        Ok(())
    }

    /// Update part placement (P3D-041): devices `ids` drawn anew from what their parts say
    /// now. Those that cannot be are named, the others updated.
    pub fn update_placements(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let bodies = self.device_bodies(ids);
        for b in ids.iter().filter_map(|id| bodies.get(id)) {
            self.store_body(b)?;
        }
        let (changes, failed) = self.with_store(|doc, store| {
            // One after the other, since a device can stand on another one.
            let mut copy = doc.clone();
            let mut changes = Vec::new();
            let mut failed = Vec::new();
            for id in ids {
                if let Some(o) = copy.get(*id).filter(|o| drawn_by_size(o)) {
                    let size =
                        p3::part_of(&copy, o).map_or([None; 3], seized_core::devices3d::dimensions);
                    match m3::update_from_part(&copy, *id, size, store) {
                        Ok(c) => {
                            c3::apply(&mut copy, &c);
                            changes.extend(c);
                        }
                        Err(_) => failed.push(*id),
                    }
                    continue;
                }
                let none = Default::default();
                let mut to =
                    crate::devices3d_ui::to_place(&copy, *id, &bodies, &none, |_| (0.0, 0.0, 0.0));
                // It keeps the drilling pattern chosen for it.
                to.pattern = None;
                match seized_core::devices3d::update_placement(&copy, *id, &to, store) {
                    Ok(c) => {
                        c3::apply(&mut copy, &c);
                        changes.extend(c);
                    }
                    Err(_) => failed.push(*id),
                }
            }
            Ok((changes, failed))
        })?;
        if !changes.is_empty() {
            self.commit_sizes_3d("Update part placement", changes)?;
        }
        if failed.is_empty() {
            return Ok(());
        }
        let names: Vec<String> = failed
            .iter()
            .map(|id| self.placement_name_3d(*id))
            .collect();
        Err(format!(
            "{}: {}",
            self.i18n.tr("Updating of part placement not possible"),
            names.join(", ")
        ))
    }

    /// The full device tag and part number of placement `id`.
    fn placement_name_3d(&self, id: ObjectId) -> String {
        let doc = self.session().map(|s| &s.doc);
        let Some((doc, o)) = doc.and_then(|d| Some((d, d.get(id)?))) else {
            return String::new();
        };
        if o.text(Block::Device.key()).is_empty() {
            let part = p3::part_of(doc, o).map_or("", |p| p.text(seized_core::parts::NUMBER_KEY));
            return format!("{} ({part})", seized_core::devices3d::label(doc, o));
        }
        let tag: Vec<&str> = DEVICE_BLOCKS
            .iter()
            .map(|b| o.text(b.key()))
            .filter(|t| !t.is_empty())
            .collect();
        let part = p3::part_of(doc, o).map_or("", |p| p.text(seized_core::parts::NUMBER_KEY));
        format!("{} ({part})", tag.join(" "))
    }

    /// Exchange mounting surface (P3D-042).
    pub fn exchange_surfaces(&mut self, a: ObjectId, b: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = c3::exchange_surfaces(doc, a, b)?;
        self.commit_3d("Exchange mounting surface", changes)
    }

    /// The mounting surfaces Tab goes through while `r` exchanges two of them: all what stands
    /// on `first` can be exchanged with. The fronts of devices are left to the mouse.
    fn exchangeable(&self, first: Option<ObjectId>) -> Vec<ObjectId> {
        let Some((space, s)) = self.mouse_space().zip(self.session()) else {
            return Vec::new();
        };
        crate::devices3d_ui::surfaces(&s.doc, space)
            .into_iter()
            .map(|(id, _)| id)
            .filter(|id| below_device(&s.doc, *id) == *id)
            .filter(|id| first.is_none_or(|a| c3::exchanged(&s.doc, a, *id).is_ok()))
            .collect()
    }

    /// Tab, or with Shift `back`: the next surface the running exchange is previewed with.
    fn next_exchange(&mut self, r: &Running, back: bool) {
        let first = r.picks.first().and_then(|p| p.surface).map(|s| s.0);
        let ids = self.exchangeable(first);
        let at = |id: ObjectId| ids.iter().position(|i| *i == id);
        let next = match self.tools3d.previewed.and_then(at) {
            Some(n) if back => (n + ids.len() - 1) % ids.len(),
            Some(n) => (n + 1) % ids.len(),
            None if back => ids.len().saturating_sub(1),
            None => 0,
        };
        self.tools3d.previewed = ids.get(next).copied();
        if ids.is_empty() {
            self.status = self.i18n.tr("There is nothing to pick here").to_string();
        }
    }

    /// Whether the mouse is over the view while surfaces are exchanged: Tab is the view's.
    pub(crate) fn exchanges_surfaces(&self) -> bool {
        let running = self.tools3d.running.as_ref();
        self.view3d.hovered && running.is_some_and(|r| r.command == Command::Exchange)
    }

    /// The keys of a running exchange (P3D-042): Tab goes through the mounting surfaces, the
    /// space bar takes the one previewed.
    pub(crate) fn exchange_keys(&mut self, ui: &egui::Ui) {
        let running = self.tools3d.running.clone();
        let Some(r) = running.filter(|r| r.command == Command::Exchange) else {
            return;
        };
        let (tab, back, space) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Tab),
                i.modifiers.shift,
                i.key_pressed(egui::Key::Space),
            )
        });
        if tab {
            self.next_exchange(&r, back);
        }
        if let Some(p) = self.previewed_surface().filter(|_| space) {
            self.tool3d_pick(p);
        }
    }

    /// The middle of the mounting surface chosen with Tab.
    pub(crate) fn previewed_surface(&self) -> Option<Pick> {
        let doc = &self.session()?.doc;
        let s = doc.get(self.tools3d.previewed?)?;
        let (w, h) = seized_core::arrange3d::size_of(s);
        let at = (w / 2.0, h / 2.0);
        Some(Pick {
            item: s.parent,
            surface: Some((s.id, at)),
            ..Pick::at(lg::world(doc, s).apply(v3(at.0, at.1, 0.0)))
        })
    }

    /// The marks of an exchange with surface `under` under the mouse: the first surface light
    /// green with its items in a darker green, the second one and its items yellow, and
    /// where all of them go.
    pub(crate) fn exchange_marks(
        &self,
        doc: &Document,
        r: &Running,
        under: Option<ObjectId>,
    ) -> Vec<Mark3d> {
        let picked = r.picks.first().and_then(|p| p.surface).map(|s| s.0);
        let (first, second) = picked.map_or((under, None), |a| (Some(a), under));
        let mut out = Vec::new();
        let chosen = [
            (first, SOURCE_COLOR, SOURCE_ITEMS_COLOR),
            (second, TARGET_COLOR, TARGET_COLOR),
        ];
        for (id, color, items) in chosen {
            let Some(s) = id.and_then(|id| doc.get(id)) else {
                continue;
            };
            out.extend(surface_marks(doc, s, color));
            let on: Vec<ObjectId> = seized_core::arrange3d::standing_on(doc, s)
                .into_iter()
                .collect();
            let boxes = self.body_boxes(doc, &on).into_iter();
            out.extend(boxes.flat_map(|(t, lo, hi)| box_marks(&t, lo, hi, items)));
        }
        if let Some(moved) = first
            .zip(second)
            .and_then(|(a, b)| c3::exchanged(doc, a, b).ok())
        {
            let ids: Vec<ObjectId> = moved.iter().map(|m| m.0).collect();
            out.extend(self.relocated_marks(doc, moved, &ids));
        }
        out
    }
}

/// Whether item `o` is a rail, a duct or a mounting panel drawn by its size, not by a macro.
fn drawn_by_size(o: &Object) -> bool {
    o.text(seized_core::macros::INSTANCE_KEY).is_empty()
        && (m3::length_kind(o).is_some() || m3::panel_size(o).is_some())
}

/// The mounting surface a click on `surface` means in an exchange (P3D-042): of a device the
/// one it stands on.
pub(crate) fn below_device(doc: &Document, surface: ObjectId) -> ObjectId {
    let item = doc.get(surface).and_then(|s| doc.get(s.parent?));
    item.filter(|o| m3::length_kind(o).is_none() && !has_structure(doc, &[o.id]))
        .and_then(|o| seized_core::arrange3d::carrier(doc, o))
        .map_or(surface, |s| s.id)
}

/// The question before Update part placement (P3D-041).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(ids) = state.tools3d.updating.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    egui::Window::new(i.tr("Update part placement"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            ui.label(i.tr("These placements are drawn anew from their parts. Continue?"));
            egui::ScrollArea::vertical()
                .max_height(240.0)
                .show(ui, |ui| {
                    for id in &ids {
                        ui.label(state.placement_name_3d(*id));
                    }
                });
            ui.checkbox(&mut state.tools3d.update_unasked, i.tr("Do not show again"));
            answer = crate::panel_layout_nav::yes_no(ui, &i);
        });
    if let Some(yes) = answer {
        state.tools3d.updating = None;
        state.tools3d.update_unasked &= yes;
        if yes && let Err(e) = state.update_placements(&ids) {
            state.status = e;
        }
    }
}

#[cfg(test)]
mod tests {
    use seized_core::mechanics3d::LengthKind;

    #[test]
    fn a_rail_through_a_device_is_refused_and_both_are_coloured() {
        // P3D-037 AC through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        let space = s.view3d.layout_space.unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        // The first device stands at x 100…140, y 600…680.
        let e = s
            .place_length_item(
                surface,
                LengthKind::MountingRail,
                (35.0, 7.5),
                ((0.0, 640.0), (500.0, 640.0)),
            )
            .unwrap_err();
        assert!(e.contains("collides with"), "{e}");
        assert_eq!(s.view3d.collisions.len(), 2);
        s.sync_view3d();
        // The rail was refused, so only the device it would have hit is drawn coloured.
        assert_eq!(
            s.view3d
                .scene
                .models
                .iter()
                .filter(|m| m.color == crate::viewport3d::parse_color("#e61a1a"))
                .count(),
            1
        );
        // Clear of it: placed.
        s.place_length_item(
            surface,
            LengthKind::MountingRail,
            (35.0, 7.5),
            ((0.0, 300.0), (500.0, 300.0)),
        )
        .unwrap();
        assert!(s.view3d.collisions.is_empty());
        let _ = tmp;
    }

    #[test]
    fn a_rail_and_a_panel_are_updated_from_their_parts() {
        // P3D-041: with the entries below the panel, those without a size are named.
        use seized_core::command::Change;
        use seized_core::object::Object;
        use seized_core::value::Value;
        use seized_core::{mechanics3d as m3, part_data, part_reference, parts};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let mut place = |kind, y| {
            let ends = ((50.0, y), (450.0, y));
            s.place_length_item(surface, kind, (35.0, 7.5), ends)
                .unwrap()
        };
        let rail = place(LengthKind::MountingRail, 300.0);
        let duct = place(LengthKind::WireDuct, 600.0);
        // Rails and ducts carry parts once they are ticked as main functions (GED-080).
        let main = [rail, duct]
            .map(|id| Change::set(id, seized_core::function::MAIN_KEY, Value::Bool(true)));
        s.commit_3d("main", main.into()).unwrap();
        let mut store = Object::new(parts::DATABASE_CLASS);
        store.parent = Some(s.project.as_ref().unwrap().root);
        let parts_of_project = store.id;
        let mut changes = vec![Change::Insert(store)];
        for (id, number, size) in [
            (panel, "PANEL", [700.0, 900.0, 2.0]),
            (rail, "RAIL", [2000.0, 40.0, 15.0]),
            (duct, "DUCT", [2000.0, 60.0, 0.0]),
        ] {
            let mut part = Object::new(parts::CLASS);
            part.parent = Some(parts_of_project);
            part.props
                .insert_raw(parts::NUMBER_KEY, 0, Value::Text(number.into()));
            let keys = [
                part_data::WIDTH_KEY,
                part_data::HEIGHT_KEY,
                seized_core::devices3d::PART_DEPTH_KEY,
            ];
            for (key, v) in keys.into_iter().zip(size) {
                part.props.insert_raw(key, 0, Value::Dec(v));
            }
            if id == rail {
                let above = seized_core::collision3d::CLEARANCE_KEYS[2];
                part.props.insert_raw(above, 0, Value::Dec(20.0));
            }
            changes.push(Change::Insert(part));
            let rows = [part_reference::Row::new(number, "")];
            let doc = &s.session().unwrap().doc;
            changes.extend(part_reference::set_rows(doc, id, &rows).unwrap());
        }
        let session = &mut s.project.as_mut().unwrap().session;
        session.commit_system("parts", changes).unwrap();
        s.ask_update_placements(&[space]).unwrap();
        let asked = s.tools3d.updating.take().unwrap();
        assert_eq!(asked.len(), 3);
        let e = s.update_placements(&asked).unwrap_err();
        assert!(e.contains("(DUCT)") && !e.contains("(RAIL)"), "{e}");
        let doc = &s.session().unwrap().doc;
        let size = |id| m3::panel_size(doc.get(id).unwrap());
        assert_eq!(size(panel), Some((700.0, 900.0, 2.0)));
        let of = |id| {
            let o = doc.get(id).unwrap();
            let z = seized_core::placement3d::world(doc, o).translation.z;
            (m3::profile_of(o), m3::length_of(o), z)
        };
        assert_eq!(of(rail), ((40.0, 15.0), 400.0, 2.0));
        assert_eq!(of(duct), ((35.0, 7.5), 400.0, 2.0), "it stays on the panel");
        // P3D-038: the free space a part needs is a see-through body around the item.
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), 3);
        s.view3d.clearances = true;
        s.sync_view3d();
        let models = &s.view3d.scene.models;
        let seen = models.iter().filter(|m| m.transparent()).count();
        assert_eq!((models.len(), seen), (4, 1));
        assert_eq!(s.view3d.picker.bodies.len(), 3, "not to be picked");
    }

    #[test]
    fn a_device_placed_partly_in_a_locked_area_is_refused() {
        // P3D-020 AC through the application.
        use seized_core::object::Object;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        let space = s.view3d.layout_space.unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        // Corners in either order.
        s.locked_area_3d(surface, (300.0, 300.0), (200.0, 200.0))
            .unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut f = Object::new(seized_core::function::CLASS);
        f.parent = Some(root);
        let k3 = f.id;
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("f", vec![seized_core::command::Change::Insert(f)])
            .unwrap();
        let place = |s: &mut crate::state::AppState, at| {
            s.place_devices_3d(surface, &[k3], at, &Default::default(), |_| {
                (40.0, 80.0, 60.0)
            })
        };
        // 180…220 overlaps the area's left edge at 200.
        let e = place(&mut s, (180.0, 250.0)).unwrap_err();
        assert!(e.contains("locked area"), "{e}");
        // Touching it is allowed.
        place(&mut s, (160.0, 250.0)).unwrap();
        let _ = tmp;
    }
}
