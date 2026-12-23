//! The 3D export dialogs (T14.11, ADR-0246; spec P3D-047, MFG-019, MFG-040).

use super::*;
use seized_core::mechanics3d::EnclosureType;

/// An application with a project holding a layout space with an enclosure.
fn with_enclosure(dir: &std::path::Path) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    let space = s.new_layout_space().unwrap();
    s.place_enclosure(space, (800.0, 300.0, 1000.0), EnclosureType::Component)
        .unwrap();
    h.run();
    h
}

fn open(h: &mut Checked, action: &str) {
    h.state_mut()
        .state
        .run_action(None, action, &mut Default::default())
        .unwrap();
    h.run();
}

fn click(h: &mut Checked, button: &str) {
    h.get_by_role_and_label(Role::Button, button).click();
    h.run();
}

/// The files below the project's directory `sub`, by name.
fn written(h: &Checked, sub: &str) -> Vec<String> {
    let project = h.state().state.project_file().unwrap();
    let mut out = Vec::new();
    let mut dirs = vec![project.with_extension("").parent().unwrap().to_path_buf()];
    while let Some(d) = dirs.pop() {
        for e in std::fs::read_dir(d).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.components().any(|c| c.as_os_str() == sub) {
                out.push(e.file_name().to_string_lossy().into_owned());
            }
        }
    }
    out.sort();
    out
}

#[test]
fn an_existing_file_is_overwritten_only_when_asked_for() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = with_enclosure(tmp.path());
    open(&mut h, "file.export_3d");
    click(&mut h, "Export");
    let files = written(&h, "3D");
    assert_eq!(files.len(), 1, "{files:?}");
    // P3D-047: the enclosure's name after the layout space's.
    assert!(files[0].contains("_S1"), "{files:?}");
    h.get_by_label("1 3D files written");
    click(&mut h, "Export");
    h.get_by_label("1 of the files exist. Overwrite them?");
    click(&mut h, "Overwrite");
    h.get_by_label("1 3D files written");
    assert!(h.query_by_label_contains("Overwrite them").is_none());
}

#[test]
fn the_ifc_scheme_has_its_tables() {
    let tmp = tempfile::tempdir().unwrap();
    let sets = tmp.path().join("sets.csv");
    std::fs::write(&sets, "Set;Property;Unit\nCabinet;Room;IfcLabel\n").unwrap();
    let mut h = with_enclosure(tmp.path());
    h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
        file: Some(sets),
        ..Default::default()
    });
    open(&mut h, "file.export_3d");
    h.get_by_label("IFC").click();
    h.run();
    for section in ["Scheme settings", "IFC objects", "IFC properties"] {
        h.get_by_label(section).click();
        h.run();
        h.run();
    }
    click(&mut h, "Add IFC object");
    click(&mut h, "Add IFC property");
    click(&mut h, "Import property sets…");
    click(&mut h, "Export");
    let files = written(&h, "3D");
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].ends_with(".ifc"));
}

#[test]
fn a_design_space_and_the_production_data_are_exported() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = with_enclosure(tmp.path());
    open(&mut h, "file.export_design_space");
    h.get_by_label("Scheme settings").click();
    h.run();
    h.run();
    click(&mut h, "Export");
    let files = written(&h, "3D");
    assert_eq!(files.iter().filter(|f| f.ends_with(".xml")).count(), 1);
    assert!(files.iter().any(|f| f == "S1 Door.stp"), "{files:?}");
    h.state_mut().state.export3d_dialog = None;
    // MFG-019: the target file is named after the project.
    open(&mut h, "file.export_production_planning");
    click(&mut h, "Export");
    assert_eq!(written(&h, "Production"), ["P.aml"]);
    click(&mut h, "Export");
    h.get_by_label("1 of the files exist. Overwrite them?");
}
