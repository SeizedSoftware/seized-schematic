//! The hose line configurator in the app (T7.14, T14.21, ADR-0109, ADR-0274; spec FLU-041,
//! FLU-045…047): the Configure hose lines table, the Edit hose line dialog for one or many
//! rows, and the manufacturer and fitting selection dialogs. Closing with OK writes the rows
//! back. Its settings are in `hose_settings_ui`.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui;
use seized_core::action::{ActionError, ActionRegistry};
use seized_core::hose::{self, ElementKind, Field, Fitting, PressureUnit, Row, Scheme};

use crate::i18n::I18n;
use crate::picker::FileKind;
use crate::state::AppState;

/// What a selection dialog picks for the edit dialog (FLU-047).
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    /// The manufacturer of this short name is marked.
    Manufacturer(String),
    /// The left fitting (`left`) or the right one, from `series`; `at` counts through its
    /// fittings, the page shown is the one it is on.
    Fitting {
        left: bool,
        series: String,
        at: usize,
    },
}

/// The Edit hose line dialog (FLU-046) over rows `rows` of the table.
#[derive(Debug, Clone, PartialEq)]
pub struct Edit {
    pub rows: Vec<usize>,
    /// The values shown at opening: the first row's.
    pub before: Row,
    pub draft: Row,
    /// Fields in which the rows differ, shown as "<<...>>" until set.
    pub mixed: Vec<Field>,
    pub length_text: String,
    pub torsion_text: String,
    pub pick: Option<Pick>,
    /// The free properties dialog's values, while it is open.
    pub free: Option<BTreeMap<String, String>>,
}

/// The Configure hose lines dialog (FLU-045): a copy of the rows, written back on OK.
#[derive(Debug, Clone, PartialEq)]
pub struct HoseConfig {
    pub scheme_name: String,
    pub scheme: Scheme,
    pub rows: Vec<Row>,
    pub selected: BTreeSet<usize>,
    /// The line copied, when exactly one was (FLU-045: paste technical data).
    pub copied: Option<Row>,
    pub edit: Option<Edit>,
    pub error: Option<String>,
}

impl HoseConfig {
    /// The rows selected, in table order.
    fn chosen(&self) -> Vec<usize> {
        self.selected.iter().copied().collect()
    }

    /// FLU-045 New: a row with the scheme's next temporary DT, selected.
    pub fn new_row(&mut self) {
        let dt = hose::new_dt(&self.rows, &self.scheme);
        self.rows.push(Row {
            full_dt: dt,
            ..Default::default()
        });
        self.selected = BTreeSet::from([self.rows.len() - 1]);
    }

    /// FLU-045 Copy: the selected lines as text for the clipboard; one line is also kept
    /// for pasting its technical data.
    pub fn copy(&mut self) -> String {
        let rows = self.chosen();
        self.copied = (rows.len() == 1).then(|| self.rows[rows[0]].clone());
        rows.iter()
            .map(|k| row_cells(&self.rows[*k], &self.scheme).join("\t"))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// FLU-045 Paste technical data: the copied line's data on the selected rows, their
    /// full DTs kept.
    pub fn paste_technical(&mut self) -> Result<(), String> {
        let from = self
            .copied
            .clone()
            .ok_or("Copy exactly one hose line first")?;
        for k in self.chosen() {
            self.rows[k].paste_technical(&from);
        }
        Ok(())
    }

    /// FLU-045 Delete: the selected rows, without asking.
    pub fn delete(&mut self) {
        let chosen = self.selected.clone();
        let mut k = 0;
        self.rows.retain(|_| {
            let keep = !chosen.contains(&k);
            k += 1;
            keep
        });
        self.selected.clear();
    }

    /// FLU-046: the edit dialog over the selected rows.
    pub fn open_edit(&mut self) -> Result<(), String> {
        let rows = self.chosen();
        let first = rows.first().ok_or("Select a hose line")?;
        let all: Vec<&Row> = rows.iter().map(|k| &self.rows[*k]).collect();
        let before = self.rows[*first].clone();
        self.edit = Some(Edit {
            mixed: hose::differing(&all),
            length_text: before.length.map(|l| l.to_string()).unwrap_or_default(),
            torsion_text: before.torsion.map(|t| t.to_string()).unwrap_or_default(),
            draft: before.clone(),
            before,
            rows,
            pick: None,
            free: None,
        });
        Ok(())
    }

    /// OK of the edit dialog: what was changed set on each of its rows. Refused, it stays
    /// open.
    pub fn apply_edit(&mut self) -> Result<(), String> {
        let e = self.edit.as_ref().ok_or("No hose line is edited")?;
        let after = e.values(&self.scheme)?;
        let e = self.edit.take().expect("edited above");
        for k in &e.rows {
            if let Some(r) = self.rows.get_mut(*k) {
                hose::apply_edits(&e.before, &after, r);
            }
        }
        Ok(())
    }
}

impl Edit {
    /// The values as edited, the texts read.
    fn values(&self, scheme: &Scheme) -> Result<Row, String> {
        let mut row = self.draft.clone();
        row.length = match self.length_text.trim() {
            "" => None,
            t => Some(hose::parse_length(t, scheme).ok_or(format!("{t} is not a length"))?),
        };
        row.torsion = match self.torsion_text.trim() {
            "" => None,
            t => Some(
                t.replace(',', ".")
                    .parse()
                    .map_err(|_| format!("{t} is not an angle"))?,
            ),
        };
        Ok(row)
    }

    /// Whether field `f` shows "<<...>>": the rows differ in it and it was not set.
    fn is_mixed(&self, f: Field) -> bool {
        self.mixed.contains(&f) && !hose::differing(&[&self.before, &self.draft]).contains(&f)
    }

