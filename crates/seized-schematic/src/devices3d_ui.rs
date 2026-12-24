//! Placing devices in the application (T8.6; spec P3D-003, P3D-004, P3D-006, P3D-017,
//! P3D-018): the devices of the 3D mounting layout navigator one after another onto a
//! mounting surface, the layout space navigator's Hide, Show and Delete, and busbar systems.

use std::collections::HashMap;

use seized_core::arrange3d::Arrangement;
use seized_core::busbars3d::{self as bb, Busbars};
use seized_core::devices3d::{self as d3, ToPlace, Unit};
use seized_core::function;
use seized_core::logic3d::{self as lg, Kind};
use seized_core::object::{Document, ObjectId};
use seized_core::part_reference::Row;
use seized_core::phase_busbar;
use seized_core::placement3d as p3;

use crate::macro3d_ui::DeviceBody;
use crate::mechanics3d_ui::FromPart;
use crate::state::AppState;

/// What the commands placing in 3D take.
#[derive(Debug, Clone)]
pub struct PlaceUi {
    /// What the Dimensions dialog proposes where the part says nothing (P3D-018).
    pub dimensions: (f64, f64, f64),
    /// Busbar systems (P3D-017), all but their length.
    pub busbars: Busbars,
    pub supports: u32,
}

impl Default for PlaceUi {
    fn default() -> Self {
        PlaceUi {
            dimensions: (45.0, 90.0, 70.0),
            busbars: Busbars {
                poles: 3,
                length: 0.0,
                spacing: 60.0,
                profile: (30.0, 10.0),
                support_height: 40.0,
                support: bb::Support::default(),
                delivery: None,
            },
            supports: 2,
        }
    }
}

/// A device's width, height and depth.
pub(crate) type Size = (f64, f64, f64);

/// A row of the Dimensions dialog: the devices with the same part, what they are called, and
/// their size.
type AskedRow = (Vec<Unit>, String, Size);

/// The Dimensions dialog (P3D-018): the size of devices whose part has none.
#[derive(Debug, Clone)]
pub struct AskDimensions {
    pub rows: Vec<AskedRow>,
    /// The devices to place once it is known.
    devices: Vec<Unit>,
    /// Where they were dropped, when they were dragged into the view.
    dropped: Option<crate::pick3d_ui::Pick>,
}

/// The drilling patterns chosen for parts with one for each way of mounting them (P3D-018), by
/// those they have.
pub(crate) type ChosenPatterns = HashMap<Vec<String>, String>;

