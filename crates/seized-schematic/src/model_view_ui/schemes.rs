//! The scheme dialogs of model views (P3D-056, P3D-057): what labels the items of a view, which
//! items it selects by itself and what it dimensions.

use eframe::egui;
use seized_core::numbering::{Schemes, write_schemes};
use seized_core::value::Value;
use seized_core::view_dimensions::{self as vd, Corner, Dimensioning, Row, Start};
use seized_core::view_schemes::{self as vs, Items, LabelRow, Labeling, Selection};

use crate::function_definitions_ui::{Answer, DefinitionsDialog, dialog_ui};
use crate::i18n::I18n;
use crate::numbering_ui::{scheme_action, scheme_toolbar};
use crate::state::AppState;

/// The schemes of one kind being edited.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemesDialog {
    pub scheme: Option<String>,
    pub schemes: Of,
    name: String,
    description: String,
    row: Option<usize>,
    /// A dimensioning scheme's Items tab instead of its Dimensioning tab.
    items_tab: bool,
    /// The row whose function definition is being chosen.
    choosing: Option<(usize, DefinitionsDialog)>,
    error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Of {
    Labeling(Schemes<Labeling>),
    Selection(Schemes<Selection>),
    Dimensioning(Schemes<Dimensioning>),
}

impl SchemesDialog {
    fn new(schemes: Of, current: &str) -> SchemesDialog {
        let known = match &schemes {
            Of::Labeling(s) => s.contains_key(current),
            Of::Selection(s) => s.contains_key(current),
            Of::Dimensioning(s) => s.contains_key(current),
        };
        SchemesDialog {
            scheme: Some(if known { current } else { vs::DEFAULT }.to_string()),
            schemes,
            name: String::new(),
            description: String::new(),
            row: None,
            items_tab: false,
            choosing: None,
            error: None,
        }
    }

    pub fn labeling(state: &AppState, current: &str) -> SchemesDialog {
        Self::new(Of::Labeling(vs::labeling_schemes(&state.settings)), current)
    }

    pub fn selection(state: &AppState, current: &str) -> SchemesDialog {
        Self::new(
            Of::Selection(vs::selection_schemes(&state.settings)),
            current,
        )
    }

    pub fn dimensioning(state: &AppState, current: &str) -> SchemesDialog {
        Self::new(Of::Dimensioning(vd::schemes(&state.settings)), current)
    }

    pub fn title(&self) -> &'static str {
        match self.schemes {
            Of::Labeling(_) => "Item labeling",
            Of::Selection(_) => "Item selection scheme",
            Of::Dimensioning(_) => "Automatic dimensioning",
        }
    }
}

impl AppState {
    pub fn save_view_schemes(&mut self, d: &SchemesDialog) -> Result<(), String> {
        let (setting, text) = match &d.schemes {
            Of::Labeling(s) => (vs::LABELING_SETTING, write_schemes(s)),
            Of::Selection(s) => (vs::SELECTION_SETTING, write_schemes(s)),
            Of::Dimensioning(s) => (vd::SETTING, write_schemes(s)),
        };
        self.set_setting(setting, Value::Text(text))
    }
}

/// The toolbar of schemes `all`.
fn toolbar<T>(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    fixed: &[&str],
    all: &mut Schemes<T>,
    d: (
        &mut Option<String>,
        &mut String,
        &mut String,
        &mut Option<String>,
    ),
) where
    T: Clone + Default + serde::Serialize + serde::de::DeserializeOwned,
{
    let (scheme, name, description, error) = d;
    let names: Vec<String> = all.keys().cloned().collect();
    let Some(ask) = scheme_toolbar(
        ui,
        state,
        i,
        "view_scheme",
        &names,
        scheme.as_deref(),
        name,
        description,
        true,
        fixed,
    ) else {
        return;
    };
    let current = scheme
        .as_ref()
        .and_then(|k| all.get(k))
        .map(|s| s.value.clone())
        .unwrap_or_default();
    if let Err(e) = scheme_action(state, ask, all, scheme, name, description, &current, |_| {
        Ok(())
    }) {
        *error = Some(i.tr(&e).to_string());
    }
}