    /// `text` as field `f` shows it.
    fn shown(&self, f: Field, text: &str) -> String {
        if self.is_mixed(f) {
            MIXED.into()
        } else {
            text.into()
        }
    }
}

/// The table's cells of `row` (FLU-045).
pub fn row_cells(row: &Row, scheme: &Scheme) -> Vec<String> {
    let n = |v: Option<f64>| v.map(|v| v.to_string()).unwrap_or_default();
    vec![
        row.full_dt.clone(),
        n(row.pressure),
        n(row.diameter),
        row.hose_type.clone(),
        scheme
            .hose_type(&row.hose_type)
            .map(|t| t.standard.clone())
            .unwrap_or_default(),
        n(row.length),
        row.manufacturer.clone(),
        row.date
            .map(|(y, m)| format!("{m:02} / {y}"))
            .unwrap_or_default(),
        row.left.clone(),
        row.right.clone(),
        n(row.torsion),
        hose::identification(row),
        hose::type_code(row, scheme).unwrap_or_default(),
    ]
}

/// The table's layout is remembered under this id (UI-031).
const TABLE: &str = "hose_lines";

const COLUMNS: [&str; 13] = [
    "Full DT",
    "Working pressure",
    "Nominal diameter",
    "Hose type",
    "Standard",
    "Hose line length",
    "Manufacturer",
    "Manufacturing date",
    "Fitting left",
    "Fitting right",
    "Torsion angle",
    "Identification",
    "Type code",
];

impl AppState {
    /// FLU-042, FLU-045: the configurator over the selected hose lines with a DT, else
    /// every hose line of the project.
    pub fn open_hose_config(&mut self) -> Result<usize, String> {
        let s = self.session().ok_or("no project is open")?;
        let doc = &s.doc;
        let mut ids: Vec<_> = self
            .element_selection
            .ids
            .iter()
            .copied()
            .filter(|id| doc.get(*id).is_some_and(hose::is_hose_line))
            .collect();
        if ids.is_empty() {
            ids = doc
                .of_class(seized_core::function::CLASS)
                .filter(|o| hose::is_hose_line(o))
                .map(|o| o.id)
                .collect();
        }
        let rows = hose::read(doc, &ids, &self.completion());
        let (scheme_name, scheme) = hose::scheme(&self.settings);
        let n = rows.len();
        self.hose = Some(HoseConfig {
            scheme_name,
            scheme,
            rows,
            selected: BTreeSet::new(),
            copied: None,
            edit: None,
            error: None,
        });
        Ok(n)
    }

    /// FLU-045 Update: the selected rows' length and pressure read again from their hose
    /// lines, after they were changed in the schematic.
    pub fn update_hose_rows(&mut self) -> Result<(), String> {
        let c = self.completion();
        let mut h = self.hose.take().ok_or("The configurator is not open")?;
        if let Some(s) = self.session() {
            for k in h.selected.clone() {
                let Some(id) = h.rows.get(k).and_then(|r| r.function) else {
                    continue;
                };
                if let Some(fresh) = hose::read(&s.doc, &[id], &c).into_iter().next() {
                    let r = &mut h.rows[k];
                    r.length = fresh.length;
                    r.pressure = fresh.pressure;
                }
            }
        }
        self.hose = Some(h);
        Ok(())
    }

    /// OK of the configurator (FLU-041, FLU-043): the rows written back in one step.
    pub fn close_hose_config(&mut self) -> Result<Vec<String>, String> {
        let h = self.hose.clone().ok_or("The configurator is not open")?;
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        // The scheme's parts and part template come from it; without one the line keeps the
        // names, so not having any is no error here.
        let _ = self.parts_database();
        let central = self.parts.as_ref().map(|p| &p.session.doc);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (changes, missed) =
            hose::write_back(doc, central, &h.rows, &h.scheme, &self.completion())?;
        if !changes.is_empty() {
            let label = self.i18n.tr("Configure hose lines").to_string();
            let p = self.project.as_mut().ok_or("no project is open")?;
            p.session
                .commit(&label, changes)
                .map_err(|e| e.to_string())?;
        }
        self.hose = None;
        Ok(missed)
    }
}

impl AppState {
    /// FLU-042: the configurator's rows to `file`, tab-separated Unicode text.
    pub fn export_hose_rows(&self, file: &std::path::Path) -> Result<usize, String> {
        let h = self.hose.as_ref().ok_or("The configurator is not open")?;
        let table = hose::to_table(&h.rows, &h.scheme);
        let bytes = crate::external_edit_ui::encode(
            seized_core::external_edit::FileType::UnicodeText,
            &table,
        );
        std::fs::write(file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
        Ok(h.rows.len())
    }

    /// FLU-042: rows read from `file` merged into the configurator's, by full DT.
    pub fn import_hose_rows(&mut self, file: &std::path::Path) -> Result<usize, String> {
        let bytes = std::fs::read(file).map_err(|e| format!("{}: {e}", file.display()))?;
        let table = crate::external_edit_ui::decode(file, &bytes)?;
        let h = self.hose.as_mut().ok_or("The configurator is not open")?;
        let rows = hose::from_table(&table, &h.scheme)?;
        let n = rows.len();
        hose::merge_imported(&mut h.rows, rows);
        Ok(n)
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "data.configure_hose_lines",
            "Configure hose lines",
            "Configure the selected hose lines, or all, after DIN 20066: identification and type code",
        ),
        |s: &mut AppState, c| {
            let n = s.open_hose_config().map_err(ActionError::Failed)?;
            c.set("Read", n.to_string());
            Ok(())
        },
    );
    r.enabled_when("data.configure_hose_lines", |s| s.can_edit());
}

/// What the user asked of the table (FLU-045): from its toolbar or a row's menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Do {
    SelectAll,
    Edit,
    New,
    Copy,
    PasteTechnical,
    Update,
    Delete,
    Import,
    Export,
    Settings,
}