/// The drilling patterns `unit` can be mounted with, when its part has several.
pub(crate) fn pattern_choice(doc: &Document, unit: Unit) -> Option<Vec<String>> {
    let rows = seized_core::drilling::patterns_of_part(doc, unit.part(doc)?.id);
    let mut names: Vec<String> = Vec::new();
    for (name, _) in rows {
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    (names.len() > 1).then_some(names)
}

/// Device or part `unit` as it is placed: by its body of `bodies`, else a cuboid; with the
/// drilling pattern of `patterns`, else its part's first one. An empty one stands for all.
pub(crate) fn to_place(
    doc: &Document,
    unit: Unit,
    bodies: &HashMap<Unit, DeviceBody>,
    patterns: &ChosenPatterns,
    fallback: impl Fn(Unit) -> Size,
) -> ToPlace {
    let body = bodies.get(&unit);
    ToPlace {
        unit,
        size: body
            .map(|b| b.size)
            .or_else(|| d3::part_dimensions(doc, unit))
            .unwrap_or_else(|| fallback(unit)),
        body: body.map(|b| b.body.clone()),
        pattern: pattern_choice(doc, unit)
            .map(|c| patterns.get(&c).unwrap_or(&c[0]).clone())
            .filter(|p| !p.is_empty()),
    }
}

/// The Dimensions dialog (P3D-018), in the user's unit.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.tools3d.asking.take() else {
        return;
    };
    let i = state.i18n.clone();
    let unit = state.length_unit();
    let mut answer = None;
    egui::Window::new(i.tr("Device dimensions"))
        .collapsible(false)
        .resizable(false)
        .anchor(egui::Align2::CENTER_CENTER, egui::Vec2::ZERO)
        .show(ctx, |ui| {
            ui.label(i.tr("The parts of these devices have no complete dimensions."));
            egui::ScrollArea::vertical()
                .max_height(300.0)
                .show(ui, |ui| {
                    for (_, name, (w, h, depth)) in &mut d.rows {
                        ui.label(egui::RichText::new(&*name).strong());
                        ui.horizontal(|ui| {
                            for (label, v) in [("Width", w), ("Height", h), ("Depth", depth)] {
                                let l = ui.label(i.tr(label));
                                let mut shown = unit.from_base(*v);
                                let field = egui::DragValue::new(&mut shown)
                                    .range(unit.from_base(0.1)..=unit.from_base(5000.0))
                                    .suffix(format!(" {}", unit.symbol));
                                if ui.add(field).labelled_by(l.id).changed() {
                                    *v = unit.to_base(shown);
                                }
                            }
                        });
                    }
                });
            ui.horizontal(|ui| {
                for (label, yes) in [("OK", true), ("Cancel", false)] {
                    if ui.button(i.tr(label)).clicked() {
                        answer = Some(yes);
                    }
                }
            });
        });
    match answer {
        Some(true) => state.dimensions_typed(d),
        Some(false) => {}
        None => state.tools3d.asking = Some(d),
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
    /// The size `unit` is placed with when neither a macro nor its part says it:
    /// the one typed, else what its part knows and the proposal for the rest.
    pub(crate) fn fallback_size(&self, doc: &Document, unit: Unit) -> Size {
        if let Some(size) = self.tools3d.sizes.get(&unit) {
            return *size;
        }
        let [w, h, d] = d3::known_dimensions(doc, unit);
        let busbar = doc
            .get(unit.function)
            .filter(|o| phase_busbar::is_busbar(o));
        let (x, y, z) = busbar.map_or(self.place_ui.dimensions, |o| self.busbar_size(doc, o));
        (w.unwrap_or(x), h.unwrap_or(y), d.unwrap_or(z))
    }

    /// Opens the Dimensions dialog when the size of some of `devices` has to be typed before
    /// they are placed, at `dropped` when they were dragged there. False when all is known.
    pub(crate) fn ask_dimensions(
        &mut self,
        devices: &[Unit],
        dropped: Option<crate::pick3d_ui::Pick>,
    ) -> bool {
        let bodies = self.device_bodies(devices);
        let syntax = self.completion().syntax;
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return false;
        };
        let mut rows: Vec<(Option<ObjectId>, AskedRow)> = Vec::new();
        for id in devices {
            let Some(o) = doc.get(id.function) else {
                continue;
            };
            if bodies.contains_key(id)
                || self.tools3d.sizes.contains_key(id)
                || d3::part_dimensions(doc, *id).is_some()
                || !(d3::asks_dimensions(o.text(function::DEFINITION_KEY))
                    || phase_busbar::is_busbar(o))
            {
                continue;
            }
            let mut tag = function::Function(o).device_tag(&syntax);
            if let Some(p) = id.part.and_then(|p| doc.get(p)) {
                tag += &format!(" ({})", p.text(seized_core::parts::NUMBER_KEY));
            }
            let part = id.part(doc).map(|p| p.id);
            match rows.iter_mut().find(|r| part.is_some() && r.0 == part) {
                Some((_, (ids, name, _))) => {
                    ids.push(*id);
                    *name += &format!(", {tag}");
                }
                None => rows.push((part, (vec![*id], tag, self.fallback_size(doc, *id)))),
            }
        }
        if rows.is_empty() {
            return false;
        }
        self.tools3d.asking = Some(AskDimensions {
            rows: rows.into_iter().map(|r| r.1).collect(),
            devices: devices.to_vec(),
            dropped,
        });
        true
    }

    /// OK of the Dimensions dialog `d`: its devices are placed with the sizes typed.
    fn dimensions_typed(&mut self, d: AskDimensions) {
        // The last size typed is proposed for the next part without one.
        if let Some((.., size)) = d.rows.last() {
            self.place_ui.dimensions = *size;
        }
        let sizes = d.rows.into_iter();
        let sizes = sizes.flat_map(|(ids, _, size)| ids.into_iter().map(move |id| (id, size)));
        self.place_sized_3d(d.devices, sizes.collect(), d.dropped);
    }

    /// New device (P3D-006): the device just generated with `functions` is placed with the
    /// next click in the 3D view.
    pub(crate) fn place_generated_3d(&mut self, functions: &[ObjectId]) -> Result<(), String> {
        self.mounting_nav.selected = self.devices_of(functions);
        self.start_tool3d(crate::tools3d_ui::Command::Devices)
    }

    /// Place (P3D-006): devices or parts `units` onto mounting surface `surface` as `a` arranges
    /// them, the first one's handle at `at`, each as its part's 3D macro draws it, else a
    /// cuboid of its part's dimensions or of `fallback`, the Dimensions dialog's values
    /// (P3D-018).
    pub fn place_devices_3d(
        &mut self,
        surface: ObjectId,
        units: &[impl Into<Unit> + Copy],
        at: (f64, f64),
        a: &Arrangement,
        fallback: impl Fn(Unit) -> Size,
    ) -> Result<Vec<ObjectId>, String> {
        let units: Vec<Unit> = units.iter().map(|u| (*u).into()).collect();
        let bodies = self.device_bodies(&units);
        for b in bodies.values() {
            self.store_body(b)?;
        }
        let patterns = self.tools3d.patterns.clone();
        self.place_built("Place devices", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let devices: Vec<ToPlace> = units
                .iter()
                .map(|f| to_place(doc, *f, &bodies, &patterns, &fallback))
                .collect();
            let sizes: Vec<_> = devices.iter().map(|d| d.footprint(doc)).collect();
            let frames = seized_core::arrange3d::row(&sizes, at, a);
            d3::place_devices_at(doc, s, &devices, &frames, store)
        })
    }

    /// A busbar system (P3D-017) between two points of mounting surface `surface`: of the part
    /// chosen, else as typed.
    pub fn place_busbar_system(
        &mut self,
        surface: ObjectId,
        points: ((f64, f64), (f64, f64)),
    ) -> Result<ObjectId, String> {
        let handle = self.logic_ui.mechanics.length_handle;
        let (b, start, angle) = self.place_ui.busbars.between(points, handle)?;
        let supports = b.even_supports(self.place_ui.supports);
        let chosen = self.chosen_part_3d(FromPart::Busbars)?;
        let parts = match &chosen {
            Some((db, part, _)) => {
                let part = db.get(*part).ok_or("the part no longer exists")?;
                Some((db, bb::from_catalogue(db, part)?))
            }
            None => None,
        };
        let drawing = parts
            .as_ref()
            .and_then(|(db, c)| self.support_body(db, c.support.as_ref()?));
        if let Some(b) = &drawing {
            self.store_body(b)?;
        }
        self.place_built("Busbar system", |doc, store| {
            let s = doc
                .get(surface)
                .ok_or("the mounting surface no longer exists")?;
            let at = bb::Place {
                start,
                angle,
                supports: &supports,
            };
            let parts = parts.as_ref().map(|(db, c)| (*db, c));
            let drawing = drawing.as_ref().map(|d| &*d.body);
            bb::busbar_system(doc, s, &at, &b, (parts, drawing), store)
        })
    }

    /// What the 3D macro of support part `row` of parts database `db` draws.
    pub(crate) fn support_body(&self, db: &Document, row: &Row) -> Option<DeviceBody> {
        self.part_body(seized_core::parts::find(db, &row.number, &row.variant)?)
    }

    /// Changes busbar system `system`'s supports to `count` (P3D-017).
    pub fn set_busbar_supports(&mut self, system: ObjectId, count: u32) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let part = doc.get(system).and_then(|o| bb::support_part(doc, o));
        let drawing = part.and_then(|p| self.part_body(p));
        if let Some(b) = &drawing {
            self.store_body(b)?;
        }
        self.place_built("Supports", |doc, store| {
            let drawing = drawing.as_ref().map(|d| &*d.body);
            bb::set_supports(doc, system, count, drawing, store).map(|c| ((), c))
        })
    }

    /// Delete (P3D-004): items `ids`, none mounted on another of them, with everything
    /// beneath them.
    pub fn delete_items_3d(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut changes: Vec<_> = ids
            .iter()
            .flat_map(|id| d3::delete_with_subordinates(doc, *id))
            .collect();
        // MFG-025: a copper bundle ends with its last busbar.
        changes.extend(seized_core::copper::emptied(doc, ids, None));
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

/// The function templates tab (P3D-045): what the part of 3D item `id` defines its device to
/// consist of. They belong to the part and are changed there.
pub fn templates_tab(
    state: &AppState,
    ui: &mut eframe::egui::Ui,
    i: &crate::i18n::I18n,
    id: ObjectId,
) {
    use seized_core::function_template as ft;
    let part = state.session().and_then(|s| {
        let part = p3::part_of(&s.doc, s.doc.get(id)?)?;
        Some((&s.doc, part))
    });
    let Some((doc, part)) = part else {
        ui.label(i.tr("The item has no part"));
        return;
    };
    let templates = ft::templates(doc, part.id);
    let format = state.display_format();
    ui.label(part.text(seized_core::parts::NUMBER_KEY));
    if templates.is_empty() {
        ui.label(i.tr("The part has no function templates"));
        return;
    }
    let columns = [
        ("Function definition", ft::DEFINITION_KEY),
        ("Connection point designation", ft::DESIGNATIONS_KEY),
        ("Description", ft::DESCRIPTION_KEY),
        ("Technical characteristics", ft::TECHNICAL_KEY),
        ("PLC address", ft::PLC_ADDRESS_KEY),
    ];
    eframe::egui::Grid::new("function_templates3d")
        .num_columns(columns.len())
        .striped(true)
        .show(ui, |ui| {
            for (title, _) in columns {
                ui.strong(i.tr(title));
            }
            ui.end_row();
            for t in templates {
                for (_, key) in columns {
                    let text = match key {
                        ft::DEFINITION_KEY => crate::function_definitions_ui::name(i, t.text(key)),
                        _ => {
                            let slots = t.props.iter().filter(|(k, _, _)| *k == key);
                            let texts: Vec<String> =
                                slots.map(|(_, _, v)| v.display(&format)).collect();
                            texts.join(" ")
                        }
                    };
                    ui.label(text);
                }
                ui.end_row();
            }
        });
}

/// The keys [`placement_tab`] and the format tab edit: the dialog holds them whatever its
/// table shows.
pub const ITEM_TAB_KEYS: [&str; 7] = [
    p3::NAME_KEY,
    seized_core::collision3d::LEGEND_KEY,
    seized_core::drilling::USED_PATTERN_KEY,
    seized_core::mounting_list::OUTPUT_KEY,
    seized_core::machining::REQUIRES_HOLES_KEY,
    p3::ATTACHED_KEY,
    seized_core::mechanics3d::TRANSPARENCY_KEY,
];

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
        let placed = |s: &AppState| -> Vec<bool> {
            let all = s.mounting_devices();
            let all = all.iter().flat_map(|g| &g.devices);
            all.map(|d| !d.to_place()).collect()
        };
        assert_eq!(placed(&s), [false; 3]);
        let doc = &s.session().unwrap().doc;
        let (surface, label) = surfaces(doc, space).into_iter().next().unwrap();
        assert_eq!(label, "MP1 Mounting panel / Front");
        let ids = s
            .place_devices_3d(
                surface,
                &fs,
                (20.0, 20.0),
                &Arrangement {
                    distance: 10.0,
                    ..Default::default()
                },
                |_| (45.0, 90.0, 70.0),
            )
            .unwrap();
        assert_eq!(ids.len(), 3);
        assert_eq!(placed(&s), [true; 3]);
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

    #[test]
    fn a_placed_device_has_its_part_and_the_drilling_pattern_chosen() {
        // P3D-018: a part with a drilling pattern for each way of mounting it; the first one
        // unless another is chosen. The placement takes the part from its device.
        use seized_core::{drilling as dr, function_template as ft, parts};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) = parts::new_part(&db.session.doc, db.root, "K", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let definition = seized_core::panel_layout::PLACEMENT;
        let (_, c) = ft::add(&db.session.doc, part, definition).unwrap();
        db.session.commit("t", vec![c]).unwrap();
        for name in ["Screws", "Rail"] {
            let (pattern, c) = dr::new_pattern(&db.session.doc, db.root);
            db.session.commit("n", vec![c]).unwrap();
            let named = Change::set(pattern, dr::NAME_KEY, Value::Text(name.into()));
            let text = Value::Text(name.into());
            let (_, c) = dr::REFS.add(&db.session.doc, part, &[(dr::REF_NAME_KEY, text)]);
            db.session.commit("r", vec![named, c]).unwrap();
        }
        let devices: Vec<ObjectId> = (0..3)
            .map(|_| s.generate_device("K", "", &[], false).unwrap()[0])
            .collect();
        let both = pattern_choice(&s.session().unwrap().doc, devices[0].into()).unwrap();
        assert_eq!(both, ["Screws", "Rail"]);
        let on = surfaces(&s.session().unwrap().doc, space)[0].0;
        for (k, chosen, stored) in [
            (0, None, "Screws"),
            (1, Some("Rail"), "Rail"),
            (2, Some(""), ""),
        ] {
            if let Some(p) = chosen {
                s.tools3d.patterns.insert(both.clone(), p.into());
            }
            let at = (100.0 * k as f64, 100.0);
            let size = (45.0, 90.0, 70.0);
            let ids = s
                .place_devices_3d(on, &[devices[k]], at, &Default::default(), |_| size)
                .unwrap();
            let doc = &s.session().unwrap().doc;
            let item = doc.get(ids[0]).unwrap();
            assert_eq!(item.text(dr::USED_PATTERN_KEY), stored);
            let part = p3::part_of(doc, item).unwrap();
            assert_eq!(part.text(parts::NUMBER_KEY), "K");
            let used = dr::patterns_of(doc, item);
            assert_eq!(used.len(), if stored.is_empty() { 2 } else { 1 });
        }
    }
}
