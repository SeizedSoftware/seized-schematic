//! Display configurations in the desktop (T10.70, T10.71, T14.24; spec HDOC-011 to HDOC-018):
//! the window managing the project's sets, with the settings, decorations and item numbers of
//! the chosen one by kind of object, and the drawing's own part of it in the Nailboard
//! window.

use eframe::egui;
use seized_core::action::{ActionDef, ActionError, ActionRegistry};
use seized_core::color::Background;
use seized_core::formula::{Formula, Opener, Type};
use seized_core::harness_display::{self as dc, Decoration, DisplaySet, Setting};
use seized_core::harness_display_schema as schema;
use seized_core::harness_prefs::DISPLAY_DIR_SETTING;
use seized_core::object::{Document, Object, ObjectId};

use crate::harness_chooser_ui::Purpose;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::state::AppState;

/// The action opening the window.
pub const ACTION: &str = "harness.display_configurations";

/// Which formula of a decoration is being edited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Place {
    Text,
    Value,
    ValueShown,
    SymbolShown,
}

impl Place {
    const ALL: [(Place, &'static str); 4] = [
        (Place::Text, "Text shown when"),
        (Place::Value, "External value"),
        (Place::ValueShown, "External value shown when"),
        (Place::SymbolShown, "Symbol shown when"),
    ];

    fn of(self, d: &mut Decoration) -> &mut Option<Formula> {
        match self {
            Place::Text => &mut d.condition,
            Place::Value => &mut d.value,
            Place::ValueShown => &mut d.value_condition,
            Place::SymbolShown => &mut d.symbol_condition,
        }
    }

    fn wants(self) -> Type {
        if self == Place::Value {
            Type::Text
        } else {
            Type::Bool
        }
    }
}

/// A decoration being edited: its place in the set's list, none for a new one.
#[derive(Debug, Clone)]
struct Draft {
    at: Option<usize>,
    decoration: Decoration,
    formula: Option<(Place, Formula)>,
}

/// The window: the set it shows, the kind of object, and what is being typed.
#[derive(Debug, Clone, Default)]
pub struct DisplayWindow {
    chosen: String,
    cable_drawing: bool,
    group: Option<&'static str>,
    name: String,
    path: String,
    decorated: usize,
    draft: Option<Draft>,
}

impl AppState {
    /// Part `number` (`variant`) of the library, stored in the project with it, as the wire
    /// symbol of the configuration being edited (HPRT-039) or the symbol of the decoration
    /// being edited (HDOC-016).
    pub(crate) fn set_display_symbol(
        &mut self,
        number: &str,
        variant: &str,
        decoration: bool,
    ) -> Result<(), String> {
        let wanted = [(number.to_string(), variant.to_string())];
        let mut cs = seized_core::part_reference::store_parts(
            self.project_doc()?,
            self.library_doc()?,
            &wanted,
        )?;
        let w = self
            .harness_display
            .as_mut()
            .ok_or("The display configurations are closed")?;
        if decoration {
            let draft = w.draft.as_mut().ok_or("No decoration is being edited")?;
            draft.decoration.symbol = number.to_string();
            if cs.is_empty() {
                return Ok(());
            }
            return self.harness_project_commit("Store part", cs);
        }
        let set = w.chosen.clone();
        self.display_sets("Wire symbols", |d| {
            let mut set = dc::named(d, &set).ok_or("The display configuration is gone")?;
            set.set(SYMBOL_PART, Setting::Text(number.to_string()))?;
            cs.extend(dc::put(d, set)?);
            Ok(cs)
        })
    }
}

impl DisplayWindow {
    /// The window on set `chosen`, showing the kinds of a cable drawing or of a nailboard.
    pub fn new(chosen: String, cable_drawing: bool) -> Self {
        DisplayWindow {
            chosen,
            cable_drawing,
            ..Default::default()
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            ACTION,
            "Display configurations…",
            "How nailboards and cable drawings show each kind of object",
        ),
        |s: &mut AppState, _| s.open_display_configurations().map_err(ActionError::Failed),
    );
    r.enabled_when(ACTION, AppState::has_project);
}

impl AppState {
    /// The window on the open drawing's set, or on the project's default.
    pub fn open_display_configurations(&mut self) -> Result<(), String> {
        let doc = self.project_doc()?;
        let board = self.harness_nailboard.and_then(|b| doc.get(b));
        self.harness_display = Some(DisplayWindow::new(
            board.map_or_else(|| dc::default_name(doc), |b| dc::active(doc, b).name),
            board.is_some_and(seized_core::harness_nailboard::is_cable_drawing),
        ));
        Ok(())
    }
}

/// The drawing's part of it in the Nailboard window (HDOC-018): the set it is drawn by,
/// applying another, and what keeps its own look.
pub fn section(
    ui: &mut egui::Ui,
    doc: &Document,
    o: &Object,
    i: &I18n,
    board: ObjectId,
    has_selection: bool,
    asks: &mut Vec<Ask>,
) {
    egui::CollapsingHeader::new(i.tr("Display configuration"))
        .id_salt("harness_board_display")
        .show(ui, |ui| {
            let current = dc::active(doc, o).name;
            ui.horizontal(|ui| {
                let l = ui.label(i.tr("Drawn by"));
                let mut chosen = current.clone();
                egui::ComboBox::from_id_salt(("harness_display_set", board))
                    .selected_text(&current)
                    .show_ui(ui, |ui| {
                        for s in dc::sets(doc) {
                            ui.selectable_value(&mut chosen, s.name.clone(), s.name);
                        }
                    })
                    .response
                    .labelled_by(l.id);
                if chosen != current || ui.button(i.tr("Apply")).clicked() {
                    asks.push(Box::new(move |s: &mut AppState| {
                        s.apply_display_set(board, &chosen)
                    }));
                }
                if ui.button(i.tr("Edit…")).clicked() {
                    asks.push(Box::new(|s: &mut AppState| s.open_display_configurations()));
                }
            });
            ui.horizontal(|ui| {
                for (label, on) in [
                    ("Avoid display configuration", true),
                    ("Follow display configuration", false),
                ] {
                    if ui
                        .add_enabled(has_selection, egui::Button::new(i.tr(label)))
                        .clicked()
                    {
                        asks.push(Box::new(move |s: &mut AppState| s.set_avoid_display(on)));
                    }
                }
            });
        });
}

/// The window, when open.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut w) = state.harness_display.take() else {
        return;
    };
    let Ok(doc) = state.project_doc() else { return };
    let i = state.i18n.clone();
    let bg = Background::from_key(&state.settings.text("user.graphics.background"));
    let mut asks: Vec<Ask> = Vec::new();
    let mut open = true;
    let sets = dc::sets(doc);
    if !sets.iter().any(|s| s.name == w.chosen) {
        w.chosen = dc::default_name(doc);
    }
    egui::Window::new(i.tr("Display configurations"))
        .id(egui::Id::unique("harness_display_configurations"))
        .default_size([640.0, 520.0])
        .open(&mut open)
        .show(ctx, |ui| {
            sets_bar(ui, doc, &i, &sets, &mut w, &mut asks);
            ui.separator();
            let Some(set) = sets.iter().find(|s| s.name == w.chosen) else {
                return;
            };
            ui.horizontal_top(|ui| {
                kinds(ui, &i, &mut w);
                ui.separator();
                // The scroll area lays its page out as the row around it would.
                ui.vertical(|ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("harness_display_page")
                        .auto_shrink([false, false])
                        .show(ui, |ui| page(ui, &i, bg, set, &mut w, &mut asks));
                });
            });
        });
    if open {
        state.harness_display = Some(w);
    }
    for a in asks {
        if let Err(e) = a(state) {
            state.report_error(e);
        }
    }
}