/// The commands of a row's menu (FLU-045), the toolbar's too; `copied`: a line's technical
/// data can be pasted.
fn row_commands(ui: &mut egui::Ui, i: &I18n, copied: bool) -> Option<Do> {
    let mut picked = None;
    for (label, what) in [
        ("Select all", Do::SelectAll),
        ("Edit…", Do::Edit),
        ("New", Do::New),
        ("Copy", Do::Copy),
        ("Paste technical data", Do::PasteTechnical),
        ("Update", Do::Update),
        ("Delete", Do::Delete),
    ] {
        let on = what != Do::PasteTechnical || copied;
        if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
            picked = Some(what);
        }
    }
    picked
}

/// The configurator windows (FLU-045…047).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut h) = state.hose.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut answer = None;
    let mut act: Option<Do> = None;
    let mut clicked: Option<(usize, bool)> = None;
    // Enter and Escape are the front window's.
    let front = h.edit.is_none() && state.hose_settings.is_none();
    egui::Window::new(i.tr("Configure hose lines"))
        .default_size([1000.0, 420.0])
        .show(ctx, |ui| {
            egui::Panel::bottom("hose_config_buttons").show(ui, |ui| {
                if let Some(e) = &h.error {
                    ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
                }
                answer = ui
                    .add_enabled_ui(front, |ui| crate::app::ok_cancel(ui, &i, "OK"))
                    .inner
                    .filter(|_| front);
            });
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("{}: {}", i.tr("Scheme"), h.scheme_name));
                act = row_commands(ui, &i, h.copied.is_some());
                ui.menu_button(i.tr("Extras"), |ui| {
                    for (label, what) in [
                        ("Import…", Do::Import),
                        ("Export…", Do::Export),
                        ("Settings…", Do::Settings),
                    ] {
                        if ui.button(i.tr(label)).clicked() {
                            act = Some(what);
                            ui.close();
                        }
                    }
                });
            });
            ui.separator();
            if h.rows.is_empty() {
                ui.weak(i.tr("The project has no hose lines with a device tag."));
                return;
            }
            let titles: Vec<String> = COLUMNS.iter().map(|c| i.tr(c).to_string()).collect();
            let mut memory = state.table_memory(TABLE);
            let cells: Vec<Vec<String>> = h.rows.iter().map(|r| row_cells(r, &h.scheme)).collect();
            let out = crate::table::show(
                ui,
                &i,
                TABLE,
                &titles,
                None,
                &mut memory,
                cells.len(),
                h.selected.first().copied(),
                crate::table::Features::default(),
                |ui, r, c| {
                    let on = h.selected.contains(&r);
                    let cell = ui.selectable_label(on, &cells[r][c]);
                    if cell.clicked() || cell.double_clicked() || cell.secondary_clicked() && !on {
                        clicked = Some((r, ui.input(|inp| inp.modifiers.command)));
                    }
                    if cell.double_clicked() {
                        act = Some(Do::Edit);
                    }
                    cell.context_menu(|ui| {
                        if let Some(a) = row_commands(ui, &i, h.copied.is_some()) {
                            act = Some(a);
                            ui.close();
                        }
                    });
                },
            );
            if out.memory_changed {
                state.set_table_memory(TABLE, memory);
            }
        });
    if let Some((k, add)) = clicked {
        if !add {
            h.selected.clear();
        }
        if !h.selected.remove(&k) {
            h.selected.insert(k);
        }
    }
    let done = match act {
        Some(Do::Copy) => {
            ctx.copy_text(h.copy());
            Ok(None)
        }
        Some(Do::SelectAll) => {
            h.selected = (0..h.rows.len()).collect();
            Ok(None)
        }
        Some(Do::Edit) => h.open_edit().map(|()| None),
        Some(Do::New) => {
            h.new_row();
            Ok(None)
        }
        Some(Do::PasteTechnical) => h.paste_technical().map(|()| None),
        Some(Do::Delete) => {
            h.delete();
            Ok(None)
        }
        Some(Do::Update | Do::Import | Do::Export | Do::Settings) | None => Ok(None),
    };
    edit_window(&mut h, state, &i, ctx);
    if answer == Some(false) {
        return;
    }
    if act.is_some() {
        h.error = None;
    }
    state.hose = Some(h);
    let done = done.and_then(|none| match act {
        Some(Do::Update) => state.update_hose_rows().map(|()| None),
        Some(Do::Settings) => {
            state.open_hose_settings();
            Ok(None)
        }
        Some(Do::Export) => state
            .picker
            .save_file(&state.projects_dir, "hose_lines.txt", FileKind::HoseLines)
            .map(|f| state.export_hose_rows(&f))
            .transpose()
            .map(|n| n.map(|n| format!("{} {n}", i.tr("Hose lines exported:")))),
        Some(Do::Import) => state
            .picker
            .open_file(&state.projects_dir, FileKind::HoseLines)
            .map(|f| state.import_hose_rows(&f))
            .transpose()
            .map(|n| n.map(|n| format!("{} {n}", i.tr("Hose lines imported:")))),
        _ => Ok(none),
    });
    let closed = if answer == Some(true) {
        state.close_hose_config().map(|missed| {
            (!missed.is_empty()).then(|| {
                format!(
                    "{}: {}",
                    i.tr("No hose line has the full DT"),
                    missed.join(", ")
                )
            })
        })
    } else {
        Ok(None)
    };
    for result in [done, closed] {
        match result {
            Ok(Some(message)) => state.status = message,
            Ok(None) => {}
            Err(e) => {
                if let Some(h) = state.hose.as_mut() {
                    h.error = Some(e);
                }
            }
        }
    }
}

const MIXED: &str = "<<...>>";

