//! Placing devices in the application (T8.6; spec P3D-003, P3D-004, P3D-006, P3D-017,
//! P3D-018): the 3D mounting layout navigator listing the project's devices and placing the
//! selected ones one after another onto a mounting surface, the layout space navigator's
//! Hide, Show and Delete, and busbar systems.

use std::collections::HashMap;

use seized_core::arrange3d::Arrangement;
use seized_core::devices3d::{self as d3, Busbars, ToPlace};
use seized_core::logic3d::{self as lg, Kind};
use seized_core::object::{Document, ObjectId};
use seized_core::placement3d as p3;

use crate::filter_ui::NavList;
use crate::macro3d_ui::DeviceBody;
use crate::state::AppState;

/// The 3D mounting layout navigator's inputs.
#[derive(Debug, Clone)]
pub struct PlaceUi {
    /// The devices ticked for placing, by their main function.
    pub chosen: Vec<ObjectId>,
    /// The Dimensions dialog's values for devices whose part has none (P3D-018).
    pub dimensions: (f64, f64, f64),
    /// Busbar systems (P3D-017).
    pub busbars: Busbars,
    pub supports: u32,
}

impl Default for PlaceUi {
    fn default() -> Self {
        PlaceUi {
            chosen: Vec::new(),
            dimensions: (45.0, 90.0, 70.0),
            busbars: Busbars {
                poles: 3,
                length: 500.0,
                spacing: 60.0,
                profile: (30.0, 10.0),
                support_height: 40.0,
            },
            supports: 2,
        }
    }
}

/// The project's devices to place (P3D-006): main functions with a device tag, with whether
/// the device already has a 3D placement.
pub fn devices(
    doc: &Document,
    c: &seized_core::device_tag::Completion,
) -> Vec<(ObjectId, String, bool)> {
    let placed: std::collections::HashSet<String> = doc
        .of_class(seized_core::function::CLASS)
        .filter(|o| p3::is_item(o))
        .map(|o| seized_core::function::Function(o).device_key(c))
        .filter(|k| !k.is_empty())
        .collect();
    seized_core::function::devices(doc, c)
        .into_iter()
        .filter(|d| !d.tag.is_empty())
        .filter_map(|d| {
            let id = d.main.or_else(|| {
                d.functions
                    .iter()
                    .copied()
                    .find(|f| doc.get(*f).is_some_and(|o| !p3::is_item(o)))
            })?;
            Some((id, d.tag.clone(), placed.contains(&d.tag)))
        })
        .collect()
}

/// Device `function` as it is placed: by its body of `bodies`, else a cuboid.
pub(crate) fn to_place(
    doc: &Document,
    function: ObjectId,
    bodies: &HashMap<ObjectId, DeviceBody>,
    fallback: (f64, f64, f64),
) -> ToPlace {
    let body = bodies.get(&function);
    ToPlace {
        function,
        size: body
            .map(|b| b.size)
            .or_else(|| d3::part_dimensions(doc, function))
            .unwrap_or(fallback),
        body: body.map(|b| b.body.clone()),
    }
}

/// The mounting surfaces of layout space `space`, labelled by item and surface.
pub fn surfaces(doc: &Document, space: ObjectId) -> Vec<(ObjectId, String)> {
    let mut out = Vec::new();
    for item in p3::items_in(doc, space) {
        for o in lg::of_item(doc, item.id) {
            if lg::kind(o) == Some(Kind::MountingSurface) {
                out.push((
                    o.id,
                    format!("{} / {}", d3::label(doc, item), o.text(lg::NAME_KEY)),
                ));
            }
        }
    }
    out
}