/// New, Delete and the order of `rows`; the order counts, as an item takes the first row
/// that is for it.
pub(super) fn rows_toolbar<T: Default>(
    ui: &mut egui::Ui,
    i: &I18n,
    rows: &mut Vec<T>,
    row: &mut Option<usize>,
) {
    ui.horizontal(|ui| {
        if ui.button(i.tr("New")).clicked() {
            rows.push(T::default());
            *row = Some(rows.len() - 1);
        }
        let at = row.filter(|k| *k < rows.len());
        if ui
            .add_enabled(at.is_some(), egui::Button::new(i.tr("Delete")))
            .clicked()
            && let Some(k) = at
        {
            rows.remove(k);
            *row = None;
        }
        for (label, up) in [("Move up", true), ("Move down", false)] {
            let to = at.and_then(|k| if up { k.checked_sub(1) } else { Some(k + 1) });
            let to = to.filter(|k| *k < rows.len());
            if ui
                .add_enabled(to.is_some(), egui::Button::new(i.tr(label)))
                .clicked()
                && let (Some(a), Some(b)) = (at, to)
            {
                rows.swap(a, b);
                *row = Some(b);
            }
        }
    });
}

/// Which items a row is for: a kind, and a function definition or a category of them.
/// Whether the definition is to be chosen.
pub(super) fn items_cell(ui: &mut egui::Ui, i: &I18n, k: usize, items: &mut Items) -> bool {
    let shown = match items.kind.as_str() {
        "" => i.tr("Any item"),
        kind => i.tr(kind),
    };
    egui::ComboBox::from_id_salt(("view_scheme_kind", k))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut items.kind, String::new(), i.tr("Any item"));
            for e in vs::KINDS {
                ui.selectable_value(&mut items.kind, e.label().to_string(), i.tr(e.label()));
            }
        });
    let library = seized_core::function_definitions::library();
    let name = match items.definition.as_str() {
        "" => i.tr("Any function definition").to_string(),
        key => library
            .get(key)
            .map_or_else(|| key.to_string(), |d| i.tr(d.name()).to_string()),
    };
    let b = ui.button("…");
    let choose =
        crate::widgets::name_control(b, &format!("{} {}", i.tr("Function definition"), k + 1))
            .clicked();
    ui.label(name);
    if !items.definition.is_empty() {
        let b = ui.small_button("×");
        let label = format!("{} {}", i.tr("Any function definition"), k + 1);
        if crate::widgets::name_control(b, &label).clicked() {
            items.definition.clear();
        }
    }
    choose
}

/// The function definition being chosen for a row; the row and its definition once chosen.
pub(super) fn definition_window(
    state: &mut AppState,
    ctx: &egui::Context,
    i: &I18n,
    choosing: &mut Option<(usize, DefinitionsDialog)>,
) -> Option<(usize, String)> {
    let (k, mut c) = choosing.take()?;
    let mut answer = Answer::Open;
    egui::Window::new(i.tr("Function definitions"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| answer = dialog_ui(state, ui, i, &mut c));
    match answer {
        Answer::Open => *choosing = Some((k, c)),
        Answer::Closed => {}
        Answer::Chosen(key) => return Some((k, key)),
    }
    None
}

pub(super) fn choose(k: usize, key: &str) -> Option<(usize, DefinitionsDialog)> {
    let d = DefinitionsDialog {
        choosing: true,
        selected: (!key.is_empty()).then(|| key.to_string()),
        ..Default::default()
    };
    Some((k, d))
}

fn label_rows(ui: &mut egui::Ui, i: &I18n, named: &[(String, String)], d: &mut SchemesDialog) {
    let SchemesDialog {
        schemes: Of::Labeling(all),
        scheme: Some(scheme),
        row,
        choosing,
        ..
    } = d
    else {
        return;
    };
    let Some(rows) = all.get_mut(scheme).map(|s| &mut s.value.rows) else {
        return;
    };
    rows_toolbar(ui, i, rows, row);
    grid(
        ui,
        i,
        &["", "Items", "Property arrangement", "From layout space"],
        rows,
        row,
        |ui, k, r: &mut LabelRow| {
            ui.horizontal(|ui| {
                if items_cell(ui, i, k, &mut r.items) {
                    *choosing = choose(k, &r.items.definition);
                }
            });
            let of_view = i.tr("Of the model view");
            let shown = match r.arrangement.as_str() {
                "" => of_view,
                name => named
                    .iter()
                    .find(|(n, _)| n == name)
                    .map_or(name, |(_, label)| label),
            }
            .to_string();
            ui.add_enabled_ui(!r.from_space, |ui| {
                egui::ComboBox::from_id_salt(("view_scheme_arrangement", k))
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut r.arrangement, String::new(), of_view);
                        for (name, label) in named {
                            ui.selectable_value(&mut r.arrangement, name.clone(), label);
                        }
                    });
            });
            let b = ui.checkbox(&mut r.from_space, "");
            let name = format!("{} {}", i.tr("From layout space"), k + 1);
            crate::widgets::name_control(b, &name);
        },
    );
}