fn number_combo(
    ui: &mut egui::Ui,
    id: &str,
    value: &mut Option<f64>,
    choices: &[f64],
    mixed: bool,
    unit: &str,
) -> egui::Response {
    let shown = match value {
        _ if mixed => MIXED.to_string(),
        Some(v) => format!("{v} {unit}"),
        None => String::new(),
    };
    crate::widgets::choice(ui, id, &shown, |ui| {
        for c in choices {
            ui.selectable_value(value, Some(*c), format!("{c} {unit}"));
        }
    })
}

/// The month `by` months after `date` (year, month).
fn shifted(date: (i64, i64), by: i64) -> (i64, i64) {
    let months = date.0 * 12 + date.1 - 1 + by;
    (months.div_euclid(12), months.rem_euclid(12) + 1)
}

/// A month (FLU-046): MM / YYYY with arrows to the months beside it, and a calendar of the
/// year's months. An empty one starts at `today`. `shown` stands in its place where given.
fn month_field(
    ui: &mut egui::Ui,
    i: &I18n,
    date: &mut Option<(i64, i64)>,
    today: (i64, i64),
    shown: Option<&str>,
) {
    let arrow = |ui: &mut egui::Ui, sign: &str, tip: &str| {
        ui.small_button(sign).on_hover_text(i.tr(tip)).clicked()
    };
    ui.horizontal(|ui| {
        if arrow(ui, "⏴", "Previous month") {
            *date = Some(date.map_or(today, |d| shifted(d, -1)));
        }
        let text = match (shown, *date) {
            (Some(s), _) => s.to_string(),
            (None, Some((y, m))) => format!("{m:02} / {y:04}"),
            (None, None) => "–".into(),
        };
        // The year the calendar shows, until a month is picked.
        let id = ui.scope_id().with("hose_calendar_year");
        ui.menu_button(text, |ui| {
            let own = date.map_or(today.0, |(y, _)| y);
            let mut year = ui.data(|d| d.get_temp::<i64>(id)).unwrap_or(own);
            ui.horizontal(|ui| {
                if arrow(ui, "⏴", "Previous year") {
                    year -= 1;
                }
                ui.strong(year.to_string());
                if arrow(ui, "⏵", "Next year") {
                    year += 1;
                }
            });
            ui.data_mut(|d| d.insert_temp(id, year));
            egui::Grid::new("hose_months").show(ui, |ui| {
                for m in 1..=12 {
                    if ui
                        .selectable_label(*date == Some((year, m)), format!("{m:02}"))
                        .clicked()
                    {
                        *date = Some((year, m));
                        ui.data_mut(|d| d.remove::<i64>(id));
                        ui.close();
                    }
                    if m % 4 == 0 {
                        ui.end_row();
                    }
                }
            });
            if ui.button(i.tr("No date")).clicked() {
                *date = None;
                ui.data_mut(|d| d.remove::<i64>(id));
                ui.close();
            }
        });
        if arrow(ui, "⏵", "Next month") {
            *date = Some(date.map_or(today, |d| shifted(d, 1)));
        }
    });
}

/// The bend of a fitting's construction type, degrees: 0 for a straight one.
fn bend(construction_type: &str) -> f32 {
    [90.0, 45.0]
        .into_iter()
        .find(|a| construction_type.ends_with(&a.to_string()))
        .unwrap_or(0.0)
}

/// Draws the outline of a hose end fitting of `construction_type` in `rect`: the hose from the
/// left, its ferrule, the nut and the bend its name tells. Shown where the scheme has no image.
fn sketch(ui: &egui::Ui, rect: egui::Rect, construction_type: &str) {
    use egui::{Stroke, vec2};
    let painter = ui.painter().with_clip_rect(rect);
    let ink = ui.visuals().text_color();
    let r = rect.shrink(4.0);
    let unit = r.height().min(r.width()) / 10.0;
    let start = r.left_center() + vec2(0.0, unit * 2.0);
    let elbow = start + vec2(r.width() * 0.55, 0.0);
    // The hose and its ferrule.
    let ferrule = start + vec2(r.width() * 0.25, 0.0);
    painter.line_segment(
        [start, ferrule],
        Stroke::new(unit * 2.4, ui.visuals().weak_text_color()),
    );
    painter.line_segment(
        [ferrule, ferrule + vec2(unit * 2.5, 0.0)],
        Stroke::new(unit * 3.0, ink),
    );
    // The pipe, bent up, and the nut across its end.
    let angle = bend(construction_type).to_radians();
    let along = vec2(angle.cos(), -angle.sin());
    let nut = elbow + along * unit * 2.5;
    painter.line_segment([ferrule, elbow], Stroke::new(unit * 1.2, ink));
    painter.circle_filled(elbow, unit * 0.6, ink);
    painter.line_segment([elbow, nut], Stroke::new(unit * 1.2, ink));
    painter.line_segment(
        [nut, nut + along * unit * 1.8],
        Stroke::new(unit * 3.4, ink),
    );
}

/// `fitting`'s picture in a box of `size` (FLU-047): its image, moving with `live`, else a
/// sketch of its bend.
fn picture(
    ui: &mut egui::Ui,
    images: &mut crate::image_ui::ImageCache,
    fitting: &Fitting,
    rect: egui::Rect,
    live: bool,
) {
    let file = std::path::Path::new(&fitting.image);
    let texture = if fitting.image.is_empty() {
        None
    } else if live {
        images.animated(ui.ctx(), file)
    } else {
        images.texture(ui.ctx(), file)
    };
    let size = texture.and_then(|t| {
        let [w, h] = ui.ctx().tex_manager().read().meta(t)?.size;
        (w > 0 && h > 0).then_some(egui::vec2(w as f32, h as f32))
    });
    match (texture, size) {
        (Some(t), Some(size)) => {
            let scale = (rect.width() / size.x).min(rect.height() / size.y);
            let at = egui::Rect::from_center_size(rect.center(), size * scale);
            let whole = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            ui.painter().image(t, at, whole, egui::Color32::WHITE);
        }
        _ => sketch(ui, rect, &fitting.construction_type),
    }
}

