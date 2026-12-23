//! Plugs and pins in the app (T4.19, ADR-0056; spec TRM-037…045): the Pin and Plug
//! definition tabs, the plugs navigator and the Edit plug dialog.

use eframe::egui;
use seized_core::function::Function;
use seized_core::object::{Object, ObjectId};
use seized_core::plug::{self as p, PinEnd, PinJumper, Plug};
use seized_core::strip_edit::{self as se, Sort};
use seized_core::terminal as t;
use seized_core::value::Value;

use crate::component_ui::ComponentDialog;
use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
use crate::terminal_ui::{checkbox, get, set, text};

/// The Pin tab (TRM-042): designation, end assignment and saddle jumper.
pub fn pin_tab(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    egui::Grid::new("pin_tab").num_columns(2).show(ui, |ui| {
        text(ui, i, d, t::DESIGNATION_KEY, "Designation");
        ui.end_row();
        let l = ui.label(i.tr("Assignment to male / female pin end"));
        let mut v: i64 = get(d, p::END_KEY).parse().unwrap_or(0);
        let before = v;
        let names = ["Automatic", "Male pin end", "Female pin end"];
        egui::ComboBox::from_id_salt("pin_end")
            .selected_text(i.tr(names.get(v as usize).copied().unwrap_or("Automatic")))
            .show_ui(ui, |ui| {
                for (k, n) in names.iter().enumerate() {
                    ui.selectable_value(&mut v, k as i64, i.tr(n));
                }
            })
            .response
            .labelled_by(l.id);
        if v != before {
            set(d, p::END_KEY, v.to_string());
        }
        ui.end_row();
        let l = ui.label(i.tr("Saddle jumper"));
        let mut v: i64 = get(d, p::JUMPER_KEY).parse().unwrap_or(0);
        let before = v;
        let shown = PinJumper::ALL
            .iter()
            .find(|j| j.code() == v)
            .map_or("None", |j| j.label());
        egui::ComboBox::from_id_salt("pin_jumper")
            .selected_text(i.tr(shown))
            .show_ui(ui, |ui| {
                for j in PinJumper::ALL {
                    ui.selectable_value(&mut v, j.code(), i.tr(j.label()));
                }
            })
            .response
            .labelled_by(l.id);
        if v != before {
            set(d, p::JUMPER_KEY, v.to_string());
        }
        ui.end_row();
    });
}

/// The Plug definition tab (TRM-041): its output suppression.
pub fn plug_tab(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    for (key, label) in [
        (p::NO_DIAGRAM_KEY, "No output to plug diagram"),
        (
            p::NO_CONNECTION_DIAGRAM_KEY,
            "No output to pin connection diagram",
        ),
        (p::NO_OVERVIEW_KEY, "No output to plug overview"),
    ] {
        checkbox(ui, i, d, key, label, false);
    }
}

/// The plugs navigator's state (TRM-043).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PlugNav {
    pub selected: Vec<ObjectId>,
    pub mode: crate::nav_commands::ListMode,
    pub find: String,
}

/// The Edit plug dialog (TRM-044, TRM-045).
#[derive(Debug, Clone, PartialEq)]
pub struct PlugEditor {
    pub plug: String,
    pub designations: std::collections::BTreeMap<ObjectId, String>,
    pub selected: Vec<ObjectId>,
    pub numbering: Option<crate::terminal_numbering_ui::NumberDialog>,
    /// TRM-044 Customize row: the height of every row; 0 follows the font.
    pub row_height: f32,
    /// The name typed for New, Copy and Import of a column scheme.
    pub scheme_name: String,
    pub error: Option<String>,
}

/// The user setting holding the Edit plug dialog's optional columns (TRM-044).
pub const COLUMNS_SETTING: &str = "user.plug_editor.columns";

/// The user setting naming the column scheme last chosen (TRM-044).
pub const COLUMN_SCHEME_SETTING: &str = "user.plug_editor.column_scheme";

/// The scheme group of the Edit plug dialog's column schemes (TRM-044): each scheme holds
/// the optional columns under [`COLUMNS_SETTING`]'s format.
pub const COLUMN_SCHEME_GROUP: &str = "plug_editor_columns";
const COLUMN_SCHEME_KEY: &str = "columns";

/// The column schemes: the shipped Default shows no optional column.
pub fn default_column_schemes() -> seized_core::scheme::SchemeSet {
    seized_core::scheme::SchemeSet::new(
        COLUMN_SCHEME_GROUP,
        std::collections::BTreeMap::from([(
            COLUMN_SCHEME_KEY.to_string(),
            Value::Text(String::new()),
        )]),
    )
}

/// An optional column of the Edit plug dialog (TRM-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlugColumn {
    /// The function texts of the targets at connection point n (1: female, 2: male).
    TargetText(usize),
    /// The targets' placements (page and column) at connection point n.
    TargetPlacement(usize),
    BlockProperty(u8),
}

impl PlugColumn {
    pub fn all() -> Vec<PlugColumn> {
        [
            PlugColumn::TargetText(1),
            PlugColumn::TargetText(2),
            PlugColumn::TargetPlacement(1),
            PlugColumn::TargetPlacement(2),
        ]
        .into_iter()
        .chain((1..=10).map(PlugColumn::BlockProperty))
        .collect()
    }

    pub fn key(self) -> String {
        match self {
            PlugColumn::TargetText(n) => format!("target_text_{n}"),
            PlugColumn::TargetPlacement(n) => format!("target_placement_{n}"),
            PlugColumn::BlockProperty(n) => format!("block_property_{n}"),
        }
    }

    pub fn label(self) -> String {
        let end = |n: usize| {
            if n == 1 {
                "female pin end"
            } else {
                "male pin end"
            }
        };
        match self {
            PlugColumn::TargetText(n) => format!("Function text of target ({})", end(n)),
            PlugColumn::TargetPlacement(n) => format!("Placement of target ({})", end(n)),
            PlugColumn::BlockProperty(n) => format!("Block property {n}"),
        }
    }
}