/// The page of the group chosen at the left.
fn page(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    set: &DisplaySet,
    w: &mut DisplayWindow,
    asks: &mut Vec<Ask>,
) {
    match w.group {
        Some(DECORATIONS) => decorations(ui, i, bg, set, w, asks),
        Some(NUMBERS) => numbering(ui, i, set, asks),
        Some(TABLES) => {
            let mut error = None;
            if let Some((kind, s)) =
                crate::harness_table_ui::defaults(ui, i, bg, set, w.cable_drawing, &mut error)
            {
                put(set, asks, "Table settings", move |set| {
                    set.tables.insert(kind.key().to_string(), s);
                    Ok(())
                });
            }
            if let Some(e) = error {
                asks.push(Box::new(move |_: &mut AppState| Err(e)));
            }
        }
        g => settings(ui, i, bg, set, w.cable_drawing, g, asks),
    }
}

const DECORATIONS: &str = "Decorations";
const NUMBERS: &str = "Item numbers";
const TABLES: &str = "Tables";

/// The sets: choosing, naming, adding, copying and deleting them, and their files
/// (HDOC-011).
fn sets_bar(
    ui: &mut egui::Ui,
    doc: &Document,
    i: &I18n,
    sets: &[DisplaySet],
    w: &mut DisplayWindow,
    asks: &mut Vec<Ask>,
) {
    let default = dc::default_name(doc);
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Display configuration"));
        egui::ComboBox::from_id_salt("harness_display_sets")
            .selected_text(&w.chosen)
            .show_ui(ui, |ui| {
                for s in sets {
                    ui.selectable_value(&mut w.chosen, s.name.clone(), &s.name);
                }
            })
            .response
            .labelled_by(l.id);
        if w.chosen == default {
            ui.weak(i.tr("Default"));
        } else if ui.button(i.tr("Set as default")).clicked() {
            let n = w.chosen.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.display_sets("Set as default", |d| dc::set_default(d, &n))
            }));
        }
        if ui
            .add_enabled(sets.len() > 1, egui::Button::new(i.tr("Delete")))
            .clicked()
        {
            let n = w.chosen.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.display_sets("Delete display configuration", |d| dc::delete(d, &n))
            }));
        }
        ui.separator();
        ui.selectable_value(&mut w.cable_drawing, false, i.tr("Nailboard"));
        ui.selectable_value(&mut w.cable_drawing, true, i.tr("Cable drawing"));
    });
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name"));
        ui.add(egui::TextEdit::singleline(&mut w.name).desired_width(160.0))
            .labelled_by(l.id);
        let n = w.name.trim().to_string();
        let named = !n.is_empty();
        // The window goes on to the set a command makes.
        let then = |label: &'static str, ui: &mut egui::Ui, w: &mut DisplayWindow| {
            let hit = ui
                .add_enabled(named, egui::Button::new(i.tr(label)))
                .clicked();
            hit.then(|| std::mem::replace(&mut w.chosen, n.clone()))
        };
        if then("Add", ui, w).is_some() {
            let n = n.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.display_sets("Add display configuration", |d| {
                    if dc::named(d, &n).is_some() {
                        return Err(format!("There is a set {n} already"));
                    }
                    dc::put(d, DisplaySet::new(&n))
                })
            }));
        }
        if let Some(from) = then("Clone", ui, w) {
            let n = n.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                s.display_sets("Clone display configuration", |d| {
                    dc::clone_set(d, &from, &n)
                })
            }));
        }
        if let Some(from) = then("Rename", ui, w) {
            asks.push(Box::new(move |s: &mut AppState| {
                s.display_sets("Rename display configuration", |d| dc::rename(d, &from, &n))
            }));
        }
        ui.separator();
        let l = ui.label(i.tr("File"));
        ui.add(egui::TextEdit::singleline(&mut w.path).desired_width(160.0))
            .labelled_by(l.id);
        let typed = w.path.trim().to_string();
        if ui.button(i.tr("Export")).clicked() {
            let (typed, n) = (typed.clone(), w.chosen.clone());
            asks.push(Box::new(move |s: &mut AppState| {
                let p = s.harness_dir(DISPLAY_DIR_SETTING).join(typed);
                let text = dc::export(s.project_doc()?, &n)?;
                std::fs::write(&p, text).map_err(|e| format!("{}: {e}", p.display()))
            }));
        }
        if ui.button(i.tr("Import")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                let p = s.harness_dir(DISPLAY_DIR_SETTING).join(typed);
                let text =
                    std::fs::read_to_string(&p).map_err(|e| format!("{}: {e}", p.display()))?;
                s.display_sets("Import display configuration", |d| dc::import(d, &text))
            }));
        }
    });
}

