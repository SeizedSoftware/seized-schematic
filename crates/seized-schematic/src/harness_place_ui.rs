//! The part navigator and placing parts in harness 3D documents (T10.7; spec HPRT-011,
//! HPRJ-028, HPRJ-062, HPRJ-037, HWS-009): the navigator over the open harness library, and
//! placing the chosen part by typed coordinates or by a click in the 3D view, which lands on
//! a placed part's face with the offset above it, or on its mounting point with a constraint.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_library as hl;
use seized_core::harness_merge::Spot;
use seized_core::harness_navigator::{self as hn, At, Condition, Op, PinType, Query};
use seized_core::harness_pins as pn;
use seized_core::harness_project as hpj;
use seized_core::object::ObjectId;
use seized_core::parts;

use crate::state::AppState;

/// A typed length in mm; a decimal comma is accepted.
fn length(t: &str) -> Option<f64> {
    t.trim().replace(',', ".").parse().ok()
}

/// Where a part to place is read from (HPRJ-028 … HPRJ-030).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Source {
    /// The open harness library.
    #[default]
    Library,
    /// The user's bookmarks: placed whatever library is open.
    Bookmarks,
    /// The project's copy of a part placed before: the placement history.
    Project,
    /// The rapid prototype in hand, which no library has (HPRJ-095).
    Prototype,
}

/// The navigator's state (HPRJ-028).
#[derive(Debug, Default)]
pub struct PartNavigator {
    pub query: Query,
    pub pins: String,
    /// The part chosen to place: number and variant, read from `from`.
    pub chosen: Option<(String, String)>,
    pub from: Source,
    /// The offset above a surface, mm (HPRJ-037).
    pub offset: String,
    /// Typed coordinates.
    pub typed: [String; 3],
    /// Clicks in the 3D view place the chosen part.
    pub armed: bool,
    /// The conditions row being typed.
    pub condition: (String, usize, String),
    /// How the part in hand is held (HPRJ-062): turned with R by `angle` degrees, and by which
    /// of its points, `base` counting them with G.
    pub hold: hn::Hold,
    pub angle: f64,
    pub base: usize,
    /// Placing on mounting points (HLIB-054): the part placed onto and the mounting point
    /// shown; single slot placement skips occupied points.
    pub mount: Option<(ObjectId, Option<usize>)>,
    pub single_slot: bool,
    pub message: Option<String>,
}

const OPS: [(Op, &str); 5] = [
    (Op::Equals, "="),
    (Op::NotEquals, "≠"),
    (Op::Contains, "contains"),
    (Op::Greater, ">"),
    (Op::Less, "<"),
];

impl PartNavigator {
    /// Part `key` (number and variant) of `from` taken in hand, held as it comes.
    pub fn choose(&mut self, key: (String, String), from: Source) {
        self.chosen = Some(key);
        self.from = from;
        self.hold = hn::Hold::default();
        self.base = 0;
    }

    /// The offset typed, mm.
    pub fn offset_mm(&self) -> f64 {
        length(&self.offset).unwrap_or(0.0)
    }
}

impl AppState {
    /// Places part `number`/`variant` of `from` in harness document `document` at `at`
    /// (HPRJ-062), and notes it in the placement history (HPRJ-029): the part comes into the
    /// project's parts copy with its pins first.
    pub fn place_harness_part(
        &mut self,
        document: ObjectId,
        from: Source,
        number: &str,
        variant: &str,
        at: At,
    ) -> Result<ObjectId, String> {
        self.place_held_harness_part(document, from, number, variant, at, &hn::Hold::default())
    }