impl AppState {
    /// The devices functions `ids` belong to, each once, as [`devices`] lists them.
    pub fn devices_of(&self, ids: &[ObjectId]) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let c = self.completion();
        let tags: std::collections::HashSet<String> = ids
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .map(|o| seized_core::function::Function(o).device_key(&c))
            .collect();
        devices(&s.doc, &c)
            .into_iter()
            .filter(|(_, tag, _)| tags.contains(tag))
            .map(|(id, _, _)| id)
            .collect()
    }

    /// New device (P3D-006): the device just generated with `functions` is placed with the
    /// next click in the 3D view.
    pub(crate) fn place_generated_3d(&mut self, functions: &[ObjectId]) -> Result<(), String> {
        self.place_ui.chosen = self.devices_of(functions);
        self.start_tool3d(crate::tools3d_ui::Command::Devices)
    }

    /// Place (P3D-006): devices `functions` onto mounting surface `surface` as `a` arranges
    /// them, the first one's handle at `at`, each as its part's 3D macro draws it, else a
    /// cuboid of its part's dimensions or of `fallback`, the Dimensions dialog's values
    /// (P3D-018).
    pub fn place_devices_3d(
        &mut self,
        surface: ObjectId,
        functions: &[ObjectId],
        at: (f64, f64),
        a: &Arrangement,
        fallback: (f64, f64, f64),
    ) -> Result<Vec<ObjectId>, String> {
        let bodies = self.device_bodies(functions);
        for b in bodies.values() {
            self.store_body(b)?;
        }
        self.place_built("Place devices", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let devices: Vec<ToPlace> = functions
                .iter()
                .map(|f| to_place(doc, *f, &bodies, fallback))
                .collect();
            let sizes: Vec<(f64, f64)> = devices.iter().map(|d| (d.size.0, d.size.1)).collect();
            let frames = seized_core::arrange3d::row(&sizes, at, a);
            d3::place_devices_at(doc, s, &devices, &frames, store)
        })
    }

    /// A busbar system (P3D-017) on mounting surface `surface`.
    pub fn place_busbar_system(
        &mut self,
        surface: ObjectId,
        start: (f64, f64),
        b: Busbars,
        supports: u32,
    ) -> Result<ObjectId, String> {
        self.place_built("Busbar system", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            d3::busbar_system(s, start, &b, supports, store)
        })
    }

    /// Changes busbar system `system`'s supports to `count` (P3D-017).
    pub fn set_busbar_supports(&mut self, system: ObjectId, count: u32) -> Result<(), String> {
        self.place_built("Supports", |doc, store| {
            d3::set_supports(doc, system, count, store).map(|c| ((), c))
        })
    }

    /// Delete (P3D-004): items `ids`, none mounted on another of them, with everything
    /// beneath them.
    pub fn delete_items_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = ids
            .iter()
            .flat_map(|id| d3::delete_with_subordinates(doc, *id))
            .collect();
        self.commit_3d("Delete", changes)
    }

    /// Hide (P3D-004): items or whole layout spaces.
    pub fn hide_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = d3::hide(doc, ids);
        self.commit_3d("Hide", changes)
    }

    /// Show > Selection (P3D-004): node `id` and everything below it.
    pub fn show_selection_3d(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = d3::show_selection(doc, id);
        self.commit_3d("Show", changes)
    }

    /// Show > All (P3D-004): the open layout space with nothing left out.
    pub fn show_all_3d(&mut self) -> Result<(), String> {
        let space = self.mouse_space().ok_or("Open a layout space")?;
        self.view3d.active_surface = None;
        self.view3d.only = None;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = d3::show_selection(doc, space);
        if changes.is_empty() || !self.can_edit() {
            return Ok(());
        }
        self.commit_3d("Show", changes)
    }
}