/// The cells of [`AppState::pin_row`] belonging to the male end: its target and cable. A
/// combined pin shows them on its second row (TRM-044).
const MALE_CELLS: [usize; 2] = [2, 4];

/// What the Connection column draws in one row (TRM-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConnectionPart {
    /// A male or female pin: its one end.
    Single(PinEnd),
    /// The first row of a combined pin: its female end, joined downwards.
    CombinedFemale,
    /// The second row: its male end, joined upwards.
    CombinedMale,
}

/// The Connection column (TRM-044): which side the female and male ends are on; a combined
/// pin's two rows are joined by a line, a plug symbol marks each end (female: open
/// half-circle, male: filled bar).
fn connection_graphic(ui: &mut egui::Ui, i: &I18n, part: ConnectionPart) {
    let size = egui::vec2(48.0, ui.spacing().interact_size.y);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::hover());
    let stroke = egui::Stroke::new(1.5, ui.visuals().text_color());
    let painter = ui.painter();
    let mid = rect.center().y;
    let x = rect.left() + 10.0;
    let end = |female: bool| {
        let c = egui::pos2(rect.right() - 12.0, mid);
        if female {
            painter.circle_stroke(c, 5.0, stroke);
        } else {
            painter.rect_filled(
                egui::Rect::from_center_size(c, egui::vec2(10.0, 4.0)),
                1.0,
                stroke.color,
            );
        }
        painter.line_segment([egui::pos2(x, mid), egui::pos2(c.x - 6.0, mid)], stroke);
    };
    let tip = match part {
        ConnectionPart::Single(PinEnd::Male) => {
            end(false);
            "Male pin end"
        }
        ConnectionPart::Single(_) => {
            end(true);
            "Female pin end"
        }
        ConnectionPart::CombinedFemale => {
            end(true);
            // Down into the next row, through the grid's spacing.
            painter.line_segment(
                [
                    egui::pos2(x, mid),
                    egui::pos2(x, rect.bottom() + ui.spacing().item_spacing.y),
                ],
                stroke,
            );
            "Female pin end"
        }
        ConnectionPart::CombinedMale => {
            end(false);
            painter.line_segment([egui::pos2(x, rect.top()), egui::pos2(x, mid)], stroke);
            "Male pin end"
        }
    };
    r.on_hover_text(i.tr(tip));
}

impl AppState {
    /// The column scheme last chosen (TRM-044); Default when it is gone.
    pub fn plug_column_scheme(&self) -> String {
        let name = self.settings.text(COLUMN_SCHEME_SETTING);
        if self.plug_column_schemes.get(&name).is_some() {
            name.to_string()
        } else {
            seized_core::scheme::DEFAULT_SCHEME.to_string()
        }
    }

    /// Shows the columns of scheme `name` (TRM-044).
    pub fn use_plug_column_scheme(&mut self, name: &str) -> Result<(), String> {
        let columns = self
            .plug_column_schemes
            .get(name)
            .ok_or_else(|| format!("no scheme named {name}"))?
            .values
            .get(COLUMN_SCHEME_KEY)
            .and_then(Value::as_text)
            .unwrap_or("")
            .to_string();
        self.set_setting(COLUMN_SCHEME_SETTING, Value::Text(name.to_string()))?;
        self.set_setting(COLUMNS_SETTING, Value::Text(columns))
    }

    /// A scheme toolbar command on the column schemes (TRM-044, UI-041): New and Save store
    /// the columns shown; choosing a scheme shows its columns.
    pub fn run_plug_column_scheme(
        &mut self,
        cmd: crate::widgets::SchemeCmd,
        name: &mut String,
        i: &I18n,
    ) -> Result<(), String> {
        let current = std::collections::BTreeMap::from([(
            COLUMN_SCHEME_KEY.to_string(),
            Value::Text(self.settings.text(COLUMNS_SETTING).to_string()),
        )]);
        let selected = self.plug_column_scheme();
        let config_root = self.config.root.clone();
        let out = crate::widgets::run_scheme_cmd(
            cmd,
            crate::widgets::SchemeTarget {
                set: &mut self.plug_column_schemes,
                selected: &selected,
                origin: seized_core::scheme::SchemeOrigin::User,
                config_root: &config_root,
            },
            name,
            || current,
            i,
        )?;
        if out.changed {
            self.save_user_schemes(&self.plug_column_schemes)?;
        }
        if let Some(n) = out.selected {
            self.use_plug_column_scheme(&n)?;
        }
        if let Some(m) = out.status {
            self.status = m;
        }
        Ok(())
    }

    /// The optional columns the user shows (TRM-044).
    pub fn plug_columns(&self) -> Vec<PlugColumn> {
        let keys = self.settings.text(COLUMNS_SETTING);
        PlugColumn::all()
            .into_iter()
            .filter(|c| keys.split(',').any(|k| k.trim() == c.key()))
            .collect()
    }

    /// The text of optional column `c` for pin `o`.
    fn plug_cell(&self, o: &Object, c: PlugColumn) -> String {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return String::new();
        };
        let targets = |point: usize| -> Vec<&Object> {
            let end = seized_core::connection::End {
                function: o.id,
                point,
            };
            seized_core::connection::connections(doc)
                .filter_map(|x| {
                    let other = if x.source() == Some(end) {
                        x.target()
                    } else if x.target() == Some(end) {
                        x.source()
                    } else {
                        None
                    }?;
                    doc.get(other.function)
                })
                .collect()
        };
        match c {
            PlugColumn::TargetText(n) => targets(n)
                .into_iter()
                .filter_map(|g| match g.get(seized_core::function::FUNCTION_TEXT_KEY) {
                    Some(Value::MlText(m)) => m.get(&self.lang, &self.lang).map(str::to_string),
                    Some(v) => v.as_text().map(str::to_string),
                    None => None,
                })
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
            PlugColumn::TargetPlacement(n) => targets(n)
                .into_iter()
                .map(|g| {
                    seized_core::xref::location(
                        doc,
                        g,
                        None,
                        &self.page_structure,
                        &seized_core::xref::Format::default(),
                    )
                })
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join(", "),
            PlugColumn::BlockProperty(n) => self
                .derived()
                .and_then(|ctx| {
                    seized_core::derived::value(
                        &ctx,
                        o,
                        seized_core::block_format::VALUE_KEY,
                        u16::from(n),
                    )
                    .map(|v| v.display(&ctx.display))
                })
                .unwrap_or_default(),
        }
    }

    /// Moves `pins` to the other end (TRM-044): male pins become female and the reverse;
    /// combined pins stay.
    pub fn move_pins_between_ends(&mut self, pins: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<_> = pins
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter_map(|o| {
                let to = match p::end(o) {
                    PinEnd::Male => PinEnd::Female,
                    PinEnd::Female => PinEnd::Male,
                    PinEnd::Combined => return None,
                };
                Some(seized_core::command::Change::set(
                    o.id,
                    p::END_KEY,
                    Value::Int(to.assignment()),
                ))
            })
            .collect();
        if changes.is_empty() {
            return Err("Select male or female pins".into());
        }
        let label = self.i18n.tr("Move to the other pin end").to_string();
        let proj = self.project.as_mut().ok_or("no project is open")?;
        proj.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }
}

