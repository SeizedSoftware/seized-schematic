//! Interconnect devices (T7.7, T14.21; spec FLU-013, CON-033). Per side a device and its
//! connection points; the points chosen on both sides are connected pairwise, in the order
//! chosen, by unplaced connections, as cable connections when a cable DT is given. Below,
//! the connections between the two devices, edited in place.
//!
//! The same contents serve the free mode, a window, and the single-line-point mode
//! (FLU-012), the "Interconnect devices" tab of a definition point on a single-line
//! connection: there the connection fixes devices and cable, and the connections are kept
//! as pairs at the point.

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::command::Change;
use seized_core::connection::{ConnectionRef, End};
use seized_core::connection_data as cd;
use seized_core::format::Choice;
use seized_core::identifier::{Block, DEVICE_BLOCKS};
use seized_core::interconnect::{self, CableChoice, DevicePoint, Listed, TerminalSides};
use seized_core::multi_line;
use seized_core::object::ObjectId;
use seized_core::point_logic::{Field, PointLogic};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;
use crate::table::Sort;

/// The points tables' width and height, and the connections table's height: a table takes
/// all the room it gets, so the dialog gives it a fixed one.
const SIDE: egui::Vec2 = egui::vec2(430.0, 220.0);
const CONNECTIONS_HEIGHT: f32 = 130.0;

/// One side of the dialog: its device and the points chosen, in order of choice.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Side {
    pub device: String,
    pub chosen: Vec<End>,
    /// Which sides of a terminal strip are listed.
    pub sides: TerminalSides,
    pub sort: Sort,
    /// The chosen point the move buttons act on.
    pub current: Option<End>,
}

/// The connection point logic of a function, as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct LogicEdit {
    pub function: ObjectId,
    pub logic: Vec<PointLogic>,
    pub cells: Vec<(Field, usize)>,
}

/// The dialog's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Interconnect {
    pub source: Side,
    pub target: Side,
    /// The cable DT; empty: wire connections.
    pub cable: String,
    /// The part of a cable the project does not have yet: number and variant.
    pub cable_part: Option<(String, String)>,
    pub part_chooser: Option<Box<crate::parts_editor::PartsEditor>>,
    /// Opens the Edit cable dialog after generation.
    pub edit_cable: bool,
    pub saddle_jumpers: bool,
    /// FLU-012: single-line-point mode, for this connection definition point.
    pub point: Option<ObjectId>,
    /// The connections marked in the lower table, by their ends.
    pub marked: Vec<(End, End)>,
    /// The cell of the lower table being typed in: its row, whether it is the colour, and
    /// the text so far.
    pub typing: Option<((End, End), bool, String)>,
    pub logic: Option<LogicEdit>,
    /// Add insulation: the device entered.
    pub insulation: Option<String>,
    pub error: Option<String>,
}

/// A connection between the two devices, as the lower table lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub source: End,
    pub target: End,
    pub designation: String,
    pub color: String,
    pub cable: String,
    /// The connection itself; a pair whose update is still to come has none.
    pub connection: Option<ObjectId>,
}

impl Row {
    fn key(&self) -> (End, End) {
        (self.source, self.target)
    }
}

impl AppState {
    /// Opens Interconnect devices (FLU-013), the source pre-filled with the device of the
    /// function selected in a navigator or the editor, if any; with a definition point on
    /// a single-line connection selected, that point's properties on their tab for it.
    pub fn open_interconnect(&mut self) {
        let point = self
            .element_selection
            .ids
            .iter()
            .copied()
            .find(|id| self.interconnect_at(*id).is_some());
        if let Some(point) = point {
            self.open_definition_point(point);
            if let Some(crate::state::Dialog::DefinitionPoint(d)) = &mut self.dialog {
                d.tab = crate::definition_point_ui::Tab::Interconnect;
            }
            return;
        }
        let device = self
            .element_selection
            .ids
            .iter()
            .next()
            .and_then(|id| self.session()?.doc.get(*id))
            .filter(|o| o.class == seized_core::function::CLASS)
            .map(|o| seized_core::function::Function(o).device_tag(&self.completion().syntax))
            .unwrap_or_default();
        self.interconnect = Some(Interconnect {
            source: Side {
                device,
                ..Default::default()
            },
            ..Default::default()
        });
    }

    /// The single-line-point mode's state for definition point `point` (FLU-013): the
    /// devices and cable of its single-line connection. None when it lies on none.
    pub fn interconnect_at(&self, point: ObjectId) -> Option<Interconnect> {
        let doc = &self.session()?.doc;
        doc.get(point)
            .filter(|o| o.class == seized_core::definition_point::CLASS)?;
        let k = multi_line::single_line_connection(doc, point)?;
        let c = self.completion();
        let side = |e: Option<End>| Side {
            device: e
                .and_then(|e| doc.get(e.function))
                .map(|f| seized_core::function::Function(f).device_tag(&c.syntax))
                .unwrap_or_default(),
            ..Default::default()
        };
        Some(Interconnect {
            source: side(k.source()),
            target: side(k.target()),
            cable: cable_dt(k, &c),
            point: Some(point),
            ..Default::default()
        })
    }