fn selection_rows(ui: &mut egui::Ui, i: &I18n, d: &mut SchemesDialog) {
    let SchemesDialog {
        schemes: Of::Selection(all),
        scheme: Some(scheme),
        row,
        choosing,
        ..
    } = d
    else {
        return;
    };
    let Some(rows) = all.get_mut(scheme).map(|s| &mut s.value.rows) else {
        return;
    };
    rows_toolbar(ui, i, rows, row);
    if rows.is_empty() {
        ui.weak(i.tr("Without rows every item is shown"));
    }
    grid(
        ui,
        i,
        &["", "Items shown"],
        rows,
        row,
        |ui, k, r: &mut Items| {
            ui.horizontal(|ui| {
                if items_cell(ui, i, k, r) {
                    *choosing = choose(k, &r.definition);
                }
            });
        },
    );
}

/// A labelled row of `ui`'s grid that chooses one of `all`.
fn choice<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    i: &I18n,
    label: &str,
    all: &[(T, &str)],
    value: &mut T,
) {
    let l = ui.label(i.tr(label));
    let shown = all.iter().find(|(v, _)| v == value).map_or("", |(_, n)| *n);
    egui::ComboBox::from_id_salt(("view_scheme_choice", label))
        .selected_text(i.tr(shown))
        .show_ui(ui, |ui| {
            for (v, name) in all {
                ui.selectable_value(value, *v, i.tr(name));
            }
        })
        .response
        .labelled_by(l.id);
    ui.end_row();
}

fn millimetres(ui: &mut egui::Ui, i: &I18n, label: &str, value: &mut f64) -> egui::Response {
    let l = ui.label(i.tr(label));
    let drag = egui::DragValue::new(value).speed(0.5).suffix(" mm");
    let r = ui.add(drag.range(0.0..=500.0)).labelled_by(l.id);
    ui.end_row();
    r
}

fn dimensioning_tabs(ui: &mut egui::Ui, i: &I18n, d: &mut SchemesDialog) {
    let SchemesDialog {
        schemes: Of::Dimensioning(all),
        scheme: Some(scheme),
        row,
        items_tab,
        choosing,
        ..
    } = d
    else {
        return;
    };
    let Some(s) = all.get_mut(scheme).map(|s| &mut s.value) else {
        return;
    };
    ui.horizontal(|ui| {
        for (items, label) in [(false, "Dimensioning"), (true, "Items")] {
            ui.selectable_value(items_tab, items, i.tr(label));
        }
    });
    let corners = Corner::ALL.map(|c| (c, c.label()));
    if *items_tab {
        rows_toolbar(ui, i, &mut s.rows, row);
        let titles = [
            "",
            "Items to be dimensioned",
            "Up to hierarchy level",
            "Measuring point at the item",
        ];
        grid(ui, i, &titles, &mut s.rows, row, |ui, k, r: &mut Row| {
            ui.horizontal(|ui| {
                if items_cell(ui, i, k, &mut r.items) {
                    *choosing = choose(k, &r.items.definition);
                }
            });
            let level = egui::DragValue::new(&mut r.level).range(0..=50);
            let all_levels = i.tr("All").to_string();
            let level = level.custom_formatter(move |v, _| match v as u32 {
                0 => all_levels.clone(),
                n => n.to_string(),
            });
            let b = ui.add(level);
            let name = format!("{} {}", i.tr("Up to hierarchy level"), k + 1);
            crate::widgets::name_control(b, &name);
            egui::ComboBox::from_id_salt(("view_scheme_corner", k))
                .selected_text(i.tr(r.corner.label()))
                .show_ui(ui, |ui| {
                    for (c, name) in corners {
                        ui.selectable_value(&mut r.corner, c, i.tr(name));
                    }
                });
        });
        return;
    }
    egui::Grid::new("view_scheme_dimensioning").show(ui, |ui| {
        let starts = Start::ALL.map(|s| (s, s.label()));
        choice(ui, i, "First measuring point", &starts, &mut s.from);
        choice(ui, i, "Its corner", &corners, &mut s.corner);
        let sides = [(true, "Above the items"), (false, "Below the items")];
        choice(ui, i, "Horizontal dimensions", &sides, &mut s.above);
        let sides = [(true, "Left of the items"), (false, "Right of the items")];
        choice(ui, i, "Vertical dimensions", &sides, &mut s.left);
        millimetres(ui, i, "Distance of the dimension line", &mut s.distance);
        millimetres(ui, i, "Length of further help lines", &mut s.help)
            .on_hover_text(i.tr("0: as far as the item"));
        ui.label("");
        ui.checkbox(&mut s.cutouts, i.tr("Dimension cut-outs"))
            .on_hover_text(i.tr("2D drilling views and copper unfolds always do"));
        ui.end_row();
    });
}