impl AppState {
    /// The pins selected in the editor, else in the plugs navigator.
    pub fn selected_pins(&self) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let pick = |ids: &mut dyn Iterator<Item = &ObjectId>| {
            ids.filter(|id| s.doc.get(**id).is_some_and(p::is_pin))
                .copied()
                .collect::<Vec<_>>()
        };
        [
            pick(&mut self.element_selection.ids.iter()),
            pick(&mut self.plug_nav.selected.iter()),
        ]
        .into_iter()
        .find(|v| !v.is_empty())
        .unwrap_or_default()
    }

    fn plug_named(&self, key: &str) -> Option<Plug> {
        let doc = &self.session()?.doc;
        p::plugs(doc, &self.completion())
            .into_iter()
            .find(|x| x.key == key)
    }

    /// The Edit plug dialog of `id`'s plug (a pin or plug definition), else of the first
    /// selected pin's.
    pub fn plug_editor_for(&self, id: Option<ObjectId>) -> Result<PlugEditor, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let id = id
            .or_else(|| self.selected_pins().first().copied())
            .ok_or("Select a pin or a plug")?;
        let plug = p::plug_of(doc, id, &self.completion()).ok_or("Select a pin or a plug")?;
        Ok(PlugEditor {
            selected: self
                .selected_pins()
                .into_iter()
                .filter(|x| plug.pins.contains(x))
                .collect(),
            plug: plug.key,
            designations: Default::default(),
            numbering: None,
            row_height: 0.0,
            scheme_name: String::new(),
            error: None,
        })
    }

    /// Writes the dialog's edited pin designations.
    pub fn apply_plug_editor(&mut self, d: &mut PlugEditor) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<_> = d
            .designations
            .iter()
            .filter(|(id, v)| {
                doc.get(**id)
                    .is_some_and(|o| t::designation(o) != v.as_str())
            })
            .map(|(id, v)| {
                seized_core::command::Change::set(*id, t::DESIGNATION_KEY, Value::Text(v.clone()))
            })
            .collect();
        if changes.iter().any(|c| {
            matches!(c, seized_core::command::Change::SetProp { value: Some(Value::Text(v)), .. }
                if v.trim().is_empty())
        }) {
            return Err("A pin needs a designation".into());
        }
        d.designations.clear();
        self.commit_connections("Edit plug", changes)
    }

    /// Sorts plug `key` (TRM-044): delete sorting, numeric, alphanumeric, by position.
    pub fn sort_plug(&mut self, key: &str, how: Sort) -> Result<(), String> {
        let plug = self.plug_named(key).ok_or("The plug no longer exists")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = se::sort(
            doc,
            &plug.as_strip(),
            how,
            &self.completion(),
            &self.page_structure,
        );
        self.commit_connections("Sort plug", changes)
    }

    /// Moves the selected pins `by` rows (TRM-045).
    pub fn move_pins(&mut self, key: &str, selected: &[ObjectId], by: i64) -> Result<(), String> {
        let plug = self.plug_named(key).ok_or("The plug no longer exists")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = se::move_rows(doc, &plug.as_strip(), selected, by, &self.completion());
        self.commit_connections("Move pins", changes)
    }

    /// The pins' cell texts of the Edit plug dialog: designation, end, the targets at the
    /// female (1) and male (2) points, definition, placement, potential type, counterpart.
    fn pin_row(&self, o: &Object) -> [String; 9] {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return Default::default();
        };
        let targets = self.point_targets(o.id);
        let at = |k: usize| {
            targets
                .get(k)
                .map(|v| {
                    v.iter()
                        .map(|(s, _)| s.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
        };
        let f = Function(o);
        let placement = o
            .parent
            .and_then(|x| doc.get(x))
            .filter(|x| x.class == seized_core::props::class::PAGE)
            .map(|x| seized_core::page::PageRef(x).name().to_string())
            .unwrap_or_default();
        let mut kinds: Vec<_> = f.logic().iter().map(|l| l.potential).collect();
        kinds.dedup();
        let potential = match kinds.as_slice() {
            [one] => format!("{one:?}"),
            _ => "Undefined".into(),
        };
        // The pair partner as DT:designation (TRM-037).
        let c = self.completion();
        let counterpart = p::counterpart(doc, o.id, &c)
            .and_then(|x| doc.get(x))
            .map(|x| {
                format!(
                    "{}:{}",
                    seized_core::device_tag::shown(doc, x, &c),
                    t::designation(x)
                )
            })
            .unwrap_or_default();
        // TRM-044: the cable at each end's point.
        let cable = |point: usize| {
            se::connections_at(doc, o, None)
                .iter()
                .filter(|k| {
                    [k.source(), k.target()]
                        .into_iter()
                        .flatten()
                        .any(|e| e.function == o.id && e.point == point)
                })
                .find(|k| {
                    !k.0.text(seized_core::identifier::Block::Device.key())
                        .is_empty()
                })
                .map(|k| {
                    seized_core::device_tag::full(
                        &seized_core::device_tag::blocks_of(k.0),
                        &self.completion().syntax,
                    )
                })
                .unwrap_or_default()
        };
        [
            p::end(o).label().to_string(),
            at(0),
            at(1),
            cable(1),
            cable(2),
            f.definition()
                .map(|x| x.name().to_string())
                .unwrap_or_default(),
            placement,
            potential,
            counterpart,
        ]
    }
}

/// A pin dragged in the Edit plug dialog.
#[derive(Debug, Clone, Copy)]
struct DraggedPin(ObjectId);

/// A toolbar command of the Edit plug dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Command {
    Move(i64),
    /// A pin dragged to a row.
    MoveTo(ObjectId, usize),
    Sort(Sort),
    Number,
    GoTo,
    /// Selected pins to the other end (TRM-044).
    OtherEnd,
}

