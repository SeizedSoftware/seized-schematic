//! Enclosure legends in the editor (T7.4, ADR-0106; spec GED-082, GED-083): window legends
//! generated beside each mounting panel of a panel layout page that does not suppress its
//! own, and the Edit legend item dialog that orders and numbers a panel's legend items.

use eframe::egui;
use seized_core::function::Function;
use seized_core::object::ObjectId;
use seized_core::panel_layout as pl;
use seized_core::report;
use seized_core::report_panel::{self as rp, Numbering, NumberingDirection};

use crate::reports_ui::NewReport;
use crate::state::AppState;

/// One row of the Edit legend item dialog: a placement, its label and its legend item.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendRow {
    pub placement: ObjectId,
    pub label: String,
    pub item: Option<i64>,
}

/// The Edit legend item dialog (GED-083) of one mounting panel.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendEdit {
    pub panel: ObjectId,
    pub rows: Vec<LegendRow>,
    pub selected: Option<usize>,
    /// The Number dialog, open with its settings.
    pub numbering: Option<Numbering>,
}

/// Where a row moves in the Edit legend item dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    Top,
    Up,
    Down,
    Bottom,
}

impl AppState {
    /// GED-082: a window legend beside each mounting panel of panel layout `page`, the
    /// enclosure legend of that panel alone, placed right of its upper right corner. Panels
    /// that suppress theirs, and those that have one on the page, get none. Returns how many
    /// were generated.
    pub fn generate_window_legends(&mut self, page: ObjectId) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let syntax = self.completion().syntax;
        let existing: Vec<Vec<String>> = report::report_blocks(doc)
            .into_iter()
            .filter(|b| {
                b.text(report::TYPE_KEY) == rp::ENCLOSURE_LEGEND
                    && report::embedded_page(b) == Some(page)
            })
            .map(|b| report::ReportSettings::of_block(b).selection)
            .collect();
        let wanted: Vec<(String, seized_geom::Point)> = doc
            .children(page)
            .filter(|o| pl::is_panel(o) && !rp::suppressed(o))
            .filter_map(|o| {
                let r = seized_core::graphics::shape_of(o)?.bounds();
                let dt = Function(o).device_tag(&syntax);
                let at = seized_geom::Point::new(r.max.x + 10.0, r.max.y);
                (!existing.iter().any(|s| *s == [dt.clone()])).then_some((dt, at))
            })
            .collect();
        for (dt, at) in &wanted {
            self.generate_report(&NewReport {
                report_type: rp::ENCLOSURE_LEGEND.into(),
                start: String::new(),
                structure: Vec::new(),
                form: None,
                settings: report::ReportSettings {
                    selection: vec![dt.clone()],
                    ..Default::default()
                },
                template: None,
                embedded: Some((page, *at, false)),
                source_project: String::new(),
            })?;
        }
        Ok(wanted.len())
    }

    /// Opens the Edit legend item dialog of mounting panel `panel` (GED-083): its
    /// placements by legend item.
    pub fn open_legend_edit(&mut self, panel: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let p = doc
            .get(panel)
            .filter(|o| pl::is_panel(o))
            .ok_or("No such mounting panel")?;
        let c = self.completion();
        let rows = rp::placements_of(doc, p)
            .into_iter()
            .map(|o| {
                let part = seized_core::part_reference::references(doc, o.id)
                    .first()
                    .map_or(String::new(), |r| {
                        r.text(seized_core::part_reference::NUMBER_KEY).to_string()
                    });
                LegendRow {
                    placement: o.id,
                    label: format!("{} {part}", seized_core::device_tag::shown(doc, o, &c))
                        .trim()
                        .to_string(),
                    item: rp::legend_item(o),
                }
            })
            .collect();
        self.panel_layout_nav.legend = Some(LegendEdit {
            panel,
            rows,
            selected: None,
            numbering: None,
        });
        Ok(())
    }

    /// Moves the selected row of the Edit legend item dialog.
    pub fn move_legend_row(&mut self, to: Move) {
        let Some(e) = self.panel_layout_nav.legend.as_mut() else {
            return;
        };
        let Some(k) = e.selected.filter(|k| *k < e.rows.len()) else {
            return;
        };
        let last = e.rows.len() - 1;
        let target = match to {
            Move::Top => 0,
            Move::Up => k.saturating_sub(1),
            Move::Down => (k + 1).min(last),
            Move::Bottom => last,
        };
        let row = e.rows.remove(k);
        e.rows.insert(target, row);
        e.selected = Some(target);
    }

    /// Number in the Edit legend item dialog (GED-083): the rows take the numbers `n`
    /// gives, the given sequence being the dialog's order; nothing is applied before OK.
    pub fn number_legend_rows(&mut self, n: &Numbering) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let e = self
            .panel_layout_nav
            .legend
            .as_ref()
            .ok_or("The Edit legend item dialog is not open")?;
        let ids: Vec<ObjectId> = e.rows.iter().map(|r| r.placement).collect();
        let numbers = rp::numbers(doc, &ids, n);
        let e = self
            .panel_layout_nav
            .legend
            .as_mut()
            .expect("checked above");
        for r in &mut e.rows {
            r.item = numbers
                .iter()
                .find(|(id, _)| *id == r.placement)
                .map(|(_, x)| *x);
        }
        // The rows in their new order.
        e.rows.sort_by_key(|r| r.item.unwrap_or(i64::MAX));
        e.numbering = None;
        Ok(())
    }

    /// OK of the Edit legend item dialog: its legend items written to the placements.
    pub fn apply_legend_edit(&mut self) -> Result<(), String> {
        let e = self
            .panel_layout_nav
            .legend
            .take()
            .ok_or("The Edit legend item dialog is not open")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes: Vec<seized_core::command::Change> = e
            .rows
            .iter()
            .filter(|r| doc.get(r.placement).and_then(rp::legend_item) != r.item)
            .map(|r| match r.item {
                Some(n) => seized_core::command::Change::set(
                    r.placement,
                    rp::LEGEND_ITEM_KEY,
                    seized_core::value::Value::Int(n),
                ),
                None => seized_core::command::Change::SetProp {
                    id: r.placement,
                    key: rp::LEGEND_ITEM_KEY.into(),
                    slot: 0,
                    value: None,
                },
            })
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        let page = doc
            .get(e.panel)
            .and_then(|o| o.parent)
            .ok_or("The panel is gone")?;
        let label = self.i18n.tr("Edit legend item").to_string();
        self.commit_on_page(page, label, changes)
    }
}