    /// The points both sides of the dialog list.
    fn interconnect_points(&self, d: &Interconnect) -> (Vec<DevicePoint>, Vec<DevicePoint>) {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Default::default();
        };
        let c = self.completion();
        let listed = |s: &Side| Listed {
            sides: s.sides,
            saddle_jumpers: d.saddle_jumpers,
        };
        match d.point {
            Some(p) => {
                let of = |l| multi_line::offered(doc, &c, p, l).unwrap_or_default();
                (of(listed(&d.source)).0, of(listed(&d.target)).1)
            }
            None => (
                interconnect::device_points(doc, &c, &d.source.device, listed(&d.source)),
                interconnect::device_points(doc, &c, &d.target.device, listed(&d.target)),
            ),
        }
    }

    /// The connections between the points of the two devices (FLU-013), jumpers within one
    /// of them included; in single-line-point mode the pairs the point defines.
    pub fn interconnect_rows(&self, d: &Interconnect) -> Vec<Row> {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Vec::new();
        };
        let c = self.completion();
        let made = |a: End, b: End| {
            seized_core::connection::connections(doc)
                .find(|k| k.source() == Some(a) && k.target() == Some(b))
                .map(|k| k.0.id)
        };
        if let Some((o, line)) = d
            .point
            .and_then(|p| Some((doc.get(p)?, multi_line::single_line_connection(doc, p)?)))
        {
            return multi_line::applicable(doc, &c, o, line)
                .into_iter()
                .filter_map(|p| {
                    let (source, target) = p.ends()?;
                    Some(Row {
                        source,
                        target,
                        designation: p.designation,
                        color: p.color,
                        cable: d.cable.clone(),
                        connection: made(source, target).or_else(|| made(target, source)),
                    })
                })
                .collect();
        }
        let functions: std::collections::HashSet<ObjectId> = [&d.source, &d.target]
            .iter()
            .flat_map(|s| interconnect::device_points(doc, &c, &s.device, Listed::ALL))
            .map(|p| p.end.function)
            .collect();
        seized_core::connection::connections(doc)
            .filter_map(|k| {
                let (source, target) = (k.source()?, k.target()?);
                let both =
                    functions.contains(&source.function) && functions.contains(&target.function);
                both.then(|| Row {
                    source,
                    target,
                    designation: k.0.text(cd::DESIGNATION_KEY).to_string(),
                    color: k.0.text(cd::COLOR_KEY).to_string(),
                    cable: cable_dt(k, &c),
                    connection: Some(k.0.id),
                })
            })
            .collect()
    }

    /// Generate connections (FLU-013): the chosen points paired in order of choice.
    /// Returns how many connections were made.
    pub fn generate_interconnections(&mut self, d: &Interconnect) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        // FLU-012: the pairs go to the definition point; the update makes them connections.
        if let Some(point) = d.point {
            let (n, change) =
                multi_line::add_pairs(doc, &c, point, &d.source.chosen, &d.target.chosen)?;
            self.commit_at_point(point, change)?;
            return Ok(n);
        }
        let new_part = match &d.cable_part {
            Some((n, v)) if !self.cable_exists(&d.cable) => {
                let central = &self.parts_database()?.session.doc;
                let part = seized_core::parts::find(central, n, v)
                    .ok_or_else(|| format!("No part {n} in the parts database"))?;
                Some(interconnect::of_part(central, part.id, &[]).connections)
            }
            _ => None,
        };
        let cable = if d.cable.trim().is_empty() {
            None
        } else {
            Some(CableChoice {
                tag: c
                    .syntax
                    .parse_tag(d.cable.trim(), &DEVICE_BLOCKS)
                    .map_err(|e| e.to_string())?
                    .blocks,
                conductors: new_part,
            })
        };
        let s = self.session().ok_or("no project is open")?;
        let g = interconnect::generate(
            &s.doc,
            &c,
            &d.source.chosen,
            &d.target.chosen,
            cable.as_ref(),
            &s.connections,
        )?;
        let n = g.connections.len();
        self.commit_connections("Interconnect devices", g.changes)?;
        if let Some(cable) = &cable {
            let dt = seized_core::device_tag::full(&cable.tag, &c.syntax);
            if let (Some(_), Some((number, variant))) = (new_part, &d.cable_part) {
                self.set_cable_part(&dt, number, variant)?;
            }
            // The conductors of the cable's part give the new connections colour and
            // cross-section, where it has any.
            if self
                .cable_template_rows(&dt)
                .is_some_and(|(r, _)| !r.is_empty())
            {
                self.assign_cable_connections(&dt, seized_core::cable_parts::Assign::KeepExisting)?;
            }
            if d.edit_cable
                && let Some(id) = self.cable_main(&dt)
            {
                let e = self.edit_cable_dialog(id)?;
                self.dialog = Some(crate::state::Dialog::EditCable(e));
            }
        }
        Ok(n)
    }

    fn cable_main(&self, dt: &str) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        seized_core::cable::cables(doc, &self.completion())
            .into_iter()
            .find(|x| x.dt == dt)?
            .main(doc)
    }

    /// Whether the project has the cable typed as `dt`.
    fn cable_exists(&self, dt: &str) -> bool {
        self.typed_cable(dt)
            .is_some_and(|dt| self.cable_main(&dt).is_some())
    }

    /// The full DT of a cable DT as typed.
    fn typed_cable(&self, dt: &str) -> Option<String> {
        let syntax = &self.completion().syntax;
        let tag = syntax.parse_tag(dt.trim(), &DEVICE_BLOCKS).ok()?;
        Some(seized_core::device_tag::full(&tag.blocks, syntax))
    }

    fn commit_at_point(&mut self, point: ObjectId, change: Change) -> Result<(), String> {
        let page = self
            .session()
            .and_then(|s| s.doc.get(point))
            .and_then(|o| o.parent)
            .ok_or("The definition point lies on no page")?;
        let label = self.i18n.tr("Interconnect devices").to_string();
        self.commit_on_page(page, label, vec![change])
    }

    /// Changes the pairs of the dialog's definition point (FLU-012); those that do not
    /// apply to its connection stay as they are.
    fn edit_pairs(
        &mut self,
        point: ObjectId,
        edit: impl FnOnce(&mut Vec<multi_line::Pair>),
    ) -> Result<(), String> {
        let o = self
            .session()
            .and_then(|s| s.doc.get(point))
            .ok_or("the definition point is gone")?;
        let mut all = multi_line::pairs(o);
        edit(&mut all);
        self.commit_at_point(point, multi_line::set_pairs(point, &all))
    }

    /// Gives the connection of `row` a designation or a colour (FLU-013).
    pub fn set_interconnection(
        &mut self,
        d: &Interconnect,
        row: &Row,
        color: bool,
        text: &str,
    ) -> Result<(), String> {
        let text = text.trim();
        if let Some(point) = d.point {
            return self.edit_pairs(point, |all| {
                for p in all.iter_mut().filter(|p| p.ends() == Some(row.key())) {
                    let field = if color {
                        &mut p.color
                    } else {
                        &mut p.designation
                    };
                    *field = text.to_string();
                }
            });
        }
        let id = row.connection.ok_or("The connection is gone")?;
        let s = self.session().ok_or("no project is open")?;
        let key = if color {
            cd::COLOR_KEY
        } else {
            cd::DESIGNATION_KEY
        };
        let value = (!text.is_empty()).then(|| Value::Text(text.into()));
        let changes = seized_core::unplaced::set_data(&s.doc, id, &[(key, value)], &s.connections)?;
        self.commit_connections("Connection", changes)
    }

    /// Deletes the connections of `rows` (FLU-013); a drawn one goes with its line only.
    pub fn delete_interconnections(
        &mut self,
        d: &Interconnect,
        rows: &[Row],
    ) -> Result<(), String> {
        if let Some(point) = d.point {
            return self.edit_pairs(point, |all| {
                all.retain(|p| !rows.iter().any(|r| p.ends() == Some(r.key())));
            });
        }
        let ids: Vec<ObjectId> = rows.iter().filter_map(|r| r.connection).collect();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = seized_core::unplaced::delete(doc, &ids)?;
        self.commit_connections("Delete connections", changes)
    }

    /// Exchanges source and target of the connections of `rows`.
    fn turn_interconnections(&mut self, d: &Interconnect, rows: &[Row]) -> Result<(), String> {
        if let Some(point) = d.point {
            return self.edit_pairs(point, |all| {
                for p in all {
                    if rows.iter().any(|r| p.ends() == Some(r.key())) {
                        std::mem::swap(&mut p.source, &mut p.target);
                    }
                }
            });
        }
        let ids: Vec<ObjectId> = rows.iter().filter_map(|r| r.connection).collect();
        let s = self.session().ok_or("no project is open")?;
        let changes = seized_core::unplaced::exchange(&s.doc, &ids, &s.connections)?;
        self.commit_connections("Exchange source and target", changes)
    }

    /// A wire jumper between two chosen points of one side (FLU-013).
    pub fn generate_wire_jumper(&mut self, a: End, b: End) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let change = interconnect::wire_jumper(&s.doc, &self.completion(), a, b, &s.connections)?;
        self.commit_connections("Generate wire jumper", vec![change])
    }

    /// Add insulation (FLU-013): an insulated wire end at the device entered.
    pub fn add_insulated_end(&mut self, dt: &str) -> Result<End, String> {
        let c = self.completion();
        let tag = c
            .syntax
            .parse_tag(dt.trim(), &DEVICE_BLOCKS)
            .map_err(|e| e.to_string())?
            .blocks;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (end, changes) = interconnect::add_insulated_end(doc, &c, &tag)?;
        self.commit_connections("Add insulation", changes)?;
        Ok(end)
    }

    /// InterconnectDevices: `Source` and `Target` full DTs, `SourcePoints` and
    /// `TargetPoints` designations separated by `;` (empty: all free points), `Cable`.
    fn interconnect_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let doc = &self
            .session()
            .ok_or_else(|| ActionError::Failed("no project is open".into()))?
            .doc;
        let comp = self.completion();
        let side = |device: &str, points: &str| -> Result<Side, ActionError> {
            let all = interconnect::device_points(doc, &comp, device, Listed::default());
            if all.is_empty() {
                return Err(ActionError::InvalidArgument(format!(
                    "{device} has no connection points"
                )));
            }
            let wanted: Vec<&str> = points
                .split(';')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .collect();
            let chosen = if wanted.is_empty() {
                all.iter().filter(|p| p.is_free()).map(|p| p.end).collect()
            } else {
                wanted
                    .iter()
                    .map(|w| {
                        all.iter()
                            .find(|p| p.designation == *w)
                            .map(|p| p.end)
                            .ok_or_else(|| {
                                ActionError::InvalidArgument(format!("{device} has no point {w}"))
                            })
                    })
                    .collect::<Result<_, _>>()?
            };
            Ok(Side {
                device: device.into(),
                chosen,
                ..Default::default()
            })
        };
        let d = Interconnect {
            source: side(
                c.get("Source").unwrap_or_default(),
                c.get("SourcePoints").unwrap_or_default(),
            )?,
            target: side(
                c.get("Target").unwrap_or_default(),
                c.get("TargetPoints").unwrap_or_default(),
            )?,
            cable: c.get("Cable").unwrap_or_default().to_string(),
            ..Default::default()
        };
        let n = self
            .generate_interconnections(&d)
            .map_err(ActionError::Failed)?;
        c.set("Connections", n.to_string());
        Ok(())
    }
}