/// The torsion angle drawn (FLU-046): along the hose, the left fitting's elbow upwards and
/// the right one's turned from it clockwise by `angle`.
fn torsion_graphic(ui: &mut egui::Ui, i: &I18n, angle: f64) {
    use egui::{Stroke, vec2};
    let (rect, response) = ui.allocate_exact_size(vec2(72.0, 72.0), egui::Sense::hover());
    response.on_hover_text(i.tr(
        "Seen along the hose from its left end: the left fitting points up, the right one is turned clockwise by the torsion angle",
    ));
    let painter = ui.painter();
    let (weak, ink) = (ui.visuals().weak_text_color(), ui.visuals().hyperlink_color);
    let (c, r) = (rect.center(), 30.0);
    painter.circle_stroke(c, r, Stroke::new(1.0, weak));
    painter.circle_filled(c, 6.0, weak);
    let towards = |degrees: f64| {
        let a = degrees.to_radians() as f32;
        vec2(a.sin(), -a.cos())
    };
    painter.line_segment([c, c + towards(0.0) * r], Stroke::new(5.0, weak));
    painter.line_segment([c, c + towards(angle) * r], Stroke::new(3.0, ink));
    let steps = 24;
    let arc: Vec<egui::Pos2> = (0..=steps)
        .map(|k| c + towards(angle.rem_euclid(360.0) * f64::from(k) / f64::from(steps)) * r * 0.6)
        .collect();
    painter.line(arc, Stroke::new(1.5, ink));
}

/// Whether the scheme's free properties can be entered (FLU-046): some have values and the
/// type code names them.
fn free_offered(scheme: &Scheme) -> bool {
    scheme.free.iter().any(|f| {
        !f.values.is_empty()
            && scheme
                .format
                .iter()
                .any(|e| e.kind == ElementKind::Free && e.text == f.name)
    })
}

/// The Edit hose line window (FLU-046) and what it opens: the selection dialogs (FLU-047)
/// and the free properties.
fn edit_window(h: &mut HoseConfig, state: &mut AppState, i: &I18n, ctx: &egui::Context) {
    let Some(mut e) = h.edit.take() else {
        return;
    };
    let scheme = h.scheme.clone();
    let mut answer = None;
    let front = e.pick.is_none() && e.free.is_none();
    let (y, m, ..) = seized_core::datetime::utc(state.env.now());
    egui::Window::new(i.tr("Edit hose line"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("hose_edit").num_columns(2).show(ui, |ui| {
                ui.strong(i.tr("Hose group"));
                ui.end_row();
                let l = ui.label(i.tr("Working pressure"));
                let mixed = e.is_mixed(Field::Pressure);
                number_combo(
                    ui,
                    "hose_p",
                    &mut e.draft.pressure,
                    &scheme.pressures(),
                    mixed,
                    "bar",
                )
                .labelled_by(l.id);
                ui.end_row();
                let l = ui.label(i.tr("Nominal diameter"));
                let mixed = e.is_mixed(Field::Diameter);
                number_combo(
                    ui,
                    "hose_dn",
                    &mut e.draft.diameter,
                    &scheme.diameters,
                    mixed,
                    "mm",
                )
                .labelled_by(l.id);
                ui.end_row();
                hose_type_row(ui, i, &mut e, &scheme);
                let l = ui.label(i.tr("Hose line length"));
                let hint = e.shown(Field::Length, "");
                ui.add(egui::TextEdit::singleline(&mut e.length_text).hint_text(hint))
                    .on_hover_text(i.tr(
                        "With or without a unit; between the sealing heads, at elbows between their centre points",
                    ))
                    .labelled_by(l.id);
                ui.end_row();
                ui.strong(i.tr("Further specifications"));
                ui.end_row();
                let l = ui.label(i.tr("Manufacturer"));
                let shown = e.shown(Field::Manufacturer, &e.draft.manufacturer);
                if ui
                    .button(format!("{shown} …"))
                    .labelled_by(l.id)
                    .clicked()
                {
                    e.pick = Some(Pick::Manufacturer(e.draft.manufacturer.clone()));
                }
                ui.end_row();
                ui.label(i.tr("Manufacturing date"));
                let mixed = e.is_mixed(Field::Date).then_some(MIXED);
                month_field(ui, i, &mut e.draft.date, (y, m), mixed);
                ui.end_row();
                ui.label(i.tr("Pressure indication"));
                ui.horizontal(|ui| {
                    ui.radio_value(&mut e.draft.pressure_unit, PressureUnit::Bar, "bar");
                    ui.radio_value(&mut e.draft.pressure_unit, PressureUnit::MPa, "MPa");
                });
                ui.end_row();
                ui.label(i.tr("Identification"));
                ui.label(hose::identification(&e.draft));
                ui.end_row();
                fitting_rows(ui, i, &mut e, &scheme, &mut state.images);
                let l = ui.label(i.tr("Torsion angle"));
                picture_cell(ui, 72.0, |ui| {
                    let hint = e.shown(Field::Torsion, "");
                    ui.add(
                        egui::TextEdit::singleline(&mut e.torsion_text)
                            .desired_width(80.0)
                            .hint_text(hint),
                    )
                    .labelled_by(l.id);
                    if let Ok(Row { torsion: Some(t), .. }) = e.values(&scheme) {
                        torsion_graphic(ui, i, t);
                    }
                });
                ui.end_row();
                ui.label("");
                if ui
                    .add_enabled(
                        free_offered(&scheme),
                        egui::Button::new(i.tr("Free properties…")),
                    )
                    .on_disabled_hover_text(i.tr(
                        "The scheme has no free property with values in its type code format",
                    ))
                    .clicked()
                {
                    e.free = Some(e.draft.free.clone());
                }
                ui.end_row();
                ui.label(i.tr("Type code"));
                let code = e
                    .values(&scheme)
                    .ok()
                    .and_then(|row| hose::type_code(&row, &scheme));
                match code {
                    Some(code) => ui.monospace(code),
                    None => ui.weak(i.tr("Needs the hose line length")),
                };
                ui.end_row();
            });
            if let Some(e) = &h.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            answer = ui
                .add_enabled_ui(front, |ui| crate::app::ok_cancel(ui, i, "OK"))
                .inner
                .filter(|_| front);
        });
    pick_window(&mut e, &scheme, &mut state.images, i, ctx);
    free_window(&mut e, &scheme, i, ctx);
    if answer == Some(false) {
        h.error = None;
        return;
    }
    h.edit = Some(e);
    if answer == Some(true) {
        h.error = h.apply_edit().err();
    }
}