    /// [`Self::place_harness_part`], the part held as `hold`.
    pub fn place_held_harness_part(
        &mut self,
        document: ObjectId,
        from: Source,
        number: &str,
        variant: &str,
        at: At,
        hold: &hn::Hold,
    ) -> Result<ObjectId, String> {
        if from == Source::Bookmarks {
            self.harness_bookmarks_db()?;
        }
        let central = self.harness_part_source(from)?;
        let project = &self.session().ok_or("No project is open")?.doc;
        let mut changes = seized_core::part_reference::store_parts(
            project,
            central,
            &[(number.to_string(), variant.to_string())],
        )?;
        let part = parts::find(central, number, variant).ok_or("The part is not in the library")?;
        // HLIB-023: a part without its mandatory harness data is listed, not placed.
        let missing = seized_core::harness_part::check_part(central, part);
        if from == Source::Library && !missing.is_empty() {
            return Err(format!(
                "{number} cannot be placed until its harness data is complete: {}",
                missing.join("; ")
            ));
        }
        let (id, placed) = hn::place_held(project, document, part, at, hold)?;
        changes.extend(placed);
        self.harness_project_commit("Place part", changes)?;
        self.selection3d = vec![id];
        if from != Source::Prototype {
            self.record_harness_placement(document, number, variant);
        }
        // HWS-017: a library part's accessories are offered.
        if from == Source::Library {
            self.offer_harness_accessories(id, number, variant);
        }
        Ok(id)
    }

    /// The part chosen in the part navigator, stored in the project from its source: what
    /// the commands placing it on something else (special components, ties, accessories,
    /// attached parts) take.
    pub(crate) fn store_navigator_part(&mut self) -> Result<(String, String), String> {
        let nav = self
            .harness_navigator
            .as_ref()
            .ok_or("Choose the part in the part navigator")?;
        let (number, variant) = nav
            .chosen
            .clone()
            .ok_or("Choose a part in the part navigator")?;
        let from = nav.from;
        if from == Source::Bookmarks {
            self.harness_bookmarks_db()?;
        }
        let stored = seized_core::part_reference::store_parts(
            self.project_doc()?,
            self.harness_part_source(from)?,
            &[(number.clone(), variant.clone())],
        )?;
        if !stored.is_empty() {
            self.harness_project_commit("Store part", stored)?;
        }
        Ok((number, variant))
    }

    /// The path clicked, and where on it, when the part to place is a special component.
    fn harness_path_to_part(
        &mut self,
        c: &crate::viewport3d::Click,
        from: Source,
        number: &str,
        variant: &str,
    ) -> Option<(ObjectId, seized_geom::view3d::Vec3)> {
        let source = self.harness_part_source(from).ok()?;
        let kind = hl::item_type(parts::find(source, number, variant)?)?;
        if !kind.is_special_component() {
            return None;
        }
        let reach = self.view3d.reach();
        let under = self.harness_objects_under(c);
        let doc = self.project_doc().ok()?;
        let path = under
            .into_iter()
            .find(|id| doc.get(*id).is_some_and(|o| o.class == hd::PATH_CLASS))?;
        match crate::harness_points_ui::on_path(doc, path, c, reach)? {
            Spot::Path { path, at } => Some((path, at)),
            Spot::Part { .. } => None,
        }
    }

    /// Places the navigator's chosen part where the 3D view was clicked, when armed.
    /// `true` when the click was taken.
    pub fn take_harness_place_click(&mut self) -> bool {
        let Some(document) = self.open_harness_document_id() else {
            return false;
        };
        let Some((from, number, variant)) = self.harness_placing() else {
            return false;
        };
        // A part that only ever goes on something is attached.
        let attached = self
            .harness_part_source(from)
            .ok()
            .and_then(|d| parts::find(d, &number, &variant))
            .and_then(seized_core::harness_library::item_type)
            .is_some_and(crate::harness_attach_ui::only_attached);
        if attached && self.view3d.clicked.is_some() {
            self.selection3d.clear();
            if let Err(e) = self.start_harness_attach(crate::harness_attach_ui::Way::Own) {
                self.view3d.clicked = None;
                if let Some(n) = &mut self.harness_navigator {
                    n.message = Some(e);
                }
                return true;
            }
            return self.take_harness_attach_click();
        }
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let nav = self.harness_navigator.as_ref();
        let (offset, hold) = nav.map_or((0.0, hn::Hold::default()), |n| (n.offset_mm(), n.hold));
        // HWS-008: a special component goes onto the path clicked.
        let at = match self.harness_path_to_part(&c, from, &number, &variant) {
            Some((path, p)) => Some(At::Path {
                path,
                point: [p.x, p.y, p.z],
            }),
            None => self.harness_aim(&c, None).map(|aim| aim.placed(offset)),
        };
        let r = match at {
            Some(at) => self
                .place_held_harness_part(document, from, &number, &variant, at, &hold)
                .map(drop),
            None => Err("Nothing there to place on".to_string()),
        };
        if from == Source::Prototype {
            // The next one is a part of its own.
            let r = r.and_then(|()| self.continue_harness_prototype());
            if let (Err(e), Some(p)) = (r, &mut self.harness_prototype) {
                p.message = Some(e);
            }
            return true;
        }
        if let Some(n) = &mut self.harness_navigator {
            n.message = r.err();
        }
        true
    }
}

