//! Print frames in the window of a nailboard or cable drawing (T14.24, ADR-0285; spec
//! HDOC-047): placing, setting and printing them.

use eframe::egui;
use seized_core::harness_board_print::{self as bpr, PrintFrame};
use seized_core::harness_board_raster::Align;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::paper;

use crate::harness_board_tools::BoardTool;
use crate::harness_library_ui::Ask;
use crate::i18n::I18n;
use crate::spool::{DriverOption, SheetPaper, SystemDialog};
use crate::state::AppState;

/// The driver option that names the paper.
const PAGE_SIZE: &str = "PageSize";

/// What the section keeps between frames.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PrintView {
    /// The print frame whose settings show.
    pub chosen: Option<ObjectId>,
    /// Its settings while they are edited, with those they were made from.
    draft: Option<(ObjectId, PrintFrame, PrintFrame)>,
    /// The printers, asked for once: the system takes its time to answer.
    printers: Option<Vec<String>>,
    /// The options of the driver of this printer.
    driver: Option<(String, Vec<DriverOption>)>,
    properties: bool,
}

/// `f` with the paper its driver is set to, when the driver's choice was changed from
/// `before`; else the driver set to `f`'s paper. A paper the driver does not have is refused.
fn in_step(
    f: &mut PrintFrame,
    before: &PrintFrame,
    options: &[DriverOption],
) -> Result<(), String> {
    let Some(o) = options.iter().find(|o| o.key == PAGE_SIZE) else {
        return Ok(());
    };
    let choice = f.driver.get(PAGE_SIZE).unwrap_or(&o.default);
    if f.printer == before.printer && f.driver.get(PAGE_SIZE) != before.driver.get(PAGE_SIZE) {
        if let Some((w, h)) = paper::of_driver(choice) {
            f.paper = (w.min(h), w.max(h));
        }
        return Ok(());
    }
    if f.paper == before.paper && f.printer == before.printer {
        return Ok(());
    }
    match paper::choice_for(&o.choices, f.paper) {
        Some(c) if *c == o.default => {
            f.driver.remove(PAGE_SIZE);
        }
        Some(c) => {
            f.driver.insert(PAGE_SIZE.into(), c.clone());
        }
        None => return Err(SheetPaper::of(f).refused_by(&f.printer)),
    }
    Ok(())
}

impl AppState {
    /// Print frame `id` of `board` set to `f`, its driver in step with it.
    pub fn set_print_frame(
        &mut self,
        board: ObjectId,
        id: ObjectId,
        mut f: PrintFrame,
    ) -> Result<(), String> {
        let before = PrintFrame::of(
            self.project_doc()?
                .get(id)
                .ok_or("The print frame is gone")?,
        );
        let options = if f.printer.is_empty() {
            Vec::new()
        } else {
            self.spooler.options(&f.printer)
        };
        in_step(&mut f, &before, &options)?;
        let paper = SheetPaper::of(&f);
        if !f.printer.is_empty()
            && f.driver == before.driver
            && (f.printer != before.printer || paper != SheetPaper::of(&before))
        {
            // A printer that cannot be reached now, as in a project from elsewhere, is no
            // reason to refuse the paper: printing asks again, and says so.
            if let Ok(set) = self.spooler.with_paper(&f.printer, &f.driver, paper) {
                f.driver = set.ok_or_else(|| paper.refused_by(&f.printer))?;
            }
        }
        self.board_step(board, "Print frame", |d, b| bpr::change(d, b, id, f))
    }
}