/// The sorts of pins (TRM-044).
const PIN_SORTS: [(Sort, &str); 5] = [
    (Sort::Delete, "Delete sorting"),
    (Sort::Numeric, "Numeric"),
    (Sort::Alphanumeric, "Alphanumeric"),
    (Sort::PageBased, "By position"),
    (Sort::ByCables, "By external cables"),
];

/// The Edit plug dialog; true when it closes.
pub fn editor_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PlugEditor) -> bool {
    ui.set_width((ui.ctx().content_rect().width() - 120.0).clamp(480.0, 1200.0));
    if let Some(n) = &mut d.numbering {
        if crate::terminal_numbering_ui::number_ui(state, ui, i, n) {
            d.numbering = None;
            d.designations.clear();
        }
        return false;
    }
    let Some(plug) = state.plug_named(&d.plug) else {
        ui.weak(i.tr("The plug no longer exists"));
        return crate::app::ok_cancel(ui, i, "OK").is_some();
    };
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let mut ask = None;
    let shown_columns = state.plug_columns();
    let mut scheme_cmd = None;
    let mut new_columns: Option<Vec<PlugColumn>> = None;
    ui.horizontal_wrapped(|ui| {
        let any = !d.selected.is_empty();
        if ui.add_enabled(any, egui::Button::new(i.tr("Up"))).clicked() {
            ask = Some(Command::Move(-1));
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Down")))
            .clicked()
        {
            ask = Some(Command::Move(1));
        }
        ui.menu_button(i.tr("Sort"), |ui| {
            for (how, label) in PIN_SORTS {
                if ui.button(i.tr(label)).clicked() {
                    ask = Some(Command::Sort(how));
                    ui.close();
                }
            }
        });
        if ui.button(i.tr("Number pins…")).clicked() {
            ask = Some(Command::Number);
        }
        let placed = d
            .selected
            .first()
            .and_then(|x| doc.get(*x))
            .is_some_and(|o| Function(o).is_placed(doc));
        if ui
            .add_enabled(placed, egui::Button::new(i.tr("Go to (graphic)")))
            .clicked()
        {
            ask = Some(Command::GoTo);
        }
        if ui
            .add_enabled(any, egui::Button::new(i.tr("Move to the other pin end")))
            .clicked()
        {
            ask = Some(Command::OtherEnd);
        }
        let l = ui.label(i.tr("Row height"));
        ui.add(egui::DragValue::new(&mut d.row_height).range(0.0..=80.0))
            .labelled_by(l.id)
            .on_hover_text(i.tr("0 follows the font"));
        // TRM-044: the optional columns, kept per user, and named schemes of them.
        crate::widgets::form_menu_button(ui, i.tr("Columns…"), |ui| {
            scheme_cmd = crate::widgets::scheme_bar(
                ui,
                i,
                "plug_column_schemes",
                &state.plug_column_schemes,
                &state.plug_column_scheme(),
            );
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Name"));
                ui.text_edit_singleline(&mut d.scheme_name)
                    .labelled_by(l.id);
            });
            ui.separator();
            let mut shown = shown_columns.clone();
            let mut changed = false;
            for c in PlugColumn::all() {
                let mut on = shown.contains(&c);
                if ui.checkbox(&mut on, i.tr(&c.label())).changed() {
                    changed = true;
                    if on {
                        shown.push(c);
                    } else {
                        shown.retain(|x| *x != c);
                    }
                }
            }
            if changed {
                new_columns = Some(shown);
            }
        });
    });
    ui.separator();
    if let Some(shown) = new_columns {
        let keys: Vec<String> = shown.iter().map(|c| c.key()).collect();
        if let Err(e) = state.set_setting(COLUMNS_SETTING, Value::Text(keys.join(","))) {
            state.status = e;
        }
    }
    if let Some(cmd) = scheme_cmd {
        d.error = state
            .run_plug_column_scheme(cmd, &mut d.scheme_name, i)
            .err();
    }
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return true;
    };
    let extra = state.plug_columns();
    let headers = [
        "Row",
        "Pin designation",
        "Pin end",
        "Target (female pin end)",
        "Target (male pin end)",
        "Cable (female pin end)",
        "Cable (male pin end)",
        "Function definition",
        "Placement",
        "Potential type of connection points",
        "Counterpart",
    ];
    egui::ScrollArea::both()
        .id_salt("plug_editor")
        .vscroll(crate::multi_user_ui::scrolls(ui))
        .max_height(420.0)
        .show(ui, |ui| {
            egui::Grid::new("plug_rows")
                .num_columns(headers.len() + extra.len())
                .striped(true)
                .min_row_height(d.row_height)
                .show(ui, |ui| {
                    let mut header = egui::Id::NULL;
                    for h in headers {
                        let r = ui.strong(i.tr(h));
                        if h == "Pin designation" {
                            header = r.id;
                        }
                    }
                    ui.strong(i.tr("Connection"));
                    for c in &extra {
                        ui.strong(i.tr(&c.label()));
                    }
                    ui.end_row();
                    for (row, id) in plug.pins.iter().enumerate() {
                        let Some(o) = doc.get(*id) else { continue };
                        let on = d.selected.contains(id);
                        let mut select = |ui: &mut egui::Ui, text: String, name: &str| {
                            let empty = text.is_empty();
                            let r = ui.selectable_label(on, text);
                            if empty {
                                let name = i.tr(name).to_string();
                                r.widget_info(|| {
                                    egui::WidgetInfo::selected(egui::Role::Button, true, on, &name)
                                });
                            }
                            if r.clicked() {
                                let add = ui.input(|inp| inp.modifiers.command);
                                if !add {
                                    d.selected.clear();
                                }
                                if on && add {
                                    d.selected.retain(|x| x != id);
                                } else if !d.selected.contains(id) {
                                    d.selected.push(*id);
                                }
                            }
                            r
                        };
                        // TRM-045: a row dragged by its number onto another moves there; a
                        // thick red line marks where.
                        let r =
                            select(ui, (row + 1).to_string(), "Row").interact(egui::Sense::drag());
                        if r.drag_started() {
                            r.dnd_set_drag_payload(DraggedPin(*id));
                        }
                        if r.dnd_hover_payload::<DraggedPin>().is_some() {
                            ui.painter().hline(
                                r.rect.x_range(),
                                r.rect.top(),
                                egui::Stroke::new(3.0, egui::Color32::RED),
                            );
                        }
                        if let Some(p) = r.dnd_release_payload::<DraggedPin>() {
                            ask = Some(Command::MoveTo(p.0, row));
                        }
                        let v = d
                            .designations
                            .entry(*id)
                            .or_insert_with(|| t::designation(o).to_string());
                        ui.add(egui::TextEdit::singleline(v).desired_width(60.0))
                            .labelled_by(header);
                        let cells = state.pin_row(o);
                        // TRM-044: a combined pin takes two rows, the female end's on the
                        // first and the male end's on the second, joined by the connection
                        // graphic.
                        let end = p::end(o);
                        let combined = end == PinEnd::Combined;
                        for (k, text) in cells.iter().enumerate() {
                            let shown = if combined && MALE_CELLS.contains(&k) {
                                String::new()
                            } else {
                                i.tr(text).to_string()
                            };
                            select(ui, shown, headers[k + 2]);
                        }
                        let first = if combined {
                            ConnectionPart::CombinedFemale
                        } else {
                            ConnectionPart::Single(end)
                        };
                        connection_graphic(ui, i, first);
                        for c in &extra {
                            ui.weak(state.plug_cell(o, *c));
                        }
                        ui.end_row();
                        if combined {
                            select(ui, String::new(), "Row");
                            ui.label("");
                            for (k, text) in cells.iter().enumerate() {
                                let shown = if MALE_CELLS.contains(&k) {
                                    i.tr(text).to_string()
                                } else {
                                    String::new()
                                };
                                select(ui, shown, headers[k + 2]);
                            }
                            connection_graphic(ui, i, ConnectionPart::CombinedMale);
                            for _ in &extra {
                                ui.label("");
                            }
                            ui.end_row();
                        }
                    }
                });
        });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    if let Some(cmd) = ask {
        let result = state.apply_plug_editor(d).and_then(|()| {
            let sel = d.selected.clone();
            match cmd {
                Command::Move(by) => state.move_pins(&d.plug, &sel, by),
                Command::MoveTo(pin, to) => {
                    let from = plug.pins.iter().position(|x| *x == pin).unwrap_or(to);
                    state.move_pins(&d.plug, &[pin], to as i64 - from as i64)
                }
                Command::Sort(how) => state.sort_plug(&d.plug, how),
                Command::Number => {
                    let pins = if sel.is_empty() {
                        plug.pins.clone()
                    } else {
                        sel
                    };
                    let mut n = state.number_dialog(pins);
                    if !d.selected.is_empty() {
                        n.options.extent = seized_core::terminal_numbering::Extent::Selected;
                    }
                    d.numbering = Some(n);
                    Ok(())
                }
                Command::GoTo => {
                    let first = sel.first().copied().ok_or("Select a pin")?;
                    state.go_to_function(first)
                }
                Command::OtherEnd => state.move_pins_between_ends(&sel),
            }
        });
        if cmd == Command::GoTo && result.is_ok() {
            return true;
        }
        d.error = result.err().map(|e| i.tr(&e).to_string());
    }
    ui.separator();
    let mut close = false;
    ui.horizontal(|ui| {
        if ui.button(i.tr("OK")).clicked() {
            match state.apply_plug_editor(d) {
                Ok(()) => close = true,
                Err(e) => d.error = Some(i.tr(&e).to_string()),
            }
        }
        if ui.button(i.tr("Apply")).clicked()
            && let Err(e) = state.apply_plug_editor(d)
        {
            d.error = Some(i.tr(&e).to_string());
        }
        if ui.button(i.tr("Cancel")).clicked() {
            close = true;
        }
    });
    close
}

