//! Cables and shields in the app (T4.20, ADR-0057; spec CAB-030): the Cable and Shield tabs.

use eframe::egui;
use seized_core::cable as cb;

use crate::component_ui::ComponentDialog;
use crate::i18n::I18n;
use crate::state::AppState;
use crate::terminal_ui::{checkbox, get, set, text};

/// The data of a cable's main function (CAB-030) as the Cable and Shield tabs show it; a
/// reused unplaced cable definition passes them on (CAB-015).
pub const DATA: [(&str, &str); 9] = [
    (cb::TYPE_KEY, "Type"),
    (cb::CONNECTIONS_KEY, "Number of connections"),
    (cb::LENGTH_KEY, "Length"),
    (cb::LENGTH_UNIT_KEY, "Unit of length"),
    (cb::CROSS_SECTION_KEY, "Connection cross-section / diameter"),
    (cb::CROSS_SECTION_UNIT_KEY, "Unit"),
    (cb::ALTERNATIVE_KEY, "Alternative cross-section / diameter"),
    (
        cb::ALTERNATIVE_UNIT_KEY,
        "Unit for alternative cross-section",
    ),
    (cb::VOLTAGE_KEY, "Voltage"),
];

/// The data of a cable's main function (CAB-030), shared by the Cable and Shield tabs.
fn data(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    use seized_core::connection_data::{CrossSectionUnit, LengthUnit};
    egui::Grid::new("cable_tab").num_columns(2).show(ui, |ui| {
        for (key, label) in DATA {
            match key {
                cb::CROSS_SECTION_UNIT_KEY | cb::ALTERNATIVE_UNIT_KEY => {
                    unit::<CrossSectionUnit>(ui, i, d, key, label);
                }
                cb::LENGTH_UNIT_KEY => unit::<LengthUnit>(ui, i, d, key, label),
                _ => text(ui, i, d, key, label),
            }
            ui.end_row();
        }
    });
}

/// A unit field: its choices (CON-031), held in the table as their codes.
fn unit<C: seized_core::format::Choice>(
    ui: &mut egui::Ui,
    i: &I18n,
    d: &mut ComponentDialog,
    key: &str,
    label: &str,
) {
    let l = ui.label(i.tr(label));
    let current = C::from_code(get(d, key).trim().parse().unwrap_or(0)).code();
    let mut picked = None;
    egui::ComboBox::from_id_salt(("cable_unit", key))
        .selected_text(i.tr(C::from_code(current).name()))
        .show_ui(ui, |ui| {
            for c in C::ALL {
                if ui
                    .selectable_label(c.code() == current, i.tr(c.name()))
                    .clicked()
                {
                    picked = Some(c.code());
                }
            }
        })
        .response
        .labelled_by(l.id);
    if let Some(code) = picked {
        set(d, key, code.to_string());
    }
}

/// The Type field's part selection (CAB-030): the chosen part becomes the cable's main
/// cable part, overwriting type and number of connections without asking.
pub fn type_chooser(state: &mut AppState, ctx: &egui::Context, i: &I18n, d: &mut ComponentDialog) {
    let Some(mut ed) = d.type_chooser.take() else {
        return;
    };
    let mut keep = true;
    let mut chosen = None;
    egui::Window::new(i.tr("Part selection"))
        .id(egui::Id::unique("cable_type_chooser"))
        .default_size([520.0, 520.0])
        .show(ctx, |ui| {
            crate::parts_editor::toolbar(state, ui, i, &mut ed);
            ui.separator();
            crate::parts_editor::navigation(state, ui, i, &mut ed);
            ui.separator();
            match crate::parts_editor::chooser_ok_cancel(ui, i, &mut ed) {
                Some(true) => {
                    chosen = state.parts_chosen(&ed).first().copied();
                    keep = false;
                }
                Some(false) => keep = false,
                None => {}
            }
        });
    if let Some(id) = chosen {
        let part = state.parts.as_ref().and_then(|db| {
            let p = seized_core::parts::Part(db.session.doc.get(id)?);
            Some((p.number().to_string(), p.variant().to_string()))
        });
        let dt = state
            .session()
            .and_then(|s| cb::cable_of(&s.doc, d.id, &state.completion()).map(|x| x.dt));
        if let (Some((n, v)), Some(dt)) = (part, dt) {
            match state.set_cable_part(&dt, &n, &v) {
                Ok(()) => {
                    // The tab shows what the part wrote; Apply keeps it.
                    if let Some(o) = state.session().and_then(|s| s.doc.get(d.id)) {
                        for key in [cb::TYPE_KEY, cb::CONNECTIONS_KEY] {
                            set(d, key, o.text(key).to_string());
                        }
                    }
                }
                Err(e) => d.error = Some(e),
            }
        }
    }
    if keep {
        d.type_chooser = Some(ed);
    }
}

