//! The Number terminals dialog and its scheme settings (T4.18, ADR-0055; spec TRM-034,
//! TRM-035).

use eframe::egui;
use seized_core::numbering::Schemes;
use seized_core::object::ObjectId;
use seized_core::terminal_numbering::{
    self as tn, Alphabetic, Designations, Extent, Multiple, NonFloating, Options, Sequence,
};
use seized_core::value::Value;

use crate::connection_numbering_ui::combo;
use crate::i18n::I18n;
use crate::state::AppState;

/// "Settings: Numbering" (TRM-035): the schemes, the one edited and its table as text.
#[derive(Debug, Clone, PartialEq)]
pub struct SchemesDialog {
    pub schemes: Schemes<Designations>,
    pub scheme: Option<String>,
    pub name: String,
    pub description: String,
}

/// The Number terminals dialog (TRM-034): its options and the terminals it was opened on.
#[derive(Debug, Clone, PartialEq)]
pub struct NumberDialog {
    pub options: Options,
    pub scheme: String,
    pub selected: Vec<ObjectId>,
    /// Numbering pins of plugs (TRM-034: the plug commands), not terminals.
    pub plugs: bool,
    pub settings: Option<SchemesDialog>,
}

impl AppState {
    fn terminal_schemes(&self) -> Schemes<Designations> {
        tn::schemes(&self.settings.text(tn::SCHEMES_SETTING))
    }

    /// The dialog for `selected` terminals (none: all strips).
    pub fn number_dialog(&self, selected: Vec<ObjectId>) -> NumberDialog {
        let schemes = self.terminal_schemes();
        let current = self.settings.text(tn::CURRENT_SETTING);
        let scheme = if schemes.contains_key(&current) {
            current
        } else {
            tn::NUMERIC.to_string()
        };
        let plugs = self.session().is_some_and(|s| {
            !selected.is_empty()
                && selected
                    .iter()
                    .all(|x| s.doc.get(*x).is_some_and(seized_core::plug::is_pin))
        });
        NumberDialog {
            plugs,
            options: Options {
                extent: if selected.is_empty() {
                    Extent::All
                } else {
                    Extent::SelectedStrips
                },
                ..Default::default()
            },
            scheme,
            selected,
            settings: None,
        }
    }

    /// Numbers terminals as `d` says (TRM-034); returns the number of changed terminals.
    pub fn number_terminals(&mut self, d: &NumberDialog) -> Result<usize, String> {
        let schemes = self.terminal_schemes();
        let designations = schemes
            .get(&d.scheme)
            .map(|s| s.value.clone())
            .ok_or("Choose a scheme")?;
        let options = Options {
            designations,
            ..d.options.clone()
        };
        let c = self.completion();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let strips = if d.plugs {
            // TRM-034: the selected pins' plugs, or all plugs.
            seized_core::plug::plugs(doc, &c)
                .into_iter()
                .filter(|x| {
                    options.extent == Extent::All || x.pins.iter().any(|p| d.selected.contains(p))
                })
                .map(|x| x.as_strip())
                .collect()
        } else {
            match options.extent {
                Extent::All => seized_core::terminal::strips(doc, &c),
                _ if d.selected.is_empty() => {
                    return Err("Select terminals or terminal strips".into());
                }
                _ => seized_core::distributed::strips_of(doc, &d.selected, &c),
            }
        };
        let changes = tn::number(
            doc,
            &strips,
            &d.selected,
            &options,
            &c,
            &self.page_structure,
        );
        let changes = self.within_section(changes);
        let n = changes
            .iter()
            .filter(|ch| {
                matches!(ch, seized_core::command::Change::SetProp { key, .. }
                    if key == seized_core::terminal::DESIGNATION_KEY)
            })
            .count();
        self.commit_connections("Number terminals", changes)?;
        self.set_setting(tn::CURRENT_SETTING, Value::Text(d.scheme.clone()))?;
        Ok(n)
    }
}