/// The kinds of object, with the decorations, item numbers and tables below them.
fn kinds(ui: &mut egui::Ui, i: &I18n, w: &mut DisplayWindow) {
    ui.vertical(|ui| {
        ui.set_width(190.0);
        let mut groups: Vec<&'static str> = Vec::new();
        for d in schema::SCHEMA
            .iter()
            .filter(|d| d.on.applies(w.cable_drawing))
        {
            if !groups.contains(&d.group) {
                groups.push(d.group);
            }
        }
        if w.group
            .is_none_or(|g| !groups.contains(&g) && ![DECORATIONS, NUMBERS, TABLES].contains(&g))
        {
            w.group = groups.first().copied();
        }
        for g in groups {
            ui.selectable_value(&mut w.group, Some(g), i.tr(g));
        }
        ui.separator();
        for g in [DECORATIONS, NUMBERS, TABLES] {
            ui.selectable_value(&mut w.group, Some(g), i.tr(g));
        }
    });
}

/// A colour: its swatch, and the palette on a click. Whether another was chosen.
pub(crate) fn color(ui: &mut egui::Ui, i: &I18n, bg: Background, c: &mut i64, name: &str) -> bool {
    let index = u8::try_from(*c).unwrap_or(0);
    let r = crate::color_ui::swatch(ui, index, bg, false, name);
    let mut changed = false;
    egui::Popup::menu(&r).show(|ui| {
        egui::Grid::new(("harness_display_palette", name))
            .spacing([2.0, 2.0])
            .show(ui, |ui| {
                for n in 0..=255u8 {
                    let label = format!("{} {n}", i.tr("Colour"));
                    if crate::color_ui::swatch(ui, n, bg, n == index, &label).clicked() {
                        *c = i64::from(n);
                        changed = true;
                    }
                    if n % 16 == 15 {
                        ui.end_row();
                    }
                }
            });
    });
    changed
}