/// `rows` as a grid with the headings `titles`, numbered to select them.
pub(super) fn grid<T>(
    ui: &mut egui::Ui,
    i: &I18n,
    titles: &[&str],
    rows: &mut [T],
    row: &mut Option<usize>,
    mut cells: impl FnMut(&mut egui::Ui, usize, &mut T),
) {
    egui::ScrollArea::vertical()
        .id_salt("view_scheme_rows")
        .max_height(260.0)
        .show(ui, |ui| {
            egui::Grid::new("view_scheme_rows")
                .striped(true)
                .show(ui, |ui| {
                    for t in titles {
                        ui.strong(i.tr(t));
                    }
                    ui.end_row();
                    for (k, r) in rows.iter_mut().enumerate() {
                        ui.selectable_value(row, Some(k), (k + 1).to_string());
                        cells(ui, k, r);
                        ui.end_row();
                    }
                });
        });
}

/// The dialog's contents; whether OK or Cancel was chosen. OK has saved the schemes.
pub fn ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SchemesDialog,
) -> Option<bool> {
    let bar = (&mut d.scheme, &mut d.name, &mut d.description, &mut d.error);
    match &mut d.schemes {
        Of::Labeling(all) => toolbar(state, ui, i, &[vs::DEFAULT, vs::FROM_SPACE], all, bar),
        Of::Selection(all) => toolbar(state, ui, i, &[vs::DEFAULT], all, bar),
        Of::Dimensioning(all) => toolbar(state, ui, i, &[vs::DEFAULT], all, bar),
    }
    ui.separator();
    match d.schemes {
        Of::Labeling(_) => {
            let named: Vec<(String, String)> = state
                .session()
                .map(|s| {
                    let subject = seized_core::model_view::arrangement_subject();
                    seized_core::project_arrangements::for_symbol(&s.doc, &subject)
                        .into_iter()
                        .map(|n| (n.name.clone(), n.label(&state.lang)))
                        .collect()
                })
                .unwrap_or_default();
            label_rows(ui, i, &named, d);
        }
        Of::Selection(_) => selection_rows(ui, i, d),
        Of::Dimensioning(_) => dimensioning_tabs(ui, i, d),
    }
    if let Some((k, key)) = definition_window(state, ui.ctx(), i, &mut d.choosing) {
        let scheme = d.scheme.clone().unwrap_or_default();
        let items = match &mut d.schemes {
            Of::Labeling(all) => all
                .get_mut(&scheme)
                .and_then(|s| s.value.rows.get_mut(k))
                .map(|r| &mut r.items),
            Of::Selection(all) => all.get_mut(&scheme).and_then(|s| s.value.rows.get_mut(k)),
            Of::Dimensioning(all) => all
                .get_mut(&scheme)
                .and_then(|s| s.value.rows.get_mut(k))
                .map(|r| &mut r.items),
        };
        if let Some(items) = items {
            items.definition = key;
        }
    }
    crate::backstage::show_error(ui, &d.error);
    if d.choosing.is_some() {
        return None;
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.save_view_schemes(d) {
            Ok(()) => Some(true),
            Err(e) => {
                d.error = Some(e);
                None
            }
        },
        other => other,
    }
}