/// The hose types pressure and diameter offer, with their standards (FLU-046).
fn hose_type_row(ui: &mut egui::Ui, i: &I18n, e: &mut Edit, scheme: &Scheme) {
    let l = ui.label(i.tr("Hose type"));
    let types: Vec<&hose::HoseType> = match (e.draft.pressure, e.draft.diameter) {
        (Some(p), Some(dn)) => scheme.hose_types(p, dn),
        _ => Vec::new(),
    };
    let label = |t: &hose::HoseType| match t.standard.as_str() {
        "" => t.hose_type.clone(),
        standard => format!("{} ({standard})", t.hose_type),
    };
    let own = scheme
        .hose_type(&e.draft.hose_type)
        .map_or_else(|| e.draft.hose_type.clone(), label);
    let shown = e.shown(Field::HoseType, &own);
    ui.horizontal(|ui| {
        crate::widgets::choice(ui, "hose_type", &shown, |ui| {
            for t in &types {
                ui.selectable_value(&mut e.draft.hose_type, t.hose_type.clone(), label(t));
            }
        })
        .labelled_by(l.id);
        // A type chosen for another pressure or diameter stays, and says that it does not
        // bear them: the choice is the designer's.
        let own = &e.draft.hose_type;
        if !e.is_mixed(Field::HoseType)
            && e.draft.pressure.is_some()
            && e.draft.diameter.is_some()
            && !own.is_empty()
            && !types.iter().any(|t| t.hose_type == *own)
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                i.tr("Not offered for this pressure and diameter"),
            );
        }
    });
    ui.end_row();
}

/// A grid cell with a picture `height` high beside its field: a plain row starts out as high
/// as a field, so the picture would hang into the next row.
fn picture_cell(ui: &mut egui::Ui, height: f32, content: impl FnOnce(&mut egui::Ui)) {
    ui.allocate_ui_with_layout(
        egui::vec2(ui.available_width(), height),
        egui::Layout::left_to_right(egui::Align::Center),
        content,
    );
}

/// The two fittings with their pictures (FLU-046).
fn fitting_rows(
    ui: &mut egui::Ui,
    i: &I18n,
    e: &mut Edit,
    scheme: &Scheme,
    images: &mut crate::image_ui::ImageCache,
) {
    for (left, field, label) in [
        (true, Field::Left, "Fitting left"),
        (false, Field::Right, "Fitting right"),
    ] {
        let l = ui.label(i.tr(label));
        let (kind, series) = if left {
            (&e.draft.left, &e.draft.left_series)
        } else {
            (&e.draft.right, &e.draft.right_series)
        };
        let text = if kind.is_empty() || series.is_empty() {
            kind.clone()
        } else {
            format!("{kind} ({series})")
        };
        let shown = e.shown(field, &text);
        let fitting = scheme.fitting(kind, series);
        let first = scheme.series().first().map(|s| s.to_string());
        // The selection opens on the fitting there is.
        let pick = Pick::Fitting {
            left,
            series: fitting
                .map(|f| f.series.clone())
                .or(first)
                .unwrap_or_default(),
            at: fitting.map_or(0, |f| {
                scheme
                    .fittings
                    .iter()
                    .filter(|x| x.series == f.series)
                    .position(|x| x == f)
                    .unwrap_or(0)
            }),
        };
        let mixed = e.is_mixed(field);
        let mut open = false;
        picture_cell(ui, 48.0, |ui| {
            open = ui.button(format!("{shown} …")).labelled_by(l.id).clicked();
            if let Some(f) = fitting.filter(|_| !mixed) {
                let (rect, r) =
                    ui.allocate_exact_size(egui::vec2(90.0, 48.0), egui::Sense::hover());
                picture(ui, images, f, rect, r.hovered());
            }
        });
        if open {
            e.pick = Some(pick);
        }
        ui.end_row();
    }
}