/// The setting naming the wire symbol of a configuration (HPRT-039).
const SYMBOL_PART: &str = "wire_symbol.part";

/// The part whose 2D symbol is drawn: chosen from the library, cleared here. Whether it was.
fn library_symbol(
    ui: &mut egui::Ui,
    i: &I18n,
    number: &mut String,
    purpose: Purpose,
    asks: &mut Vec<Ask>,
) -> bool {
    ui.horizontal(|ui| {
        ui.label(if number.is_empty() {
            i.tr("None")
        } else {
            number.as_str()
        });
        if ui.small_button(i.tr("Choose from library…")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| s.choose_part(purpose)));
        }
        let clear = !number.is_empty() && ui.small_button(i.tr("Clear")).clicked();
        if clear {
            number.clear();
        }
        clear
    })
    .inner
}

/// The settings of one kind of object; switches hide what they turn off (HDOC-012).
fn settings(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    set: &DisplaySet,
    cable_drawing: bool,
    group: Option<&'static str>,
    asks: &mut Vec<Ask>,
) {
    egui::Grid::new("harness_display_settings")
        .num_columns(2)
        .show(ui, |ui| {
            for def in set
                .shown(cable_drawing)
                .into_iter()
                .filter(|d| Some(d.group) == group)
            {
                let l = ui.label(i.tr(def.label));
                let mut v = set.get(&def.key);
                let changed = match &mut v {
                    Setting::Color(c) => color(ui, i, bg, c, i.tr(def.label)),
                    Setting::Bool(b) => ui.checkbox(b, "").labelled_by(l.id).changed(),
                    Setting::Number(x) => {
                        let drag = egui::DragValue::new(x);
                        // A font is a number too, but one of a list.
                        let drag = if def.key.ends_with(".font") {
                            drag.speed(0.1).max_decimals(0)
                        } else {
                            drag.speed(0.5)
                        };
                        ui.add(drag).labelled_by(l.id).changed()
                    }
                    Setting::Text(t) if def.key == SYMBOL_PART => {
                        library_symbol(ui, i, t, Purpose::WireSymbol, asks)
                    }
                    Setting::Text(t) if def.choices.is_empty() => {
                        crate::widgets::kept_line(ui, &def.key, &l, t)
                    }
                    Setting::Text(t) => {
                        let before = t.clone();
                        egui::ComboBox::from_id_salt(&def.key)
                            .selected_text(i.tr(t))
                            .show_ui(ui, |ui| {
                                for c in &def.choices {
                                    ui.selectable_value(t, (*c).to_string(), i.tr(c));
                                }
                            })
                            .response
                            .labelled_by(l.id);
                        *t != before
                    }
                };
                if changed {
                    put(set, asks, "Display configuration", move |s| {
                        s.set(&def.key, v)
                    });
                }
                ui.end_row();
            }
        });
}

