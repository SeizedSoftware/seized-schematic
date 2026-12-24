//! The files other programs read, written from the pilot cabinet and the delivered sample
//! projects for `tools/validate` (T14.34, ADR-0313), which opens them with other programs.

use std::path::{Path, PathBuf};

use super::pilot_cabinet as pilot;
use super::*;
use crate::actions::tests::test_state;
use seized_core::action::Channel;
use seized_core::command::Change;
use seized_core::drilling::{self, Cutout, DrillType, Subtype};
use seized_core::export3d::ifc::IfcVersion;
use seized_core::export3d::{DesignScheme, Format, Scheme, StepVersion};
use seized_core::files::FileRef;
use seized_core::format::Choice;
use seized_core::labeling::FileType;
use seized_geom::{Shape, pt};
use seized_io::output::ColorMode;
use seized_store::basic_project::CreateOptions;

fn run(s: &mut AppState, action: &str, parameters: &[(&str, &str)]) {
    let mut c: ActionContext = parameters
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    s.run_action(Some(Channel::CommandLine), action, &mut c)
        .unwrap_or_else(|e| panic!("{action} {parameters:?}: {e}"));
}

/// A new folder `name` of `out`.
fn folder(out: &Path, name: &str) -> PathBuf {
    let dir = out.join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Two pictures on the first page, one of them partly transparent.
fn pictures(s: &mut AppState, dir: &Path) {
    let page = s.open_pages()[0];
    let glass = dir.join("glass.png");
    image::RgbaImage::from_fn(40, 20, |x, y| {
        image::Rgba([200, 30, 30, (6 * (x + y)) as u8])
    })
    .save(&glass)
    .unwrap();
    let grey = dir.join("grey.jpg");
    image::GrayImage::from_fn(40, 20, |x, _| image::Luma([(6 * x) as u8]))
        .save(&grey)
        .unwrap();
    for (file, x) in [(glass, 200.0), (grey, 260.0)] {
        let frame = Shape::Rectangle {
            corner: pt(x, 200.0),
            width: 40.0,
            height: 20.0,
            angle: 0.0,
        };
        let file = FileRef::referenced(file.display().to_string());
        s.place_image(page, frame, &file, (40.0, 20.0)).unwrap();
    }
}

/// A cut-out of every kind on the mounting panel.
fn cutouts(s: &mut AppState) {
    let space = s.view3d.layout_space.unwrap();
    let session = &mut s.project.as_mut().unwrap().session;
    let (panel, _) = crate::devices3d_ui::surfaces(&session.doc, space)
        .into_iter()
        .find(|(_, label)| label.contains("MP1"))
        .unwrap();
    let panel = session.doc.get(panel).unwrap();
    let changes = DrillType::ALL
        .iter()
        .copied()
        .filter(|kind| *kind != DrillType::Outline)
        .enumerate()
        .map(|(n, kind)| {
            let cutout = Cutout {
                kind,
                subtype: Subtype::Square,
                at: (100.0 + 60.0 * n as f64, 100.0),
                angle: 0.0,
                dimensions: [30.0, 20.0, 5.0],
                outline: String::new(),
                always: false,
            };
            Change::Insert(drilling::insert(&session.doc, panel, &cutout).unwrap())
        })
        .collect();
    session.commit("cut-outs", changes).unwrap();
}

/// Every page as PDF in each of `kinds`, the settings that change the file's structure.
fn pdf(s: &mut AppState, out: &Path, name: &str, kinds: &[&str]) {
    let dir = folder(out, "pdf");
    let mut d = s.pdf_dialog();
    d.entire_project = true;
    d.values.copy_linked = false;
    let plain = d.values.clone();
    for kind in kinds {
        d.values = plain.clone();
        d.values.pdfa = kind.starts_with("archive");
        d.values.quick_web = *kind == "web";
        d.values.read_only = *kind == "read-only";
        d.values.device_pages.tree = true;
        d.values.device_pages.generate = true;
        if *kind == "archive-grey" {
            d.values.color = ColorMode::Grayscale;
        }
        d.file = dir.join(format!("{name}-{kind}.pdf")).display().to_string();
        s.export_pdf(&d).unwrap();
    }
}

/// Every page as DXF in every version, with symbols, forms and frames as plain graphics and
/// as blocks.
fn dxf(s: &mut AppState, out: &Path) {
    for (version, _) in seized_io::dxf::VERSIONS {
        for blocks in [false, true] {
            let mut d = s.dxf_dialog();
            d.entire_project = true;
            d.values.version = version.into();
            d.values.symbol_blocks = blocks;
            d.values.frame_blocks = blocks;
            d.values.form_blocks = blocks;
            let kind = if blocks { "blocks" } else { "plain" };
            d.dir = folder(out, &format!("dxf/{version}-{kind}"))
                .display()
                .to_string();
            s.export_dxf(&d).unwrap();
        }
    }
}

/// Every page as an image in every format, and as the web viewer shows it.
fn images(s: &mut AppState, out: &Path) {
    for format in ["BMP", "GIF", "JPG", "PNG", "TIF"] {
        let dir = folder(out, &format!("image/{format}"));
        let to = dir.to_str().unwrap();
        run(
            s,
            "exportToGraphics",
            &[
                ("TYPE", "GRAPHICPROJECT"),
                ("DESTINATIONPATH", to),
                ("FORMAT", format),
                ("IMAGEWIDTH", "1200"),
            ],
        );
    }
    let dir = folder(out, "svg");
    for (n, page) in s.viewer_form().unwrap().pages.iter().enumerate() {
        std::fs::write(dir.join(format!("{n}.svg")), &page.svg).unwrap();
    }
}

/// The layout spaces in every 3D format and version, as they are shipped and with
/// everything the schemes can add.
fn models(s: &AppState, out: &Path) {
    let dir = folder(out, "3d");
    let spaces = s.export_spaces(true).unwrap();
    let write = |scheme: &Scheme, name: &str| {
        let files = s
            .export_3d(scheme, Some(&dir), &spaces, Some(name))
            .unwrap();
        crate::export3d_ui::write_all(files).unwrap();
    };
    for format in [Format::Vrml, Format::Gltf] {
        for detail in 1..=3 {
            let mut scheme = Scheme::shipped(format);
            scheme.detail = detail;
            write(&scheme, &format!("detail-{detail}"));
        }
    }
    for version in IfcVersion::ALL {
        let mut scheme = Scheme::shipped(Format::Ifc);
        scheme.ifc.version = version;
        write(&scheme, &format!("{version:?}"));
    }
    for version in StepVersion::ALL {
        let mut scheme = Scheme::shipped(Format::Step);
        scheme.per_enclosure = false;
        scheme.step.version = version;
        write(&scheme, &format!("{version:?}-shipped"));
        scheme.external_only = false;
        scheme.step.auxiliary = true;
        scheme.step.connections = true;
        scheme.step.strips_as_blocks = false;
        scheme.step.macros_as_cuboids = false;
        write(&scheme, &format!("{version:?}-all"));
    }
    let parts = folder(out, "design-space");
    let files = s
        .export_design_space(&DesignScheme::default(), Some(&parts), &spaces)
        .unwrap();
    crate::export3d_ui::write_all(files).unwrap();
}

/// The drilling data and the wires for production.
fn production(s: &mut AppState, out: &Path) {
    for machine in ["nc_dxf", "drilling_template"] {
        let dir = folder(out, &format!("production/{machine}"));
        let to = dir.to_str().unwrap();
        run(
            s,
            "ExportNCData",
            &[("MACHINETYPE", machine), ("TARGETDIRECTORY", to)],
        );
    }
    let aml = folder(out, "production").join("enclosures.aml");
    run(
        s,
        "ExportEnclosureMachiningAml",
        &[("FILENAME", aml.to_str().unwrap())],
    );
}

/// The lists that spreadsheet programs open.
fn workbooks(s: &mut AppState, out: &Path) {
    let dir = folder(out, "workbook");
    s.export_bom(&dir.join("bill-of-materials.xlsx")).unwrap();
    let schemes: Vec<String> = s.labeling_schemes.names().map(str::to_string).collect();
    for (n, name) in schemes.iter().enumerate() {
        let mut d = s.labeling_dialog();
        d.edit = s.labeling_scheme(name);
        d.edit.file.file_type = FileType::Spreadsheet;
        d.edit.file.template.clear();
        d.edit.file.target = dir.join(format!("labels-{n}.xlsx")).display().to_string();
        d.whole_project = true;
        s.run_labeling(&d).unwrap();
    }
    for (action, name) in [
        ("ExportFunctionsForEdit", "functions"),
        ("ExportConnectionsForEdit", "connections"),
        ("ExportPagesForEdit", "pages"),
        ("ExportPartsForEdit", "parts"),
    ] {
        let file = dir.join(format!("{name}.xlsx"));
        run(
            s,
            action,
            &[
                ("COMPLETEPROJECT", "1"),
                ("DESTINATION", file.to_str().unwrap()),
            ],
        );
    }
}

/// The folder the files go to.
fn out() -> PathBuf {
    PathBuf::from(std::env::var_os("SEIZED_EXPORTS").expect("SEIZED_EXPORTS is set"))
}

/// The fonts of the computer, as the program embeds them.
fn with_system_fonts(s: &mut AppState) {
    s.fonts = crate::fonts::FontLibrary::new(Box::<crate::fonts::SystemFonts>::default());
}

#[test]
#[ignore = "writes files for tools/validate to SEIZED_EXPORTS"]
fn exchange_files_of_the_pilot_cabinet() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = pilot::build(tmp.path());
    pilot::build_layout(&mut h);
    pilot::mount_and_wire(&mut h);
    let s = &mut h.state_mut().state;
    with_system_fonts(s);
    pictures(s, tmp.path());
    cutouts(s);
    let dir = out().join("Pilot");
    models(s, &dir);
    production(s, &dir);
    workbooks(s, &dir);
    let kinds = ["plain", "archive", "archive-grey", "web", "read-only"];
    pdf(s, &dir, "Pilot", &kinds);
    dxf(s, &dir);
    images(s, &dir);
}

#[test]
#[ignore = "writes files for tools/validate to SEIZED_EXPORTS"]
fn exchange_files_of_the_samples() {
    let tmp = tempfile::tempdir().unwrap();
    for file in crate::delivered_content::sample_files(tmp.path()) {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let mut s = test_state(tmp.path());
        with_system_fonts(&mut s);
        s.create_project_from_basic(tmp.path(), &name, &file, &CreateOptions::default())
            .unwrap();
        let dir = out().join(&name);
        pdf(&mut s, &dir, &name, &["archive", "web"]);
        dxf(&mut s, &dir);
    }
}