/// What the navigator asks for.
enum Ask {
    Select(ObjectId, bool),
    /// A command the navigators share.
    Common(crate::nav_commands::Common),
    Edit(ObjectId),
    Number(Vec<ObjectId>),
    Sort(String, Sort),
    New(String, String, bool),
    GoTo(ObjectId),
    Properties(Vec<ObjectId>),
    /// EDT-059: the function and its representations at once.
    PropertiesGlobal(ObjectId),
    Place(Vec<ObjectId>),
    Delete(Vec<ObjectId>),
}

/// The full DT a plug's new functions take.
fn full_dt(
    doc: &seized_core::object::Document,
    x: &Plug,
    c: &seized_core::device_tag::Completion,
) -> String {
    x.definitions
        .first()
        .or(x.pins.first())
        .and_then(|f| doc.get(*f))
        .map(|o| seized_core::device_tag::full(&seized_core::device_tag::blocks_of(o), &c.syntax))
        .unwrap_or_default()
}

/// The plugs navigator panel (TRM-043).
/// The list view: the pin, its function definition and plug assignment (TRM-043), then the
/// configured columns.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "plug_nav_list",
    class: seized_core::function::CLASS,
    titles: &["Function", "Function definition", "Plug assignment"],
};

/// The navigator's view and selection, for the shared commands.
fn view(s: &mut AppState) -> (&mut crate::nav_commands::ListMode, &mut Vec<ObjectId>) {
    (&mut s.plug_nav.mode, &mut s.plug_nav.selected)
}