/// Stores `set` changed by `change`.
fn put(
    set: &DisplaySet,
    asks: &mut Vec<Ask>,
    label: &'static str,
    change: impl FnOnce(&mut DisplaySet) -> Result<(), String> + 'static,
) {
    let mut edited = set.clone();
    asks.push(Box::new(move |s: &mut AppState| {
        change(&mut edited)?;
        s.display_sets(label, |d| dc::put(d, edited))
    }));
}

/// The decorations of the chosen kind of object, and the one being edited (HDOC-016).
fn decorations(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    set: &DisplaySet,
    w: &mut DisplayWindow,
    asks: &mut Vec<Ask>,
) {
    let (kind, label) = dc::DECORATED[w.decorated.min(dc::DECORATED.len() - 1)];
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Decorate"));
        egui::ComboBox::from_id_salt("harness_decorated")
            .selected_text(i.tr(label))
            .show_ui(ui, |ui| {
                for (n, (_, l)) in dc::DECORATED.iter().enumerate() {
                    if ui.selectable_value(&mut w.decorated, n, i.tr(l)).clicked() {
                        w.draft = None;
                    }
                }
            })
            .response
            .labelled_by(l.id);
        if crate::widgets::add_button(ui, i.tr("Add decoration"), true) {
            w.draft = Some(Draft {
                at: None,
                decoration: Decoration::new(""),
                formula: None,
            });
        }
    });
    for (k, d) in set.decorations.get(kind).into_iter().flatten().enumerate() {
        ui.horizontal(|ui| {
            let value = d.value.as_ref().map(Formula::describe).unwrap_or_default();
            ui.label(format!(
                "{} – {} {value} ({})",
                d.name,
                d.text,
                i.tr(d.orientation.label())
            ));
            if ui.small_button(i.tr("Edit…")).clicked() {
                w.draft = Some(Draft {
                    at: Some(k),
                    decoration: d.clone(),
                    formula: None,
                });
            }
            if ui.small_button(i.tr("Remove")).clicked() {
                w.draft = None;
                put(set, asks, "Decorations", move |s| {
                    if let Some(v) = s.decorations.get_mut(kind) {
                        v.remove(k);
                    }
                    Ok(())
                });
            }
        });
    }
    let Some(mut draft) = w.draft.take() else {
        return;
    };
    ui.separator();
    if draft_form(ui, i, bg, kind, &mut draft, asks) {
        w.draft = Some(draft);
        return;
    }
    // Closed by OK: a name is there; closed by Cancel: it was emptied.
    if !draft.decoration.name.is_empty() {
        put(set, asks, "Decorations", move |s| {
            let v = s.decorations.entry(kind.into()).or_default();
            match draft.at.and_then(|k| v.get_mut(k)) {
                Some(d) => *d = draft.decoration,
                None => v.push(draft.decoration),
            }
            Ok(())
        });
    }
}

