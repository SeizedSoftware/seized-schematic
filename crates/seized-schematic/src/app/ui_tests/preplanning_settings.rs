//! Settings of the pre-planning that are tables (T14.22; PRE-039, PRE-041).

use super::*;
use seized_core::value::Value;
use seized_core::{pct, planning_depth};

fn page(dir: &std::path::Path, page: &str) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    s.settings_ui.open = true;
    s.settings_ui.page = page.into();
    h.run_steps(4);
    h
}

fn type_into(h: &mut Checked, name: &str, text: &str) {
    h.get_by_label(name).focus();
    h.run_steps(2);
    h.get_by_label(name).type_text(text);
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(3);
}

#[test]
fn measurands_are_a_table() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = page(tmp.path(), "Project/Pre-planning/PCT loops/Measurands");
    let s = &h.state().state;
    let before = pct::identifiers(&s.settings.text(pct::MEASURANDS_SETTING)).len();
    h.get_all_by_label("New").last().unwrap().click();
    h.run_steps(3);
    let row = before + 1;
    type_into(&mut h, &format!("Identifier {row}"), "ZZ");
    type_into(&mut h, &format!("Description {row}"), "Test quantity");
    let s = &h.state().state;
    let list = pct::identifiers(&s.settings.text(pct::MEASURANDS_SETTING));
    assert_eq!(list.len(), row);
    assert_eq!(list[before].identifier, "ZZ");
    assert_eq!(list[before].description, "Test quantity");
}

#[test]
fn depth_rules_are_a_table_with_a_property_chooser() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = page(tmp.path(), "Project/Pre-planning/Depth");
    let s = &mut h.state_mut().state;
    s.set_setting(planning_depth::SETTING, Value::Text(String::new()))
        .unwrap();
    h.run_steps(3);
    h.get_all_by_label("New").last().unwrap().click();
    h.run_steps(3);
    type_into(&mut h, "Name 1", "Order");
    h.get_by_label("Mandatory properties 1").click();
    h.run_steps(3);
    type_into(&mut h, "Find:", "Designation");
    h.get_all_by_label("Designation").last().unwrap().click();
    h.run_steps(4);
    let s = &h.state().state;
    let rules = planning_depth::rules(&s.settings.text(planning_depth::SETTING));
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0].name, "Order");
    assert_eq!(
        rules[0].properties,
        [seized_core::segments::DESIGNATION_KEY]
    );
}
