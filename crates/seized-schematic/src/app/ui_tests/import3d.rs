//! The 3D import dialog (T14.11, ADR-0241; spec P3D-048, MFG-039).

use super::*;
use seized_core::macro_box as mb;
use seized_core::placement3d as p3;
use seized_core::value::Value;

/// The test file `name` of the STEP reader.
fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../seized-io/tests/data/step")
        .join(name)
}

/// An application whose file dialogs answer `file`, with a project open.
fn with_file(dir: &std::path::Path, file: std::path::PathBuf) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    s.picker = Box::new(crate::picker::NoPicker {
        file: Some(file),
        ..Default::default()
    });
    h.run();
    h
}

/// Runs frames until the reading started by the last click has ended: the dialog has closed
/// itself, shows an error or asks what the objects are.
fn wait(h: &mut Checked) {
    // The frame after the click is the first to show the progress and its "Cancel".
    h.step();
    let end = std::time::Instant::now() + std::time::Duration::from_secs(20);
    while h.query_by_label("Cancel").is_some() {
        assert!(std::time::Instant::now() < end, "the import does not end");
        std::thread::sleep(std::time::Duration::from_millis(5));
        h.step();
    }
    h.run();
}

#[test]
fn a_step_file_is_read_with_the_settings_of_the_dialog() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = with_file(tmp.path(), fixture("two_solids.step"));
    h.state_mut()
        .state
        .set_setting(
            mb::PROJECT_TYPE_SETTING,
            Value::Text(mb::MACRO_PROJECT.into()),
        )
        .unwrap();
    h.state_mut()
        .state
        .run_action(None, "layout_space.import_step", &mut Default::default())
        .unwrap();
    h.run();
    h.get_by_label("Separate items").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Import").click();
    h.step();
    wait(&mut h);
    let s = &h.state().state;
    assert!(s.import3d_dialog.is_none());
    let space = s.view3d.layout_space.unwrap();
    assert_eq!(p3::items_in(&s.session().unwrap().doc, space).len(), 2);
    // The choice is the project's setting from now on.
    assert!(s.settings.bool(p3::IMPORT_SEPARATE_SETTING));
}

#[test]
fn a_design_space_is_imported_and_a_refusal_is_shown() {
    let tmp = tempfile::tempdir().unwrap();
    let bad = tmp.path().join("bad.step");
    std::fs::write(&bad, "not a step file").unwrap();
    let mut h = with_file(tmp.path(), bad.clone());
    let start = |h: &mut Checked| {
        h.state_mut()
            .state
            .run_action(
                None,
                "layout_space.import_design_space",
                &mut Default::default(),
            )
            .unwrap();
        h.run();
        h.get_by_role_and_label(Role::Button, "Import").click();
        h.step();
        wait(h);
    };
    start(&mut h);
    h.get_by_label_contains("not a readable STEP file");
    std::fs::copy(fixture("cylinder.step"), &bad).unwrap();
    start(&mut h);
    // MFG-039: the read objects are defined before they are imported.
    h.get_by_label("Define items");
    h.get_by_label("Placement area").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Import").click();
    h.run();
    let s = &h.state().state;
    assert!(s.import3d_dialog.is_none());
    let doc = &s.session().unwrap().doc;
    let space = s.view3d.layout_space.unwrap();
    // The enclosure and the item in it.
    assert_eq!(p3::items_in(doc, space).len(), 2);
}

#[test]
fn a_kept_assignment_defines_the_next_import() {
    // MFG-039: the user's table of CAD designations gives the defaults of the dialog.
    use seized_core::design_space::{Assignment, ImportScheme};
    use seized_core::export3d::scheme as sc;
    use seized_core::scheme::{SchemeOrigin, SchemeSet};
    let tmp = tempfile::tempdir().unwrap();
    let mut h = with_file(tmp.path(), fixture("cylinder.step"));
    let s = &mut h.state_mut().state;
    let mut scheme = ImportScheme::default();
    scheme.assign(Assignment {
        designation: "*".into(),
        definition: seized_core::mechanics3d::DOOR_DEFINITION.into(),
        item: "Front door".into(),
    });
    let mut set = SchemeSet::new(ImportScheme::GROUP, sc::to_values(&ImportScheme::default()));
    set.create("Cabinets", "", SchemeOrigin::User, sc::to_values(&scheme))
        .unwrap();
    s.save_scheme_set(&set).unwrap();
    let file = fixture("cylinder.step");
    let mut c = seized_core::action::ActionContext::from([
        ("TYPE", "DESIGNSPACE"),
        ("IMPORTFILE", file.to_str().unwrap()),
        ("SCHEME", "Cabinets"),
    ]);
    s.run_action(None, "import3d", &mut c).unwrap();
    let doc = &s.session().unwrap().doc;
    let space = s.view3d.layout_space.unwrap();
    let door = p3::items_in(doc, space)
        .into_iter()
        .find(|o| o.text(p3::NAME_KEY) == "Front door")
        .unwrap();
    assert_eq!(
        door.text(seized_core::function::DEFINITION_KEY),
        seized_core::mechanics3d::DOOR_DEFINITION
    );
    c.set("SCHEME", "Nobody");
    assert!(s.run_action(None, "import3d", &mut c).is_err());
}
