//! Enclosure legends in the editor (T7.4, ADR-0106, ADR-0256; spec GED-082, GED-083, P3D-043):
//! window legends of the mounting panels of a page that do not suppress theirs, placed one
//! after the other with the cursor, and the Edit legend item dialog that orders and numbers
//! the legend items of a panel or a layout space.

use eframe::egui;
use seized_core::function::Function;
use seized_core::object::ObjectId;
use seized_core::panel_layout as pl;
use seized_core::part_reference as pr;
use seized_core::report;
use seized_core::report_panel::{self as rp, Numbering, NumberingDirection};

use crate::reports_ui::NewReport;
use crate::state::AppState;

/// One row of the Edit legend item dialog: a placement and its legend item.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendRow {
    pub placement: ObjectId,
    pub item: Option<i64>,
}

/// The Edit legend item dialog (GED-083) of one mounting panel or layout space.
#[derive(Debug, Clone, PartialEq)]
pub struct LegendEdit {
    /// The items of a layout space (P3D-043) instead of a panel's placements.
    pub space: bool,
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

/// The dialog's columns (GED-083), then the ones the user configures. The first is the one
/// that can be edited, and like the others of its own never hidden.
const LIST: crate::nav_list::List<'static> = crate::nav_list::List {
    id: "legend_items",
    class: seized_core::function::CLASS,
    titles: &["Legend item", "Device tag", "Part number"],
};