impl AppState {
    /// The mounting points of `target` the chosen part may go onto (HLIB-054): named in the
    /// chosen part's main handle list (all when it has none), free ones only in single slot
    /// placement.
    pub fn harness_mount_choices(&self, target: ObjectId) -> Result<Vec<usize>, String> {
        use seized_core::harness_part_logic as lg;
        let document = self.required_harness_document()?;
        let nav = self
            .harness_navigator
            .as_ref()
            .ok_or("Open the part navigator")?;
        let (number, variant) = nav.chosen.clone().ok_or("Choose a part to place")?;
        let lib = self.harness_part_source(nav.from)?;
        let part = parts::find(lib, &number, &variant).ok_or("The part is not in the library")?;
        let (_, list) = lg::main_handle(lib, part.id);
        let project = &self.session().ok_or("No project is open")?.doc;
        let o = project.get(target).ok_or("Select the part to place onto")?;
        let points = lg::placed_mounting_points(project, o);
        let occupied = lg::occupied(project, document, target);
        Ok(lg::allowed_points(
            &points,
            &list,
            &occupied,
            nav.single_slot,
        ))
    }

    /// Starts placing on the mounting points of the selected placement, or moves to the next
    /// one (`back`: the one before) it may go onto.
    pub fn cycle_harness_mount(&mut self, back: bool) -> Result<(), String> {
        let current = self.harness_navigator.as_ref().and_then(|n| n.mount);
        let target = match current {
            Some((t, _)) => t,
            None => *self
                .selection3d
                .first()
                .ok_or("Select the part to place onto")?,
        };
        let allowed = self.harness_mount_choices(target)?;
        let next =
            seized_core::harness_part_logic::cycle(&allowed, current.and_then(|c| c.1), back)
                .ok_or("The part has no free mounting point this part attaches to")?;
        if let Some(n) = &mut self.harness_navigator {
            n.mount = Some((target, Some(next)));
        }
        Ok(())
    }

    /// Places the chosen part on the mounting point shown (Enter).
    pub fn place_harness_on_mount(&mut self) -> Result<ObjectId, String> {
        let document = self.required_harness_document()?;
        let nav = self
            .harness_navigator
            .as_ref()
            .ok_or("Open the part navigator")?;
        let (number, variant) = nav.chosen.clone().ok_or("Choose a part to place")?;
        let (from, hold) = (nav.from, nav.hold);
        let Some((target, Some(index))) = nav.mount else {
            return Err("Choose a mounting point with the arrow keys".into());
        };
        let at = At::MountingPoint { target, index };
        let id = self.place_held_harness_part(document, from, &number, &variant, at, &hold)?;
        if let Some(n) = &mut self.harness_navigator {
            n.mount = None;
        }
        Ok(id)
    }
}

/// What the navigator does with the mounting points of the selected part.
#[derive(Clone, Copy)]
enum Mount {
    Next,
    Place,
}

