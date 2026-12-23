//! The configurator in the whole window (T14.27).

use super::*;

#[test]
fn the_configurator_shows_without_a_project() {
    // The tutorial starts from a model file alone: no project is open.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.run();
    assert!(
        h.query_by_label("New project…").is_some(),
        "the start screen"
    );
    let s = &mut h.state_mut().state;
    s.run_action(None, "configurator.workbench", &mut Default::default())
        .unwrap();
    h.run();
    assert!(h.query_by_label("New project…").is_none());
    assert!(h.query_by_label("Library catalog").is_some());
    assert!(h.query_by_label("Project catalog").is_some());
}
