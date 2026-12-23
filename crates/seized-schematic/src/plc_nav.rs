//! The PLC navigator (T4.23; spec PLC-012, PLC-014, PLC-015, PLC-034): the project's PLC
//! boxes and points in five views or a list, with the navigator commands and the Edit rack
//! dialog.

use eframe::egui;
use seized_core::object::ObjectId;
use seized_core::plc;
use seized_core::plc_views::{self as pv, Level, Node, View};

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};

/// The navigator's state.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlcNav {
    pub view: View,
    pub mode: crate::nav_commands::ListMode,
    pub find: String,
    pub selected: Vec<ObjectId>,
}

/// The Edit rack dialog (PLC-034): the cards of one rack, as edited.
#[derive(Debug, Clone, PartialEq)]
pub struct EditRackDialog {
    pub project: String,
    pub station: String,
    pub rack: String,
    /// Card, position and card name, in the dialog's order.
    pub rows: Vec<RackRow>,
    pub selected: Vec<usize>,
    pub start: i64,
    pub increment: i64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RackRow {
    pub card: ObjectId,
    pub dt: String,
    pub type_designation: String,
    pub position: String,
    pub name: String,
}

/// The PLC type designation of a card (PLC-034), from its part data once parts exist.
const TYPE_DESIGNATION_KEY: &str = "plc_type_designation";
const CARD_NAME_KEY: &str = "plc_card_name";

/// Draws a function's row of the tree.
type Row<'a> = dyn Fn(&mut egui::Ui, ObjectId, String, &mut Option<Ask>) + 'a;

/// What the panel was asked to do this frame.
enum Ask {
    Select(ObjectId, bool),
    New(String, bool),
    /// PLC-016: New device, device-oriented: a card from a part, its channels as templates.
    NewDevice,
    Place(Vec<ObjectId>),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
    GoTo(ObjectId),
    Properties(Vec<ObjectId>),
    /// EDT-059: the function and its representations at once.
    PropertiesGlobal(ObjectId),
    Delete(Vec<ObjectId>),
    EditRack(String, String, String),
    AssignToSelection(Vec<ObjectId>),
    Reuse,
    MoveIo(Vec<ObjectId>),
}

impl AppState {
    /// The Edit rack dialog of rack `rack` of `station` in `project` (PLC-034).
    pub fn edit_rack_dialog(&self, project: &str, station: &str, rack: &str) -> EditRackDialog {
        let c = self.completion();
        let rows = self.session().map_or_else(Vec::new, |s| {
            pv::rack_cards(&s.doc, &c, project, station, rack)
                .into_iter()
                .filter_map(|id| s.doc.get(id))
                .map(|o| RackRow {
                    card: o.id,
                    dt: seized_core::device_tag::shown(&s.doc, o, &c),
                    type_designation: o.text(TYPE_DESIGNATION_KEY).to_string(),
                    position: o.text(plc::POSITION_KEY).to_string(),
                    name: o.text(CARD_NAME_KEY).to_string(),
                })
                .collect()
        });
        EditRackDialog {
            project: project.into(),
            station: station.into(),
            rack: rack.into(),
            rows,
            selected: Vec::new(),
            start: 1,
            increment: 1,
        }
    }