/// The part navigator window (HPRJ-028, HPRT-011).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut nav) = state.harness_navigator.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut place: Option<At> = None;
    let mut asks: Vec<crate::harness_library_ui::Ask> = Vec::new();
    // Placing on mounting points: the arrows cycle, Enter places.
    let mut mount_action: Option<Mount> = None;
    let document = state.open_harness_document_id();
    if nav.mount.is_some() && !ctx.egui_wants_keyboard_input() {
        ctx.input(|inp| {
            if inp.key_pressed(egui::Key::Enter) {
                mount_action = Some(Mount::Place);
            } else if inp.key_pressed(egui::Key::Escape) {
                nav.mount = None;
            }
        });
    }
    egui::Window::new(i.tr("Part navigator"))
        .id(egui::Id::unique("harness_part_navigator"))
        .open(&mut open)
        .default_width(420.0)
        .show(ctx, |ui| {
            // HPRJ-029, HPRJ-030: placing again without the library.
            crate::harness_bookmarks_ui::sections(state, ui, &mut nav, &mut asks);
            ui.separator();
            let Some(lib) = state.harness_library.as_ref() else {
                ui.label(i.tr("Open the harness library first"));
                return;
            };
            let doc = &lib.db.session.doc;
            let fmt = state.display_format();
            ui.horizontal(|ui| {
                ui.label(i.tr("Search"));
                ui.text_edit_singleline(&mut nav.query.search);
            });
            ui.horizontal(|ui| {
                ui.label(i.tr("Tag"));
                ui.text_edit_singleline(&mut nav.query.tag);
                ui.label(i.tr("No. of pins"));
                ui.add(egui::TextEdit::singleline(&mut nav.pins).desired_width(40.0));
            });
            nav.query.pins = nav.pins.trim().parse().ok();
            let cats = hl::categories(doc);
            let shown = nav
                .query
                .category
                .clone()
                .unwrap_or_else(|| i.tr("All").to_string());
            egui::ComboBox::from_label(i.tr("Category"))
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut nav.query.category, None, i.tr("All"));
                    for c in &cats {
                        ui.selectable_value(&mut nav.query.category, Some(c.key()), c.key());
                    }
                });
            // HPRT-011: the connectable object type and pin type buttons.
            ui.horizontal_wrapped(|ui| {
                for t in pn::CONNECTABLE_TYPES {
                    let mut on = !nav.query.hidden_connectable.contains(t);
                    if ui.toggle_value(&mut on, i.tr(t)).changed() {
                        if on {
                            nav.query.hidden_connectable.remove(t);
                        } else {
                            nav.query.hidden_connectable.insert(t.to_string());
                        }
                    }
                }
            });
            ui.horizontal_wrapped(|ui| {
                for (t, label) in [
                    (PinType::Single, "Single pins"),
                    (PinType::Grouped, "Grouped pins"),
                    (PinType::RibbonGrouped, "Ribbon grouped pins"),
                ] {
                    let mut on = !nav.query.hidden_pins.contains(&t);
                    if ui.toggle_value(&mut on, i.tr(label)).changed() {
                        if on {
                            nav.query.hidden_pins.remove(&t);
                        } else {
                            nav.query.hidden_pins.insert(t);
                        }
                    }
                }
            });
            // The AND-combined conditions.
            let mut drop_row = None;
            for (k, c) in nav.query.conditions.iter().enumerate() {
                ui.horizontal(|ui| {
                    let op = OPS.iter().find(|o| o.0 == c.op).map_or("", |o| o.1);
                    ui.label(format!("{} {op} {}", c.key, c.value));
                    if ui.small_button(i.tr("Remove")).clicked() {
                        drop_row = Some(k);
                    }
                });
            }
            if let Some(k) = drop_row {
                nav.query.conditions.remove(k);
            }
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut nav.condition.0).desired_width(130.0))
                    .on_hover_text(i.tr("Property key"));
                egui::ComboBox::from_id_salt("harness_nav_op")
                    .selected_text(OPS[nav.condition.1.min(OPS.len() - 1)].1)
                    .show_ui(ui, |ui| {
                        for (k, o) in OPS.iter().enumerate() {
                            ui.selectable_value(&mut nav.condition.1, k, o.1);
                        }
                    });
                ui.add(egui::TextEdit::singleline(&mut nav.condition.2).desired_width(80.0));
                if ui.button(i.tr("Add condition")).clicked() && !nav.condition.0.trim().is_empty()
                {
                    nav.query.conditions.push(Condition {
                        key: nav.condition.0.trim().to_string(),
                        op: OPS[nav.condition.1.min(OPS.len() - 1)].0,
                        value: nav.condition.2.clone(),
                    });
                    nav.condition = Default::default();
                }
            });
            ui.separator();
            // The parts list: part number and state always shown.
            let found = hn::run(doc, &nav.query, &fmt);
            ui.label(format!("{} {}", found.len(), i.tr("parts")));
            egui::ScrollArea::vertical()
                .max_height(220.0)
                .show(ui, |ui| {
                    egui::Grid::new("harness_nav_parts")
                        .striped(true)
                        .show(ui, |ui| {
                            for h in ["Part number", "Variant", "Status", "Description"] {
                                ui.strong(i.tr(h));
                            }
                            ui.end_row();
                            for id in &found {
                                let Some(o) = doc.get(*id) else { continue };
                                let key = (
                                    parts::Part(o).number().to_string(),
                                    parts::Part(o).variant().to_string(),
                                );
                                let on = nav.from == Source::Library
                                    && nav.chosen.as_ref() == Some(&key);
                                // HLIB-023: red without its mandatory harness data.
                                let missing = seized_core::harness_part::check_part(doc, o);
                                let mut text = egui::RichText::new(&key.0);
                                if !missing.is_empty() {
                                    text = text.color(ui.visuals().error_fg_color);
                                }
                                let r = ui.selectable_label(on, text);
                                let r = if missing.is_empty() {
                                    r
                                } else {
                                    r.on_hover_text(missing.join("\n"))
                                };
                                if r.clicked() {
                                    nav.choose(key.clone(), Source::Library);
                                }
                                ui.label(&key.1);
                                ui.label(i.tr(seized_core::harness_part::status(o).label()));
                                ui.label(
                                    o.get("part.description")
                                        .map(|v| v.display(&fmt))
                                        .unwrap_or_default(),
                                );
                                ui.end_row();
                            }
                        });
                });
            ui.separator();
            // Placing (HPRJ-062, HPRJ-037).
            ui.add_enabled_ui(nav.chosen.is_some() && document.is_some(), |ui| {
                ui.horizontal(|ui| {
                    ui.label(i.tr("Offset"));
                    ui.add(egui::TextEdit::singleline(&mut nav.offset).desired_width(50.0));
                    ui.toggle_value(&mut nav.armed, i.tr("Place by click"));
                    // HPRJ-062: how far R turns the part in hand.
                    let l = ui.label(i.tr("Angle"));
                    ui.add(egui::DragValue::new(&mut nav.angle).suffix("°"))
                        .labelled_by(l.id)
                        .on_hover_text(i.tr(
                            "R turns the part in hand by this angle, G holds it by its next point",
                        ));
                    // HPRJ-028, HPRJ-030: the chosen library part bookmarked.
                    if nav.from == Source::Library
                        && ui.button(i.tr("Add bookmark")).clicked()
                        && let Some((n, v)) = nav.chosen.clone()
                    {
                        asks.push(Box::new(move |s: &mut AppState| {
                            s.add_harness_bookmark(Source::Library, &n, &v)
                        }));
                    }
                });
                ui.horizontal(|ui| {
                    for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
                        ui.label(*axis);
                        ui.add(egui::TextEdit::singleline(&mut nav.typed[k]).desired_width(50.0));
                    }
                    if ui.button(i.tr("Place")).clicked() {
                        let v: Vec<f64> =
                            nav.typed.iter().map(|t| length(t).unwrap_or(0.0)).collect();
                        place = Some(At::Free([v[0], v[1], v[2]]));
                    }
                });
            });
            // HLIB-054: onto the selected part's mounting points; the arrows cycle, Enter places.
            ui.horizontal(|ui| {
                if ui
                    .button(i.tr("Place on mounting points"))
                    .on_hover_text(i.tr("Arrow keys: next mounting point, Enter: place"))
                    .clicked()
                {
                    mount_action = Some(Mount::Next);
                }
                ui.checkbox(&mut nav.single_slot, i.tr("Single slot placement"));
            });
            if let Some((target, Some(k))) = nav.mount {
                let name = state
                    .session()
                    .and_then(|x| {
                        let o = x.doc.get(target)?;
                        seized_core::harness_part_logic::placed_mounting_points(&x.doc, o)
                            .get(k)
                            .map(|m| m.0.clone())
                    })
                    .unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(format!("{} {name}", i.tr("Mounting point")));
                    if ui.button(i.tr("Place")).clicked() {
                        mount_action = Some(Mount::Place);
                    }
                });
            }
            if document.is_none() {
                ui.label(i.tr("Open a workspace or workdesk to place parts"));
            }
            if let Some(m) = &nav.message {
                ui.colored_label(ui.visuals().warn_fg_color, m);
            }
        });
    if let (Some(at), Some(d), Some((n, v))) = (place, document, nav.chosen.clone()) {
        let hold = nav.hold;
        nav.message = state
            .place_held_harness_part(d, nav.from, &n, &v, at, &hold)
            .err();
    }
    for a in asks {
        if let Err(e) = a(state) {
            nav.message = Some(e);
        }
    }
    // HPRJ-087: placing is another command; the measurement goes.
    if nav.armed
        && let Some(p) = &mut state.harness_panel
        && p.measure.active
    {
        p.measure.stop();
    }
    if !open {
        return;
    }
    state.harness_navigator = Some(nav);
    if let Some(m) = mount_action {
        let r = match m {
            Mount::Place => state.place_harness_on_mount().map(drop),
            Mount::Next => state.cycle_harness_mount(false),
        };
        if let Some(n) = &mut state.harness_navigator {
            n.message = r.err();
        }
    }
}