/// The manufacturer and fitting selection windows (FLU-047).
fn pick_window(
    e: &mut Edit,
    scheme: &Scheme,
    images: &mut crate::image_ui::ImageCache,
    i: &I18n,
    ctx: &egui::Context,
) {
    match e.pick.take() {
        Some(Pick::Manufacturer(mut marked)) => {
            let mut answer = None;
            egui::Window::new(i.tr("Select manufacturer"))
                .collapsible(false)
                .show(ctx, |ui| {
                    egui::Grid::new("hose_mfr").striped(true).show(ui, |ui| {
                        ui.strong(i.tr("Short name"));
                        ui.strong(i.tr("Name"));
                        ui.end_row();
                        for m in &scheme.manufacturers {
                            let r = ui.selectable_label(marked == m.short, &m.short);
                            if r.clicked() {
                                marked.clone_from(&m.short);
                            }
                            if r.double_clicked() {
                                answer = Some(true);
                            }
                            ui.label(&m.long);
                            ui.end_row();
                        }
                    });
                    answer = answer.or(crate::app::ok_cancel(ui, i, "OK"));
                });
            match answer {
                Some(true) => e.draft.manufacturer = marked,
                Some(false) => {}
                None => e.pick = Some(Pick::Manufacturer(marked)),
            }
        }
        Some(Pick::Fitting {
            left,
            mut series,
            mut at,
        }) => {
            let count = |series: &str| {
                scheme
                    .fittings
                    .iter()
                    .filter(|f| f.series == series)
                    .count()
            };
            let mut answer = None;
            let window = egui::Window::new(i.tr("Select fitting")).collapsible(false);
            window.show(ctx, |ui| {
                let l = ui.label(i.tr("Series"));
                crate::widgets::choice(ui, "hose_series", &series.clone(), |ui| {
                    for s in scheme.series() {
                        if ui.selectable_value(&mut series, s.to_string(), s).changed() {
                            at = 0;
                        }
                    }
                })
                .labelled_by(l.id);
                at = fitting_cursor(ui, at, count(&series));
                let page = at / hose::PAGE_SIZE;
                let (shown, pages) = scheme.fittings_page(&series, page);
                egui::Grid::new("hose_fittings").show(ui, |ui| {
                    for (k, f) in shown.iter().enumerate() {
                        let k = page * hose::PAGE_SIZE + k;
                        let r = fitting_tile(ui, images, f, k == at);
                        if r.clicked() {
                            at = k;
                        }
                        if r.double_clicked() {
                            answer = Some(true);
                        }
                        if k % 2 == 1 {
                            ui.end_row();
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(page > 0, egui::Button::new("⏴"))
                        .on_hover_text(i.tr("Previous page"))
                        .clicked()
                    {
                        at = (page - 1) * hose::PAGE_SIZE;
                    }
                    ui.label(format!(
                        "{} {} {} {pages}",
                        i.tr("Page"),
                        page + 1,
                        i.tr("of")
                    ));
                    if ui
                        .add_enabled(page + 1 < pages, egui::Button::new("⏵"))
                        .on_hover_text(i.tr("Next page"))
                        .clicked()
                    {
                        at = (page + 1) * hose::PAGE_SIZE;
                    }
                });
                answer = answer.or(crate::app::ok_cancel(ui, i, "OK"));
            });
            let picked = scheme
                .fittings
                .iter()
                .filter(|f| f.series == series)
                .nth(at);
            match (answer, picked) {
                (Some(true), Some(f)) => {
                    let (kind, of) = if left {
                        (&mut e.draft.left, &mut e.draft.left_series)
                    } else {
                        (&mut e.draft.right, &mut e.draft.right_series)
                    };
                    kind.clone_from(&f.construction_type);
                    of.clone_from(&f.series);
                }
                (Some(_), _) => {}
                (None, _) => e.pick = Some(Pick::Fitting { left, series, at }),
            }
        }
        None => {}
    }
}

/// The fitting the cursor keys move to from `at` among `count` (FLU-047): in two columns,
/// a page at a time with Page up and Page down.
fn fitting_cursor(ui: &egui::Ui, at: usize, count: usize) -> usize {
    use egui::Key;
    let by = [
        (Key::ArrowLeft, -1),
        (Key::ArrowRight, 1),
        (Key::ArrowUp, -2),
        (Key::ArrowDown, 2),
        (Key::PageUp, -(hose::PAGE_SIZE as isize)),
        (Key::PageDown, hose::PAGE_SIZE as isize),
    ]
    .into_iter()
    .find(|(k, _)| ui.input(|inp| inp.key_pressed(*k)))
    .map_or(0, |(_, by)| by);
    let last = count.saturating_sub(1);
    match at.checked_add_signed(by) {
        Some(to) if to <= last => to,
        // Paging onto a last page that is not full stops at its last fitting.
        Some(_) if by == hose::PAGE_SIZE as isize => last,
        _ => at.min(last),
    }
}

/// A fitting of the selection (FLU-047): its picture, moving under the pointer or when
/// chosen, and its construction type.
fn fitting_tile(
    ui: &mut egui::Ui,
    images: &mut crate::image_ui::ImageCache,
    f: &Fitting,
    on: bool,
) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(150.0, 84.0), egui::Sense::click());
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, on, &f.construction_type)
    });
    let visuals = ui.style().interact_selectable(&r, on);
    ui.painter().rect(
        rect.shrink(1.0),
        visuals.corner_radius,
        visuals.weak_bg_fill,
        visuals.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let text = egui::Align2::CENTER_BOTTOM;
    ui.painter().text(
        rect.center_bottom() - egui::vec2(0.0, 4.0),
        text,
        &f.construction_type,
        egui::TextStyle::Body.resolve(ui.style()),
        visuals.text_color(),
    );
    let above = egui::Rect::from_min_max(
        rect.min + egui::vec2(6.0, 4.0),
        rect.max - egui::vec2(6.0, 22.0),
    );
    picture(ui, images, f, above, on || r.hovered());
    r
}