/// The *Print* section.
pub fn section(
    ui: &mut egui::Ui,
    state: &AppState,
    doc: &Document,
    board: &Object,
    pv: &mut PrintView,
    asks: &mut Vec<Ask>,
) {
    let i = &state.i18n;
    let b = board.id;
    let frames = bpr::of_board(doc, b);
    // A click on a frame in the drawing chooses it here.
    let clicked = state
        .element_selection
        .ids
        .iter()
        .find_map(|e| seized_core::harness_board::source_of(doc.get(*e)?))
        .filter(|s| frames.iter().any(|(o, _)| o.id == *s));
    if clicked.is_some() {
        pv.chosen = clicked;
    }
    if !frames.iter().any(|(o, _)| Some(o.id) == pv.chosen) {
        pv.chosen = frames.first().map(|(o, _)| o.id);
    }
    if frames.is_empty() {
        ui.weak(i.tr("Without a print frame the page prints on one sheet"));
    }
    for (o, f) in &frames {
        let id = o.id;
        let label = format!("{} ({} x {})", f.name, f.columns, f.rows);
        if ui.selectable_label(pv.chosen == Some(id), label).clicked() {
            pv.chosen = Some(id);
            asks.push(Box::new(move |s: &mut AppState| {
                let page = s.board_page(b)?;
                let doc = s.project_doc()?;
                let es: Vec<ObjectId> = seized_core::graphics::elements(doc, page)
                    .into_iter()
                    .filter(|e| seized_core::harness_board::source_of(e) == Some(id))
                    .map(|e| e.id)
                    .collect();
                s.select_board_elements(b, &es)
            }));
        }
    }
    if ui.button(i.tr("Place print frame")).clicked() {
        asks.push(Box::new(move |s: &mut AppState| {
            let frame = Box::new(PrintFrame::new(&s.settings));
            s.start_board_tool(BoardTool::PrintFrame { id: None, frame })
        }));
    }
    let Some((o, stored)) = frames.into_iter().find(|(o, _)| Some(o.id) == pv.chosen) else {
        return;
    };
    let id = o.id;
    ui.separator();
    let mut f = match pv.draft.take() {
        Some((d, from, now)) if d == id && from == stored => now,
        _ => stored.clone(),
    };
    let printers = pv.printers.get_or_insert_with(|| {
        let all = state.spooler.printers();
        all.into_iter().map(|p| p.name).collect()
    });
    settings(ui, i, &mut f, printers);
    if !f.printer.is_empty() {
        if ui.button(i.tr("Properties…")).clicked() {
            // The system's own dialog where it has one, else the driver's options here.
            let paper = SheetPaper::of(&f);
            match state
                .spooler
                .system_dialog(&f.printer, &f.driver, Some(paper))
            {
                Ok(SystemDialog::None) => pv.properties = !pv.properties,
                Ok(SystemDialog::Cancelled) => {}
                Ok(SystemDialog::Chosen { options, paper }) => {
                    f.driver = options;
                    if let Some(p) = paper {
                        f.paper = p.size;
                        f.landscape = p.landscape;
                    }
                }
                Err(e) => asks.push(Box::new(move |_: &mut AppState| Err(e))),
            }
        }
        if pv.properties {
            if pv.driver.as_ref().is_none_or(|(p, _)| *p != f.printer) {
                pv.driver = Some((f.printer.clone(), state.spooler.options(&f.printer)));
            }
            let options = pv.driver.as_ref().map_or(&[][..], |(_, o)| o);
            crate::print_ui::driver_options_ui(ui, i, options, &mut f.driver);
        }
    }
    ui.horizontal(|ui| {
        if ui.button(i.tr("Print")).clicked() {
            let f = f.clone();
            asks.push(Box::new(move |s: &mut AppState| {
                let page = s.board_page(b)?;
                s.print_frame(page, &f)
            }));
        }
        if ui.button(i.tr("Move")).clicked() {
            let frame = Box::new(f.clone());
            asks.push(Box::new(move |s: &mut AppState| {
                s.start_board_tool(BoardTool::PrintFrame {
                    id: Some(id),
                    frame,
                })
            }));
        }
        if ui.button(i.tr("Remove print frame")).clicked() {
            asks.push(Box::new(move |s: &mut AppState| {
                s.board_step(b, "Remove print frame", |d, n| bpr::remove(d, n, id))
            }));
        }
    });
    if f == stored {
        return;
    }
    // One step for what was dragged or typed, not one for each number on the way.
    let busy = ui.ctx().dragged_id().is_some() || ui.memory(|m| m.focused().is_some());
    if busy {
        pv.draft = Some((id, stored, f));
    } else {
        asks.push(Box::new(move |s: &mut AppState| {
            s.set_print_frame(b, id, f)
        }));
    }
}