/// Registers the navigator's action and Add to bookmarks.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError};
    r.register(
        ActionDef::new(
            "harness.add_bookmark",
            "Add to bookmarks",
            "Bookmark the parts of the selected placed objects",
        )
        .shortcut(Some("Ctrl+B")),
        |s: &mut AppState, _| {
            let n = s
                .bookmark_selected_harness_parts()
                .map_err(ActionError::Failed)?;
            s.status = format!("{n} bookmarked");
            Ok(())
        },
    );
    r.register(
        // HPRJ-005: Place part on P in the 3D view (ADR-0169).
        ActionDef::new(
            "harness.part_navigator",
            "Part navigator",
            "Find library parts and place them in the open 3D document",
        )
        .shortcut(Some("P"))
        .scope(seized_core::action::KeyScope::View3d),
        |s: &mut AppState, _| {
            if !s.is_harness_project() {
                return Err(ActionError::Failed("Open a harness project first".into()));
            }
            // The project's active library opens with it when none is open.
            if s.harness_library.is_none() {
                let active = s.session().and_then(|x| hpj::active_library(&x.doc));
                if let Some(c) = active {
                    s.open_harness_library(std::path::Path::new(&c), "", false, false)
                        .map_err(ActionError::Failed)?;
                }
            }
            // HPRJ-030: the bookmarks are listed in the navigator.
            s.harness_bookmarks_db().map_err(ActionError::Failed)?;
            s.harness_navigator.get_or_insert_with(|| PartNavigator {
                offset: "0".into(),
                typed: ["0".into(), "0".into(), "0".into()],
                angle: 90.0,
                ..PartNavigator::default()
            });
            Ok(())
        },
    );
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_doc as hd;
    use seized_core::harness_library::ItemType;
    use seized_core::harness_part as hp;
    use seized_geom::view3d::{Vec3, v3};

    /// Connector `number` with two pins in the open harness library (its Connectors
    /// category made when missing).
    pub(crate) fn library_connector(s: &mut AppState, number: &str) {
        let l = s.harness_library.as_mut().unwrap();
        let doc = &l.db.session.doc;
        if !hl::categories(doc).iter().any(|c| c.path == ["Connectors"]) {
            let cats =
                hl::add_category(&hl::categories(doc), &[], "Connectors", ItemType::Connector)
                    .unwrap();
            let c = seized_core::command::Change::set(
                l.db.root,
                hl::CATEGORIES_KEY,
                seized_core::value::Value::Text(hl::categories_text(&cats)),
            );
            l.db.session.commit("cats", vec![c]).unwrap();
        }
        let data = hp::NewItem {
            number: number.into(),
            category: "Connectors".into(),
            ..hp::NewItem::default()
        };
        let (id, c) =
            hp::new_item(&l.db.session.doc, l.db.root, ItemType::Connector, &data).unwrap();
        l.db.session.commit("new", vec![c]).unwrap();
        let (_, g) = pn::add_group(&l.db.session.doc, id, None).unwrap();
        l.db.session.commit("group", g).unwrap();
        let p = pn::add_table_pins(&l.db.session.doc, id, 2).unwrap();
        l.db.session.commit("pins", p).unwrap();
    }

    #[test]
    fn incomplete_parts_are_not_placed_and_obsolete_goes_with_discontinued() {
        // T10.79 (HLIB-023, HLIB-027).
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        library_connector(&mut s, "C-1");
        let c1 = parts::find(s.library_doc().unwrap(), "C-1", "").unwrap().id;
        // HLIB-027 AC: obsolete marks it discontinued; cleared, the status before returns.
        s.set_harness_text(c1, hp::STATUS_KEY, "approved").unwrap();
        s.set_harness_text(c1, hp::STATUS_KEY, "obsolete").unwrap();
        let o = s.library_doc().unwrap().get(c1).unwrap();
        assert_eq!(
            o.get(parts::DISCONTINUED_KEY),
            Some(&seized_core::value::Value::Bool(true))
        );
        let clear = hp::set_discontinued(s.library_doc().unwrap().get(c1).unwrap(), false);
        s.library_commit("clear", clear).unwrap();
        let o = s.library_doc().unwrap().get(c1).unwrap();
        assert_eq!(hp::status(o), hp::Status::Approved);
        // HLIB-023: a part whose harness data are incomplete (made in the parts editor) is
        // listed red and not placed.
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let l = s.harness_library.as_mut().unwrap();
        seized_core::command::apply_raw(
            &mut l.db.session.doc,
            vec![seized_core::command::Change::set(
                c1,
                hl::CATEGORY_KEY,
                seized_core::value::Value::Text(String::new()),
            )],
        );
        let err = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0; 3]))
            .unwrap_err();
        assert!(err.contains("cannot be placed"), "{err}");
    }

    impl AppState {
        /// The part navigator with C-1 in hand.
        fn place_navigator(&mut self) {
            self.harness_navigator = Some(PartNavigator {
                chosen: Some(("C-1".into(), String::new())),
                armed: true,
                ..PartNavigator::default()
            });
        }

        fn aimed(&mut self, origin: Vec3, dir: Vec3) -> crate::harness_aim_ui::Aim {
            self.harness_aim(&crate::viewport3d::Click::along(origin, dir), None)
                .unwrap()
        }
    }

    #[test]
    fn a_click_lands_on_a_face_with_the_offset_or_on_a_mounting_point() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        // A connector in the library, with two pins.
        library_connector(&mut s, "C-1");
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0, 0.0, 0.0]))
            .unwrap();
        // The part came into the project with its pins.
        let doc = &s.session().unwrap().doc;
        let copy = seized_core::part_reference::stored(doc, "C-1", "").unwrap();
        assert_eq!(pn::pins(doc, copy.id).len(), 2);
        // A click from above lands on X1's top face (z = 10) and the part sits 5 above.
        s.place_navigator();
        let at = s.aimed(v3(0.0, 0.0, 100.0), v3(0.0, 0.0, -1.0)).placed(5.0);
        let x2 = s
            .place_harness_part(ws, Source::Library, "C-1", "", at)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(x2).unwrap()), [0.0, 0.0, 15.0]);
        // A mounting point near the click takes the part, with a constraint.
        let c = seized_core::command::Change::set(
            x1,
            hn::MOUNTING_POINTS_KEY,
            seized_core::value::Value::Text("0 -10 3".into()),
        );
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("mp", vec![c])
            .unwrap();
        let at = s.aimed(v3(0.0, -100.0, 3.0), v3(0.0, 1.0, 0.0)).placed(5.0);
        assert_eq!(
            at,
            At::MountingPoint {
                target: x1,
                index: 0
            }
        );
        let x3 = s
            .place_harness_part(ws, Source::Library, "C-1", "", at)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::harness_manipulate::constraints_of(doc, ws, x3).len(),
            1
        );
        // Missing the parts lands on the ground.
        let at = s
            .aimed(v3(500.0, 0.0, 100.0), v3(0.0, 0.0, -1.0))
            .placed(0.0);
        assert_eq!(at, At::Free([500.0, 0.0, 0.0]));
    }

    #[test]
    fn the_arrows_cycle_the_mounting_points_of_the_parts_window_and_single_slot_skips_used_ones() {
        use seized_core::harness_window3d as w3;
        use seized_geom::design::Aux;
        use seized_geom::primitives::Placement;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        // A connector whose 3D window holds mounting points MP1 and MP2.
        {
            let l = s.harness_library.as_mut().unwrap();
            let doc = &l.db.session.doc;
            let cats =
                hl::add_category(&hl::categories(doc), &[], "Connectors", ItemType::Connector)
                    .unwrap();
            let c = seized_core::command::Change::set(
                l.db.root,
                hl::CATEGORIES_KEY,
                seized_core::value::Value::Text(hl::categories_text(&cats)),
            );
            l.db.session.commit("cats", vec![c]).unwrap();
            let data = hp::NewItem {
                number: "C-1".into(),
                category: "Connectors".into(),
                ..hp::NewItem::default()
            };
            let (id, c) =
                hp::new_item(&l.db.session.doc, l.db.root, ItemType::Connector, &data).unwrap();
            l.db.session.commit("new", vec![c]).unwrap();
            for (name, x) in [("MP1", 10.0), ("MP2", 20.0)] {
                let at = Placement {
                    t: v3(x, 0.0, 0.0),
                    ..Placement::default()
                };
                let (_, cs) =
                    w3::add_aux(&l.db.session.doc, id, &Aux::MountingPoint, &at, name).unwrap();
                l.db.session.commit("mp", cs).unwrap();
            }
        }
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        let x1 = s
            .place_harness_part(ws, Source::Library, "C-1", "", At::Free([0.0, 0.0, 0.0]))
            .unwrap();
        s.harness_navigator = Some(PartNavigator {
            chosen: Some(("C-1".into(), String::new())),
            ..PartNavigator::default()
        });
        s.selection3d = vec![x1];
        // T10.21 AC: the arrows cycle MP1, MP2 and back.
        let shown = |s: &AppState| s.harness_navigator.as_ref().unwrap().mount;
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(0))));
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(1))));
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(0))));
        // Enter places on MP1, with the window's position.
        let x2 = s.place_harness_on_mount().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hd::position(doc.get(x2).unwrap()), [10.0, 0.0, 0.0]);
        // Single slot placement skips the occupied MP1.
        s.harness_navigator.as_mut().unwrap().single_slot = true;
        s.selection3d = vec![x1];
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(1))));
        s.cycle_harness_mount(false).unwrap();
        assert_eq!(shown(&s), Some((x1, Some(1))));
    }
}