/// The fields of the decoration being edited; false once it is closed.
fn draft_form(
    ui: &mut egui::Ui,
    i: &I18n,
    bg: Background,
    kind: &'static str,
    draft: &mut Draft,
    asks: &mut Vec<Ask>,
) -> bool {
    let d = &mut draft.decoration;
    egui::Grid::new("harness_decoration_grid").show(ui, |ui| {
        for (label, v) in [("Name", &mut d.name), ("Text", &mut d.text)] {
            let l = ui.label(i.tr(label));
            ui.text_edit_singleline(v).labelled_by(l.id);
            ui.end_row();
        }
        ui.label(i.tr("2D symbol of part"));
        library_symbol(ui, i, &mut d.symbol, Purpose::Decoration, asks);
        ui.end_row();
        for (place, label) in Place::ALL {
            ui.label(i.tr(label));
            ui.horizontal(|ui| {
                let f = place.of(d);
                let shown = match (f.as_ref(), place) {
                    (Some(f), _) => f.describe(),
                    (None, Place::Text) => i.tr("Always").to_string(),
                    (None, Place::Value) => i.tr("None").to_string(),
                    (None, _) => i.tr("With the text").to_string(),
                };
                ui.label(shown);
                if ui.small_button(i.tr("Formula…")).clicked() {
                    draft.formula = Some((place, f.clone().unwrap_or_default()));
                }
                if f.is_some() && ui.small_button(i.tr("Clear")).clicked() {
                    *f = None;
                }
            });
            ui.end_row();
        }
        let l = ui.label(i.tr("Orientation"));
        egui::ComboBox::from_id_salt("harness_decoration_orientation")
            .selected_text(i.tr(d.orientation.label()))
            .show_ui(ui, |ui| {
                for o in dc::Orientation::ALL {
                    ui.selectable_value(&mut d.orientation, o, i.tr(o.label()));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        let l = ui.label(i.tr("Alignment"));
        egui::ComboBox::from_id_salt("harness_decoration_alignment")
            .selected_text(i.tr(d.alignment.label()))
            .show_ui(ui, |ui| {
                for a in dc::Alignment::ALL {
                    ui.selectable_value(&mut d.alignment, a, i.tr(a.label()));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        ui.label(i.tr("Color"));
        color(ui, i, bg, &mut d.color, i.tr("Color"));
        ui.end_row();
        for (label, v) in [("Font", &mut d.font), ("Priority", &mut d.priority)] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v)).labelled_by(l.id);
            ui.end_row();
        }
        for (label, v, suffix) in [
            ("Text size", &mut d.size, " mm"),
            ("Margin", &mut d.margin, " mm"),
            ("Rotation", &mut d.rotation, " °"),
        ] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).speed(0.5).suffix(suffix))
                .labelled_by(l.id);
            ui.end_row();
        }
    });
    if let Some((place, f)) = &mut draft.formula {
        let place = *place;
        match crate::formula_ui::editor(ui, i, Opener::Decoration(kind), f, place.wants()) {
            Some(true) => {
                let f = f.clone();
                *place.of(&mut draft.decoration) = Some(f);
                draft.formula = None;
            }
            Some(false) => draft.formula = None,
            None => {}
        }
        // The formula's own buttons come first.
        return true;
    }
    let d = &mut draft.decoration;
    let mut open = true;
    ui.horizontal(|ui| {
        let ready = !d.name.trim().is_empty();
        if ui
            .add_enabled(ready, egui::Button::new(i.tr("OK")))
            .clicked()
        {
            d.name = d.name.trim().to_string();
            open = false;
        }
        if ui.button(i.tr("Cancel")).clicked() {
            d.name.clear();
            open = false;
        }
    });
    open
}