/// The part placement (3D) tab's settings (P3D-045) below its device tag and definition; they
/// are rows of the dialog's property table.
pub fn placement_tab(
    state: &AppState,
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
    d: &mut crate::component_ui::ComponentDialog,
) {
    use crate::terminal_ui::{checkbox, get, role, set, text};
    use eframe::egui;
    use seized_core::drilling as dr;
    use seized_core::function_definitions::ReportRole;
    let Some((doc, o)) = state
        .session()
        .and_then(|s| Some((&s.doc, s.doc.get(d.id)?)))
    else {
        return;
    };
    egui::Grid::new("placement3d_settings")
        .num_columns(2)
        .show(ui, |ui| {
            if matches!(role(d), Some(ReportRole::Terminal | ReportRole::Pin)) {
                text(
                    ui,
                    i,
                    d,
                    seized_core::terminal::DESIGNATION_KEY,
                    "Designation",
                );
                ui.end_row();
            }
            text(ui, i, d, p3::NAME_KEY, "Item");
            ui.end_row();
            text(
                ui,
                i,
                d,
                seized_core::collision3d::LEGEND_KEY,
                "Legend item",
            );
            ui.end_row();
            let l = ui.label(i.tr("Used drilling pattern"));
            let used = get(d, dr::USED_PATTERN_KEY);
            let all = i.tr("Those of the part");
            egui::ComboBox::from_id_salt("used_drilling_pattern")
                .selected_text(if used.is_empty() { all } else { used.as_str() })
                .show_ui(ui, |ui| {
                    let mut pick = |name: &str, shown: &str| {
                        if ui.selectable_label(used == name, shown).clicked() {
                            set(d, dr::USED_PATTERN_KEY, name.to_string());
                        }
                    };
                    pick("", all);
                    let mut names: Vec<&str> = doc
                        .of_class(dr::PATTERN_CLASS)
                        .map(|p| p.text(dr::NAME_KEY))
                        .collect();
                    names.sort_unstable();
                    for n in names {
                        pick(n, n);
                    }
                })
                .response
                .labelled_by(l.id);
            ui.end_row();
        });
    checkbox(
        ui,
        i,
        d,
        seized_core::mounting_list::OUTPUT_KEY,
        "Output in mounting list",
        false,
    );
    checkbox(
        ui,
        i,
        d,
        seized_core::machining::REQUIRES_HOLES_KEY,
        "Item requires holes in mounting surface",
        true,
    );
    checkbox(
        ui,
        i,
        d,
        p3::ATTACHED_KEY,
        "Immovably attached to superior item",
        p3::attached(o),
    );
}

/// The keys [`placement_tab`] edits: the dialog holds them whatever its table shows.
pub const PLACEMENT_TAB_KEYS: [&str; 6] = [
    p3::NAME_KEY,
    seized_core::collision3d::LEGEND_KEY,
    seized_core::drilling::USED_PATTERN_KEY,
    seized_core::mounting_list::OUTPUT_KEY,
    seized_core::machining::REQUIRES_HOLES_KEY,
    p3::ATTACHED_KEY,
];