/// The Cable tab (CAB-030): the cable's data, its flags and its source and target.
pub fn cable_tab(state: &AppState, ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    data(ui, i, d);
    if ui
        .add_enabled(
            state.parts.is_some(),
            egui::Button::new(i.tr("Type: part selection…")),
        )
        .on_disabled_hover_text(i.tr("Open a parts database first"))
        .clicked()
    {
        d.type_chooser = Some(Box::new(crate::parts_editor::PartsEditor {
            read_only: true,
            choosing: true,
            prop_tree: true,
            ..Default::default()
        }));
    }
    checkbox(
        ui,
        i,
        d,
        cb::USE_CONNECTED_KEY,
        "Use connected devices as source and target",
        false,
    );
    checkbox(
        ui,
        i,
        d,
        cb::EXCHANGE_KEY,
        "Exchange source and target",
        false,
    );
    ui.separator();
    // CAB-007: what the rules give, after the last connection update.
    let (source, target) = state
        .session()
        .and_then(|s| {
            let o = s.doc.get(d.id)?;
            let ctx = state.derived()?;
            let get = |k: &str| {
                seized_core::derived::value(&ctx, o, k, 0)
                    .and_then(|v| v.as_text().map(str::to_string))
                    .unwrap_or_default()
            };
            Some((get(cb::SOURCE_KEY), get(cb::TARGET_KEY)))
        })
        .unwrap_or_default();
    egui::Grid::new("cable_ends").num_columns(2).show(ui, |ui| {
        for (label, v) in [("Source", source), ("Target", target)] {
            ui.label(i.tr(label));
            ui.weak(if v.is_empty() { "-".to_string() } else { v });
            ui.end_row();
        }
    });
}