/// The DT of the cable connection `k` belongs to; empty for none.
fn cable_dt(k: ConnectionRef<'_>, c: &seized_core::device_tag::Completion) -> String {
    if k.0.text(Block::Device.key()).is_empty() {
        return String::new();
    }
    seized_core::device_tag::full(&seized_core::device_tag::blocks_of(k.0), &c.syntax)
}

/// What a click in the dialog asks for, done once it is drawn.
enum Do {
    Generate,
    Set(Row, bool, String),
    Delete(Vec<Row>),
    /// Exchange source and target.
    Turn(Vec<Row>),
    /// Exchange the conductors of two connections of one cable, their ends unchanged.
    ExchangeConductors(ObjectId, ObjectId),
    WireJumper(End, End),
    Insulate(String),
    Logic(ObjectId),
    /// Properties, or Properties (global), of an object.
    Properties(ObjectId, bool),
}

/// One side: its device, the filter for terminal strips, the table of its points and the
/// buttons ordering the chosen ones.
#[allow(clippy::too_many_arguments)]
fn side_ui(
    ui: &mut egui::Ui,
    state: &mut AppState,
    i: &I18n,
    label: &str,
    table: &str,
    side: &mut Side,
    points: &[DevicePoint],
    fixed: bool,
    act: &mut Option<Do>,
    insulation: &mut Option<String>,
) {
    let c = state.completion();
    let lang = state.lang.clone();
    ui.horizontal(|ui| {
        let l = ui.strong(i.tr(label));
        if fixed {
            // FLU-013: the single-line connection fixes the devices.
            ui.label(&side.device);
        } else {
            let devices = state
                .session()
                .map(|s| interconnect::devices(&s.doc, &c))
                .unwrap_or_default();
            let before = side.device.clone();
            egui::ComboBox::from_id_salt((table, "device"))
                .selected_text(side.device.clone())
                .show_ui(ui, |ui| {
                    for d in &devices {
                        ui.selectable_value(&mut side.device, d.clone(), d);
                    }
                })
                .response
                .labelled_by(l.id);
            if side.device != before {
                side.chosen.clear();
                side.current = None;
            }
        }
        let l = ui.label(i.tr("Terminals"));
        egui::ComboBox::from_id_salt((table, "sides"))
            .selected_text(i.tr(side.sides.name()))
            .width(80.0)
            .show_ui(ui, |ui| {
                for s in TerminalSides::ALL {
                    ui.selectable_value(&mut side.sides, *s, i.tr(s.name()));
                }
            })
            .response
            .labelled_by(l.id)
            .on_hover_text(i.tr("Which sides of a terminal strip are listed"));
    });
    let text = state
        .session()
        .map(|s| interconnect::function_text(&s.doc, &c, &side.device, &lang))
        .unwrap_or_default();
    ui.weak(if fixed && points.is_empty() {
        // FLU-013: placed functions are connected on their pages.
        i.tr("The device has no unplaced multi-line functions")
    } else if text.is_empty() {
        "–"
    } else {
        &text
    });

    let mut memory = state.table_memory(table);
    let extra = memory.extra.clone();
    let class = seized_core::function::CLASS;
    let mut titles: Vec<String> = [
        "#",
        "Function",
        "Connection point",
        "Connection point type",
        "Colour / number",
    ]
    .iter()
    .map(|t| i.tr(t).to_string())
    .collect();
    let mut cells: Vec<Vec<String>> = Vec::new();
    if let (Some(s), Some(ctx)) = (state.session(), state.derived()) {
        titles.extend(extra.iter().map(|k| {
            s.registry
                .get(class, k)
                .map_or_else(|| k.clone(), |d| i.tr(&d.name).to_string())
        }));
        for p in points {
            let order = side.chosen.iter().position(|e| *e == p.end);
            let kind = PointLogic {
                kind: p.kind,
                ..Default::default()
            };
            let data = p
                .connection
                .and_then(|k| s.doc.get(k))
                .map(|k| {
                    [cd::COLOR_KEY, cd::DESIGNATION_KEY]
                        .iter()
                        .map(|key| k.text(key))
                        .find(|t| !t.is_empty())
                        .unwrap_or("•")
                        .to_string()
                })
                .unwrap_or_default();
            let mut row = vec![
                order.map_or_else(String::new, |k| (k + 1).to_string()),
                p.function.clone(),
                p.designation.clone(),
                i.tr(&kind.text(Field::Kind)).to_string(),
                data,
            ];
            let o = s.doc.get(p.end.function);
            row.extend(extra.iter().map(|k| {
                o.and_then(|o| seized_core::derived::value(&ctx, o, k, 0))
                    .map(|v| v.display(&ctx.display))
                    .unwrap_or_default()
            }));
            cells.push(row);
        }
    }
    let order = crate::nav_list::order(&cells, side.sort);
    let mut clicked = None;
    let out = ui
        .allocate_ui(SIDE, |ui| {
            crate::table::show(
                ui,
                i,
                table,
                &titles,
                side.sort,
                &mut memory,
                order.len(),
                None,
                crate::table::Features {
                    configurable: true,
                    keyboard: false,
                    ..Default::default()
                },
                |ui, r, col| {
                    let p = &points[order[r]];
                    let on = side.chosen.contains(&p.end);
                    let mut text = egui::RichText::new(cells[order[r]][col].as_str());
                    if !p.is_free() {
                        text = text.weak();
                    }
                    let cell = ui.selectable_label(on, text);
                    if cell.clicked() && p.is_free() {
                        clicked = Some(p.end);
                    }
                    cell.context_menu(|ui| {
                        let item = |ui: &mut egui::Ui, on: bool, text: &str| {
                            ui.add_enabled(on, egui::Button::new(i.tr(text))).clicked()
                        };
                        if item(ui, side.chosen.len() == 2, "Generate wire jumper") {
                            *act = Some(Do::WireJumper(side.chosen[0], side.chosen[1]));
                        }
                        if item(ui, true, "Add insulation…") {
                            *insulation = Some(side.device.clone());
                        }
                        ui.separator();
                        if item(ui, true, "Connection point logic…") {
                            *act = Some(Do::Logic(p.end.function));
                        }
                        if item(ui, true, "Properties…") {
                            *act = Some(Do::Properties(p.end.function, false));
                        }
                        if item(ui, true, "Properties (global)…") {
                            *act = Some(Do::Properties(p.end.function, true));
                        }
                    });
                },
            )
        })
        .inner;
    if out.memory_changed {
        state.set_table_memory(table, memory);
    }
    if let Some(sort) = out.sort_changed {
        side.sort = sort;
    }
    if out.configure {
        state.nav_columns = Some(crate::nav_list::ColumnsDialog {
            table: table.to_string(),
            class: class.to_string(),
            keys: extra,
        });
    }
    if let Some(e) = clicked {
        match side.chosen.iter().position(|x| *x == e) {
            Some(k) => {
                side.chosen.remove(k);
                side.current = side.chosen.last().copied();
            }
            None => {
                side.chosen.push(e);
                side.current = Some(e);
            }
        }
    }
    ui.horizontal(|ui| {
        ui.label(
            i.tr("{0} selected")
                .replace("{0}", &side.chosen.len().to_string()),
        );
        let at = side
            .current
            .and_then(|e| side.chosen.iter().position(|x| *x == e));
        let last = side.chosen.len().saturating_sub(1);
        for (icon, tip, to) in [
            ("⏮", "Move to the beginning", Some(0)),
            ("⏶", "Move up", at.and_then(|k| k.checked_sub(1))),
            ("⏷", "Move down", at.map(|k| k + 1)),
            ("⏭", "Move to the end", Some(last)),
        ] {
            let to = to.filter(|t| *t <= last && at.is_some_and(|k| k != *t));
            if ui
                .add_enabled(to.is_some(), egui::Button::new(icon))
                .on_hover_text(i.tr(tip))
                .clicked()
                && let (Some(from), Some(to)) = (at, to)
            {
                let e = side.chosen.remove(from);
                side.chosen.insert(to, e);
            }
        }
    });
}