/// Item numbering per part type: prefix, suffix and range delimiter (HDOC-015).
fn numbering(ui: &mut egui::Ui, i: &I18n, set: &DisplaySet, asks: &mut Vec<Ask>) {
    use seized_core::harness_library::ItemType;
    egui::Grid::new("harness_numbering_grid").show(ui, |ui| {
        let heads = ["Type", "Prefix", "Suffix", "Delimiter"].map(|h| ui.strong(i.tr(h)));
        ui.end_row();
        for t in ItemType::ALL {
            let key = t.key().to_string();
            let mut n = set.numbering.get(&key).cloned().unwrap_or_default();
            ui.label(i.tr(t.label()));
            let mut changed = false;
            for (l, v) in heads[1..]
                .iter()
                .zip([&mut n.prefix, &mut n.suffix, &mut n.delimiter])
            {
                changed |= crate::widgets::kept_line(ui, (l.id, &key), l, v);
            }
            if changed {
                put(set, asks, "Item numbers", move |s| {
                    if n == dc::Numbering::default() {
                        s.numbering.remove(&key);
                    } else {
                        s.numbering.insert(key, n);
                    }
                    Ok(())
                });
            }
            ui.end_row();
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Checked;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    fn open(tmp: &std::path::Path) -> Harness<'static, Checked> {
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp);
        s.harness_nailboard = Some(board);
        s.open_display_configurations().unwrap();
        let mut h = Harness::builder()
            .with_size([1000.0, 800.0])
            .build_ui_state(|ui: &mut egui::Ui, s: &mut Checked| window(s, ui.ctx()), s);
        h.run();
        h
    }

    fn click(h: &mut Harness<'static, Checked>, label: &str) {
        h.get_by_label(label).click();
        h.run();
    }

    fn set(h: &Harness<'static, Checked>) -> DisplaySet {
        dc::named(h.state().project_doc().unwrap(), dc::STANDARD).unwrap()
    }

    #[test]
    fn every_kind_of_object_has_its_page_in_both_drawings() {
        // HDOC-013: each kind is reached, and each setting of it is on its page.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = open(tmp.path());
        for (drawing, cable) in [("Nailboard", false), ("Cable drawing", true)] {
            click(&mut h, drawing);
            let mut groups: Vec<&str> = Vec::new();
            for d in set(&h).shown(cable) {
                if !groups.contains(&d.group) {
                    groups.push(d.group);
                }
            }
            assert!(groups.len() > 10, "{groups:?}");
            for g in groups {
                h.state_mut().harness_display.as_mut().unwrap().group = Some(g);
                h.run();
                for d in set(&h).shown(cable).iter().filter(|d| d.group == g) {
                    assert!(
                        h.query_all_by_label(d.label).next().is_some(),
                        "{g}: {}",
                        d.label
                    );
                }
            }
        }
    }

    #[test]
    fn the_settings_of_tables_stand_below_each_other() {
        // In a row they ran out of the window.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = open(tmp.path());
        click(&mut h, TABLES);
        let at = |label| h.get_by_label(label).rect().min;
        let (kind, title, header) = (at("Kind of table"), at("Use title"), at("Use header"));
        assert!(kind.y < title.y && title.y < header.y);
        assert_eq!(title.x, header.x);
    }

    #[test]
    fn a_colour_is_chosen_from_the_palette() {
        // HDOC-013: a colour is picked by eye and stored in the set.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = open(tmp.path());
        let def = set(&h)
            .shown(false)
            .into_iter()
            .find(|d| matches!(d.default, Setting::Color(_)))
            .unwrap();
        h.state_mut().harness_display.as_mut().unwrap().group = Some(def.group);
        h.run();
        h.get_all_by_label(def.label).last().unwrap().click();
        h.run();
        click(&mut h, "Colour 3");
        assert_eq!(set(&h).color(&def.key), 3);
    }

    #[test]
    fn a_decoration_is_written_with_a_formula_for_its_condition() {
        // HDOC-016: name, text and the condition the formula editor makes.
        let tmp = tempfile::tempdir().unwrap();
        let mut h = open(tmp.path());
        click(&mut h, DECORATIONS);
        click(&mut h, "Add decoration");
        {
            let w = h.state_mut().harness_display.as_mut().unwrap();
            let d = &mut w.draft.as_mut().unwrap().decoration;
            d.name = "Sealed".into();
            d.text = "S".into();
        }
        h.run();
        click(&mut h, "OK");
        let (kind, _) = dc::DECORATED[0];
        let stored = set(&h).decorations[kind].clone();
        assert_eq!(stored.len(), 1);
        assert_eq!(
            (stored[0].name.as_str(), stored[0].text.as_str()),
            ("Sealed", "S")
        );
        click(&mut h, "Edit…");
        click(&mut h, "Cancel");
        assert_eq!(set(&h).decorations[kind], stored);
        click(&mut h, "Remove");
        assert!(set(&h).decorations[kind].is_empty());
    }
}