    /// Applies the Edit rack dialog: positions and card names as edited, one undo step.
    pub fn apply_edit_rack(&mut self, d: &EditRackDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let s = self.session().ok_or("no project is open")?;
        let mut changes = Vec::new();
        for r in &d.rows {
            let Some(o) = s.doc.get(r.card) else {
                continue;
            };
            for (key, v) in [(plc::POSITION_KEY, &r.position), (CARD_NAME_KEY, &r.name)] {
                if o.text(key) != v.as_str() {
                    changes.push(seized_core::command::Change::SetProp {
                        id: r.card,
                        key: key.into(),
                        slot: 0,
                        value: (!v.is_empty()).then(|| seized_core::value::Value::Text(v.clone())),
                    });
                }
            }
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Edit rack").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

impl EditRackDialog {
    /// "Number Position" (PLC-034): the selected rows, or all, numbered from the start by the
    /// increment in the dialog's order.
    pub fn number(&mut self) {
        let rows: Vec<usize> = if self.selected.is_empty() {
            (0..self.rows.len()).collect()
        } else {
            let mut v = self.selected.clone();
            v.sort_unstable();
            v
        };
        for (k, r) in rows.into_iter().enumerate() {
            if let Some(row) = self.rows.get_mut(r) {
                row.position = (self.start + self.increment * k as i64).to_string();
            }
        }
    }

    /// Moves row `r` up (`-1`) or down (`1`).
    pub fn shift(&mut self, r: usize, by: isize) {
        let Some(to) = r.checked_add_signed(by).filter(|t| *t < self.rows.len()) else {
            return;
        };
        self.rows.swap(r, to);
        for s in &mut self.selected {
            if *s == r {
                *s = to;
            } else if *s == to {
                *s = r;
            }
        }
    }
}

/// The Edit rack dialog (PLC-034). Returns true when it closes.
pub fn edit_rack_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut EditRackDialog,
) -> bool {
    ui.label(format!(
        "{} {} · {} {} · {} {}",
        i.tr("Configuration project"),
        d.project,
        i.tr("Station ID"),
        d.station,
        i.tr("Rack ID"),
        d.rack
    ));
    let mut shift: Option<(usize, isize)> = None;
    egui::Grid::new("edit_rack")
        .num_columns(6)
        .striped(true)
        .show(ui, |ui| {
            for h in [
                "",
                "Position (slot / module)",
                "DT",
                "PLC type designation",
                "PLC card name",
                "",
            ] {
                ui.strong(i.tr(h));
            }
            ui.end_row();
            for (k, r) in d.rows.iter_mut().enumerate() {
                let on = d.selected.contains(&k);
                if ui.selectable_label(on, (k + 1).to_string()).clicked() {
                    if on {
                        d.selected.retain(|x| *x != k);
                    } else {
                        d.selected.push(k);
                    }
                }
                ui.add_sized(
                    [80.0, ui.spacing().interact_size.y],
                    egui::TextEdit::singleline(&mut r.position),
                );
                ui.label(&r.dt);
                ui.label(&r.type_designation);
                ui.add_sized(
                    [140.0, ui.spacing().interact_size.y],
                    egui::TextEdit::singleline(&mut r.name),
                );
                ui.horizontal(|ui| {
                    if ui.small_button(i.tr("Up")).clicked() {
                        shift = Some((k, -1));
                    }
                    if ui.small_button(i.tr("Down")).clicked() {
                        shift = Some((k, 1));
                    }
                });
                ui.end_row();
            }
        });
    if let Some((k, by)) = shift {
        d.shift(k, by);
    }
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Start value"));
        ui.add(egui::DragValue::new(&mut d.start)).labelled_by(l.id);
        let l = ui.label(i.tr("Increment"));
        ui.add(egui::DragValue::new(&mut d.increment).range(1..=1000))
            .labelled_by(l.id);
        if ui.button(i.tr("Number Position")).clicked() {
            d.number();
        }
    });
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_edit_rack(d) {
            Ok(()) => true,
            Err(e) => {
                state.status = e;
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// "Use existing PLC points" (PLC-026): placed PLC functions (`to`, in graphical order) and
/// the unplaced ones chosen to replace them, slot by slot.
#[derive(Debug, Clone, PartialEq)]
pub struct ReuseDialog {
    pub to: Vec<ObjectId>,
    pub from: Vec<Option<ObjectId>>,
    /// The From slot selected for Up and Down.
    pub selected: Option<usize>,
    /// The unplaced functions ticked in the selection list, in the order ticked.
    pub picked: Vec<ObjectId>,
    pub find: String,
    pub error: Option<String>,
}

impl ReuseDialog {
    /// Fills the free From slots with the picked functions, in order.
    pub fn add_picked(&mut self) {
        let mut picked = std::mem::take(&mut self.picked).into_iter();
        for slot in self.from.iter_mut().filter(|f| f.is_none()) {
            match picked.next() {
                Some(id) => *slot = Some(id),
                None => break,
            }
        }
    }

    /// Moves the selected From entry up (`-1`) or down (`1`), into a free slot or swapping.
    pub fn shift(&mut self, by: isize) {
        let Some(r) = self.selected else {
            return;
        };
        let Some(to) = r.checked_add_signed(by).filter(|t| *t < self.from.len()) else {
            return;
        };
        self.from.swap(r, to);
        self.selected = Some(to);
    }

    pub fn pairs(&self) -> Vec<(ObjectId, ObjectId)> {
        self.from
            .iter()
            .zip(&self.to)
            .filter_map(|(f, t)| Some(((*f)?, *t)))
            .collect()
    }
}

/// "Move PLC inputs/outputs" (PLC-028): the points of the chosen cards (the physical
/// points, fixed) and, per row, the point whose function data it is to carry.
#[derive(Debug, Clone, PartialEq)]
pub struct MoveIoDialog {
    pub rows: Vec<ObjectId>,
    pub data: Vec<Option<ObjectId>>,
    pub selected: Option<usize>,
    /// "Edit channel-oriented": a channel moves as a whole.
    pub channel: bool,
    pub error: Option<String>,
}

impl AppState {
    /// The placed PLC functions to re-use unplaced ones for (PLC-026): the editor's
    /// selection, else the navigator's; in graphical order.
    pub fn reuse_dialog(&self) -> Result<ReuseDialog, String> {
        let s = self.session().ok_or("no project is open")?;
        let mut ids: Vec<ObjectId> = self.element_selection.ids.iter().copied().collect();
        if ids.is_empty() {
            ids = self.plc_nav.selected.clone();
        }
        let mut to: Vec<&seized_core::object::Object> = ids
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .filter(|o| plc::kind(o).is_some())
            .filter(|o| seized_core::function::Function(o).is_placed(&s.doc))
            .collect();
        if to.is_empty() {
            return Err("Select placed PLC boxes or points first".into());
        }
        seized_core::xref::graphic_order(&s.doc, &self.page_structure, &mut to);
        let to: Vec<ObjectId> = to.iter().map(|o| o.id).collect();
        Ok(ReuseDialog {
            from: vec![None; to.len()],
            to,
            selected: None,
            picked: Vec::new(),
            find: String::new(),
            error: None,
        })
    }

    /// Applies "Use existing PLC points": each placed function takes its chosen one's data
    /// (PLC-026), one undo step.
    pub fn apply_reuse(&mut self, pairs: &[(ObjectId, ObjectId)]) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let c = self.completion();
        let s = self.session().ok_or("no project is open")?;
        let mut changes = plc::reuse(&s.doc, pairs, &c)?;
        // The pages of the targets are edited.
        let pages: std::collections::BTreeSet<ObjectId> = pairs
            .iter()
            .filter_map(|(_, t)| s.doc.get(*t)?.parent)
            .collect();
        let (editor, now) = (self.editor(), self.env.now());
        for page in pages {
            changes.extend(seized_core::page::touch(page, &editor, now));
        }
        let label = self.i18n.tr("Use existing PLC points").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        // The placements taken over are Seized Schematic's to write (as with Assign).
        p.session
            .commit_edit(
                &label,
                seized_core::command::Edit {
                    user: Vec::new(),
                    system: changes,
                },
            )
            .map_err(|e| e.to_string())?;
        let doc = &p.session.doc;
        self.element_selection
            .ids
            .retain(|id| doc.get(*id).is_some());
        Ok(())
    }

    /// Assigns the navigator's selected functions to the editor's selected components
    /// (PLC-016): in navigator order onto the components in graphical order.
    pub fn assign_to_selection(&mut self, sources: &[ObjectId]) -> Result<usize, String> {
        let s = self.session().ok_or("no project is open")?;
        let targets: Vec<ObjectId> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| {
                s.doc
                    .get(*id)
                    .is_some_and(|o| o.class == seized_core::function::CLASS)
            })
            .collect();
        if targets.is_empty() {
            return Err("Select the components to assign to on the page first".into());
        }
        let pairs = plc::pair_by_order(&s.doc, sources, &targets, &self.page_structure);
        let n = pairs.len();
        self.apply_reuse(&pairs)?;
        Ok(n)
    }

    /// The Move PLC inputs/outputs dialog of the devices of `ids` (PLC-028).
    pub fn move_io_dialog(&self, ids: &[ObjectId]) -> Result<MoveIoDialog, String> {
        let s = self.session().ok_or("no project is open")?;
        let c = self.completion();
        let keys: Vec<String> = ids
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .map(|o| seized_core::function::Function(o).device_key(&c))
            .filter(|k| !k.is_empty())
            .collect();
        if keys.is_empty() {
            return Err("Select PLC functions with a DT first".into());
        }
        let rows: Vec<ObjectId> = pv::list(&s.doc, &c)
            .into_iter()
            .filter(|id| {
                s.doc.get(*id).is_some_and(|o| {
                    plc::is_point(o)
                        && keys.contains(&seized_core::function::Function(o).device_key(&c))
                })
            })
            .collect();
        let data = rows
            .iter()
            .map(|id| {
                s.doc
                    .get(*id)
                    .filter(|o| plc::has_function_data(o))
                    .map(|o| o.id)
            })
            .collect();
        Ok(MoveIoDialog {
            rows,
            data,
            selected: None,
            channel: true,
            error: None,
        })
    }

    /// Applies the Move PLC inputs/outputs dialog (PLC-028), one undo step.
    pub fn apply_move_io(&mut self, d: &MoveIoDialog) -> Result<(), String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let (from, to): (Vec<ObjectId>, Vec<ObjectId>) = d
            .data
            .iter()
            .zip(&d.rows)
            .filter_map(|(f, t)| f.filter(|f| f != t).map(|f| (f, *t)))
            .unzip();
        if from.is_empty() {
            return Ok(());
        }
        let s = self.session().ok_or("no project is open")?;
        let changes = plc::move_data(&s.doc, &from, &to)?;
        let label = self.i18n.tr("Move PLC inputs/outputs").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map(|_| ())
            .map_err(|e| e.to_string())
    }
}

impl MoveIoDialog {
    /// The rows moving with row `r`: its channel's when editing channel-oriented, else it
    /// alone.
    fn group(
        &self,
        doc: &seized_core::object::Document,
        c: &seized_core::device_tag::Completion,
        r: usize,
    ) -> Vec<usize> {
        if !self.channel {
            return vec![r];
        }
        let Some(o) = self.rows.get(r).and_then(|id| doc.get(*id)) else {
            return vec![r];
        };
        plc::channel_points(doc, o, c)
            .into_iter()
            .filter_map(|id| self.rows.iter().position(|x| *x == id))
            .collect()
    }