/// The 3D mounting layout navigator (P3D-006): the project's devices, placed ones marked;
/// ticked ones are placed onto the chosen surface of the open layout space.
pub fn show(state: &mut AppState, ui: &mut eframe::egui::Ui) {
    use eframe::egui;
    let i = state.i18n.clone();
    if state.view3d.layout_space.is_none() {
        ui.label(i.tr("Open a layout space in the layout space navigator"));
        return;
    }
    crate::filter_ui::nav_selector(state, ui, NavList::MountingLayout);
    let c = state.completion();
    let edit = state.can_edit();
    let Some(s) = state.session() else {
        return;
    };
    let mut list = devices(&s.doc, &c);
    list.retain(|(id, _, _)| {
        s.doc
            .get(*id)
            .is_some_and(|o| state.nav_passes(NavList::MountingLayout, o))
    });
    let mut p = std::mem::take(&mut state.place_ui);
    p.chosen.retain(|id| list.iter().any(|(f, _, _)| f == id));
    let (mut place, mut new) = (false, false);
    // MFG-034: devices and connections from lists, for placing here afterwards.
    let mut import = None;
    ui.horizontal(|ui| {
        for (kind, label) in [
            (
                seized_core::list_import::Kind::Devices,
                "Import device data",
            ),
            (
                seized_core::list_import::Kind::Connections,
                "Import connection data",
            ),
        ] {
            if ui
                .add_enabled(edit, egui::Button::new(i.tr(label)))
                .clicked()
            {
                import = Some(kind);
            }
        }
    });
    ui.horizontal_wrapped(|ui| {
        ui.label(i.tr("Dimensions"));
        for (label, v) in [
            ("Width", &mut p.dimensions.0),
            ("Height", &mut p.dimensions.1),
            ("Depth", &mut p.dimensions.2),
        ] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).range(1.0..=5000.0))
                .labelled_by(l.id);
        }
    })
    .response
    .on_hover_text(i.tr("Width, height and depth of devices whose part has none"));
    ui.horizontal_wrapped(|ui| {
        place = ui
            .add_enabled(
                edit && !p.chosen.is_empty(),
                egui::Button::new(i.tr("Place devices")),
            )
            .clicked();
        new = ui
            .add_enabled(edit, egui::Button::new(i.tr("New device…")))
            .on_hover_text(i.tr("Choose a part and place its device with the next click"))
            .clicked();
    });
    ui.separator();
    egui::ScrollArea::vertical()
        .max_height(300.0)
        .show(ui, |ui| {
            if list.is_empty() {
                ui.label(i.tr("No devices"));
            }
            for (id, tag, placed) in &list {
                let mut on = p.chosen.contains(id);
                let text = if *placed {
                    format!("{tag}  ({})", i.tr("placed"))
                } else {
                    tag.clone()
                };
                let row = ui.checkbox(&mut on, text);
                // P3D-006: dragged onto a surface of the 3D view, with the ticked ones when it
                // is one of them.
                let ids = if p.chosen.contains(id) {
                    p.chosen.clone()
                } else {
                    vec![*id]
                };
                row.interact(egui::Sense::drag())
                    .dnd_set_drag_payload(crate::device_nav::DraggedFunctions(ids));
                if row.changed() {
                    if on {
                        p.chosen.push(*id);
                    } else {
                        p.chosen.retain(|x| x != id);
                    }
                }
            }
        });
    state.place_ui = p;
    if place && let Err(e) = state.start_tool3d(crate::tools3d_ui::Command::Devices) {
        state.status = e;
    }
    if new {
        match state.new_device_dialog(Vec::new()) {
            Ok(d) => {
                state.dialog = Some(crate::state::Dialog::NewDevice(Box::new(
                    crate::device_insert_ui::NewDevice {
                        place_3d: true,
                        ..d
                    },
                )));
            }
            Err(e) => state.status = e,
        }
    }
    if let Some(kind) = import {
        state.open_list_import(kind);
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "data.mounting_layout_3d_navigator",
            "3D mounting layout",
            "Open the 3D mounting layout navigator: the project's devices, placed onto a mounting surface one after another",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::MountingLayout3d);
            Ok(())
        },
    );
    r.enabled_when("data.mounting_layout_3d_navigator", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::identifier::Block;
    use seized_core::object::Object;
    use seized_core::value::Value;

    #[test]
    fn three_unplaced_devices_are_placed_and_hidden_ones_shown_again() {
        // P3D-006 AC through the application; P3D-004 Hide and Show > Selection.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut fs = Vec::new();
        for dt in ["K1", "K2", "K3"] {
            let mut f = Object::new(seized_core::function::CLASS);
            f.parent = Some(root);
            f.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            f.props.insert_raw(
                seized_core::function::DEFINITION_KEY,
                0,
                Value::Text(seized_core::panel_layout::PLACEMENT.into()),
            );
            fs.push(f.id);
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit_system("f", vec![Change::Insert(f)])
                .unwrap();
        }
        let c = s.completion();
        let doc = &s.session().unwrap().doc;
        let listed = devices(doc, &c);
        assert!(listed.iter().all(|(_, _, placed)| !placed), "{listed:?}");
        assert_eq!(listed.len(), 3);
        let (surface, label) = surfaces(doc, space).into_iter().next().unwrap();
        assert_eq!(label, "MP1 Mounting panel / Front");
        let chosen: Vec<ObjectId> = listed.iter().map(|(f, _, _)| *f).collect();
        let ids = s
            .place_devices_3d(
                surface,
                &chosen,
                (20.0, 20.0),
                &Arrangement {
                    distance: 10.0,
                    ..Default::default()
                },
                (45.0, 90.0, 70.0),
            )
            .unwrap();
        assert_eq!(ids.len(), 3);
        let c = s.completion();
        assert!(
            devices(&s.session().unwrap().doc, &c)
                .iter()
                .all(|(_, _, placed)| *placed)
        );
        s.sync_view3d();
        let drawn = s.view3d.scene.models.len();
        s.hide_3d(&[panel]).unwrap();
        s.sync_view3d();
        assert_eq!(
            s.view3d.scene.models.len(),
            drawn - 4,
            "the panel and its devices"
        );
        s.show_selection_3d(panel).unwrap();
        s.sync_view3d();
        assert_eq!(s.view3d.scene.models.len(), drawn);
        s.delete_items_3d(&[panel]).unwrap();
        assert!(p3::items_in(&s.session().unwrap().doc, space).is_empty());
    }
}