fn settings(ui: &mut egui::Ui, i: &I18n, f: &mut PrintFrame, printers: &[String]) {
    egui::Grid::new("harness_print_frame").show(ui, |ui| {
        let l = ui.label(i.tr("Name"));
        ui.add(egui::TextEdit::singleline(&mut f.name).desired_width(160.0))
            .labelled_by(l.id);
        ui.end_row();
        for (label, v) in [("X", &mut f.at.0), ("Y", &mut f.at.1)] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).suffix(" mm"))
                .labelled_by(l.id);
            ui.end_row();
        }
        for (label, v) in [("Columns", &mut f.columns), ("Rows", &mut f.rows)] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).range(1..=bpr::MAX_TILES))
                .labelled_by(l.id);
            ui.end_row();
        }
        let l = ui.label(i.tr("Print scale"));
        ui.horizontal(|ui| {
            ui.add(
                egui::DragValue::new(&mut f.scale)
                    .speed(0.01)
                    .range(0.001..=1000.0),
            )
            .labelled_by(l.id);
            ui.weak(f.scale_text());
        });
        ui.end_row();
        let l = ui.label(i.tr("Paper format"));
        let user = i.tr("User-defined");
        egui::ComboBox::from_id_salt("harness_print_frame_paper")
            .selected_text(paper::name_of(f.paper).unwrap_or(user))
            .show_ui(ui, |ui| {
                for (n, w, h) in paper::FORMATS {
                    ui.selectable_value(&mut f.paper, (w, h), format!("{n} ({w} x {h} mm)"));
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
        for (label, v) in [
            ("Paper width", &mut f.paper.0),
            ("Paper height", &mut f.paper.1),
        ] {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).range(10.0..=5000.0).suffix(" mm"))
                .labelled_by(l.id);
            ui.end_row();
        }
        for (label, v) in ["Left margin", "Right margin", "Top margin", "Bottom margin"]
            .into_iter()
            .zip(&mut f.margins)
        {
            let l = ui.label(i.tr(label));
            ui.add(egui::DragValue::new(v).range(0.0..=200.0).suffix(" mm"))
                .labelled_by(l.id);
            ui.end_row();
        }
        let l = ui.label(i.tr("Printer"));
        let none = i.tr("(chosen when printing)");
        egui::ComboBox::from_id_salt("harness_print_frame_printer")
            .selected_text(if f.printer.is_empty() {
                none
            } else {
                &f.printer
            })
            .show_ui(ui, |ui| {
                let mut p = f.printer.clone();
                ui.selectable_value(&mut p, String::new(), none);
                for n in printers {
                    ui.selectable_value(&mut p, n.clone(), n);
                }
                if p != f.printer {
                    f.printer = p;
                    // Another printer's driver has options of its own.
                    f.driver.clear();
                }
            })
            .response
            .labelled_by(l.id);
        ui.end_row();
    });
    ui.checkbox(&mut f.landscape, i.tr("Landscape"));
    ui.checkbox(&mut f.selectable, i.tr("Selectable"));
    for (on, align, label, place) in [
        (
            &mut f.page_numbers,
            &mut f.page_align,
            "Print page numbers",
            "Page number place",
        ),
        (
            &mut f.show_scale,
            &mut f.scale_align,
            "Print the scale",
            "Scale place",
        ),
    ] {
        ui.horizontal(|ui| {
            ui.checkbox(on, i.tr(label));
            let name = Align::ALL
                .iter()
                .find(|(a, _)| a == align)
                .map_or("", |(_, n)| n);
            let r = egui::ComboBox::from_id_salt(("harness_print_frame_align", label))
                .selected_text(i.tr(name))
                .show_ui(ui, |ui| {
                    for (a, n) in Align::ALL {
                        ui.selectable_value(align, a, i.tr(n));
                    }
                })
                .response;
            crate::table_filter_ui::named(&r, i.tr(place), i.tr(name));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::Checked;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;
    use std::path::{Path, PathBuf};

    type Sent = Vec<(Vec<u8>, crate::spool::DriverChoices)>;

    /// A printer with a driver that knows two papers; keeps what it was sent.
    #[derive(Default)]
    struct Plotter(std::rc::Rc<std::cell::RefCell<Sent>>);

    impl crate::spool::Spooler for Plotter {
        fn printers(&self) -> Vec<crate::spool::Printer> {
            vec![crate::spool::Printer {
                name: "Plotter".into(),
                status: "idle".into(),
            }]
        }
        fn print(
            &self,
            _: &str,
            file: &Path,
            _: u32,
            _: bool,
            options: &crate::spool::DriverChoices,
        ) -> Result<(), String> {
            let bytes = std::fs::read(file).map_err(|e| e.to_string())?;
            self.0.borrow_mut().push((bytes, options.clone()));
            Ok(())
        }
        fn options(&self, _: &str) -> Vec<DriverOption> {
            crate::spool::parse_lpoptions("PageSize/Media Size: *A4 A3\n")
        }
    }

    /// A printer whose driver has a dialog of its own, as on Windows: whoever opens it
    /// chooses A3 landscape. Its driver knows A3 and A4.
    struct WithDialog(std::rc::Rc<std::cell::RefCell<Sent>>);

    impl crate::spool::Spooler for WithDialog {
        fn printers(&self) -> Vec<crate::spool::Printer> {
            Plotter::default().printers()
        }
        fn print(
            &self,
            printer: &str,
            file: &Path,
            copies: u32,
            collate: bool,
            options: &crate::spool::DriverChoices,
        ) -> Result<(), String> {
            Plotter(std::rc::Rc::clone(&self.0)).print(printer, file, copies, collate, options)
        }
        fn system_dialog(
            &self,
            printer: &str,
            options: &crate::spool::DriverChoices,
            _: Option<SheetPaper>,
        ) -> Result<SystemDialog, String> {
            let paper = SheetPaper {
                size: (297.0, 420.0),
                landscape: true,
            };
            Ok(SystemDialog::Chosen {
                options: self.with_paper(printer, options, paper)?.unwrap(),
                paper: Some(paper),
            })
        }
        fn with_paper(
            &self,
            _: &str,
            _: &crate::spool::DriverChoices,
            p: SheetPaper,
        ) -> Result<Option<crate::spool::DriverChoices>, String> {
            let known = paper::name_of(p.size).filter(|n| ["A3", "A4"].contains(n));
            Ok(known.map(|n| [("MODE".into(), format!("{n} {}", p.landscape))].into()))
        }
    }

    #[test]
    fn what_the_driver_s_own_dialog_sets_is_the_frame_s() {
        // HDOC-047: paper size and orientation come back from the dialog, and go to the
        // driver from the frame.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let jobs = std::rc::Rc::default();
        s.spooler = std::rc::Rc::new(WithDialog(std::rc::Rc::clone(&jobs)));
        let page = s.board_page(board).unwrap();
        let f = PrintFrame {
            printer: "Plotter".into(),
            ..PrintFrame::new(&s.settings)
        };
        s.board_step(board, "Print frame", |d, b| {
            bpr::place(d, b, f).map(|(_, c)| c)
        })
        .unwrap();
        let of = |s: &AppState| {
            let (id, f) = bpr::of_page(s.project_doc().unwrap(), page)[0].clone();
            let mode = f.driver.get("MODE").cloned();
            (id, f, mode)
        };
        let mut h = Harness::builder()
            .with_size([500.0, 1000.0])
            .build_ui_state(
                move |ui: &mut egui::Ui, s: &mut Checked| {
                    let mut asks = Vec::new();
                    let mut pv = s.board_print.clone();
                    let doc = s.project_doc().unwrap();
                    section(ui, s, doc, doc.get(board).unwrap(), &mut pv, &mut asks);
                    s.board_print = pv;
                    for a in asks {
                        a(s).unwrap();
                    }
                },
                s,
            );
        h.run();
        h.get_by_label("Properties…").click();
        h.run();
        let (id, f, mode) = of(h.state());
        assert_eq!((f.paper, f.landscape), ((297.0, 420.0), true));
        assert_eq!(mode.as_deref(), Some("A3 true"));
        let a4 = PrintFrame {
            paper: (210.0, 297.0),
            landscape: false,
            ..f
        };
        h.state_mut().set_print_frame(board, id, a4).unwrap();
        let (_, f, mode) = of(h.state());
        assert_eq!(mode.as_deref(), Some("A4 false"));
        let odd = PrintFrame {
            paper: (100.0, 100.0),
            ..f
        };
        assert!(h.state_mut().set_print_frame(board, id, odd).is_err());
        h.get_by_label("Print").click();
        h.run();
        let sent = jobs.borrow()[0].1.get("MODE").cloned();
        assert_eq!(sent.as_deref(), Some("A4 false"));
    }

    fn sheets(pdf: &[u8]) -> usize {
        let text = String::from_utf8_lossy(pdf);
        text.matches("/Type/Page\n").count() + text.matches("/Type/Page/").count()
    }

    #[test]
    fn a_frame_two_wide_prints_two_sheets_on_its_own_printer() {
        // HDOC-047 AC: multipage 2 x 1 prints two pages; paper in step with the driver.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, board) = crate::harness_nailboard_ui::tests::with_nailboard(tmp.path());
        let jobs = std::rc::Rc::default();
        s.spooler = std::rc::Rc::new(Plotter(std::rc::Rc::clone(&jobs)));
        s.set_setting(
            bpr::PAPER_SETTING,
            seized_core::value::Value::Text("A3".into()),
        )
        .unwrap();
        let page = s.board_page(board).unwrap();
        let mut h = Harness::builder()
            .with_size([500.0, 1000.0])
            .build_ui_state(
                move |ui: &mut egui::Ui, s: &mut Checked| {
                    let mut asks = Vec::new();
                    let mut pv = s.board_print.clone();
                    let doc = s.project_doc().unwrap();
                    section(ui, s, doc, doc.get(board).unwrap(), &mut pv, &mut asks);
                    s.board_print = pv;
                    for a in asks {
                        a(s).unwrap();
                    }
                },
                s,
            );
        h.run();
        h.get_by_label("Place print frame").click();
        h.run();
        h.state_mut()
            .pick_with(page, seized_geom::pt(-10.0, -10.0), 1.0, false)
            .unwrap();
        h.run();
        let of = |h: &Harness<'_, Checked>| {
            let (id, f) = bpr::of_page(h.state().project_doc().unwrap(), page)[0].clone();
            (id, f)
        };
        let (id, mut f) = of(&h);
        assert_eq!((f.at, f.paper), ((-10.0, -10.0), (297.0, 420.0)));
        assert_eq!(f.name, "Print frame 1");
        h.get_by_label("Print the scale").click();
        h.run();
        assert!(of(&h).1.show_scale);
        // The printer is given: its driver is set to the frame's paper.
        f.show_scale = true;
        f.columns = 2;
        f.printer = "Plotter".into();
        h.state_mut().set_print_frame(board, id, f.clone()).unwrap();
        h.run();
        assert_eq!(
            of(&h).1.driver.get(PAGE_SIZE).map(String::as_str),
            Some("A3")
        );
        h.get_by_label("Print").click();
        h.run();
        {
            let jobs = jobs.borrow();
            assert_eq!(jobs.len(), 1);
            assert_eq!(sheets(&jobs[0].0), 2);
            assert_eq!(jobs[0].1.get(PAGE_SIZE).map(String::as_str), Some("A3"));
        }
        // A paper the driver has not is refused; its own choice changes the frame's paper.
        let odd = PrintFrame {
            paper: (100.0, 100.0),
            ..of(&h).1
        };
        assert!(h.state_mut().set_print_frame(board, id, odd).is_err());
        let mut by_driver = of(&h).1;
        by_driver.driver.clear();
        h.state_mut().set_print_frame(board, id, by_driver).unwrap();
        assert_eq!(of(&h).1.paper, (210.0, 297.0));
        // File > Print takes the frames too, here into a file.
        let file: PathBuf = tmp.path().join("out.pdf");
        let mut d = h.state().print_dialog();
        d.which = crate::print_ui::Which::Current;
        d.to_file = true;
        d.file = file.display().to_string();
        h.state_mut().print(&d).unwrap();
        assert_eq!(sheets(&std::fs::read(&file).unwrap()), 2);
        // Deleting what shows it deletes it.
        let doc = h.state().project_doc().unwrap();
        let shown: Vec<ObjectId> = seized_core::graphics::elements(doc, page)
            .into_iter()
            .filter(|e| seized_core::harness_board::source_of(e) == Some(id))
            .map(|e| e.id)
            .take(1)
            .collect();
        h.state_mut().select_board_elements(board, &shown).unwrap();
        h.state_mut().delete_elements().unwrap();
        assert!(bpr::of_page(h.state().project_doc().unwrap(), page).is_empty());
    }
}