/// The Number terminals dialog; true when it closes.
pub fn number_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut NumberDialog) -> bool {
    if let Some(s) = &mut d.settings {
        if let Some(saved) = settings_ui(state, ui, i, s) {
            if let Some(k) = saved {
                d.scheme = k;
            }
            d.settings = None;
        }
        return false;
    }
    let names: Vec<String> = state.terminal_schemes().keys().cloned().collect();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Scheme"));
        egui::ComboBox::from_id_salt("terminal_numbering_scheme")
            .selected_text(&d.scheme)
            .show_ui(ui, |ui| {
                for n in &names {
                    ui.selectable_value(&mut d.scheme, n.clone(), n);
                }
            })
            .response
            .labelled_by(l.id);
        if ui
            .button("…")
            .on_hover_text(i.tr("Settings: Numbering"))
            .clicked()
        {
            d.settings = Some(SchemesDialog {
                schemes: state.terminal_schemes(),
                scheme: Some(d.scheme.clone()),
                name: String::new(),
                description: String::new(),
            });
        }
    });
    let o = &mut d.options;
    combo(
        ui,
        i,
        "tn_sequence",
        "Sequence",
        &mut o.sequence,
        &Sequence::ALL.map(|s| (s, s.label())),
    );
    ui.horizontal(|ui| {
        ui.label(i.tr("Extent"));
        let any = !d.selected.is_empty();
        ui.add_enabled_ui(any, |ui| {
            ui.radio_value(&mut o.extent, Extent::Selected, i.tr("Selected"));
            ui.radio_value(
                &mut o.extent,
                Extent::SelectedStrips,
                i.tr(if d.plugs {
                    "All of the selected plugs"
                } else {
                    "All of the selected terminal strips"
                }),
            );
        });
        ui.radio_value(
            &mut o.extent,
            Extent::All,
            i.tr(if d.plugs {
                "All plugs"
            } else {
                "All terminal strips"
            }),
        );
    });
    let online = state
        .terminal_schemes()
        .get(&d.scheme)
        .is_none_or(|s| s.value == Designations::Online);
    ui.add_enabled_ui(online, |ui| {
        egui::Grid::new("tn_numbers").num_columns(4).show(ui, |ui| {
            let l = ui.label(i.tr("Start value"));
            ui.add(egui::DragValue::new(&mut o.start).range(0..=999_999))
                .labelled_by(l.id);
            let l = ui.label(i.tr("Increment"));
            ui.add(egui::DragValue::new(&mut o.increment).range(1..=1000))
                .labelled_by(l.id);
            ui.end_row();
            let l = ui.label(i.tr("Prefix"));
            ui.add(egui::TextEdit::singleline(&mut o.prefix).desired_width(80.0))
                .labelled_by(l.id);
            let l = ui.label(i.tr("Suffix"));
            ui.add(egui::TextEdit::singleline(&mut o.suffix).desired_width(80.0))
                .labelled_by(l.id);
            ui.end_row();
        });
    });
    ui.separator();
    let floating = [
        (NonFloating::Keep, "Do not modify"),
        (NonFloating::Number, "Number"),
        (
            NonFloating::KeepInSequence,
            "Do not modify, but include in sequence",
        ),
    ];
    combo(ui, i, "tn_pe", "PE/PEN terminals", &mut o.pe, &floating);
    combo(ui, i, "tn_n", "N terminals", &mut o.n, &floating);
    combo(ui, i, "tn_sh", "SH terminals", &mut o.sh, &floating);
    combo(
        ui,
        i,
        "tn_multiple",
        "Multiple terminals",
        &mut o.multiple,
        &[
            (Multiple::Keep, "Do not modify"),
            (Multiple::Same, "Number same"),
            (Multiple::Individually, "Number individually"),
        ],
    );
    combo(
        ui,
        i,
        "tn_alphabetic",
        "Terminals with alphabetical characters",
        &mut o.alphabetic,
        &[
            (Alphabetic::Keep, "Do not modify"),
            (Alphabetic::KeepLetters, "Keep alphabetical elements"),
            (Alphabetic::Number, "Number"),
        ],
    );
    ui.checkbox(&mut o.allow_sort_change, i.tr("Allow change in sorting"));
    ui.checkbox(&mut o.only_marked, i.tr("Only number marked ones"));
    ui.checkbox(
        &mut o.skip_plc,
        i.tr("Leave terminals numbered using PLC data"),
    );
    ui.add_enabled(
        o.only_marked,
        egui::Checkbox::new(&mut o.fill_gaps, i.tr("Fill gaps")),
    );
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.number_terminals(d) {
            Ok(n) => {
                state.status = format!("{} {n}", i.tr("Terminals numbered:"));
                true
            }
            Err(e) => {
                state.status = i.tr(&e).to_string();
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// "Settings: Numbering" (TRM-035); `Some` when it closes, with the scheme chosen on OK.
fn settings_ui(
    state: &mut AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut SchemesDialog,
) -> Option<Option<String>> {
    let names: Vec<String> = d.schemes.keys().cloned().collect();
    if let Some(ask) = crate::numbering_ui::scheme_toolbar(
        ui,
        state,
        i,
        "terminal_numbering_schemes",
        &names,
        d.scheme.as_deref(),
        &mut d.name,
        &mut d.description,
        true,
        &[tn::NUMERIC],
    ) {
        let current = d
            .scheme
            .as_ref()
            .and_then(|k| d.schemes.get(k))
            .map_or(Designations::Online, |s| s.value.clone());
        if let Err(e) = crate::numbering_ui::scheme_action(
            state,
            ask,
            &mut d.schemes,
            &mut d.scheme,
            &mut d.name,
            &mut d.description,
            &current,
            |_| Ok(()),
        ) {
            state.status = e;
        }
    }
    ui.separator();
    let fixed = d.scheme.as_deref() == Some(tn::NUMERIC);
    if let Some(s) = d.scheme.as_ref().and_then(|k| d.schemes.get_mut(k)) {
        ui.add_enabled_ui(!fixed, |ui| table_ui(ui, i, &mut s.value));
    } else {
        ui.weak(i.tr("Choose a scheme"));
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => {
            let text = seized_core::numbering::write_schemes(&d.schemes);
            match state.set_setting(tn::SCHEMES_SETTING, Value::Text(text)) {
                Ok(()) => Some(d.scheme.clone()),
                Err(e) => {
                    state.status = e;
                    None
                }
            }
        }
        Some(false) => Some(None),
        None => None,
    }
}

/// A scheme's designations (TRM-035): the default format, or a table of `Quantity` rows,
/// one designation per line, so a column pasted from a spreadsheet fills it.
fn table_ui(ui: &mut egui::Ui, i: &I18n, v: &mut Designations) {
    let mut default = !matches!(v, Designations::Table(_));
    if ui.checkbox(&mut default, i.tr("Default formats")).changed() {
        *v = if default {
            Designations::Online
        } else {
            Designations::Table(Vec::new())
        };
    }
    // TRM-035: the default formats follow the online numbering format or the device
    // definition.
    if default {
        ui.indent("tn_default", |ui| {
            ui.radio_value(
                v,
                Designations::Online,
                i.tr("According to online numbering format"),
            );
            ui.radio_value(
                v,
                Designations::DeviceDefinition,
                i.tr("According to device definition"),
            );
        });
    }
    let Designations::Table(rows) = v else {
        return;
    };
    let mut quantity = rows.len();
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Quantity"));
        ui.add(egui::DragValue::new(&mut quantity).range(0..=9999))
            .labelled_by(l.id);
    });
    rows.resize(quantity, String::new());
    let mut text = rows.join("\n");
    let l = ui.label(i.tr("Designations (one per row)"));
    let r = egui::ScrollArea::vertical()
        .id_salt("tn_table")
        .max_height(240.0)
        .show(ui, |ui| {
            ui.add(
                crate::widgets::multiline(&mut text)
                    .desired_rows(8)
                    .code_editor(),
            )
            .labelled_by(l.id)
        })
        .inner;
    if r.changed() {
        *rows = text.lines().map(|x| x.trim().to_string()).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::symbol::VariantName;
    use seized_core::terminal as t;
    use seized_geom::pt;

    fn strip(s: &mut AppState, dir: &std::path::Path, n: usize) -> Vec<ObjectId> {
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
                    23,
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
    fn numbering_with_a_table_scheme() {
        // TRM-035 acceptance: a table A1, A2, A3 numbers three terminals A1–A3; the scheme
        // used is remembered.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let ids = strip(&mut s, tmp.path(), 3);
        let mut schemes = tn::schemes("");
        schemes.insert(
            "Table".into(),
            seized_core::numbering::Scheme {
                description: String::new(),
                value: Designations::Table(vec!["A1".into(), "A2".into(), "A3".into()]),
            },
        );
        s.set_setting(
            tn::SCHEMES_SETTING,
            Value::Text(seized_core::numbering::write_schemes(&schemes)),
        )
        .unwrap();
        let mut d = s.number_dialog(ids.clone());
        d.scheme = "Table".into();
        assert_eq!(s.number_terminals(&d).unwrap(), 3);
        assert_eq!(names(&s, &ids), ["A1", "A2", "A3"]);
        assert_eq!(s.number_dialog(Vec::new()).scheme, "Table");
        // Numeric again, from 10 by 10, undone in one step.
        let mut d = s.number_dialog(ids.clone());
        d.scheme = tn::NUMERIC.into();
        d.options.start = 10;
        d.options.increment = 10;
        s.number_terminals(&d).unwrap();
        assert_eq!(names(&s, &ids), ["10", "20", "30"]);
        s.undo(1).unwrap();
        assert_eq!(names(&s, &ids), ["A1", "A2", "A3"]);
    }

    #[test]
    fn the_selected_extent_needs_a_selection() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        strip(&mut s, tmp.path(), 2);
        let mut d = s.number_dialog(Vec::new());
        assert_eq!(d.options.extent, Extent::All);
        d.options.extent = Extent::Selected;
        assert!(s.number_terminals(&d).is_err());
    }
}