/// The Shield tab (CAB-030): its name (its connection point designation) and the cable data.
pub fn shield_tab(ui: &mut egui::Ui, i: &I18n, d: &mut ComponentDialog) {
    ui.horizontal(|ui| {
        let l = ui.label(i.tr("Name of shield"));
        let mut lines: Vec<String> = d.designations.lines().map(str::to_string).collect();
        if lines.is_empty() {
            lines.push(String::new());
        }
        if ui
            .add(egui::TextEdit::singleline(&mut lines[0]).desired_width(120.0))
            .labelled_by(l.id)
            .changed()
        {
            d.designations = lines.join("\n");
        }
    });
    data(ui, i, d);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::symbol::VariantName;
    use seized_core::value::Value;
    use seized_geom::{Point, Shape, pt};

    /// A page with four vertical wires at x = 40, 80, 120, 160 (y 160–200).
    fn wires(s: &mut AppState, dir: &std::path::Path) -> seized_core::object::ObjectId {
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
        for x in [40.0, 80.0, 120.0, 160.0] {
            for y in [200.0, 160.0] {
                s.place_symbol(page, pt(x, y), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
            }
        }
        page
    }

    fn cable_connections(s: &AppState) -> usize {
        let doc = &s.session().unwrap().doc;
        cb::cables(doc, &s.completion())
            .first()
            .map_or(0, |c| c.connections.len())
    }

    #[test]
    fn a_definition_line_assigns_the_wires_it_crosses() {
        // CAB-002 acceptance: a line over three wires, stretched over a fourth, gives it a
        // definition point with the cable DT; shrinking removes it again.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(seized_core::connection::connections(doc).count(), 4);
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            Point::new(30.0, 180.0),
            Point::new(130.0, 180.0),
        )
        .unwrap();
        s.dialog = None;
        s.update_connections(true).unwrap();
        assert_eq!(cable_connections(&s), 3);
        let doc = &s.session().unwrap().doc;
        let line = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| cb::is_cable(o))
            .unwrap()
            .id;
        let points = |s: &AppState| {
            seized_core::definition_point::on_page(&s.session().unwrap().doc, page).count()
        };
        assert_eq!(points(&s), 3);
        let stretch = |s: &mut AppState, x: f64| {
            s.commit_connections(
                "stretch",
                vec![Change::set(
                    line,
                    seized_core::graphics::GEOMETRY_KEY,
                    Value::Shape(Shape::Line {
                        a: Point::new(30.0, 180.0),
                        b: Point::new(x, 180.0),
                    }),
                )],
            )
            .unwrap();
            s.update_connections(true).unwrap();
        };
        stretch(&mut s, 170.0);
        assert_eq!((cable_connections(&s), points(&s)), (4, 4));
        stretch(&mut s, 90.0);
        assert_eq!((cable_connections(&s), points(&s)), (2, 2));
        // One undo step takes the update with its points back.
        s.undo(1).unwrap();
        assert_eq!(points(&s), 4);
    }

    #[test]
    fn the_automatic_updates_place_cable_points_too() {
        // CAB-002 with CON-036's automatic updates (after an edit, on switching pages): the
        // cable is in step without a manual update.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            Point::new(30.0, 180.0),
            Point::new(90.0, 180.0),
        )
        .unwrap();
        s.dialog = None;
        s.set_setting(
            seized_core::connection::AUTO_UPDATE_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        s.selected_page = Some(page);
        s.connections_page = None;
        s.update_on_page_switch();
        assert_eq!(cable_connections(&s), 2);
    }

    #[test]
    fn cable_points_hand_their_dt_along_the_row() {
        // CAB-002: definition points of cable connections inherit the DT from the one to
        // their left, which is not written into them; one going Individual passes its DT
        // to the next point, so the rest keep it.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let (mut ids, ch) = seized_core::definition_point::place_across(
            doc,
            page,
            Point::new(30.0, 185.0),
            Point::new(130.0, 185.0),
            None,
        )
        .unwrap();
        s.commit_connections("cdp", ch).unwrap();
        let doc = &s.session().unwrap().doc;
        let x = |id: &seized_core::object::ObjectId| {
            seized_core::component::insertion_point(doc.get(*id).unwrap())
                .unwrap()
                .x
        };
        ids.sort_by(|a, b| x(a).total_cmp(&x(b)));
        assert_eq!(ids.len(), 3);
        let device = seized_core::identifier::Block::Device.key();
        let mut changes: Vec<Change> = ids
            .iter()
            .map(|id| Change::set(*id, cb::ASSOCIATION_KEY, Value::Int(cb::ASSOCIATION_CABLE)))
            .collect();
        changes.push(Change::set(ids[0], device, Value::Text("W9".into())));
        s.commit_connections("cable", changes).unwrap();
        s.update_connections(true).unwrap();
        let with_w9 = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            seized_core::connection::connections(doc)
                .filter(|c| c.0.text(device) == "W9")
                .count()
        };
        assert_eq!(with_w9(&s), 3);
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(ids[1]).unwrap().text(device), "", "not written in");
        // The first point goes Individual: the second takes W9 as its own.
        s.set_property(
            &[ids[0]],
            cb::ASSOCIATION_KEY,
            0,
            Some(Value::Int(cb::ASSOCIATION_INDIVIDUAL)),
        )
        .unwrap();
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.get(ids[1]).unwrap().text(device), "W9");
        assert_eq!(with_w9(&s), 2);
    }

    #[test]
    fn a_phase_busbar_drawn_over_wires_makes_them_phase_busbar_connections() {
        // RTE-010 through the application: the Phase busbar command draws a numbered busbar
        // whose crossed connections leave wiring.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.insert_cable_line(
            page,
            crate::tools::LineKind::PhaseBusbar,
            pt(30.0, 185.0),
            pt(130.0, 185.0),
        )
        .unwrap();
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let busbars: Vec<_> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| seized_core::phase_busbar::is_busbar(o))
            .collect();
        assert_eq!(busbars.len(), 1);
        let combined = seized_core::connection::connections(doc)
            .filter(|k| seized_core::phase_busbar::is_connection(k.0))
            .count();
        assert_eq!(combined, 3, "the wires at x 40, 80 and 120");
        assert!(cb::cables(doc, &s.completion()).is_empty(), "no cable");
    }

    #[test]
    fn cable_and_shield_points_take_their_chosen_symbols() {
        // CAB-019: the symbols of definition points placed by cable definition lines and
        // by shields, per representation type, from the project settings.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.set_setting(cb::POINT_SYMBOL_SETTINGS[0], Value::Text("Mine:3".into()))
            .unwrap();
        s.set_setting(cb::POINT_SYMBOL_SETTINGS[2], Value::Text("Mine:4".into()))
            .unwrap();
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            pt(30.0, 185.0),
            pt(50.0, 185.0),
        )
        .unwrap();
        s.dialog = None;
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Shield,
            pt(70.0, 175.0),
            pt(90.0, 175.0),
        )
        .unwrap();
        s.dialog = None;
        let doc = &s.session().unwrap().doc;
        let mut symbols: Vec<(String, i64)> = seized_core::definition_point::on_page(doc, page)
            .filter(|o| !o.text(cb::DEFINED_BY_KEY).is_empty())
            .map(|o| {
                (
                    o.text(seized_core::component::LIBRARY_KEY).to_string(),
                    o.get(seized_core::component::NUMBER_KEY)
                        .and_then(Value::as_int)
                        .unwrap_or_default(),
                )
            })
            .collect();
        symbols.sort();
        assert_eq!(symbols, [("Mine".into(), 3), ("Mine".into(), 4)]);
    }

    #[test]
    fn an_individual_connection_takes_no_cable_dt() {
        // CAB-002: association "individual connection" removes the cable DT.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.update_connections(true).unwrap();
        // A hand-placed definition point with a DT.
        let doc = &s.session().unwrap().doc;
        let (ids, ch) = seized_core::definition_point::place_across(
            doc,
            page,
            Point::new(30.0, 185.0),
            Point::new(50.0, 185.0),
            None,
        )
        .unwrap();
        s.commit_connections("cdp", ch).unwrap();
        s.commit_connections(
            "dt",
            vec![Change::set(
                ids[0],
                seized_core::identifier::Block::Device.key(),
                Value::Text("W9".into()),
            )],
        )
        .unwrap();
        // A cable W9 to belong to.
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            Point::new(300.0, 100.0),
            Point::new(320.0, 100.0),
        )
        .unwrap();
        s.dialog = None;
        let doc = &s.session().unwrap().doc;
        let line = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| cb::is_cable(o))
            .unwrap()
            .id;
        s.commit_connections(
            "w9",
            vec![Change::set(
                line,
                seized_core::identifier::Block::Device.key(),
                Value::Text("W9".into()),
            )],
        )
        .unwrap();
        s.update_connections(true).unwrap();
        assert_eq!(cable_connections(&s), 1);
        s.commit_connections(
            "individual",
            vec![Change::set(
                ids[0],
                cb::ASSOCIATION_KEY,
                Value::Int(cb::ASSOCIATION_INDIVIDUAL),
            )],
        )
        .unwrap();
        s.update_connections(true).unwrap();
        assert_eq!(cable_connections(&s), 0);
    }

    #[test]
    fn definition_lines_of_one_cable_refer_to_each_other() {
        // CAB-003: cable definition lines carry cross-references and show them, not to the
        // connection definition points they place.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        for x in [40.0, 160.0] {
            s.insert_cable_line(
                page,
                crate::tools::LineKind::Cable,
                Point::new(x - 10.0, 185.0),
                Point::new(x + 10.0, 185.0),
            )
            .unwrap();
            s.dialog = None;
        }
        let doc = &s.session().unwrap().doc;
        let lines: Vec<_> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| cb::is_cable(o))
            .map(|o| o.id)
            .collect();
        assert_eq!(lines.len(), 2);
        let device = seized_core::identifier::Block::Device.key();
        let mut changes: Vec<Change> = lines
            .iter()
            .map(|id| Change::set(*id, device, Value::Text("W1".into())))
            .collect();
        changes.push(Change::set(
            lines[1],
            seized_core::function::MAIN_KEY,
            Value::Bool(false),
        ));
        s.commit_connections("w1", changes).unwrap();
        s.update_connections(true).unwrap();
        let ctx = s.derived().unwrap();
        let doc = &s.session().unwrap().doc;
        let xref = |id| {
            seized_core::derived::value(&ctx, doc.get(id).unwrap(), seized_core::xref::KEY, 0)
                .and_then(|v| v.as_text().map(str::to_string))
                .unwrap_or_default()
        };
        // Column 3 holds the line at x = 160, column 0 the one at x = 40.
        assert_eq!(xref(lines[0]), "/1.3");
        assert_eq!(xref(lines[1]), "/1.0");
        // Drawn below the line's start.
        let content = s.page_content(page).unwrap();
        let shown: Vec<&str> = content
            .items
            .iter()
            .filter_map(|it| it.text.as_ref())
            .flat_map(|t| t.lines.iter().map(String::as_str))
            .collect();
        assert!(
            shown.contains(&"/1.3") && shown.contains(&"/1.0"),
            "{shown:?}"
        );
    }

    #[test]
    fn a_cable_takes_the_path_text_at_its_first_definition_point() {
        // GED-059: cables and shields take the path function text via the graphically
        // first definition point they placed; with none, from the line's start.
        use seized_core::path_text;
        use seized_core::value::{Lang, MlText};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        let texts: Vec<Change> = [(30.0, "Line start"), (40.0, "First wire"), (80.0, "Second")]
            .into_iter()
            .map(|(x, t)| {
                seized_core::text::new_text(
                    page,
                    pt(x, 260.0),
                    [
                        (
                            seized_core::text::CONTENT_KEY,
                            Value::MlText(MlText::single(Lang::new("en"), t)),
                        ),
                        (path_text::KEY, Value::Bool(true)),
                    ],
                )
                .1
            })
            .collect();
        s.commit_connections("texts", texts).unwrap();
        let automatic = |s: &AppState, x: f64| {
            let doc = &s.session().unwrap().doc;
            let line = doc
                .of_class(seized_core::function::CLASS)
                .find(|o| {
                    cb::is_cable(o) && cb::line_of(o).is_some_and(|(a, _)| (a.x - x).abs() < 0.1)
                })
                .unwrap();
            match path_text::automatic(doc, line, &path_text::Settings::default()) {
                Some(Value::MlText(m)) => seized_core::text::in_language(&m, &Lang::new("en")),
                other => format!("{other:?}"),
            }
        };
        // Across the wires at 40 and 80: the first point's path.
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            pt(30.0, 185.0),
            pt(90.0, 185.0),
        )
        .unwrap();
        s.dialog = None;
        s.update_connections(true).unwrap();
        assert_eq!(automatic(&s, 30.0), "First wire");
        // Across no wire: its start's path.
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            pt(30.0, 120.0),
            pt(35.0, 120.0),
        )
        .unwrap();
        s.dialog = None;
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let lines = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| cb::is_cable(o))
            .count();
        assert_eq!(lines, 2);
        let short = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| {
                cb::is_cable(o) && cb::line_of(o).is_some_and(|(_, b)| (b.x - 35.0).abs() < 0.1)
            })
            .unwrap();
        match path_text::automatic(doc, short, &path_text::Settings::default()) {
            Some(Value::MlText(m)) => {
                assert_eq!(
                    seized_core::text::in_language(&m, &Lang::new("en")),
                    "Line start"
                );
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn terminals_sorted_and_numbered_by_cable() {
        // TRM-030: sorting by external cables puts terminals of one cable together; TRM-034:
        // the cable-based sequence numbers cable by cable.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.create_page(
            "1",
            seized_core::page::PageType::SchematicMultiLine,
            "",
            "A1",
            "",
        )
        .unwrap();
        let page = s.open_pages()[0];
        let terminals: Vec<_> = (0..4)
            .map(|k| {
                let x = 40.0 + 40.0 * k as f64;
                s.place_symbol(page, pt(x, 160.0), "IEC_Symbol", 1, VariantName::A)
                    .unwrap();
                s.place_symbol(
                    page,
                    pt(x, 200.0),
                    seized_core::symbol_starter::NAME,
                    23,
                    VariantName::A,
                )
                .unwrap()
            })
            .collect();
        for x in [40.0, 120.0] {
            s.insert_cable_line(
                page,
                crate::tools::LineKind::Cable,
                Point::new(x - 10.0, 185.0),
                Point::new(x + 10.0, 185.0),
            )
            .unwrap();
        }
        s.dialog = None;
        // Both lines name W1: one cable shown twice (CAB-004).
        let doc = &s.session().unwrap().doc;
        let lines: Vec<_> = doc
            .of_class(seized_core::function::CLASS)
            .filter(|o| cb::is_cable(o))
            .map(|o| o.id)
            .collect();
        s.commit_connections(
            "w1",
            lines
                .iter()
                .map(|l| {
                    Change::set(
                        *l,
                        seized_core::identifier::Block::Device.key(),
                        Value::Text("W1".into()),
                    )
                })
                .collect(),
        )
        .unwrap();
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let cables = cb::cables(doc, &s.completion());
        assert_eq!(cables.len(), 1);
        assert_eq!(cables[0].functions.len(), 2);
        assert_eq!(cables[0].connections.len(), 2);
        let names = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            seized_core::terminal::strips(doc, &s.completion())[0]
                .terminals
                .iter()
                .map(|t| seized_core::terminal::designation(doc.get(*t).unwrap()).to_string())
                .collect::<Vec<_>>()
        };
        assert_eq!(names(&s), ["1", "2", "3", "4"]);
        let key = seized_core::terminal::strips(&s.session().unwrap().doc, &s.completion())[0]
            .key
            .clone();
        s.sort_strip(&key, seized_core::strip_edit::Sort::ByCables)
            .unwrap();
        assert_eq!(names(&s), ["1", "3", "2", "4"]);
        s.undo(1).unwrap();
        let mut d = s.number_dialog(terminals.clone());
        d.options.sequence = seized_core::terminal_numbering::Sequence::CableBased;
        d.options.start = 10;
        s.number_terminals(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let by_id: Vec<_> = terminals
            .iter()
            .map(|t| seized_core::terminal::designation(doc.get(*t).unwrap()).to_string())
            .collect();
        assert_eq!(by_id, ["10", "12", "11", "13"]);
    }

    #[test]
    fn a_standard_cable_gives_crossed_wires_its_cores() {
        // CAB-013 acceptance through drawing: a standard 4-core cable; a line over three
        // plain wires gives them the first three cores' colours; the cable takes no part.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.set_setting(
            seized_core::connection::AUTO_UPDATE_SETTING,
            Value::Bool(true),
        )
        .unwrap();
        s.update_connections(true).unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let doc = &s.session().unwrap().doc;
        let wire_def = seized_core::connection::connections(doc)
            .next()
            .unwrap()
            .0
            .text(seized_core::connection::DEFINITION_KEY)
            .to_string();
        let db = s.parts.as_mut().unwrap();
        let (p, c) = seized_core::parts::new_part(&db.session.doc, db.root, "STD4", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        for color in ["BK", "BU", "BN", "GY"] {
            let (t, c) =
                seized_core::function_template::add(&db.session.doc, p, &wire_def).unwrap();
            db.session.commit("t", vec![c]).unwrap();
            db.session
                .commit(
                    "c",
                    vec![Change::set(
                        t,
                        seized_core::cable_parts::COLOR_KEY,
                        Value::Text(color.into()),
                    )],
                )
                .unwrap();
        }
        s.set_setting(
            seized_core::cable_parts::STANDARD_SETTING,
            Value::Text("STD4".into()),
        )
        .unwrap();
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            Point::new(30.0, 180.0),
            Point::new(130.0, 180.0),
        )
        .unwrap();
        s.dialog = None;
        assert_eq!(cable_connections(&s), 3);
        let doc = &s.session().unwrap().doc;
        let cable = cb::cables(doc, &s.completion()).remove(0);
        let mut colors: Vec<String> = cable
            .connections
            .iter()
            .map(|k| {
                doc.get(*k)
                    .unwrap()
                    .text(seized_core::connection_data::COLOR_KEY)
                    .to_string()
            })
            .collect();
        colors.sort();
        assert_eq!(colors, ["BK", "BN", "BU"]);
        let main = cable.main(doc).unwrap();
        assert!(
            seized_core::part_reference::rows(doc, main).is_empty(),
            "no part"
        );
        // A second line over a wire of this cable and a free one joins the cable: one cable,
        // the free wire with the fourth core.
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            Point::new(110.0, 170.0),
            Point::new(170.0, 170.0),
        )
        .unwrap();
        s.dialog = None;
        let doc = &s.session().unwrap().doc;
        let all = cb::cables(doc, &s.completion());
        assert_eq!(all.len(), 1, "joined, not a new cable");
        assert_eq!(all[0].connections.len(), 4);
        let mut colors: Vec<String> = all[0]
            .connections
            .iter()
            .map(|k| {
                doc.get(*k)
                    .unwrap()
                    .text(seized_core::connection_data::COLOR_KEY)
                    .to_string()
            })
            .collect();
        colors.sort();
        assert_eq!(colors, ["BK", "BN", "BU", "GY"]);
    }

    #[test]
    fn a_cable_part_inserts_definition_connections_and_shield() {
        // CAB-012 acceptance: a part with core 1 and a shielded core SH is offered as cable
        // definition, connection 1, shield SH, connection SH; the shield is named SH, the
        // definition points carry the cores' colours and the cable's DT.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.update_connections(true).unwrap();
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let doc = &s.session().unwrap().doc;
        let wire_def = seized_core::connection::connections(doc)
            .next()
            .unwrap()
            .0
            .text(seized_core::connection::DEFINITION_KEY)
            .to_string();
        let db = s.parts.as_mut().unwrap();
        let (p, c) = seized_core::parts::new_part(&db.session.doc, db.root, "CBL", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        let set = |k: &str, v: &str| Change::set(p, k, Value::Text(v.into()));
        db.session
            .commit(
                "g",
                vec![
                    set(
                        seized_core::parts::GENERIC_GROUP_KEY,
                        "electrical_engineering",
                    ),
                    set(
                        seized_core::parts::GROUP_KEY,
                        seized_core::cable_parts::GROUP,
                    ),
                ],
            )
            .unwrap();
        for (color, sh) in [("1", false), ("SH", true)] {
            let (t, c) =
                seized_core::function_template::add(&db.session.doc, p, &wire_def).unwrap();
            db.session.commit("t", vec![c]).unwrap();
            let mut ch = vec![Change::set(
                t,
                seized_core::cable_parts::COLOR_KEY,
                Value::Text(color.into()),
            )];
            if sh {
                ch.push(Change::set(
                    t,
                    seized_core::cable_parts::POTENTIAL_KEY,
                    Value::Int(seized_core::point_logic::Potential::SH.code()),
                ));
            }
            db.session.commit("c", ch).unwrap();
        }
        s.insert_device("CBL", "").unwrap();
        let tool = |s: &AppState| std::mem::discriminant(&s.tools.active);
        let line = std::mem::discriminant(&crate::tools::Tool::CableLine {
            kind: crate::tools::LineKind::Cable,
            start: None,
            existing: None,
        });
        let point =
            std::mem::discriminant(&crate::tools::Tool::PlaceDefinitionPoint { variant: None });
        assert_eq!(tool(&s), line, "the cable definition first");
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Cable,
            Point::new(30.0, 180.0),
            Point::new(130.0, 180.0),
        )
        .unwrap();
        assert_eq!(tool(&s), point, "connection 1");
        s.place_definition_point(page, Point::new(40.0, 175.0), 2.0, None)
            .unwrap();
        assert_eq!(tool(&s), line, "the shield");
        s.insert_cable_line(
            page,
            crate::tools::LineKind::Shield,
            Point::new(70.0, 170.0),
            Point::new(90.0, 170.0),
        )
        .unwrap();
        assert_eq!(tool(&s), point, "connection SH");
        s.place_definition_point(page, Point::new(80.0, 175.0), 2.0, None)
            .unwrap();
        assert!(s.inserting_cable.is_none(), "done");
        let doc = &s.session().unwrap().doc;
        let shield = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| cb::is_shield(o))
            .unwrap();
        assert_eq!(cb::shield_name(shield), "SH");
        let cable = doc
            .of_class(seized_core::function::CLASS)
            .find(|o| cb::is_cable(o))
            .unwrap();
        assert_eq!(
            seized_core::part_reference::rows(doc, cable.id)[0].number,
            "CBL"
        );
        let colors: Vec<String> = seized_core::definition_point::on_page(doc, page)
            .map(|o| o.text(seized_core::connection_data::COLOR_KEY).to_string())
            .filter(|c| !c.is_empty())
            .collect();
        assert!(colors.contains(&"1".to_string()) && colors.contains(&"SH".to_string()));
    }

    #[test]
    fn a_part_at_a_definition_point_is_the_connections_part() {
        // CON-026, CON-039: a part given at a definition point reaches its connection on the
        // update, shows as the navigator's first part number and counts in the parts list
        // per connection. CON-042: the defaults' part number is a project setting.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let page = wires(&mut s, tmp.path());
        s.update_connections(true).unwrap();
        s.place_definition_point(page, Point::new(40.0, 180.0), 2.0, None)
            .unwrap();
        s.dialog = None;
        let doc = &s.session().unwrap().doc;
        let point = seized_core::definition_point::on_page(doc, page)
            .next()
            .unwrap()
            .id;
        s.set_property(
            &[point],
            seized_core::connection_data::PART_NUMBER_KEY,
            0,
            Some(Value::Text("H07V-K".into())),
        )
        .unwrap();
        s.update_connections(true).unwrap();
        let doc = &s.session().unwrap().doc;
        let with_part: Vec<_> = seized_core::connection::connections(doc)
            .filter(|k| k.0.text(seized_core::connection_data::PART_NUMBER_KEY) == "H07V-K")
            .collect();
        assert_eq!(with_part.len(), 1);
        let rows = s.connection_rows();
        assert!(rows.iter().any(|r| r.part == "H07V-K"));
        let c = s.completion();
        let doc = &s.session().unwrap().doc;
        let items = seized_core::report::parts_list(
            doc,
            &c,
            &seized_core::report::BreakUp::NONE,
            &Default::default(),
            &Default::default(),
        );
        assert_eq!(items.len(), 1, "the connection's part, once per connection");
        s.set_setting(
            "project.connections.defaults.electrical.part_number",
            Value::Text("WIRE".into()),
        )
        .unwrap();
    }
}