pub fn show(state: &mut AppState, ui: &mut egui::Ui) {
    let before = state.plug_nav.selected.clone();
    show_navigator(state, ui);
    // UI-040: the graphical preview shows what a navigator selected last.
    if state.plug_nav.selected != before {
        state.preview_ids = state.plug_nav.selected.clone();
    }
}

fn show_navigator(state: &mut AppState, ui: &mut egui::Ui) {
    let i = state.i18n.clone();
    ui.heading(i.tr("Plugs"));
    if state.session().is_none() {
        ui.weak(i.tr("No project open."));
        return;
    }
    ui.horizontal(|ui| {
        state.plug_nav.mode.bar(ui, &i);
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Find"));
        ui.text_edit_singleline(&mut state.plug_nav.find)
            .labelled_by(l.id);
    });
    crate::filter_ui::nav_selector(state, ui, crate::filter_ui::NavList::Plugs);
    let c = state.completion();
    let doc = &state.session().expect("checked above").doc;
    let find = state.plug_nav.find.to_lowercase();
    let plugs: Vec<Plug> = p::plugs(doc, &c)
        .into_iter()
        .filter(|x| find.is_empty() || x.key.to_lowercase().contains(&find))
        .filter_map(|mut x| {
            // A plug shows with its pins and definitions passing the filter, when any does.
            let passes = |id: &ObjectId| {
                doc.get(*id)
                    .is_some_and(|o| state.nav_passes(crate::filter_ui::NavList::Plugs, o))
            };
            x.pins.retain(passes);
            x.definitions.retain(passes);
            let any = !x.pins.is_empty() || !x.definitions.is_empty();
            (any || !state.nav_filtered(crate::filter_ui::NavList::Plugs)).then_some(x)
        })
        .collect();
    let nav = &state.plug_nav;
    let mut ask: Option<Ask> = None;
    let label = |o: &Object| {
        if p::is_plug_definition(o) {
            return format!(
                "{} ({})",
                i.tr(p::gender(o).label()),
                i.tr("Plug definition")
            );
        }
        format!(
            "{}:{} ({})",
            seized_core::device_tag::shown(doc, o, &c),
            t::designation(o),
            i.tr(p::end(o).label())
        )
    };
    let row = |ui: &mut egui::Ui, o: &Object, ask: &mut Option<Ask>| {
        let on = nav.selected.contains(&o.id);
        let placed = Function(o).is_placed(doc);
        let text = label(o);
        let r = ui
            .selectable_label(on, if placed { text } else { format!("({text})") })
            .interact(egui::Sense::drag());
        if r.clicked() {
            *ask = Some(Ask::Select(o.id, ui.input(|inp| inp.modifiers.command)));
        }
        if r.double_clicked() && placed {
            *ask = Some(Ask::GoTo(o.id));
        }
        if r.drag_started() {
            let ids = if on { nav.selected.clone() } else { vec![o.id] };
            r.dnd_set_drag_payload(crate::device_nav::DraggedFunctions(ids));
        }
        let these = if on { nav.selected.clone() } else { vec![o.id] };
        r.context_menu(|ui| {
            for (text, a) in [
                ("Edit plug…", Ask::Edit(o.id)),
                ("Number pins…", Ask::Number(these.clone())),
                ("Properties", Ask::Properties(these.clone())),
                ("Properties (global)", Ask::PropertiesGlobal(o.id)),
            ] {
                if ui.button(i.tr(text)).clicked() {
                    *ask = Some(a);
                    ui.close();
                }
            }
            if let Some(c) = crate::nav_commands::menu(ui, &i, &these, true, Some(&nav.mode)) {
                *ask = Some(Ask::Common(c));
            }
            if ui
                .add_enabled(placed, egui::Button::new(i.tr("Go to (graphic)")))
                .clicked()
            {
                *ask = Some(Ask::GoTo(o.id));
                ui.close();
            }
            if ui
                .add_enabled(!placed, egui::Button::new(i.tr("Place")))
                .clicked()
            {
                *ask = Some(Ask::Place(these.clone()));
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
        let ids: Vec<ObjectId> = plugs
            .iter()
            .flat_map(|x| x.definitions.iter().chain(&x.pins).copied())
            .filter(|id| nav.mode.shows(*id))
            .collect();
        let own = |id: ObjectId, c: usize| {
            let Some(o) = doc.get(id) else {
                return String::new();
            };
            match c {
                0 => label(o),
                1 => Function(o)
                    .definition()
                    .map(|d| d.name().to_string())
                    .unwrap_or_default(),
                _ if p::is_plug_definition(o) => String::new(),
                _ => i.tr(p::end(o).label()).to_string(),
            }
        };
        list_out = Some(LIST.show(state, ui, &i, &nav.mode, &ids, own, |ui, id, _| {
            if let Some(o) = doc.get(id) {
                row(ui, o, &mut ask);
            }
        }));
    } else {
        egui::ScrollArea::vertical()
            .id_salt("plug_nav")
            .show(ui, |ui| {
                for x in &plugs {
                    let first = x.definitions.first().or(x.pins.first()).copied();
                    let title = first
                        .and_then(|f| doc.get(f))
                        .map(|o| seized_core::device_tag::shown(doc, o, &c))
                        .unwrap_or_else(|| x.key.clone());
                    let header = egui::CollapsingHeader::new(title)
                        .id_salt(("plug", &x.key))
                        .default_open(true)
                        .show(ui, |ui| {
                            for id in x.definitions.iter().chain(&x.pins) {
                                if let Some(o) = doc.get(*id) {
                                    row(ui, o, &mut ask);
                                }
                            }
                        });
                    let dt = full_dt(doc, x, &c);
                    header.header_response.context_menu(|ui| {
                        if let Some(f) = first
                            && ui.button(i.tr("Edit plug…")).clicked()
                        {
                            ask = Some(Ask::Edit(f));
                            ui.close();
                        }
                        if ui.button(i.tr("Number pins…")).clicked() {
                            ask = Some(Ask::Number(x.pins.clone()));
                            ui.close();
                        }
                        ui.menu_button(i.tr("Sort plug"), |ui| {
                            for (how, label) in PIN_SORTS {
                                if ui.button(i.tr(label)).clicked() {
                                    ask = Some(Ask::Sort(x.key.clone(), how));
                                    ui.close();
                                }
                            }
                        });
                        // TRM-043: one definition of each end.
                        ui.menu_button(i.tr("Generate plug definition"), |ui| {
                            for e in PinEnd::ALL {
                                let free = p::can_generate(doc, x, e);
                                if ui
                                    .add_enabled(free, egui::Button::new(i.tr(e.label())))
                                    .clicked()
                                    && let Some(def) = p::plug_definition_of(e)
                                {
                                    ask = Some(Ask::New(dt.clone(), def, false));
                                    ui.close();
                                }
                            }
                        });
                        ui.menu_button(i.tr("Generate pin"), |ui| {
                            for e in PinEnd::ALL {
                                if ui.button(i.tr(e.label())).clicked()
                                    && let Some(def) = p::pin_definition_of(e)
                                {
                                    ask = Some(Ask::New(dt.clone(), def, false));
                                    ui.close();
                                }
                            }
                        });
                        if ui.button(i.tr("New functions…")).clicked()
                            && let Some(def) = p::pin_definition_of(PinEnd::Combined)
                        {
                            ask = Some(Ask::New(dt.clone(), def, true));
                            ui.close();
                        }
                        if let Some(f) = first
                            && ui.button(i.tr("Properties")).clicked()
                        {
                            ask = Some(Ask::Properties(vec![f]));
                            ui.close();
                        }
                    });
                }
                if plugs.is_empty() {
                    ui.weak(i.tr("No plugs"));
                }
            });
    }
    if let Some(out) = list_out {
        out.apply(state, &LIST, |s| &mut s.plug_nav.mode);
    }
    match ask {
        Some(Ask::Select(id, add)) => {
            let nav = &mut state.plug_nav;
            if !add {
                nav.selected.clear();
            }
            if let Some(k) = nav.selected.iter().position(|x| *x == id) {
                nav.selected.remove(k);
            } else {
                nav.selected.push(id);
            }
        }
        Some(Ask::Edit(id)) => match state.plug_editor_for(Some(id)) {
            Ok(d) => state.dialog = Some(Dialog::PlugEditor(d)),
            Err(e) => state.status = e,
        },
        Some(Ask::Number(ids)) => {
            state.dialog = Some(Dialog::NumberTerminals(state.number_dialog(ids)));
        }
        Some(Ask::Sort(key, how)) => {
            if let Err(e) = state.sort_plug(&key, how) {
                state.status = e;
            }
        }
        Some(Ask::New(full_dt, definition, several)) => {
            state.dialog = Some(Dialog::GenerateFunctions(
                crate::device_nav::GenerateDialog {
                    full_dt,
                    definition,
                    points: 2,
                    several,
                    ..Default::default()
                },
            ));
        }
        Some(Ask::GoTo(id)) => {
            if let Err(e) = state.go_to_function(id) {
                state.status = e;
            }
        }
        Some(Ask::Common(c)) => crate::nav_commands::run(state, c, Some(view)),
        Some(Ask::Properties(ids)) => {
            if let Err(e) = state.edit_properties(ids) {
                state.status = e;
            }
        }
        Some(Ask::PropertiesGlobal(id)) => state.open_component_global(id),
        Some(Ask::Place(ids)) => {
            if state.open_pages().is_empty() {
                state.status = state
                    .i18n
                    .tr("Open a page to place functions on")
                    .to_string();
            } else {
                state.dialog = Some(Dialog::PlaceDevice(state.place_device_dialog(ids)));
            }
        }
        Some(Ask::Delete(ids)) => state.dialog = Some(Dialog::ConfirmDeleteFunctions { ids }),
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::symbol::VariantName;
    use seized_geom::pt;

    /// A project with page 1 and `n` pins placed in a row.
    fn pins(s: &mut AppState, dir: &std::path::Path, n: usize) -> Vec<ObjectId> {
        s.create_project(dir, "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        (0..n)
            .map(|k| {
                s.place_symbol(
                    page,
                    pt(40.0 + 20.0 * k as f64, 200.0),
                    seized_core::symbol_starter::NAME,
                    25,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect()
    }

    fn names(s: &AppState, ids: &[ObjectId]) -> Vec<String> {
        let doc = &s.session().unwrap().doc;
        ids.iter()
            .map(|x| t::designation(doc.get(*x).unwrap()).to_string())
            .collect()
    }

    #[test]
    fn optional_columns_and_moving_pins_between_ends() {
        // TRM-044: the optional columns are kept per user; male and female pins move to the
        // other end, combined ones stay.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        let ids = pins(&mut s, tmp.path(), 2);
        assert!(s.plug_columns().is_empty());
        s.set_setting(
            COLUMNS_SETTING,
            Value::Text("target_text_1,block_property_2".into()),
        )
        .unwrap();
        assert_eq!(
            s.plug_columns(),
            [PlugColumn::TargetText(1), PlugColumn::BlockProperty(2)]
        );
        assert_eq!(PinEnd::Male.assignment(), 1);
        assert_eq!(PinEnd::Female.assignment(), 2);
        assert!(s.move_pins_between_ends(&[]).is_err());
        s.set_property(
            &[ids[0]],
            p::END_KEY,
            0,
            Some(Value::Int(PinEnd::Male.assignment())),
        )
        .unwrap();
        s.move_pins_between_ends(&[ids[0]]).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(p::end(doc.get(ids[0]).unwrap()), PinEnd::Female);
    }

    #[test]
    fn column_schemes_store_and_restore_the_columns() {
        // TRM-044: scheme-based column selection. New stores the columns shown; Default
        // shows none; choosing the scheme again brings its columns back.
        use crate::widgets::SchemeCmd;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        let i = s.i18n.clone();
        s.set_setting(COLUMNS_SETTING, Value::Text("target_placement_2".into()))
            .unwrap();
        let mut name = String::new();
        assert!(
            s.run_plug_column_scheme(SchemeCmd::New, &mut name, &i)
                .is_err()
        );
        name = "Placements".into();
        s.run_plug_column_scheme(SchemeCmd::New, &mut name, &i)
            .unwrap();
        assert_eq!(s.plug_column_scheme(), "Placements");
        s.run_plug_column_scheme(
            SchemeCmd::Select(seized_core::scheme::DEFAULT_SCHEME.into()),
            &mut name,
            &i,
        )
        .unwrap();
        assert!(s.plug_columns().is_empty());
        s.run_plug_column_scheme(SchemeCmd::Select("Placements".into()), &mut name, &i)
            .unwrap();
        assert_eq!(s.plug_columns(), [PlugColumn::TargetPlacement(2)]);
    }

    #[test]
    fn a_pin_beside_a_pin_joins_its_plug() {
        // TRM-039 acceptance: a pin placed along a pin takes that plug's DT.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = pins(&mut s, tmp.path(), 3);
        let doc = &s.session().unwrap().doc;
        let plugs = p::plugs(doc, &s.completion());
        assert_eq!(plugs.len(), 1, "{plugs:?}");
        assert_eq!(plugs[0].pins.len(), 3);
        assert!(ids.iter().all(|x| plugs[0].pins.contains(x)));
        // Online numbering designates them.
        assert_eq!(names(&s, &plugs[0].pins), ["1", "2", "3"]);
    }

    #[test]
    fn a_pin_needs_a_designation() {
        // TRM-038 acceptance: OK with an empty pin designation is refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = pins(&mut s, tmp.path(), 1);
        s.open_component(ids[0]);
        let Some(Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("the dialog opens");
        };
        set(&mut d, t::DESIGNATION_KEY, String::new());
        assert_eq!(
            s.apply_component(&d).unwrap_err(),
            "A pin needs a designation"
        );
        set(&mut d, t::DESIGNATION_KEY, "7".into());
        set(&mut d, p::END_KEY, "2".into());
        assert!(s.apply_component(&d).unwrap());
        let doc = &s.session().unwrap().doc;
        let o = doc.get(ids[0]).unwrap();
        assert_eq!(t::designation(o), "7");
        assert_eq!(p::end(o), PinEnd::Female);
    }

    #[test]
    fn the_plug_editor_orders_and_numbers_pins() {
        // TRM-045: moving and sorting pins; TRM-034: numbering them.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = pins(&mut s, tmp.path(), 3);
        let mut d = s.plug_editor_for(Some(ids[0])).unwrap();
        let order = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            names(s, &p::plugs(doc, &s.completion())[0].pins)
        };
        s.move_pins(&d.plug, &[ids[2]], -2).unwrap();
        assert_eq!(order(&s), ["3", "1", "2"]);
        s.sort_plug(&d.plug, Sort::Alphanumeric).unwrap();
        assert_eq!(order(&s), ["1", "2", "3"]);
        d.designations.insert(ids[1], "9".into());
        s.apply_plug_editor(&mut d).unwrap();
        d.designations.insert(ids[1], " ".into());
        assert!(s.apply_plug_editor(&mut d).is_err());
        d.designations.clear();
        let mut n = s.number_dialog(ids.clone());
        assert!(n.plugs);
        n.options.start = 11;
        s.number_terminals(&n).unwrap();
        assert_eq!(names(&s, &ids), ["11", "12", "13"]);
    }

    #[test]
    fn dragging_pin_5_above_pin_2() {
        // TRM-045 acceptance: the dialog's drop moves the pin to the row it lands on.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = pins(&mut s, tmp.path(), 5);
        let d = s.plug_editor_for(Some(ids[0])).unwrap();
        // Dropped on row 2 (index 1) from index 4.
        s.move_pins(&d.plug, &[ids[4]], 1 - 4).unwrap();
        let doc = &s.session().unwrap().doc;
        let order = names(&s, &p::plugs(doc, &s.completion())[0].pins);
        assert_eq!(order, ["1", "5", "2", "3", "4"]);
    }

    #[test]
    fn counterparts_and_pin_jumpers() {
        // TRM-038: a male pin refers to its female counterpart; TRM-012: pins' manual
        // jumpers become saddle jumpers on the update.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = pins(&mut s, tmp.path(), 3);
        let male = p::pin_definition_of(PinEnd::Male).unwrap();
        let female = p::pin_definition_of(PinEnd::Female).unwrap();
        s.commit_connections(
            "pins",
            vec![
                Change::set(
                    ids[0],
                    seized_core::function::DEFINITION_KEY,
                    Value::Text(male),
                ),
                Change::set(
                    ids[1],
                    seized_core::function::DEFINITION_KEY,
                    Value::Text(female),
                ),
                Change::set(ids[1], t::DESIGNATION_KEY, Value::Text("1".into())),
                Change::set(ids[0], p::JUMPER_KEY, Value::Int(PinJumper::Start.code())),
                Change::set(ids[2], p::JUMPER_KEY, Value::Int(PinJumper::End.code())),
            ],
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(p::counterpart(doc, ids[0], &s.completion()), Some(ids[1]));
        let ctx = s.derived().unwrap();
        let text =
            seized_core::derived::value(&ctx, doc.get(ids[0]).unwrap(), p::COUNTERPIECE_KEY, 0);
        assert!(
            matches!(&text, Some(Value::Text(t)) if t.contains('1')),
            "{text:?}"
        );
        drop(ctx);
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let jumpers = seized_core::connection::connections(doc)
            .filter(|c| {
                c.0.text(seized_core::connection::DEFINITION_KEY)
                    .ends_with(seized_core::jumper::SADDLE)
            })
            .count();
        // Start to end, the unmarked pin between left out: one jumper.
        assert_eq!(jumpers, 1);
    }
}
