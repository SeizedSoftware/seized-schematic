//! Golden files of the production drawings: the sample harness as a nailboard and as a cable
//! drawing, exported to PDF as the program does it (HDOC-001, HDOC-014, HDOC-047).
//!
//! What a page draws is compared, not the file's bytes: the operators of its content stream
//! in order, numbers within a hundredth of a point. The last digits of a sine differ between
//! the systems' maths libraries, and object ids in the file are new in every run.
//!
//! After a wanted change of a drawing: `SEIZED_BLESS=1 cargo test -p seized-io --test
//! golden_drawings`, then look at the files in `tests/data/golden` before committing them.

use std::collections::HashMap;
use std::sync::Arc;

use seized_core::command::{Change, apply_raw};
use seized_core::graphics::extent;
use seized_core::harness_board_move as mv;
use seized_core::harness_board_print::PrintFrame;
use seized_core::harness_board_tables as tables;
use seized_core::harness_nailboard as nb;
use seized_core::harness_project::DocKind;
use seized_core::object::{Document, ObjectId};
use seized_core::page::{PageRef, PageStructure};
use seized_core::plot_frame::{self, PlotFrame};
use seized_core::settings::{Settings, SettingsRegistry};
use seized_core::value::{DisplayFormat, Lang, Value};
use seized_geom::{Transform, pt};
use seized_io::output::{ColorMode, Colors, DrawOptions, FontData, Page, Resources, Sheet};
use seized_io::pdf::{Options, OutputSize};
use seized_io::scene::{SceneOptions, content_of, frame_view};

/// How far a number may be from the golden file's, in PDF units (1/72 inch).
const NEAR: f32 = 0.01;

/// A0, lying.
const SHEET: (f64, f64) = (1189.0, 841.0);

/// The program's own font only, so that the files do not depend on what a system has.
struct Bundled;

impl Resources for Bundled {
    fn builtin(&mut self) -> Vec<FontData> {
        vec![FontData {
            data: Arc::new(epaint_default_fonts::UBUNTU_LIGHT.to_vec()),
            index: 0,
            italic_face: false,
        }]
    }
    fn font(&mut self, _: &str, _: bool, _: bool) -> Option<FontData> {
        None
    }
    fn image(&mut self, _: &str) -> Option<(Vec<u8>, u32, u32)> {
        None
    }
    fn link(&mut self, _: &str) -> Option<String> {
        None
    }
}

/// The sheet the drawings stand on: A0, the title block in its lower right corner.
fn sheet() -> PlotFrame {
    let mut f = plot_frame::built_in()[0].clone();
    let right = pt(SHEET.0 - f.size_mm.0, 0.0);
    f.name = "Production drawing A0".into();
    f.size_mm = SHEET;
    for (a, b) in &mut f.lines {
        (*a, *b) = (*a + right, *b + right);
    }
    for x in &mut f.fields {
        x.at = x.at + right;
    }
    f
}

/// The sample harness as a drawing of `kind` on its [`sheet`], with a bill of materials, a
/// wire list and balloons, printed by `print`.
fn pdf(kind: DocKind, print: &PrintFrame) -> Vec<u8> {
    let settings = Settings::new(SettingsRegistry::standard());
    let mut s = seized_core::harness_sample::build(Default::default());
    let (board, page) = s.drawing(kind, None, &settings);
    let frame = sheet();
    let mut cs = plot_frame::store_copy(&s.doc, &frame).expect("the plot frame");
    let name = Value::Text(frame.name);
    cs.push(Change::set(page, plot_frame::FRAME_KEY, name));
    apply_raw(&mut s.doc, cs);

    // Every part of the drawing up and to the right, so that all of it is on the sheet.
    let l = nb::layout(&s.doc, s.doc.get(board).expect("the drawing"));
    let all = extent(&s.doc, page).expect("a drawing");
    let by = Transform::translate(pt(45.0 - all.min.x, 150.0 - all.min.y));
    let mut done: Vec<usize> = Vec::new();
    for n in 0..l.nodes.len() {
        let part = l.part_of(n);
        if !done.contains(&n) && part.iter().any(|n| !l.spots(*n).is_empty()) {
            let b = s.doc.get(board).expect("the drawing");
            let cs = mv::transform_part(b, &l, &part, &by).expect("a move");
            apply_raw(&mut s.doc, cs);
        }
        done.extend(part);
    }

    let mut x = 60.0;
    for k in [tables::Kind::Bom, tables::Kind::WireList] {
        let b = s.doc.get(board).expect("the drawing");
        let spec = tables::Spec::new(k);
        let (w, _) = tables::size(&s.doc, b, &spec);
        let cs = tables::place(&s.doc, b, &spec, pt(x, SHEET.1 - 40.0)).expect("a table");
        apply_raw(&mut s.doc, cs);
        x += w + 20.0;
    }
    let b = s.doc.get(board).expect("the drawing");
    let cs = seized_core::harness_board_balloons::place(&s.doc, b, None).expect("balloons");
    apply_raw(&mut s.doc, cs);
    // What Update makes of it all is what is printed.
    s.update(board, &settings);
    print.check().expect("a print frame");
    export(&s.doc, page, print, &settings)
}

