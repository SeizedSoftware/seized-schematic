//! The interruption point symbol schemes of smart connect (spec CON-038, ADR-0253): the
//! editor opened from the project settings, and the scheme choice there.

use eframe::egui;
use seized_core::numbering::Schemes;
use seized_core::smart_connect::{self as sc, Row, SymbolScheme};
use seized_core::symbol::{Direction, Symbol, VariantName};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::numbering_ui::{scheme_action, scheme_toolbar};
use crate::state::AppState;

/// The scheme editor.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemesDialog {
    pub schemes: Schemes<SymbolScheme>,
    pub scheme: Option<String>,
    pub name: String,
    pub description: String,
    pub error: Option<String>,
}

fn direction_label(d: Direction) -> &'static str {
    match d {
        Direction::Up => "Up",
        Direction::Down => "Down",
        Direction::Left => "Left",
        Direction::Right => "Right",
    }
}

impl AppState {
    pub fn interruption_schemes_dialog(&self) -> SchemesDialog {
        let schemes = sc::schemes(&self.settings);
        SchemesDialog {
            scheme: schemes.keys().next().cloned(),
            schemes,
            name: String::new(),
            description: String::new(),
            error: None,
        }
    }

    /// Stores the project's schemes, refusing one that cannot be used.
    pub fn save_interruption_schemes(
        &mut self,
        schemes: &Schemes<SymbolScheme>,
    ) -> Result<(), String> {
        for (name, s) in schemes {
            if let Some(e) = s.value.error() {
                return Err(format!("{name}: {}", self.i18n.tr(&e)));
            }
        }
        self.set_setting(
            sc::SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(schemes)),
        )
    }

    /// The names of the property arrangements `symbol` of `library` has in the variants `row`
    /// can take: its own and the project's.
    fn arrangement_names(&self, library: &str, symbol: &Symbol, row: &Row) -> Vec<String> {
        let wanted = |v: VariantName| row.variant.is_none_or(|w| w == v);
        let mut names: Vec<String> = symbol
            .arrangements
            .iter()
            .filter(|a| wanted(a.variant))
            .map(|a| a.name.clone())
            .collect();
        if let Some(s) = self.session() {
            names.extend(
                seized_core::project_arrangements::all(&s.doc)
                    .into_iter()
                    .filter(|n| {
                        n.symbol.library == library
                            && n.symbol.number == symbol.number
                            && wanted(n.symbol.variant)
                    })
                    .map(|n| n.name),
            );
        }
        names.sort();
        names.dedup();
        names
    }
}