/// The connections between the two devices: designation and colour typed in place, the
/// commands on the marked ones.
fn connections_ui(
    ui: &mut egui::Ui,
    state: &mut AppState,
    i: &I18n,
    d: &mut Interconnect,
    act: &mut Option<Do>,
) {
    const TABLE: &str = "interconnect_connections";
    let rows = state.interconnect_rows(d);
    d.marked.retain(|m| rows.iter().any(|r| r.key() == *m));
    let can_edit = state.can_edit();
    let point = |e: End| {
        state
            .session()
            .and_then(|s| {
                let o = s.doc.get(e.function)?;
                let dt = seized_core::device_tag::shown(&s.doc, o, &state.completion());
                let p = seized_core::xref::designations(o)
                    .get(e.point - 1)
                    .cloned()
                    .unwrap_or_default();
                // A terminal's DT ends in its designation already.
                Some(if p.is_empty() || dt.ends_with(&format!(":{p}")) {
                    dt
                } else {
                    format!("{dt}:{p}")
                })
            })
            .unwrap_or_default()
    };
    let ends: Vec<(String, String)> = rows
        .iter()
        .map(|r| (point(r.source), point(r.target)))
        .collect();
    let marked: Vec<Row> = rows
        .iter()
        .filter(|r| d.marked.contains(&r.key()))
        .cloned()
        .collect();
    ui.horizontal(|ui| {
        ui.strong(i.tr("Connections"));
        let any = can_edit && !marked.is_empty();
        if ui
            .add_enabled(
                marked.len() == 1 && marked[0].connection.is_some() && d.point.is_none(),
                egui::Button::new(i.tr("Edit…")),
            )
            .clicked()
            && let Some(id) = marked[0].connection
        {
            *act = Some(Do::Properties(id, false));
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            *act = Some(Do::Delete(marked.clone()));
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Exchange source and target")))
            .clicked()
        {
            *act = Some(Do::Turn(marked.clone()));
        }
        let conductors = match marked.as_slice() {
            [a, b] if !a.cable.is_empty() && a.cable == b.cable && d.point.is_none() => {
                a.connection.zip(b.connection)
            }
            _ => None,
        };
        if ui
            .add_enabled(
                can_edit && conductors.is_some(),
                egui::Button::new(i.tr("Exchange cable connections")),
            )
            .on_hover_text(i.tr("The two marked connections swap their conductors"))
            .clicked()
            && let Some((a, b)) = conductors
        {
            *act = Some(Do::ExchangeConductors(a, b));
        }
    });
    let titles: Vec<String> = ["Source", "Target", "Designation", "Colour", "Cable"]
        .iter()
        .map(|t| i.tr(t).to_string())
        .collect();
    let mut memory = state.table_memory(TABLE);
    if memory.widths.is_empty() {
        // An empty table would fit its columns to their headings, too narrow for a DT.
        memory.widths = vec![200.0, 200.0, 120.0, 100.0, 160.0];
    }
    let mut clicked = None;
    let out = ui
        .allocate_ui(egui::vec2(2.0 * SIDE.x, CONNECTIONS_HEIGHT), |ui| {
            crate::table::show(
                ui,
                i,
                TABLE,
                &titles,
                None,
                &mut memory,
                rows.len(),
                None,
                crate::table::Features::default(),
                |ui, r, col| {
                    let row = &rows[r];
                    if can_edit && (col == 2 || col == 3) {
                        let color = col == 3;
                        let stored = if color { &row.color } else { &row.designation };
                        let mine = d
                            .typing
                            .as_ref()
                            .is_some_and(|(k, x, _)| *k == row.key() && *x == color);
                        let mut text = match &d.typing {
                            Some((_, _, t)) if mine => t.clone(),
                            _ => stored.clone(),
                        };
                        let e = ui.add(
                            egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY),
                        );
                        if e.changed() {
                            d.typing = Some((row.key(), color, text.clone()));
                        }
                        if e.lost_focus() && (mine || e.changed()) {
                            d.typing = None;
                            if text != *stored {
                                *act = Some(Do::Set(row.clone(), color, text));
                            }
                        }
                        return;
                    }
                    let text = match col {
                        0 => &ends[r].0,
                        1 => &ends[r].1,
                        2 => &row.designation,
                        3 => &row.color,
                        _ => &row.cable,
                    };
                    let on = d.marked.contains(&row.key());
                    if ui.selectable_label(on, text).clicked() {
                        clicked = Some((row.key(), ui.input(|x| x.modifiers.command)));
                    }
                },
            )
        })
        .inner;
    if out.memory_changed {
        state.set_table_memory(TABLE, memory);
    }
    if let Some((key, add)) = clicked {
        let was = d.marked.contains(&key);
        if !add {
            d.marked.clear();
        }
        if was {
            d.marked.retain(|m| *m != key);
        } else {
            d.marked.push(key);
        }
    }
}