/// The free properties of the line (FLU-046): each with the values the scheme offers.
fn free_window(e: &mut Edit, scheme: &Scheme, i: &I18n, ctx: &egui::Context) {
    let Some(mut free) = e.free.take() else {
        return;
    };
    let mut answer = None;
    egui::Window::new(i.tr("Free properties"))
        .id(egui::Id::unique("hose_free_properties"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("hose_free_values")
                .num_columns(2)
                .show(ui, |ui| {
                    ui.strong(i.tr("Name"));
                    ui.strong(i.tr("Value"));
                    ui.end_row();
                    for f in &scheme.free {
                        let l = ui.label(&f.name);
                        let mut value = free.get(&f.name).cloned().unwrap_or_default();
                        crate::widgets::choice(ui, ("hose_free", &f.name), &value.clone(), |ui| {
                            ui.selectable_value(&mut value, String::new(), "–");
                            for v in &f.values {
                                ui.selectable_value(&mut value, v.clone(), v);
                            }
                        })
                        .labelled_by(l.id);
                        if value.is_empty() {
                            free.remove(&f.name);
                        } else {
                            free.insert(f.name.clone(), value);
                        }
                        ui.end_row();
                    }
                });
            answer = crate::app::ok_cancel(ui, i, "OK");
        });
    match answer {
        Some(true) => e.draft.free = free,
        Some(false) => {}
        None => e.free = Some(free),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn three_hose_lines_are_configured_and_written_back() {
        // FLU-041 acceptance through the app: read, block-edit, paste, close.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::FluidSchematic, "", "", "")
            .unwrap();
        let key = seized_core::cable::ConduitKind::HoseLine.definition_key();
        let mut ids = Vec::new();
        for dt in ["H1", "H2", "H3"] {
            let doc = &s.session().unwrap().doc;
            let (id, ch) = seized_core::function::create(
                doc,
                page,
                &key,
                &[(seized_core::identifier::Block::Device, dt.into())],
                &s.completion(),
            )
            .unwrap();
            s.project.as_mut().unwrap().session.commit("h", ch).unwrap();
            ids.push(id);
        }
        assert_eq!(s.open_hose_config().unwrap(), 3);
        let h = s.hose.as_mut().unwrap();
        // Configure the first line.
        h.selected = BTreeSet::from([0]);
        h.open_edit().unwrap();
        let e = h.edit.as_mut().unwrap();
        e.draft.pressure = Some(140.0);
        e.draft.diameter = Some(10.0);
        e.draft.hose_type = "2SN".into();
        e.length_text = "800".into();
        e.draft.manufacturer = "MFR1".into();
        e.draft.date = Some((2016, 8));
        e.draft.left = "N".into();
        e.draft.right = "N90".into();
        e.torsion_text = "90".into();
        h.apply_edit().unwrap();
        // Copy it, paste its technical data onto the others.
        h.copy();
        h.selected = BTreeSet::from([1, 2]);
        h.paste_technical().unwrap();
        assert_eq!(
            h.rows[1].full_dt, "-H2",
            "only the full DT remains different"
        );
        assert_eq!(h.rows[1].hose_type, "2SN");
        // Block-edit the length of two lines.
        h.open_edit().unwrap();
        h.edit.as_mut().unwrap().length_text = "1 m".into();
        h.apply_edit().unwrap();
        assert_eq!(h.rows[2].length, Some(1000.0));
        assert_eq!(h.rows[2].manufacturer, "MFR1", "unchanged fields kept");
        assert!(s.close_hose_config().unwrap().is_empty());
        assert!(s.hose.is_none());
        let doc = &s.session().unwrap().doc;
        let parts = |id| {
            seized_core::part_reference::rows(doc, id)
                .into_iter()
                .map(|r| r.number)
                .collect::<Vec<_>>()
        };
        assert_eq!(parts(ids[0]), ["N", "N90", "2SN", "2SN/10NN90/800/90"]);
        assert_eq!(parts(ids[2])[3], "2SN/10NN90/1000/90");
        assert_eq!(
            doc.get(ids[1]).unwrap().text(hose::IDENTIFICATION_KEY),
            "MFR1 / 140 bar / 1608"
        );
    }

    #[test]
    fn exported_rows_edited_and_reimported_write_back_by_full_dt() {
        // FLU-042 acceptance: export, edit in a spreadsheet, re-import shows the edits;
        // FLU-043: an imported row reaches the hose line of its full DT with four part rows.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::FluidSchematic, "", "", "")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let (id, ch) = seized_core::function::create(
            doc,
            page,
            &seized_core::cable::ConduitKind::HoseLine.definition_key(),
            &[(seized_core::identifier::Block::Device, "H1".into())],
            &s.completion(),
        )
        .unwrap();
        s.project.as_mut().unwrap().session.commit("h", ch).unwrap();
        s.open_hose_config().unwrap();
        let file = tmp.path().join("hoses.txt");
        assert_eq!(s.export_hose_rows(&file).unwrap(), 1);
        // A spreadsheet edit: data typed into the row, as the design department would.
        let bytes = std::fs::read(&file).unwrap();
        let mut table = crate::external_edit_ui::decode(&file, &bytes).unwrap();
        for (col, v) in [
            (1, "140"),
            (2, "10"),
            (3, "2SN"),
            (4, "800"),
            (5, "MFR1"),
            (6, "08/2016"),
            (8, "N"),
            (9, "N90"),
            (10, "90"),
        ] {
            table[1][col] = v.into();
        }
        std::fs::write(
            &file,
            crate::external_edit_ui::encode(
                seized_core::external_edit::FileType::UnicodeText,
                &table,
            ),
        )
        .unwrap();
        // A fresh configurator over nothing: the rows come from the file alone.
        s.hose.as_mut().unwrap().rows.clear();
        assert_eq!(s.import_hose_rows(&file).unwrap(), 1);
        let h = s.hose.as_ref().unwrap();
        assert_eq!(h.rows[0].function, None);
        assert_eq!(h.rows[0].length, Some(800.0));
        assert!(s.close_hose_config().unwrap().is_empty());
        let doc = &s.session().unwrap().doc;
        let parts: Vec<String> = seized_core::part_reference::rows(doc, id)
            .into_iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(parts, ["N", "N90", "2SN", "2SN/10NN90/800/90"]);
    }
}