/// The dialog; true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut SchemesDialog) -> bool {
    let names: Vec<String> = d.schemes.keys().cloned().collect();
    if let Some(ask) = scheme_toolbar(
        ui,
        state,
        i,
        "interruption_schemes",
        &names,
        d.scheme.as_deref(),
        &mut d.name,
        &mut d.description,
        true,
        &[sc::ONE_POINT_SCHEME, sc::TWO_POINT_SCHEME],
    ) {
        let current = d
            .scheme
            .as_ref()
            .and_then(|k| d.schemes.get(k))
            .map(|s| s.value.clone())
            .unwrap_or_default();
        d.error = scheme_action(
            state,
            ask,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            |s: &SymbolScheme| s.error().map_or(Ok(()), Err),
        )
        .err()
        .map(|e| i.tr(&e).to_string());
    }
    ui.separator();
    if let Some(scheme) = d.scheme.as_ref().and_then(|k| d.schemes.get_mut(k)) {
        rows_ui(state, ui, i, &mut scheme.value);
    }
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.save_interruption_schemes(&d.schemes) {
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

/// A scheme's table: a row per page side and connection point direction.
fn rows_ui(state: &AppState, ui: &mut egui::Ui, i: &I18n, scheme: &mut SymbolScheme) {
    let symbols = state
        .session()
        .map(|s| sc::symbols(&s.doc))
        .unwrap_or_default();
    egui::Grid::new("interruption_scheme_rows")
        .num_columns(6)
        .striped(true)
        .show(ui, |ui| {
            for head in [
                "Page",
                "Connection point direction",
                "Symbol",
                "Variant",
                "Property arrangement",
                "Distance (mm)",
            ] {
                ui.strong(i.tr(head));
            }
            ui.end_row();
            for (k, row) in scheme.rows.iter_mut().enumerate() {
                row_ui(state, ui, i, &symbols, k, row);
                ui.end_row();
            }
        });
    ui.checkbox(
        &mut scheme.break_point,
        i.tr("Insert a break point at the unused connection point of symbols with two connection points"),
    );
}

fn row_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    symbols: &[(String, std::rc::Rc<Symbol>)],
    k: usize,
    row: &mut Row,
) {
    ui.label(i.tr(row.side.label()));
    ui.label(i.tr(direction_label(row.direction)));
    let current = symbols
        .iter()
        .find(|(l, s)| *l == row.library && s.number == row.number);
    let shown = |l: &str, s: &Symbol| format!("{l} {}: {}", s.number, i.tr(&s.description));
    egui::ComboBox::from_id_salt(("interruption_symbol", k))
        .selected_text(current.map_or_else(
            || format!("{} {}", row.library, row.number),
            |(l, s)| shown(l, s),
        ))
        .show_ui(ui, |ui| {
            for (l, s) in symbols {
                let on = *l == row.library && s.number == row.number;
                if ui.selectable_label(on, shown(l, s)).clicked() && !on {
                    row.library = l.clone();
                    row.number = s.number;
                    // The other symbol's variants and arrangements are its own.
                    row.variant = None;
                    row.arrangement.clear();
                }
            }
        });
    let automatic = i.tr("Automatic");
    egui::ComboBox::from_id_salt(("interruption_variant", k))
        .selected_text(row.variant.map_or(automatic, |v| v.label()))
        .show_ui(ui, |ui| {
            ui.selectable_value(&mut row.variant, None, automatic);
            for v in current.iter().flat_map(|(_, s)| s.variants.keys()) {
                ui.selectable_value(&mut row.variant, Some(*v), v.label());
            }
        });
    let default = i.tr("Default setting");
    egui::ComboBox::from_id_salt(("interruption_arrangement", k))
        .selected_text(if row.arrangement.is_empty() {
            default
        } else {
            row.arrangement.as_str()
        })
        .show_ui(ui, |ui| {
            let names = current
                .map(|(l, s)| state.arrangement_names(l, s, row))
                .unwrap_or_default();
            ui.selectable_value(&mut row.arrangement, String::new(), default);
            for n in names {
                ui.selectable_value(&mut row.arrangement, n.clone(), n);
            }
        });
    ui.add(
        egui::DragValue::new(&mut row.distance)
            .range(0.1..=1000.0)
            .speed(0.5),
    );
}

/// The choice of a scheme in the project settings: the name chosen when it changed.
pub fn scheme_combo(
    state: &AppState,
    ui: &mut egui::Ui,
    id: &str,
    current: &str,
) -> (egui::Response, Option<String>) {
    let mut chosen = current.to_string();
    let r = egui::ComboBox::from_id_salt(id)
        .selected_text(current)
        .show_ui(ui, |ui| {
            for name in sc::schemes(&state.settings).into_keys() {
                ui.selectable_value(&mut chosen, name.clone(), name);
            }
        })
        .response;
    (r, (chosen != current).then_some(chosen))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn a_scheme_is_stored_for_the_project_and_one_without_distance_refused() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut d = s.interruption_schemes_dialog();
        assert_eq!(d.scheme.as_deref(), Some(sc::ONE_POINT_SCHEME));
        let mut own = d.schemes[sc::TWO_POINT_SCHEME].clone();
        own.value.rows[0].distance = 8.0;
        d.schemes.insert("Own".into(), own.clone());
        s.save_interruption_schemes(&d.schemes).unwrap();
        assert_eq!(sc::schemes(&s.settings)["Own"].value, own.value);
        d.schemes.get_mut("Own").unwrap().value.rows[0].distance = 0.0;
        let e = s.save_interruption_schemes(&d.schemes).unwrap_err();
        assert!(e.starts_with("Own:"), "{e}");
        // The special symbols are offered though the project does not hold them yet.
        assert_eq!(sc::symbols(&s.session().unwrap().doc).len(), 2);
    }
}