/// The cable of the new connections: its DT, type and what it has left (FLU-013).
fn cable_ui(ui: &mut egui::Ui, state: &mut AppState, i: &I18n, d: &mut Interconnect) {
    let existing = state
        .typed_cable(&d.cable)
        .filter(|dt| state.cable_main(dt).is_some());
    let doc = state.session().map(|s| &s.doc);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Cable DT"));
        if d.point.is_some() {
            // No cable is created from a single-line connection definition point.
            ui.label(if d.cable.is_empty() { "–" } else { &d.cable });
            return;
        }
        ui.add(egui::TextEdit::singleline(&mut d.cable).desired_width(120.0))
            .labelled_by(l.id)
            .on_hover_text(i.tr("Empty: wire connections; a new DT creates an unplaced cable"));
        let cables: Vec<String> = doc
            .map(|doc| seized_core::cable::cables(doc, &state.completion()))
            .unwrap_or_default()
            .into_iter()
            .map(|x| x.dt)
            .collect();
        egui::ComboBox::from_id_salt("interconnect_cable")
            .selected_text("…")
            .width(24.0)
            .show_ui(ui, |ui| {
                for dt in &cables {
                    if ui.selectable_label(*dt == d.cable, dt).clicked() {
                        d.cable = dt.clone();
                    }
                }
            })
            .response
            .on_hover_text(i.tr("Select a cable"));
        ui.label(i.tr("Cable type"));
        match (&existing, doc) {
            (Some(dt), Some(doc)) => {
                let kind = state
                    .cable_main(dt)
                    .and_then(|m| doc.get(m))
                    .map_or("", |o| o.text(seized_core::cable::TYPE_KEY));
                ui.label(if kind.is_empty() { "–" } else { kind });
            }
            _ => {
                let part = d.cable_part.as_ref().map(|(n, v)| {
                    if v.is_empty() {
                        n.clone()
                    } else {
                        format!("{n} ({v})")
                    }
                });
                ui.label(part.as_deref().unwrap_or("–"));
                if ui
                    .add_enabled(
                        state.parts.is_some() && !d.cable.trim().is_empty(),
                        egui::Button::new(i.tr("Part selection…")),
                    )
                    .on_disabled_hover_text(
                        i.tr("Enter the DT of a new cable, with a parts database open"),
                    )
                    .clicked()
                {
                    d.part_chooser = Some(Box::new(crate::parts_editor::PartsEditor::chooser()));
                }
            }
        }
        ui.checkbox(&mut d.edit_cable, i.tr("Edit cable"))
            .on_hover_text(i.tr("Opens the cable's connections after generating"));
    });
    if d.cable.is_empty() {
        return;
    }
    let free = match (&existing, &d.cable_part) {
        (Some(dt), _) => doc.and_then(|doc| interconnect::free(doc, &state.completion(), dt)),
        (None, Some((n, v))) => state.parts.as_ref().and_then(|db| {
            let central = &db.session.doc;
            let part = seized_core::parts::find(central, n, v)?;
            Some(interconnect::of_part(central, part.id, &[]))
        }),
        (None, None) => None,
    };
    ui.weak(match free {
        Some(f) => i
            .tr("Free: {0} connections, {1} of them PE, and {2} shields")
            .replace("{0}", &f.connections.to_string())
            .replace("{1}", &f.protective.to_string())
            .replace("{2}", &f.shields.to_string()),
        None => i.tr("A cable without a part is not limited").to_string(),
    });
}

