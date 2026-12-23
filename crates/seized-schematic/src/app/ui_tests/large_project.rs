//! SYS-003: a project of 500 pages opens, scrolls and zooms without visible stalls.

use super::*;
use seized_core::command::Change;
use seized_core::identifier::Block;
use seized_core::object::Object;
use seized_core::props::class;
use seized_core::symbol::VariantName;
use seized_core::value::Value;
use seized_core::{component, symbol_starter};

const PAGES: usize = 500;
/// Coils and contacts on each page, wired in columns by their facing connection points.
const COLUMNS: usize = 8;
const ROWS: usize = 5;

/// Longer than this, a frame is a visible stall.
const STALL_MS: f64 = 100.0;
/// Longer than this, opening is.
const OPEN_MS: f64 = 10_000.0;

/// A project of `pages` pages of 40 components each, saved and closed; its file.
fn large_project(dir: &std::path::Path, pages: usize) -> PathBuf {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "Large").unwrap();
    s.create_page("1", PageType::SchematicMultiLine, "", "A1", "")
        .unwrap();
    let p = s.project.as_mut().unwrap();
    let first = page::pages(&p.session.doc, &Default::default())[0].id();
    // One page drawn by placing symbols, the others copies of it under names of their own.
    for column in 0..COLUMNS {
        for row in 0..ROWS {
            let doc = &p.session.doc;
            let symbol = component::symbol(doc, symbol_starter::NAME, 1).unwrap();
            let at = seized_geom::pt(40.0 + column as f64 * 40.0, 60.0 + row as f64 * 40.0);
            let (_, c) = component::place(
                doc,
                first,
                symbol_starter::NAME,
                &symbol,
                VariantName::A,
                at,
                &Default::default(),
            )
            .unwrap();
            p.session.commit_system("place", c).unwrap();
        }
    }
    let doc = &p.session.doc;
    let drawn: Vec<Object> = doc.children(first).cloned().collect();
    assert_eq!(drawn.len(), COLUMNS * ROWS, "only functions on the page");
    let template = doc.get(first).unwrap().clone();
    let mut changes = Vec::new();
    for k in 1..pages {
        let mut page = Object::new(class::PAGE);
        page.parent = template.parent;
        page.props = template.props.clone();
        page.props
            .insert_raw("page_name", 0, Value::Text((k % 10 + 1).to_string()));
        let function = Value::Text(format!("A{}", k / 10 + 1));
        page.props.insert_raw("function_designation", 0, function);
        for d in &drawn {
            let mut o = Object::new(&d.class);
            o.parent = Some(page.id);
            o.props = d.props.clone();
            // Numbered by page, as a real project's devices are: 12K3.
            let device = Block::Device.key();
            let tag = format!("{}{}", k + 1, d.text(device));
            o.props.insert_raw(device, 0, Value::Text(tag));
            changes.push(Change::Insert(o));
        }
        changes.insert(k - 1, Change::Insert(page));
    }
    p.session.commit_system("pages", changes).unwrap();
    p.path.clone()
}

/// The worst of the frames `n` calls of `f` cause, in milliseconds.
fn worst(h: &mut Checked, n: usize, mut f: impl FnMut(&mut Checked, usize)) -> f64 {
    (0..n)
        .map(|k| {
            f(h, k);
            let t = std::time::Instant::now();
            h.step();
            t.elapsed().as_secs_f64() * 1000.0
        })
        .fold(0.0, f64::max)
}

fn wheel(h: &mut Checked, delta: egui::Vec2, modifiers: egui::Modifiers) {
    h.input_mut().events.push(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Line,
        delta,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers,
    });
}

/// The measurements: opening, then the worst frame of turning pages, zooming and scrolling.
fn measure(dir: &std::path::Path, pages: usize) -> [(&'static str, f64); 4] {
    let file = large_project(dir, pages);
    let mut h = harness(dir);
    let t = std::time::Instant::now();
    h.state_mut()
        .state
        .open_project(&file, OpenMode::Default)
        .unwrap();
    h.step();
    let open = t.elapsed().as_secs_f64() * 1000.0;
    let ids: Vec<_> = h.state().state.page_index().unwrap().order().to_vec();
    assert_eq!(ids.len(), pages);
    let turn = worst(&mut h, 20, |h, k| {
        h.state_mut().state.open_page(ids[k * pages / 20]);
    });
    h.run_steps(4);
    let middle = h.state().state.canvas.screen_of(egui::pos2(200.0, 150.0));
    h.input_mut().events.push(egui::Event::PointerMoved(middle));
    h.step();
    let zoom_before = h.state().state.canvas.zoom;
    let zoom = worst(&mut h, 20, |h, k| {
        let up = if k < 10 { 1.0 } else { -1.0 };
        wheel(h, egui::vec2(0.0, up), egui::Modifiers::COMMAND);
    });
    let pan_before = h.state().state.canvas.pan;
    wheel(&mut h, egui::vec2(0.0, 1.0), egui::Modifiers::COMMAND);
    h.step();
    assert_ne!(h.state().state.canvas.zoom, zoom_before, "the wheel zooms");
    let scroll = worst(&mut h, 20, |h, _| {
        wheel(h, egui::vec2(0.0, -1.0), egui::Modifiers::NONE);
    });
    assert_ne!(h.state().state.canvas.pan, pan_before, "the wheel scrolls");
    [
        ("500 pages: open", open),
        ("500 pages: turn a page, worst frame", turn),
        ("500 pages: zoom, worst frame", zoom),
        ("500 pages: scroll, worst frame", scroll),
    ]
}

/// The same steps on a small project, so that they are known to work on every change.
#[test]
fn a_large_project_opens_turns_zooms_and_scrolls() {
    let tmp = tempfile::tempdir().unwrap();
    measure(tmp.path(), 20);
}

/// SYS-003 AC. The limits hold in a release build:
/// `cargo test --release -p seized-schematic -- --ignored --nocapture perf_500`.
#[test]
#[ignore]
fn perf_500_pages() {
    let tmp = tempfile::tempdir().unwrap();
    let measured = measure(tmp.path(), PAGES);
    for (what, ms) in measured {
        println!("{what}: {ms:.1} ms");
    }
    let [open, frames @ ..] = measured;
    assert!(open.1 < OPEN_MS, "{open:?}");
    for f in frames {
        assert!(f.1 < STALL_MS, "{f:?}");
    }
}