fn export(doc: &Document, page: ObjectId, frame: &PrintFrame, settings: &Settings) -> Vec<u8> {
    let lang = Lang::new("en");
    let display = DisplayFormat::from_settings(settings, lang.clone());
    let content = content_of(
        doc,
        page,
        &SceneOptions {
            settings,
            languages: &seized_core::translation::Display::single(lang),
            project: None,
            display: &display,
            show_invisible: false,
            hidden_color: None,
            empty_text: None,
            edit_background: false,
        },
    )
    .expect("the page");
    let pages: Vec<Page<'_>> = Sheet::of(frame)
        .into_iter()
        .enumerate()
        .map(|(n, sheet)| Page {
            content: &content,
            frame: frame_view(
                doc,
                &PageRef(doc.get(page).expect("the page")),
                &PageStructure::default(),
                None,
                &display,
                Some((1, 1)),
                &|c| c.to_string(),
            ),
            fonts: HashMap::new(),
            bookmark: vec![format!("Sheet {}", n + 1)],
            document: None,
            id: page,
            jumps: Vec::new(),
            sheet: Some(sheet),
        })
        .collect();
    let options = Options {
        title: "Drawing".into(),
        colors: Colors {
            mode: ColorMode::Color,
            invert_white: false,
        },
        size: OutputSize::Original,
        margins: None,
        pdfa: false,
        read_only: false,
        quick_web: false,
        draw: DrawOptions {
            qr_shift_jis: false,
            text_box_mm: None,
        },
        created: 1_793_000_000,
        jump_zoom_mm: None,
        tree: Vec::new(),
        models: Vec::new(),
    };
    seized_io::pdf::export(&pages, &options, &mut Bundled).expect("a PDF")
}

/// What the file's pages draw: each page's size, then its operators with their operands.
fn drawn(pdf: &[u8]) -> Vec<(String, Vec<lopdf::Object>)> {
    let doc = lopdf::Document::load_mem(pdf).expect("a PDF that reads");
    let mut out = Vec::new();
    for id in doc.get_pages().into_values() {
        let size = doc
            .get_dictionary(id)
            .and_then(|d| d.get(b"MediaBox"))
            .and_then(|b| b.as_array())
            .expect("a sheet size");
        out.push(("MediaBox".to_string(), size.clone()));
        let content = lopdf::content::Content::decode(&doc.get_page_content(id));
        let ops = content.expect("operators").operations;
        out.extend(ops.into_iter().map(|o| (o.operator, o.operands)));
    }
    out
}

fn near(a: &lopdf::Object, b: &lopdf::Object) -> bool {
    match (a.as_float(), b.as_float()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= NEAR,
        (Err(_), Err(_)) => match (a.as_array(), b.as_array()) {
            (Ok(x), Ok(y)) => x.len() == y.len() && x.iter().zip(y).all(|(x, y)| near(x, y)),
            _ => a == b,
        },
        _ => false,
    }
}

/// `pdf` draws what the golden file `name` draws.
fn check(name: &str, pdf: &[u8]) {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/data/golden")
        .join(name);
    if std::env::var_os("SEIZED_BLESS").is_some() {
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("the folder");
        std::fs::write(&path, pdf).expect("the golden file");
        return;
    }
    let want = drawn(&std::fs::read(&path).expect("the golden file"));
    let have = drawn(pdf);
    let differs = want
        .iter()
        .zip(&have)
        .position(|((o, a), (p, b))| {
            o != p || a.len() != b.len() || !a.iter().zip(b).all(|(a, b)| near(a, b))
        })
        .or((want.len() != have.len()).then_some(want.len().min(have.len())));
    if let Some(n) = differs {
        let out = std::env::temp_dir().join(format!("seized_{name}"));
        std::fs::write(&out, pdf).expect("the new file");
        panic!(
            "{name} draws something else from operator {n} on ({} operators, {} in the golden \
             file): {:?} instead of {:?}; the new file is {}",
            have.len(),
            want.len(),
            have.get(n),
            want.get(n),
            out.display()
        );
    }
}

#[test]
fn a_nailboard_prints_as_its_golden_file() {
    // On one sheet at 1:1, to work on.
    let print = PrintFrame {
        paper: (SHEET.1, SHEET.0),
        margins: [0.0; 4],
        ..PrintFrame::default()
    };
    check("nailboard.pdf", &pdf(DocKind::Nailboard, &print));
}

#[test]
fn a_cable_drawing_prints_as_its_golden_file() {
    // At half its size on four sheets of A3.
    let print = PrintFrame {
        paper: (297.0, 420.0),
        scale: 0.5,
        columns: 2,
        rows: 2,
        show_scale: true,
        ..PrintFrame::default()
    };
    check("cable_drawing.pdf", &pdf(DocKind::CableDrawing, &print));
}