/// The dialog's contents, the same in the window and on the tab.
pub fn body(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut Interconnect) {
    let (left, right) = state.interconnect_points(d);
    let fixed = d.point.is_some();
    let mut act = None;
    ui.horizontal_top(|ui| {
        for (label, table, side, points) in [
            ("Source", "interconnect_source", &mut d.source, &left),
            ("Target", "interconnect_target", &mut d.target, &right),
        ] {
            ui.vertical(|ui| {
                ui.set_width(SIDE.x);
                side_ui(
                    ui,
                    state,
                    i,
                    label,
                    table,
                    side,
                    points,
                    fixed,
                    &mut act,
                    &mut d.insulation,
                );
            });
        }
    });
    ui.checkbox(&mut d.saddle_jumpers, i.tr("Include saddle jumpers"))
        .on_hover_text(i.tr(
            "Lists the connection points for saddle jumpers too; the connection point type tells them apart",
        ));
    cable_ui(ui, state, i, d);
    if ui
        .add_enabled(
            state.can_edit() && !d.source.chosen.is_empty() && !d.target.chosen.is_empty(),
            egui::Button::new(i.tr("Generate connections")),
        )
        .clicked()
    {
        act = Some(Do::Generate);
    }
    ui.separator();
    connections_ui(ui, state, i, d, &mut act);
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
    }

    let ctx = ui.ctx().clone();
    if let Some(chosen) = crate::parts_editor::choose_part(
        state,
        &ctx,
        i,
        "interconnect_part_chooser",
        &mut d.part_chooser,
    ) {
        d.cable_part = Some(chosen);
    }
    insulation_window(state, &ctx, i, d, &mut act);
    logic_edit(state, &ctx, i, d);
    if let Some(a) = act {
        d.error = run(state, i, d, a).err();
    }
}

/// Does what was asked for.
fn run(state: &mut AppState, i: &I18n, d: &mut Interconnect, a: Do) -> Result<(), String> {
    match a {
        Do::Generate => {
            let n = state.generate_interconnections(d)?;
            state.status = i
                .tr("{0} connections generated")
                .replace("{0}", &n.to_string());
            for side in [&mut d.source, &mut d.target] {
                side.chosen.clear();
                side.current = None;
            }
        }
        Do::Set(row, color, text) => state.set_interconnection(d, &row, color, &text)?,
        Do::Delete(rows) => state.delete_interconnections(d, &rows)?,
        Do::Turn(rows) => state.turn_interconnections(d, &rows)?,
        Do::ExchangeConductors(a, b) => state.exchange_cable_connections(a, b)?,
        Do::WireJumper(a, b) => {
            state.generate_wire_jumper(a, b)?;
            for side in [&mut d.source, &mut d.target] {
                side.chosen.retain(|e| *e != a && *e != b);
            }
        }
        Do::Insulate(dt) => {
            state.add_insulated_end(&dt)?;
            d.insulation = None;
        }
        Do::Logic(function) => {
            let doc = &state.session().ok_or("no project is open")?.doc;
            let o = doc.get(function).ok_or("No such function")?;
            d.logic = Some(LogicEdit {
                function,
                logic: seized_core::function::Function(o).logic(),
                cells: Vec::new(),
            });
        }
        Do::Properties(id, global) => state.open_properties(id, global),
    }
    Ok(())
}

/// Add insulation: the device the insulated wire ends at.
fn insulation_window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut Interconnect,
    act: &mut Option<Do>,
) {
    let Some(mut dt) = d.insulation.clone() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Add insulation"))
        .id(egui::Id::unique("interconnect_insulation"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Device the insulated wire ends at"));
                ui.text_edit_singleline(&mut dt).labelled_by(l.id);
            });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    d.insulation = Some(dt.clone());
    match answer {
        Some(true) if state.can_edit() => *act = Some(Do::Insulate(dt)),
        Some(_) => d.insulation = None,
        None => {}
    }
}

/// The connection point logic of a listed function, stored when its window closes.
fn logic_edit(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut Interconnect) {
    let Some(mut e) = d.logic.take() else { return };
    let Some(o) = state.session().and_then(|s| s.doc.get(e.function)).cloned() else {
        return;
    };
    let f = seized_core::function::Function(&o);
    let open = crate::component_ui::logic_window(
        ctx,
        i,
        &mut e.logic,
        &f.default_logic(),
        &mut e.cells,
        &seized_core::point_logic::Field::ALL,
        None,
    );
    if open {
        d.logic = Some(e);
        return;
    }
    let changes = seized_core::function::logic_changes(f, &e.logic);
    d.error = state
        .commit_connections("Connection point logic", changes)
        .err();
}