    /// Moves the data of the selected row (or its channel) to row `target` (or its channel):
    /// only to free rows of the same definitions, in the same order and number (PLC-028).
    pub fn move_to(
        &mut self,
        doc: &seized_core::object::Document,
        c: &seized_core::device_tag::Completion,
        target: usize,
    ) -> Result<(), String> {
        let Some(sel) = self.selected else {
            return Err("Select the row to move first".into());
        };
        let from = self.group(doc, c, sel);
        let to = self.group(doc, c, target);
        if from.len() != to.len() {
            return Err("A channel moves only to a channel of the same layout".into());
        }
        let def = |r: usize| {
            self.rows.get(r).and_then(|id| doc.get(*id)).map(|o| {
                seized_core::function::Function(o)
                    .definition_key()
                    .to_string()
            })
        };
        for (f, t) in from.iter().zip(&to) {
            if def(*f) != def(*t) {
                return Err(
                    "Function data moves only between points of one function definition".into(),
                );
            }
            if self.data[*t].is_some() && !from.contains(t) {
                return Err("Function data moves only to free positions".into());
            }
        }
        let moved: Vec<Option<ObjectId>> = from.iter().map(|f| self.data[*f].take()).collect();
        for (t, d) in to.iter().zip(moved) {
            self.data[*t] = d;
        }
        self.selected = Some(target);
        Ok(())
    }
}

/// The Use existing PLC points dialog (PLC-026). Returns true when it closes.
pub fn reuse_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ReuseDialog) -> bool {
    let c = state.completion();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let name = |id: ObjectId| {
        doc.get(id)
            .map(|o| {
                format!(
                    "{} {}",
                    seized_core::device_tag::shown(doc, o, &c),
                    pv::label(doc, o)
                )
            })
            .unwrap_or_default()
    };
    let mut any_error = false;
    ui.columns(2, |cols| {
        cols[0].strong(i.tr("To"));
        egui::Grid::new("reuse_pairs")
            .num_columns(4)
            .striped(true)
            .show(&mut cols[0], |ui| {
                for h in ["", "To", "From", "Status"] {
                    ui.strong(i.tr(h));
                }
                ui.end_row();
                for (k, t) in d.to.iter().enumerate() {
                    ui.label((k + 1).to_string());
                    ui.label(name(*t));
                    let from = d.from[k];
                    if ui
                        .selectable_label(d.selected == Some(k), from.map(name).unwrap_or_default())
                        .clicked()
                    {
                        d.selected = Some(k);
                    }
                    let fit = from.and_then(|f| Some(plc::Fit::of(doc.get(f)?, doc.get(*t)?)));
                    any_error |= fit == Some(plc::Fit::CategoryDiffers);
                    match fit {
                        Some(plc::Fit::Usable) => ui.label(i.tr(plc::Fit::Usable.label())),
                        Some(f @ plc::Fit::GroupDiffers) => {
                            ui.colored_label(ui.visuals().warn_fg_color, i.tr(f.label()))
                        }
                        Some(f) => ui.colored_label(ui.visuals().error_fg_color, i.tr(f.label())),
                        None => ui.label(""),
                    };
                    ui.end_row();
                }
            });
        cols[0].horizontal(|ui| {
            if ui.button(i.tr("Up")).clicked() {
                d.shift(-1);
            }
            if ui.button(i.tr("Down")).clicked() {
                d.shift(1);
            }
            if ui.button(i.tr("Remove")).clicked()
                && let Some(k) = d.selected
            {
                d.from[k] = None;
            }
        });
        // The selection dialog: every unplaced PLC function not chosen yet.
        cols[1].strong(i.tr("Unplaced PLC functions"));
        cols[1].horizontal(|ui| {
            let l = ui.label(i.tr("Find"));
            ui.text_edit_singleline(&mut d.find).labelled_by(l.id);
        });
        let find = d.find.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("reuse_pick")
            .max_height(260.0)
            .show(&mut cols[1], |ui| {
                for id in pv::list(doc, &c) {
                    let Some(o) = doc.get(id) else {
                        continue;
                    };
                    if seized_core::function::Function(o).is_placed(doc)
                        || d.from.contains(&Some(id))
                    {
                        continue;
                    }
                    let text = name(id);
                    if !find.is_empty() && !text.to_lowercase().contains(&find) {
                        continue;
                    }
                    let mut on = d.picked.contains(&id);
                    if ui.checkbox(&mut on, text).changed() {
                        if on {
                            d.picked.push(id);
                        } else {
                            d.picked.retain(|x| *x != id);
                        }
                    }
                }
            });
        if cols[1].button(i.tr("Add")).clicked() {
            d.add_picked();
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    let ok_enabled = !any_error && d.from.iter().any(Option::is_some);
    let mut close = false;
    ui.horizontal(|ui| {
        if ui
            .add_enabled(ok_enabled, egui::Button::new(i.tr("OK")))
            .clicked()
        {
            match state.apply_reuse(&d.pairs()) {
                Ok(()) => close = true,
                Err(e) => d.error = Some(e),
            }
        }
        if ui.button(i.tr("Cancel")).clicked() {
            close = true;
        }
    });
    close
}

/// The Move PLC inputs/outputs dialog (PLC-028). Returns true when it closes.
pub fn move_io_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut MoveIoDialog) -> bool {
    let c = state.completion();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    ui.checkbox(&mut d.channel, i.tr("Edit channel-oriented"));
    let mut target = None;
    egui::ScrollArea::vertical()
        .id_salt("move_io")
        .max_height(420.0)
        .show(ui, |ui| {
            egui::Grid::new("move_io_rows")
                .num_columns(6)
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "",
                        "Function definition",
                        "PLC connection point",
                        "Status",
                        "Symbolic address",
                        "Function text",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for (k, id) in d.rows.iter().enumerate() {
                        let Some(o) = doc.get(*id) else {
                            continue;
                        };
                        let f = seized_core::function::Function(o);
                        let r = ui.selectable_label(d.selected == Some(k), (k + 1).to_string());
                        if r.clicked() {
                            if d.selected.is_some() && d.selected != Some(k) {
                                target = Some(k);
                            } else {
                                d.selected = Some(k);
                            }
                        }
                        ui.label(f.definition().map_or("", |x| x.name()));
                        ui.label(format!(
                            "{} {}",
                            seized_core::device_tag::shown(doc, o, &c),
                            pv::label(doc, o)
                        ));
                        ui.label(i.tr(if f.is_placed(doc) {
                            "placed"
                        } else {
                            "unplaced"
                        }));
                        let data = d.data[k].and_then(|x| doc.get(x));
                        ui.label(data.map_or("", |x| x.text(plc::SYMBOLIC_ADDRESS_KEY)));
                        let text = data
                            .and_then(|x| x.get(seized_core::function::FUNCTION_TEXT_KEY))
                            .and_then(|v| match v {
                                seized_core::value::Value::MlText(m) => {
                                    m.get(&state.lang, &state.lang).map(str::to_string)
                                }
                                v => v.as_text().map(str::to_string),
                            })
                            .unwrap_or_default();
                        ui.label(text);
                        ui.end_row();
                    }
                });
        });
    ui.weak(i.tr("Click the row whose data moves, then the free row it moves to"));
    if let Some(t) = target {
        d.error = d.move_to(doc, &c, t).err();
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    ui.separator();
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_move_io(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// Keeps the function nodes passing `keep` and the groups with any left (the filter).
fn prune(nodes: &mut Vec<Node>, keep: &dyn Fn(ObjectId) -> bool) {
    nodes.retain_mut(|n| match n.level {
        Level::Function(id) => keep(id),
        _ => {
            prune(&mut n.children, keep);
            !n.children.is_empty()
        }
    });
}

/// Whether node `n` or something below it matches `find` (by label).
fn matches(n: &Node, find: &str) -> bool {
    find.is_empty()
        || n.label.to_lowercase().contains(find)
        || n.children.iter().any(|c| matches(c, find))
}

/// The list view's default columns (PLC-015), then the configured ones.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "plc_nav_list",
    class: seized_core::function::CLASS,
    titles: &["Function", "Function text", "Address", "Symbolic address"],
};

/// The navigator's view and selection, for the shared commands.
fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.plc_nav.mode, &mut s.plc_nav.selected)
}