impl AppState {
    /// GED-082: hangs the window legends of the page being edited on the cursor, one per
    /// mounting panel, each the enclosure legend of that panel alone. Panels that suppress
    /// theirs, and those that have one on the page, get none.
    pub fn start_window_legends(&mut self) -> Result<(), String> {
        let page = self
            .panel_layout_page()
            .ok_or("Open a panel layout page first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let syntax = self.completion().syntax;
        let mut panels: Vec<&seized_core::object::Object> = doc
            .children(page)
            .filter(|o| pl::is_panel(o) && !rp::suppressed(o))
            .collect();
        // From the left, as the panels are read.
        let left = |o: &seized_core::object::Object| {
            seized_core::graphics::shape_of(o).map_or(0.0, |s| s.bounds().min.x)
        };
        panels.sort_by(|a, b| left(a).total_cmp(&left(b)));
        let tags: Vec<String> = panels
            .into_iter()
            .map(|o| Function(o).device_tag(&syntax))
            .collect();
        // A legend finds its panel by the tag.
        if tags.iter().any(String::is_empty) {
            return Err("Give each mounting panel of the page a device tag first".into());
        }
        let legends = tags.into_iter().map(|dt| (dt, None)).collect();
        self.start_legends(page, rp::ENCLOSURE_LEGEND, legends)?
            .ok_or("No mounting panel of this page needs a window legend".into())
    }

    /// MFG-018: hangs the cut-out legends of the drilling views of the page being edited on
    /// the cursor, one after the other, each in its view's form. Views that suppress theirs,
    /// show no cut-out or have one on the page get none.
    pub fn start_cut_out_legends(&mut self) -> Result<(), String> {
        let page = self.selected_page.ok_or("Open a page first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let mut legends: Vec<(String, Option<String>)> = Vec::new();
        for r in seized_core::drilling_view::records(doc) {
            let here = r.record.header.is_some_and(|v| v.parent == Some(page));
            if here && !legends.iter().any(|(name, _)| *name == r.record.device) {
                legends.push((r.record.device, r.record.form));
            }
        }
        self.start_legends(page, seized_core::drilling_view::CUT_OUT_LEGEND, legends)?
            .ok_or("No drilling view of this page needs a cut-out legend".into())
    }

    /// Hangs legends of type `report_type` on the cursor, one per name in `of` that has none
    /// on `page`, each about that one alone and in its form; none if all have theirs.
    fn start_legends(
        &mut self,
        page: ObjectId,
        report_type: &str,
        of: Vec<(String, Option<String>)>,
    ) -> Result<Option<()>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let existing: Vec<Vec<String>> = report::report_blocks(doc)
            .into_iter()
            .filter(|b| {
                b.text(report::TYPE_KEY) == report_type && report::embedded_page(b) == Some(page)
            })
            .map(|b| report::ReportSettings::of_block(b).selection)
            .collect();
        let legends: Vec<NewReport> = of
            .into_iter()
            .filter(|(name, _)| !existing.iter().any(|s| *s == [name.clone()]))
            .map(|(name, form)| NewReport {
                report_type: report_type.into(),
                start: String::new(),
                structure: Vec::new(),
                form,
                settings: report::ReportSettings {
                    selection: vec![name],
                    ..Default::default()
                },
                template: None,
                embedded: Some((page, seized_geom::Point::ORIGIN, false)),
                source_project: String::new(),
            })
            .collect();
        if legends.is_empty() {
            return Ok(None);
        }
        self.start_placing_reports(legends).map(Some)
    }

    /// Opens the Edit legend item dialog (GED-083, P3D-043) of `id`: a mounting panel, a
    /// placement on one, or a layout space.
    pub fn open_legend_edit(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("No such mounting panel")?;
        let space = o.class == seized_core::layout_space::CLASS;
        let placements = if space {
            rp::items_of_space(doc, id)
        } else if pl::is_panel(o) {
            rp::placements_of(doc, o)
        } else {
            let panel = pl::panel_of(doc, o)
                .filter(|_| pl::is_placement(o))
                .and_then(|p| doc.get(p))
                .ok_or("No such mounting panel")?;
            rp::placements_of(doc, panel)
        };
        if placements.is_empty() {
            return Err("Nothing here has a legend item".into());
        }
        let rows = placements
            .into_iter()
            .map(|o| LegendRow {
                placement: o.id,
                item: rp::legend_item(o),
            })
            .collect();
        self.panel_layout_nav.legend = Some(LegendEdit {
            space,
            rows,
            selected: None,
            numbering: None,
        });
        Ok(())
    }

    /// Edit legend item from the editor (GED-083): the panel selected there, or the one a
    /// selected placement is on, else the page's only panel.
    pub fn edit_selected_legend(&mut self) -> Result<(), String> {
        let page = self
            .panel_layout_page()
            .ok_or("Open a panel layout page first")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let selected = self
            .element_selection
            .ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .find(|o| pl::is_panel(o) || pl::is_placement(o));
        let panels: Vec<&seized_core::object::Object> =
            doc.children(page).filter(|o| pl::is_panel(o)).collect();
        let id = match (selected, &panels[..]) {
            (Some(o), _) => o.id,
            (None, [o]) => o.id,
            _ => return Err("Select a mounting panel or a placement on it".into()),
        };
        self.open_legend_edit(id)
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
            .filter_map(|r| Some((doc.get(r.placement)?, r.item)))
            .filter(|(o, item)| rp::legend_item(o) != *item)
            .map(|(o, item)| rp::set_legend_item(o, item))
            .collect();
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Edit legend item").to_string();
        self.commit_project(label, changes)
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
    let mut table = crate::nav_list::ListOut::default();
    egui::Window::new(i.tr("Edit legend item"))
        .collapsible(false)
        .default_size([460.0, 500.0])
        .show(ctx, |ui| {
            // The table takes all height there is, so what is below it comes first.
            egui::Panel::bottom("legend_edit")
                .resizable(false)
                .show(ui, |ui| {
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
                                    .selected_text(
                                        i.tr(seized_core::format::Choice::name(n.direction)),
                                    )
                                    .show_ui(ui, |ui| {
                                        for d in NumberingDirection::offered(e.space) {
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
            table = rows_ui(state, ui, &i, &mut e);
        });
    table.apply(state, &LIST, |s| &mut s.panel_layout_nav.legend_view);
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

/// The dialog's table (GED-083): a row per placement in the dialog's order, its legend item
/// to be edited.
fn rows_ui(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &crate::i18n::I18n,
    e: &mut LegendEdit,
) -> crate::nav_list::ListOut {
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return Default::default();
    };
    let c = state.completion();
    let ids: Vec<ObjectId> = e.rows.iter().map(|r| r.placement).collect();
    let own = |id: ObjectId, column: usize| match (doc.get(id), column) {
        (Some(o), 1) => seized_core::device_tag::shown(doc, o, &c),
        (Some(_), 2) => pr::references(doc, id)
            .first()
            .map_or_else(String::new, |r| r.text(pr::NUMBER_KEY).to_string()),
        _ => String::new(),
    };
    let about = |id: ObjectId| {
        let refs = pr::references(doc, id);
        std::iter::once(id)
            .chain(refs.iter().map(|r| r.id))
            .collect()
    };
    // The order is what the dialog edits: the columns do not sort.
    let order = crate::nav_commands::ListMode::default();
    LIST.show_about(state, ui, i, &order, &ids, about, own, |ui, id, _| {
        let Some(k) = e.rows.iter().position(|r| r.placement == id) else {
            return;
        };
        ui.horizontal(|ui| {
            if ui
                .selectable_label(e.selected == Some(k), (k + 1).to_string())
                .clicked()
            {
                e.selected = Some(k);
            }
            let r = &mut e.rows[k];
            let mut text = r.item.map(|n| n.to_string()).unwrap_or_default();
            let edit = ui.add(egui::TextEdit::singleline(&mut text).desired_width(50.0));
            if edit.changed() {
                r.item = text.trim().parse().ok();
            }
            if edit.gained_focus() {
                e.selected = Some(k);
            }
        });
    })
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "insert.cut_out_legends",
            "Place cut-out legends",
            "Place the cut-out legend of each drilling view of the page, one after the other",
        )
        .ui_only(),
        |s: &mut AppState, _| s.start_cut_out_legends().map_err(crate::actions::fail),
    );
    r.enabled_when("insert.cut_out_legends", |s| {
        s.can_edit() && s.selected_page.is_some()
    });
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
        // Somewhere on the form's page, as in the delivered forms.
        f.graphics.shapes.push(rect(20.0, 80.0));
        f.origin = Point::new(20.0, 200.0);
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
        s.start_window_legends().unwrap();
        assert!(matches!(
            &s.tools.active,
            crate::tools::Tool::PlaceReport { reports, outline }
                if reports.len() == 1 && !outline.is_empty()
        ));
        // Its form hangs on the cursor, where the legend then stands.
        let at = Point::new(210.0, 200.0);
        let subject = s.tool_subject(page);
        let top_left = |r: seized_geom::Rect| (r.min.x, r.max.y);
        let bounds = |v: Vec<Shape>| v.iter().map(Shape::bounds).reduce(seized_geom::Rect::union);
        let hung = bounds(s.tools.active.preview(at, &subject)).unwrap();
        assert_eq!(top_left(hung), (210.0, 200.0));
        s.pick_with(page, at, 1.0, false).unwrap();
        assert_eq!(
            s.tools.active,
            crate::tools::Tool::Idle,
            "MP2 suppresses its legend"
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
        let drawn = report::embedded_objects(doc, blocks[0].id);
        let shapes = drawn
            .into_iter()
            .filter_map(seized_core::graphics::shape_of)
            .cloned()
            .collect();
        assert_eq!(top_left(bounds(shapes).unwrap()), (210.0, 200.0));
        assert!(s.start_window_legends().is_err(), "MP1 has one");
        // Edit legend item: number horizontally, then OK.
        s.element_selection.ids = [panels[0]].into_iter().collect();
        s.edit_selected_legend().unwrap();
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
            .map(|r| {
                let doc = &s.session().unwrap().doc;
                let o = doc.get(r.placement).unwrap();
                seized_core::device_tag::shown(doc, o, &s.completion())
            })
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