impl AppState {
    /// RPT-026, GED-085: the devices wiring diagram `report_type` offers for mounting
    /// panel `panel`, in panel order; with `hide_reported`, those without a device box.
    pub fn panel_report_devices(
        &self,
        report_type: &str,
        panel: ObjectId,
        hide_reported: bool,
    ) -> Result<Vec<String>, String> {
        if !rp::WIRING_TYPES.contains(&report_type) {
            return Err(
                "Only device, terminal and pin connection diagrams are wiring diagrams".into(),
            );
        }
        let devices = self.report_devices(report_type)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let p = doc
            .get(panel)
            .filter(|o| pl::is_panel(o))
            .ok_or("No such mounting panel")?;
        Ok(rp::panel_sequence(
            doc,
            &self.completion(),
            p,
            &devices,
            hide_reported,
        ))
    }

    /// The mounting panels of the project, with their DTs (RPT-026: the mounting panel
    /// dialog appears only when there are some).
    pub fn mounting_panels(&self) -> Vec<(ObjectId, String)> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let c = self.completion();
        rp::panels(&s.doc, &c)
            .into_iter()
            .map(|o| (o.id, Function(o).device_tag(&c.syntax)))
            .collect()
    }
}

/// The Edit legend item dialog and its Number dialog (GED-083).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut e) = state.panel_layout_nav.legend.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let (mut ok, mut cancel, mut moved, mut number) = (false, false, None, None);
    egui::Window::new(i.tr("Edit legend item"))
        .collapsible(false)
        .show(ctx, |ui| {
            egui::Grid::new("legend_rows")
                .striped(true)
                .num_columns(2)
                .show(ui, |ui| {
                    ui.strong(i.tr("Legend item"));
                    ui.strong(i.tr("Part placement"));
                    ui.end_row();
                    for (k, r) in e.rows.iter_mut().enumerate() {
                        let mut text = r.item.map(|n| n.to_string()).unwrap_or_default();
                        if ui
                            .add(egui::TextEdit::singleline(&mut text).desired_width(50.0))
                            .changed()
                        {
                            r.item = text.trim().parse().ok();
                        }
                        if ui
                            .selectable_label(e.selected == Some(k), &r.label)
                            .clicked()
                        {
                            e.selected = Some(k);
                        }
                        ui.end_row();
                    }
                });
            ui.horizontal(|ui| {
                for (label, m) in [
                    ("To the top", Move::Top),
                    ("Up", Move::Up),
                    ("Down", Move::Down),
                    ("To the bottom", Move::Bottom),
                ] {
                    if ui
                        .add_enabled(e.selected.is_some(), egui::Button::new(i.tr(label)))
                        .clicked()
                    {
                        moved = Some(m);
                    }
                }
                if ui.button(i.tr("Number…")).clicked() && e.numbering.is_none() {
                    e.numbering = Some(Numbering::default());
                }
            });
            if let Some(n) = e.numbering.as_mut() {
                ui.separator();
                egui::Grid::new("legend_numbering")
                    .num_columns(2)
                    .show(ui, |ui| {
                        let l = ui.label(i.tr("Start value"));
                        ui.add(egui::DragValue::new(&mut n.start)).labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Increment"));
                        ui.add(egui::DragValue::new(&mut n.increment).range(1..=1000))
                            .labelled_by(l.id);
                        ui.end_row();
                        let l = ui.label(i.tr("Numbering direction"));
                        egui::ComboBox::from_id_salt("legend_direction")
                            .selected_text(i.tr(seized_core::format::Choice::name(n.direction)))
                            .show_ui(ui, |ui| {
                                for d in <NumberingDirection as seized_core::format::Choice>::ALL {
                                    ui.selectable_value(
                                        &mut n.direction,
                                        *d,
                                        i.tr(seized_core::format::Choice::name(*d)),
                                    );
                                }
                            })
                            .response
                            .labelled_by(l.id);
                        ui.end_row();
                    });
                ui.checkbox(
                    &mut n.same_for_identical,
                    i.tr("Same number for identical devices"),
                );
                if ui.button(i.tr("Number")).clicked() {
                    number = Some(*n);
                }
            }
            ui.separator();
            ui.horizontal(|ui| {
                ok = ui.button(i.tr("OK")).clicked();
                cancel = ui.button(i.tr("Cancel")).clicked();
            });
        });
    if cancel {
        state.panel_layout_nav.legend = None;
        return;
    }
    state.panel_layout_nav.legend = Some(e);
    if let Some(m) = moved {
        state.move_legend_row(m);
    }
    let r = match (number, ok) {
        (Some(n), _) => state.number_legend_rows(&n),
        (None, true) => state.apply_legend_edit(),
        _ => Ok(()),
    };
    if let Err(m) = r {
        state.status = m;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::form::{self, Form};
    use seized_core::page::PageType;
    use seized_core::value::Value;
    use seized_geom::{Point, Shape};

    fn rect(x0: f64, x1: f64) -> Shape {
        Shape::Rectangle {
            corner: Point::new(x0, 0.0),
            width: x1 - x0,
            height: 200.0,
            angle: 0.0,
        }
    }

    #[test]
    fn window_legends_and_legend_items() {
        // GED-082 acceptance: a suppressed legend generates no window legend.
        // GED-083 acceptance: numbering start 1, increment 1, horizontal: the left-most is 1.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let forms = tmp.path().join("forms");
        s.set_setting("user.forms_dir", Value::Text(forms.display().to_string()))
            .unwrap();
        s.create_project(tmp.path(), "P").unwrap();
        let mut f = Form::new("Legend", rp::ENCLOSURE_LEGEND);
        f.rows = 10;
        f.placeholders.push(form::PlaceholderText {
            at: Point::new(0.0, 0.0),
            element: "part_placement".into(),
            format: crate::form_editor::property_format(rp::LEGEND_ITEM_KEY, 0),
            ..crate::form_editor::default_placeholder(rp::ENCLOSURE_LEGEND)
        });
        seized_store::forms_store::save(&s.forms_dir, &f).unwrap();
        s.save_report_output(
            rp::ENCLOSURE_LEGEND,
            &report::Output {
                form: "Legend".into(),
                ..Default::default()
            },
        )
        .unwrap();
        let page = s
            .create_page("1", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_mounting_panel(page, &rect(0.0, 200.0)).unwrap();
        s.dialog = None;
        s.insert_mounting_panel(page, &rect(300.0, 500.0)).unwrap();
        s.dialog = None;
        let doc = &s.session().unwrap().doc;
        let mut panels: Vec<ObjectId> = doc
            .children(page)
            .filter(|o| pl::is_panel(o))
            .map(|o| o.id)
            .collect();
        panels.sort_by(|a, b| {
            let x = |id: &ObjectId| {
                seized_core::graphics::shape_of(doc.get(*id).unwrap())
                    .unwrap()
                    .bounds()
                    .min
                    .x
            };
            x(a).total_cmp(&x(b))
        });
        let tag = |id, dt: &str| {
            Change::set(
                id,
                seized_core::identifier::Block::Device.key(),
                Value::Text(dt.into()),
            )
        };
        let p = s.project.as_mut().unwrap();
        p.session
            .commit(
                "t",
                vec![
                    tag(panels[0], "MP1"),
                    tag(panels[1], "MP2"),
                    Change::set(panels[1], rp::SUPPRESS_KEY, Value::Bool(true)),
                ],
            )
            .unwrap();
        // Three parts on MP1.
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) = seized_core::parts::new_part(&db.session.doc, db.root, "A", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        db.session
            .commit(
                "d",
                vec![
                    Change::set(part, seized_core::part_data::WIDTH_KEY, Value::Dec(20.0)),
                    Change::set(part, seized_core::part_data::HEIGHT_KEY, Value::Dec(20.0)),
                ],
            )
            .unwrap();
        for (dt, x) in [("-K1", 120.0), ("-K2", 10.0), ("-K3", 60.0)] {
            let t = crate::panel_layout_ui::ToPlace {
                number: "A".into(),
                tag: dt.into(),
                ..Default::default()
            };
            s.place_parts_on_panel(page, Point::new(x, 100.0), &[t], &pl::Placing::default())
                .unwrap();
        }
        assert_eq!(
            s.generate_window_legends(page).unwrap(),
            1,
            "MP2 suppresses"
        );
        let doc = &s.session().unwrap().doc;
        let blocks: Vec<_> = report::report_blocks(doc)
            .into_iter()
            .filter(|b| b.text(report::TYPE_KEY) == rp::ENCLOSURE_LEGEND)
            .collect();
        assert_eq!(blocks.len(), 1);
        assert_eq!(
            report::ReportSettings::of_block(blocks[0]).selection,
            ["-MP1"]
        );
        assert_eq!(report::embedded_page(blocks[0]), Some(page));
        assert_eq!(s.generate_window_legends(page).unwrap(), 0, "MP1 has one");
        // Edit legend item: number horizontally, then OK.
        s.open_legend_edit(panels[0]).unwrap();
        assert_eq!(s.panel_layout_nav.legend.as_ref().unwrap().rows.len(), 3);
        s.number_legend_rows(&Numbering {
            direction: NumberingDirection::Horizontal,
            ..Numbering::default()
        })
        .unwrap();
        let labels: Vec<String> = s
            .panel_layout_nav
            .legend
            .as_ref()
            .unwrap()
            .rows
            .iter()
            .map(|r| r.label.clone())
            .collect();
        assert!(
            labels[0].starts_with("-K2") && labels[2].starts_with("-K1"),
            "{labels:?}"
        );
        // Moving K1 to the top and numbering the given sequence makes it 1.
        s.panel_layout_nav.legend.as_mut().unwrap().selected = Some(2);
        s.move_legend_row(Move::Top);
        s.number_legend_rows(&Numbering::default()).unwrap();
        s.apply_legend_edit().unwrap();
        let doc = &s.session().unwrap().doc;
        let item = |dt: &str| {
            doc.children(page)
                .filter(|o| pl::is_placement(o))
                .find(|o| Function(o).block(seized_core::identifier::Block::Device) == dt)
                .and_then(rp::legend_item)
        };
        assert_eq!(
            (item("K1"), item("K2"), item("K3")),
            (Some(1), Some(2), Some(3))
        );
    }

    #[test]
    fn a_terminal_connection_diagram_from_a_panel_lists_only_terminal_strips() {
        // GED-085 acceptance, RPT-026: the wiring diagram's devices from a mounting panel,
        // in panel order; a device with a device box is hidden on request.
        use seized_core::symbol::VariantName;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let schematic = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let put = |s: &mut AppState, number: u32, x: f64, dt: &str| {
            let id = s
                .place_symbol(
                    schematic,
                    Point::new(x, 150.0),
                    "IEC_Symbol",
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
                    vec![Change::set(
                        id,
                        seized_core::identifier::Block::Device.key(),
                        Value::Text(dt.into()),
                    )],
                )
                .unwrap();
        };
        put(&mut s, 23, 40.0, "X1");
        put(&mut s, 23, 80.0, "X1");
        put(&mut s, 1, 160.0, "K1");
        let page = s
            .create_page("2", PageType::PanelLayout, "", "", "")
            .unwrap();
        s.open_page(page);
        s.insert_mounting_panel(page, &rect(0.0, 300.0)).unwrap();
        s.dialog = None;
        let panel = s
            .session()
            .unwrap()
            .doc
            .children(page)
            .find(|o| pl::is_panel(o))
            .unwrap()
            .id;
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) = seized_core::parts::new_part(&db.session.doc, db.root, "A", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        db.session
            .commit(
                "d",
                vec![
                    Change::set(part, seized_core::part_data::WIDTH_KEY, Value::Dec(20.0)),
                    Change::set(part, seized_core::part_data::HEIGHT_KEY, Value::Dec(20.0)),
                ],
            )
            .unwrap();
        // K1 left of X1 on the panel.
        for (dt, x) in [("-K1", 10.0), ("-X1", 60.0)] {
            let t = crate::panel_layout_ui::ToPlace {
                number: "A".into(),
                tag: dt.into(),
                ..Default::default()
            };
            s.place_parts_on_panel(page, Point::new(x, 100.0), &[t], &pl::Placing::default())
                .unwrap();
        }
        let terminal = seized_core::report_terminals::TERMINAL_CONNECTION_DIAGRAM;
        let strips = s.panel_report_devices(terminal, panel, false).unwrap();
        assert_eq!(strips.len(), 1, "{strips:?}");
        assert!(strips[0].ends_with("X1"));
        let device = seized_core::report_connections::DEVICE_CONNECTION_DIAGRAM;
        let all = s.panel_report_devices(device, panel, false).unwrap();
        assert!(all.first().is_some_and(|d| d.ends_with("K1")), "{all:?}");
        assert!(
            s.panel_report_devices(seized_core::report::PARTS_LIST, panel, false)
                .is_err()
        );
        // A device box of X1: reported already.
        let doc = &s.session().unwrap().doc;
        let (b, mut ch) = seized_core::boxes::new_device_box(
            doc,
            schematic,
            seized_core::boxes::DEVICE_BOX_KEY,
            Shape::Rectangle {
                corner: Point::new(300.0, 20.0),
                width: 40.0,
                height: 40.0,
                angle: 0.0,
            },
            &s.completion(),
        )
        .unwrap();
        ch.push(Change::set(
            b,
            seized_core::identifier::Block::Device.key(),
            Value::Text("X1".into()),
        ));
        s.project.as_mut().unwrap().session.commit("b", ch).unwrap();
        assert!(
            s.panel_report_devices(terminal, panel, true)
                .unwrap()
                .is_empty()
        );
    }
}