/// The panel (PLC-014, PLC-015).
pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.plc_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.plc_nav.selected != before {
        state.preview_ids = state.plc_nav.selected.clone();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("PLC"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    let mut ask: Option<Ask> = None;
    ui.horizontal(|ui| {
        state.plc_nav.mode.bar(ui, &i);
        egui::ComboBox::from_id_salt("plc_view")
            .selected_text(i.tr(state.plc_nav.view.label()))
            .show_ui(ui, |ui| {
                for v in View::ALL {
                    ui.selectable_value(&mut state.plc_nav.view, v, i.tr(v.label()));
                }
            });
        if ui.button(i.tr("New…")).clicked() {
            ask = Some(Ask::New("-A?".into(), false));
        }
        if ui.button(i.tr("New device…")).clicked() {
            ask = Some(Ask::NewDevice);
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.plc_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Plc);
    let c = state.completion();
    let doc = &state.session().expect("checked above").doc;
    let nav = &state.plc_nav;
    let find = nav.find.to_lowercase();
    let name = |id: ObjectId| {
        doc.get(id)
            .map(|o| seized_core::device_tag::shown(doc, o, &c))
            .unwrap_or_default()
    };
    // A function's row: select, double-click goes to it, the pop-up menu (PLC-015).
    let row = |ui: &mut egui::Ui, id: ObjectId, text: String, ask: &mut Option<Ask>| {
        let Some(o) = doc.get(id) else {
            return;
        };
        let placed = seized_core::function::Function(o).is_placed(doc);
        let on = nav.selected.contains(&id);
        let r = ui.selectable_label(on, text);
        if r.clicked() {
            *ask = Some(Ask::Select(id, ui.input(|inp| inp.modifiers.command)));
        }
        if r.double_clicked() && placed {
            *ask = Some(Ask::GoTo(id));
        }
        let these = if on { nav.selected.clone() } else { vec![id] };
        r.context_menu(|ui| {
            if ui.button(i.tr("New…")).clicked() {
                *ask = Some(Ask::New(name(id), false));
                ui.close();
            }
            if ui.button(i.tr("New functions…")).clicked() {
                *ask = Some(Ask::New(name(id), true));
                ui.close();
            }
            if ui
                .add_enabled(!placed, egui::Button::new(i.tr("Place")))
                .clicked()
            {
                *ask = Some(Ask::Place(these.clone()));
                ui.close();
            }
            if let Some(c) = crate::nav_commands::menu(
                ui,
                &i,
                &these,
                crate::nav_commands::Rows::Functions,
                Some(&nav.mode),
            ) {
                *ask = Some(Ask::Common(c));
            }
            if ui.button(i.tr("Assign to selected components")).clicked() {
                *ask = Some(Ask::AssignToSelection(these.clone()));
                ui.close();
            }
            if placed && ui.button(i.tr("Use existing PLC points…")).clicked() {
                *ask = Some(Ask::Reuse);
                ui.close();
            }
            if ui.button(i.tr("Move PLC inputs/outputs…")).clicked() {
                *ask = Some(Ask::MoveIo(these.clone()));
                ui.close();
            }
            if placed && ui.button(i.tr("Go to (graphic)")).clicked() {
                *ask = Some(Ask::GoTo(id));
                ui.close();
            }
            if ui.button(i.tr("Properties")).clicked() {
                *ask = Some(Ask::Properties(these.clone()));
                ui.close();
            }
            if ui.button(i.tr("Properties (global)")).clicked() {
                *ask = Some(Ask::PropertiesGlobal(id));
                ui.close();
            }
            if ui.button(i.tr("Delete")).clicked() {
                *ask = Some(Ask::Delete(these.clone()));
                ui.close();
            }
        });
    };
    let mut list_out = None;
    if nav.mode.list {
        let ids: Vec<ObjectId> = pv::list(doc, &c)
            .into_iter()
            .filter(|id| {
                doc.get(*id).is_some_and(|o| {
                    let text = format!("{} {}", name(*id), pv::label(doc, o));
                    (find.is_empty() || text.to_lowercase().contains(&find))
                        && state.nav_passes(crate::filter_ui::NavList::Plc, o)
                        && nav.mode.shows(*id)
                })
            })
            .collect();
        let settings = seized_core::path_text::Settings::from_settings(&state.settings);
        let own = |id: ObjectId, col: usize| {
            let Some(o) = doc.get(id) else {
                return String::new();
            };
            match col {
                0 => format!("{} {}", name(id), pv::label(doc, o)),
                1 => seized_core::path_text::automatic(doc, o, &settings)
                    .map(seized_core::path_text::single_line)
                    .and_then(|v| match v {
                        seized_core::value::Value::MlText(m) => {
                            m.get(&state.lang, &state.lang).map(str::to_string)
                        }
                        seized_core::value::Value::Text(t) => Some(t),
                        _ => None,
                    })
                    .unwrap_or_default(),
                2 => o.text(plc::ADDRESS_KEY).to_string(),
                _ => o.text(plc::SYMBOLIC_ADDRESS_KEY).to_string(),
            }
        };
        list_out = Some(
            LIST.show(state, ui, &i, &nav.mode, &ids, own, |ui, id, text| {
                row(ui, id, text, &mut ask);
            }),
        );
    } else {
        egui::ScrollArea::vertical()
            .id_salt("plc_nav")
            .show(ui, |ui| {
                let mut nodes = pv::tree(doc, &c, nav.view);
                if state.nav_filtered(crate::filter_ui::NavList::Plc) {
                    prune(&mut nodes, &|id| {
                        doc.get(id)
                            .is_some_and(|o| state.nav_passes(crate::filter_ui::NavList::Plc, o))
                    });
                }
                if nodes.is_empty() {
                    ui.weak(i.tr("No PLC functions"));
                }
                // The path of the node being drawn: configuration project and station names
                // for a rack's Edit rack.
                fn draw(
                    ui: &mut egui::Ui,
                    n: &Node,
                    path: &[String],
                    find: &str,
                    i: &I18n,
                    ask: &mut Option<Ask>,
                    row: &Row<'_>,
                ) {
                    if !matches(n, find) {
                        return;
                    }
                    if let Level::Function(id) = n.level {
                        row(ui, id, n.label.clone(), ask);
                        return;
                    }
                    let mut here = path.to_vec();
                    here.push(n.label.clone());
                    let r = egui::CollapsingHeader::new(&n.label)
                        .id_salt(("plc", &here))
                        .default_open(!find.is_empty())
                        .show(ui, |ui| {
                            for c in &n.children {
                                draw(ui, c, &here, find, i, ask, row);
                            }
                        });
                    if n.level == Level::Rack && path.len() >= 2 {
                        let unnamed = |s: &str| {
                            if s.starts_with('(') {
                                String::new()
                            } else {
                                s.to_string()
                            }
                        };
                        let (project, station) = (unnamed(&path[0]), unnamed(&path[1]));
                        let rack = unnamed(&n.label);
                        r.header_response.context_menu(|ui| {
                            if ui.button(i.tr("Edit rack…")).clicked() {
                                *ask = Some(Ask::EditRack(project, station, rack));
                                ui.close();
                            }
                        });
                    }
                }
                for n in &nodes {
                    draw(ui, n, &[], &find, &i, &mut ask, &row);
                }
            });
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.plc_nav.mode);
    }
    match ask {
        Some(Ask::Select(id, add)) => {
            let nav = &mut state.plc_nav;
            if !add {
                nav.selected.clear();
            }
            if let Some(k) = nav.selected.iter().position(|x| *x == id) {
                nav.selected.remove(k);
            } else {
                nav.selected.push(id);
            }
        }
        Some(Ask::NewDevice) => match state.new_device_dialog(Vec::new()) {
            Ok(d) => state.dialog = Some(crate::state::Dialog::NewDevice(Box::new(d))),
            Err(e) => state.status = e,
        },
        Some(Ask::New(full_dt, several)) => {
            // PLC-012: a new unplaced PLC function; the definition is chosen in the dialog.
            state.dialog = Some(Dialog::GenerateFunctions(
                crate::device_nav::GenerateDialog {
                    full_dt,
                    definition: plc::BOX_DEFINITION.into(),
                    points: 1,
                    several,
                    ..Default::default()
                },
            ));
        }
        Some(Ask::Place(ids)) => place(state, ids),
        Some(Ask::Common(c)) => crate::nav_commands::run(state, c, Some(view)),
        Some(Ask::GoTo(id)) => {
            if let Err(e) = state.go_to_function(id) {
                state.status = e;
            }
        }
        Some(Ask::Properties(ids)) => {
            if let Err(e) = state.edit_properties(ids) {
                state.status = e;
            }
        }
        Some(Ask::PropertiesGlobal(id)) => state.open_component_global(id),
        Some(Ask::Delete(ids)) => state.dialog = Some(Dialog::ConfirmDeleteFunctions { ids }),
        Some(Ask::AssignToSelection(ids)) => match state.assign_to_selection(&ids) {
            Ok(n) => state.status = format!("{n} {}", state.i18n.tr("functions assigned")),
            Err(e) => state.status = e,
        },
        Some(Ask::Reuse) => match state.reuse_dialog() {
            Ok(d) => state.dialog = Some(Dialog::PlcReuse(d)),
            Err(e) => state.status = e,
        },
        Some(Ask::MoveIo(ids)) => match state.move_io_dialog(&ids) {
            Ok(d) => state.dialog = Some(Dialog::PlcMoveIo(d)),
            Err(e) => state.status = e,
        },
        Some(Ask::EditRack(project, station, rack)) => {
            state.dialog = Some(Dialog::EditRack(
                state.edit_rack_dialog(&project, &station, &rack),
            ));
        }
        None => {}
    }
}

/// Place (PLC-012): an unplaced box is drawn as a rectangle, unplaced points are placed with
/// symbols through the Place device options.
fn place(state: &mut AppState, ids: Vec<ObjectId>) {
    if state.open_pages().is_empty() {
        state.status = state
            .i18n
            .tr("Open a page to place functions on")
            .to_string();
        return;
    }
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let unplaced: Vec<ObjectId> = ids
        .into_iter()
        .filter(|id| {
            doc.get(*id)
                .is_some_and(|o| !seized_core::function::Function(o).is_placed(doc))
        })
        .collect();
    if let Some(b) = unplaced
        .iter()
        .copied()
        .find(|id| doc.get(*id).is_some_and(plc::is_box))
    {
        state.start_tool(crate::tools::Tool::PlaceBox {
            kind: crate::tools::BoxKind::Plc,
            first: None,
            existing: Some(b),
        });
        return;
    }
    if unplaced.is_empty() {
        return;
    }
    state.dialog = Some(Dialog::PlaceDevice(state.place_device_dialog(unplaced)));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::tools::BoxKind;
    use seized_core::command::Change;
    use seized_core::value::Value;
    use seized_geom::{Shape, pt};

    fn rect(x: f64) -> Shape {
        Shape::Rectangle {
            corner: pt(x, 140.0),
            width: 40.0,
            height: 40.0,
            angle: 0.0,
        }
    }

    #[test]
    fn edit_rack_reorders_and_numbers_positions() {
        // PLC-034 acceptance: reordering cards, then numbering with start 1 and increment 1
        // gives positions 1, 2, 3.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicSingleLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let mut cards = Vec::new();
        for (k, x) in [40.0, 100.0, 160.0].into_iter().enumerate() {
            s.insert_box(page, BoxKind::Plc, rect(x)).unwrap();
            s.dialog = None;
            let doc = &s.session().unwrap().doc;
            let id = doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| plc::is_box(o))
                .map(|o| o.id)
                .max()
                .unwrap();
            let changes = vec![
                Change::set(id, plc::ON_RACK_KEY, Value::Text("0".into())),
                Change::set(id, plc::POSITION_KEY, Value::Text((5 - k).to_string())),
                Change::set(id, seized_core::function::MAIN_KEY, Value::Bool(true)),
            ];
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit("rack", changes)
                .unwrap();
            cards.push(id);
        }
        let mut d = s.edit_rack_dialog("", "", "0");
        let order: Vec<ObjectId> = d.rows.iter().map(|r| r.card).collect();
        assert_eq!(order, vec![cards[2], cards[1], cards[0]], "by position");
        d.shift(0, 1);
        d.number();
        let positions: Vec<&str> = d.rows.iter().map(|r| r.position.as_str()).collect();
        assert_eq!(positions, ["1", "2", "3"]);
        d.rows[0].name = "DI 16".into();
        s.apply_edit_rack(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(cards[1]).unwrap().text(plc::POSITION_KEY), "1");
        assert_eq!(doc.get(cards[1]).unwrap().text(CARD_NAME_KEY), "DI 16");
        assert_eq!(doc.get(cards[0]).unwrap().text(plc::POSITION_KEY), "3");
        // The rack view follows.
        let view = pv::tree(doc, &s.completion(), View::Rack);
        let rack = &view[0].children[0].children[0];
        let listed: Vec<ObjectId> = rack.children.iter().filter_map(|n| n.card).collect();
        assert_eq!(listed, vec![cards[1], cards[2], cards[0]]);
    }

    #[test]
    fn an_unplaced_box_is_placed_as_a_rectangle() {
        // PLC-012: New in the navigator gives an unplaced box; Place draws it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        s.insert_box(page, BoxKind::Plc, rect(40.0)).unwrap();
        s.dialog = None;
        let b = {
            let doc = &s.session().unwrap().doc;
            doc.of_class(seized_core::function::CLASS)
                .find(|o| plc::is_box(o))
                .unwrap()
                .id
        };
        s.delete_placements(&[b]).unwrap();
        let unplaced = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            !seized_core::function::Function(doc.get(b).unwrap()).is_placed(doc)
        };
        assert!(unplaced(&s));
        place(&mut s, vec![b]);
        assert!(matches!(
            s.tools.active,
            crate::tools::Tool::PlaceBox {
                existing: Some(_),
                ..
            }
        ));
        s.place_existing_box(page, b, rect(120.0)).unwrap();
        assert!(!unplaced(&s));
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            seized_core::graphics::shape_of(doc.get(b).unwrap()),
            Some(&rect(120.0))
        );
    }
}