/// The Interconnect devices window (FLU-013: free mode).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.interconnect.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut close = false;
    egui::Window::new(i.tr("Interconnect devices"))
        .collapsible(false)
        .resizable(false)
        .open(&mut open)
        .show(ctx, |ui| {
            body(state, ui, &i, &mut d);
            ui.separator();
            close = ui.button(i.tr("Close")).clicked();
        });
    if open && !close {
        state.interconnect = Some(d);
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.interconnect_devices",
            "Interconnect devices",
            "Generate unplaced connections between the connection points of two devices",
        ),
        |s: &mut AppState, _| {
            s.open_interconnect();
            Ok(())
        },
    );
    r.enabled_when("data.interconnect_devices", |s| s.can_edit());
    const PARAMS: &[Param] = &[
        Param::required("Source", "The source device's full DT"),
        Param::required("Target", "The target device's full DT"),
        Param::optional(
            "SourcePoints",
            "Connection point designations, separated by semicolons; empty: every free point",
            "",
        ),
        Param::optional(
            "TargetPoints",
            "Connection point designations, separated by semicolons; empty: every free point",
            "",
        ),
        Param::optional("Cable", "The cable DT; empty: wire connections", ""),
    ];
    r.register(
        seized_core::action::ActionDef::new(
            "InterconnectDevices",
            "Interconnect devices",
            "Connect the connection points of two devices pairwise by unplaced connections",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.interconnect_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::symbol::VariantName;

    #[test]
    fn three_points_left_two_right_give_two_unplaced_connections() {
        // FLU-013 acceptance: 3 left, 2 right, generate: 2 connections, unplaced.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        // Two terminal strips of three terminals apart, unconnected.
        for (dt, x) in [("X1", 40.0), ("X2", 200.0)] {
            for k in 0..3 {
                let id = s
                    .place_symbol(
                        page,
                        seized_geom::Point::new(x + 20.0 * k as f64, 100.0 + 60.0 * k as f64),
                        "IEC_Symbol",
                        23,
                        VariantName::A,
                    )
                    .unwrap();
                s.project
                    .as_mut()
                    .unwrap()
                    .session
                    .commit(
                        "t",
                        vec![seized_core::command::Change::set(
                            id,
                            seized_core::identifier::Block::Device.key(),
                            seized_core::value::Value::Text(dt.into()),
                        )],
                    )
                    .unwrap();
            }
        }
        let before = seized_core::connection::connections(&s.session().unwrap().doc).count();
        let doc = &s.session().unwrap().doc;
        let left: Vec<_> =
            interconnect::device_points(doc, &s.completion(), "-X1", Listed::default());
        let right: Vec<_> =
            interconnect::device_points(doc, &s.completion(), "-X2", Listed::default());
        let d = Interconnect {
            source: Side {
                device: "-X1".into(),
                chosen: left.iter().take(3).map(|p| p.end).collect(),
                ..Default::default()
            },
            target: Side {
                device: "-X2".into(),
                chosen: right.iter().take(2).map(|p| p.end).collect(),
                ..Default::default()
            },
            ..Default::default()
        };
        assert_eq!(s.generate_interconnections(&d).unwrap(), 2);
        let doc = &s.session().unwrap().doc;
        let unplaced = seized_core::connection::connections(doc)
            .filter(|k| seized_core::unplaced::is_unplaced(k.0))
            .count();
        assert_eq!(unplaced, 2);
        assert_eq!(
            seized_core::connection::connections(doc).count(),
            before + 2
        );
        // The script action: a cable W1 created, one connection.
        let mut c = ActionContext::from([
            ("Source", "-X1"),
            ("Target", "-X2"),
            ("SourcePoints", ""),
            ("TargetPoints", ""),
            ("Cable", "-W1"),
        ]);
        s.run_action(Some(Channel::Script), "InterconnectDevices", &mut c)
            .unwrap();
        assert!(c.get("Connections").is_some_and(|n| n != "0"));
        let doc = &s.session().unwrap().doc;
        assert_eq!(seized_core::cable::cables(doc, &s.completion()).len(), 1);
        s.open_interconnect();
        assert!(s.interconnect.is_some());
    }

    #[test]
    fn two_pin_pairs_at_a_single_line_point_give_two_multi_line_connections() {
        // FLU-012 acceptance: two pin pairs defined at a single-line connection definition
        // point list two "Multi-line (automatic)" connections; removing the pairs removes
        // them.
        use seized_core::connection::Administration;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicSingleLine, "", "", "")
            .unwrap();
        let lib = seized_core::symbol_starter::SINGLE_LINE_NAME;
        let put = |s: &mut AppState, number: u32, y: f64, dt: &str| {
            let id = s
                .place_symbol(
                    page,
                    seized_geom::Point::new(60.0, y),
                    lib,
                    number,
                    VariantName::A,
                )
                .unwrap();
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit(
                    "t",
                    vec![Change::set(id, Block::Device.key(), Value::Text(dt.into()))],
                )
                .unwrap();
            id
        };
        let f1 = put(&mut s, 14, 200.0, "F1");
        let x1 = put(&mut s, 23, 120.0, "X1");
        // The definition point on the line between them.
        let doc = &s.session().unwrap().doc;
        let (point, ch) = seized_core::definition_point::place(
            doc,
            page,
            seized_geom::Point::new(60.0, 160.0),
            5.0,
            None,
            &[],
        )
        .unwrap()
        .unwrap();
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("dp", ch)
            .unwrap();
        // The devices' unplaced multi-line functions: two pins each.
        let root = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::props::class::PROJECT)
            .next()
            .unwrap()
            .id;
        for (f, dt) in [(f1, "F1"), (x1, "X1")] {
            let doc = &s.session().unwrap().doc;
            let key = seized_core::function::Function(doc.get(f).unwrap())
                .definition_key()
                .to_string();
            for _ in 0..2 {
                let doc = &s.session().unwrap().doc;
                let (_, mut ch) = seized_core::function::create(
                    doc,
                    root,
                    &key,
                    &[(Block::Device, dt.into())],
                    &s.completion(),
                )
                .unwrap();
                if let Some(Change::Insert(o)) = ch.first_mut() {
                    o.props
                        .insert_raw(seized_core::function::MAIN_KEY, 0, Value::Bool(false));
                }
                s.project
                    .as_mut()
                    .unwrap()
                    .session
                    .commit("pin", ch)
                    .unwrap();
            }
        }
        s.element_selection.page = Some(page);
        s.element_selection.ids = [point].into_iter().collect();
        s.open_interconnect();
        let Some(crate::state::Dialog::DefinitionPoint(dialog)) = &s.dialog else {
            panic!("the point's properties open");
        };
        assert_eq!(dialog.tab, crate::definition_point_ui::Tab::Interconnect);
        let d = dialog.interconnect.clone().unwrap();
        assert_eq!(d.point, Some(point), "the single-line-point mode");
        let doc = &s.session().unwrap().doc;
        let (left, right) =
            seized_core::multi_line::offered(doc, &s.completion(), point, Listed::ALL).unwrap();
        assert!(
            left.len() >= 2 && right.len() >= 2,
            "{} {}",
            left.len(),
            right.len()
        );
        let d = Interconnect {
            source: Side {
                chosen: vec![left[0].end, left[1].end],
                ..d.source
            },
            target: Side {
                chosen: vec![right[0].end, right[1].end],
                ..d.target
            },
            ..d
        };
        assert_eq!(s.generate_interconnections(&d).unwrap(), 2);
        let count = |s: &AppState| {
            seized_core::connection::connections(&s.session().unwrap().doc)
                .filter(|k| k.administration() == Administration::MultiLine)
                .count()
        };
        assert_eq!(count(&s), 2);
        // The same points again are refused.
        assert!(s.generate_interconnections(&d).is_err());
        // Colour and designation are edited here and stored at the point.
        let rows = s.interconnect_rows(&d);
        assert_eq!(rows.len(), 2);
        s.set_interconnection(&d, &rows[0], true, "BK").unwrap();
        s.set_interconnection(&d, &rows[0], false, "1").unwrap();
        let row = s.interconnect_rows(&d)[0].clone();
        assert_eq!((row.color.as_str(), row.designation.as_str()), ("BK", "1"));
        let k = s
            .session()
            .unwrap()
            .doc
            .get(row.connection.unwrap())
            .unwrap();
        assert_eq!(k.text(cd::COLOR_KEY), "BK");
        // So they are when the connection itself is edited, in the navigator say.
        let doc = &s.session().unwrap().doc;
        let ch = seized_core::unplaced::set_data(
            doc,
            row.connection.unwrap(),
            &[(cd::COLOR_KEY, Some(Value::Text("BU".into())))],
            &s.session().unwrap().connections,
        )
        .unwrap();
        s.commit_connections("t", ch).unwrap();
        assert_eq!(s.interconnect_rows(&d)[0].color, "BU");
        // A connection made otherwise at the same points contradicts them.
        assert!(
            seized_core::multi_line::conflicts(&s.session().unwrap().doc, &s.completion())
                .is_empty()
        );
        let session = s.session().unwrap();
        let other = seized_core::unplaced::new_object(
            &session.doc,
            Some(row.source),
            Some(row.target),
            None,
            &session.connections,
        )
        .unwrap();
        let id = other.id;
        s.commit_connections("t", vec![Change::Insert(other)])
            .unwrap();
        assert_eq!(
            seized_core::multi_line::conflicts(&s.session().unwrap().doc, &s.completion()),
            [(point, id)]
        );
        s.commit_connections("t", vec![Change::Remove(id)]).unwrap();
        // Copied without the devices, the pairs stay; with them, they follow the copies.
        let mut copy = s.session().unwrap().doc.get(point).unwrap().clone();
        let to = ObjectId::new();
        let map = [(row.source.function, to)].into_iter().collect();
        seized_core::multi_line::remap_pairs(&mut copy, &map);
        let ends = seized_core::multi_line::pairs(&copy)[0].ends().unwrap();
        assert_eq!((ends.0.function, ends.1), (to, row.target));
        // Deleted here, one goes; its points are free again.
        s.delete_interconnections(&d, &[row]).unwrap();
        assert_eq!(count(&s), 1);
        // Without pairs, they go.
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("x", vec![seized_core::multi_line::set_pairs(point, &[])])
            .unwrap();
        assert_eq!(count(&s), 0);
    }

    #[test]
    fn jumpers_and_insulated_ends_are_made_from_the_listed_points() {
        // FLU-013: a wire jumper between two points of one device is an extra row; an
        // insulated wire end is a point of its own to connect to.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        for k in 0..2 {
            let at = seized_geom::Point::new(40.0 + 40.0 * f64::from(k), 100.0);
            let id = s
                .place_symbol(page, at, "IEC_Symbol", 23, VariantName::A)
                .unwrap();
            s.commit_connections(
                "t",
                vec![Change::set(
                    id,
                    Block::Device.key(),
                    Value::Text("X1".into()),
                )],
            )
            .unwrap();
        }
        let list = |s: &AppState, dt: &str, listed| {
            interconnect::device_points(&s.session().unwrap().doc, &s.completion(), dt, listed)
        };
        let all = list(&s, "-X1", Listed::ALL);
        // A terminal's sides split its points.
        let only = |sides| {
            list(
                &s,
                "-X1",
                Listed {
                    sides,
                    saddle_jumpers: true,
                },
            )
            .len()
        };
        let (internal, external) = (only(TerminalSides::Internal), only(TerminalSides::External));
        assert!(internal > 0 && external > 0);
        assert_eq!(internal + external, all.len());
        let free: Vec<_> = all.iter().filter(|p| p.is_free()).collect();
        let (a, b) = (
            free[0].end,
            free.iter()
                .find(|p| p.end.function != free[0].end.function)
                .unwrap()
                .end,
        );
        s.generate_wire_jumper(a, b).unwrap();
        assert!(s.generate_wire_jumper(a, b).is_err(), "both are taken now");
        let mut d = Interconnect {
            source: Side {
                device: "-X1".into(),
                ..Default::default()
            },
            ..Default::default()
        };
        let rows = s.interconnect_rows(&d);
        assert_eq!(rows.len(), 1);
        let end = s.add_insulated_end("-X1").unwrap();
        let o = s.session().unwrap().doc.get(end.function).unwrap();
        assert_eq!(
            seized_core::function::Function(o)
                .definition()
                .unwrap()
                .name(),
            "Insulated wire termination, terminal strip"
        );
        // Deleting the jumper frees its points.
        d.marked = vec![rows[0].key()];
        s.delete_interconnections(&d, &rows).unwrap();
        s.generate_wire_jumper(a, end).unwrap();
    }
}