#[cfg(test)]
mod reuse_tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::pt;

    const DI: &str = "electrical_engineering/plc_bus/plc_connection_point/plc_connection_point_i_o_1_connection_point/plc_connection_point_di";

    /// Three DI points placed at x = 120, 40, 80 and three unplaced DIs of card A9 with
    /// designations 1–3 and addresses I0.0–I0.2.
    fn setup(s: &mut AppState, dir: &std::path::Path) -> (Vec<ObjectId>, Vec<ObjectId>) {
        s.create_project(dir, "P").unwrap();
        let page = s
            .create_page(
                "1",
                seized_core::page::PageType::SchematicMultiLine,
                "",
                "A1",
                "",
            )
            .unwrap();
        let placed: Vec<ObjectId> = [120.0, 40.0, 80.0]
            .into_iter()
            .map(|x| {
                s.place_symbol(page, pt(x, 160.0), "IEC_Symbol", 35, VariantName::A)
                    .unwrap()
            })
            .collect();
        s.dialog = None;
        let root = s.project.as_ref().unwrap().root;
        let mut unplaced = Vec::new();
        let mut changes = Vec::new();
        for k in 0..3 {
            let mut o = seized_core::object::Object::new(seized_core::function::CLASS);
            o.parent = Some(root);
            o.props.insert_raw(
                seized_core::function::DEFINITION_KEY,
                0,
                Value::Text(DI.into()),
            );
            o.props
                .insert_raw("device_identifier", 0, Value::Text("A9".into()));
            o.props.insert_raw(
                seized_core::symbol::POINT_DESIGNATION,
                k + 1,
                Value::Text((k + 1).to_string()),
            );
            o.props
                .insert_raw(plc::ADDRESS_KEY, 0, Value::Text(format!("I0.{k}")));
            unplaced.push(o.id);
            changes.push(Change::Insert(o));
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit("unplaced", changes)
            .unwrap();
        (placed, unplaced)
    }

    /// The function placed at `x` on the page now: its address.
    fn address_at(s: &AppState, x: f64) -> String {
        let doc = &s.session().unwrap().doc;
        doc.of_class(seized_core::function::CLASS)
            .find(|o| {
                seized_core::function::Function(o).is_placed(doc)
                    && seized_core::component::insertion_point(o)
                        .is_some_and(|p| (p.x - x).abs() < 1e-6)
            })
            .map(|o| o.text(plc::ADDRESS_KEY).to_string())
            .unwrap_or_default()
    }

    #[test]
    fn three_unplaced_points_are_used_for_three_placed_ones() {
        // PLC-026 acceptance: matching categories transfer designations and addresses.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (placed, unplaced) = setup(&mut s, tmp.path());
        s.element_selection.ids = placed.iter().copied().collect();
        let mut d = s.reuse_dialog().unwrap();
        // "To" in graphical order: x = 40, 80, 120.
        assert_eq!(d.to, vec![placed[1], placed[2], placed[0]]);
        d.picked = unplaced.clone();
        d.add_picked();
        assert!(d.from.iter().all(Option::is_some));
        // Moving an entry swaps it with its neighbour.
        d.selected = Some(0);
        d.shift(1);
        assert_eq!(d.from[1], Some(unplaced[0]));
        s.apply_reuse(&d.pairs()).unwrap();
        assert_eq!(address_at(&s, 40.0), "I0.1");
        assert_eq!(address_at(&s, 80.0), "I0.0");
        assert_eq!(address_at(&s, 120.0), "I0.2");
        let doc = &s.session().unwrap().doc;
        assert!(
            unplaced
                .iter()
                .all(|id| seized_core::function::Function(doc.get(*id).unwrap()).is_placed(doc)),
            "the unplaced points took the placements"
        );
    }

    #[test]
    fn functions_assigned_to_a_selection_follow_graphical_order() {
        // PLC-016 acceptance (with unplaced functions: function templates come with parts):
        // three framed targets are mapped in navigator order.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (placed, unplaced) = setup(&mut s, tmp.path());
        s.element_selection.ids = placed.iter().copied().collect();
        assert_eq!(s.assign_to_selection(&unplaced).unwrap(), 3);
        assert_eq!(address_at(&s, 40.0), "I0.0");
        assert_eq!(address_at(&s, 80.0), "I0.1");
        assert_eq!(address_at(&s, 120.0), "I0.2");
    }

    #[test]
    fn the_move_dialog_moves_data_to_free_points_only() {
        // PLC-028 in the dialog: rows stay, the data moves.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let (_, unplaced) = setup(&mut s, tmp.path());
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit(
                "data",
                vec![Change::set(
                    unplaced[0],
                    plc::SYMBOLIC_ADDRESS_KEY,
                    Value::Text("Pump_on".into()),
                )],
            )
            .unwrap();
        let mut d = s.move_io_dialog(&[unplaced[0]]).unwrap();
        assert_eq!(d.rows.len(), 3);
        let doc = &s.session().unwrap().doc;
        let c = s.completion();
        let row = |d: &MoveIoDialog, id| d.rows.iter().position(|x| *x == id).unwrap();
        d.selected = Some(row(&d, unplaced[0]));
        let target = row(&d, unplaced[2]);
        d.move_to(doc, &c, target).unwrap();
        s.apply_move_io(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(unplaced[2])
                .unwrap()
                .text(plc::SYMBOLIC_ADDRESS_KEY),
            "Pump_on"
        );
        assert_eq!(
            doc.get(unplaced[0])
                .unwrap()
                .text(plc::SYMBOLIC_ADDRESS_KEY),
            ""
        );
        assert_eq!(doc.get(unplaced[2]).unwrap().text(plc::ADDRESS_KEY), "I0.2");
    }
}
