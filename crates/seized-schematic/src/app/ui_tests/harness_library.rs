//! The harness library window through the application (spec HLIB-033, HLIB-034, HLIB-037,
//! HPRT-001, HPRT-009).

use super::*;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_pins as pn;
use seized_core::object::ObjectId;

/// A library with its window open.
fn library(s: &mut AppState, dir: &std::path::Path) {
    s.create_harness_library(dir, "Lib", "").unwrap();
    s.harness_window = Some(crate::harness_library_ui::LibraryWindow::default());
}

fn draft(s: &mut AppState, t: ItemType, number: &str, category: &str) -> ObjectId {
    let data = seized_core::harness_part::NewItem {
        number: number.into(),
        category: category.into(),
        ..Default::default()
    };
    s.create_harness_item(t, &data).unwrap()
}

fn part(s: &mut AppState, t: ItemType, number: &str, category: &str) -> ObjectId {
    let id = draft(s, t, number, category);
    assert!(s.save_harness_parts(&[id], true).unwrap().is_empty());
    id
}

#[test]
fn a_part_opens_in_a_tab_and_its_library_view_comes_back() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    library(s, tmp.path());
    let plug = part(s, ItemType::Connector, "PLUG-1", "Connectors");
    part(s, ItemType::Connector, "SOCKET-1", "Connectors");
    h.run_steps(3);
    // The tree chooses a category, the list opens a part with a double click.
    h.get_by_label("Connectors").click();
    h.run_steps(3);
    assert!(h.query_all_by_label("Under appraisal").next().is_some());
    let row = h.get_by_label("PLUG-1").rect().center();
    double_click_at(&mut h, row);
    let w = h.state().state.harness_window.as_ref().unwrap();
    assert_eq!(w.part, Some(plug));
    assert_eq!(w.open, [plug]);
    // HLIB-033: the library view's tab stays beside the part's.
    h.get_by_label("Library view").click();
    h.run_steps(3);
    let w = h.state().state.harness_window.as_ref().unwrap();
    assert_eq!((w.part, w.open.len()), (None, 1));
    assert!(h.query_by_label("SOCKET-1").is_some());
}

#[test]
fn the_search_field_finds_library_parts() {
    // HLIB-037: the text is part of a free property's value.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    library(s, tmp.path());
    let id = part(s, ItemType::Connector, "PLUG-1", "Connectors");
    let mut free =
        crate::free_ui::new_row("Note", seized_core::harness_part_extras::FreeType::Text);
    free.value = "watertight".into();
    s.set_harness_free(id, &[free]).unwrap();
    s.ribbon.find = "atertigh".into();
    h.run_steps(3);
    h.get_all_by_label("PLUG-1").last().unwrap().click();
    h.run_steps(3);
    let s = &h.state().state;
    assert_eq!(s.harness_window.as_ref().unwrap().part, Some(id));
    assert!(s.ribbon.find.is_empty());
}

#[test]
fn a_connector_is_assigned_its_function_definitions_by_buttons() {
    // HPRT-009 AC: four pins, the defaults assigned, one pin removed: saving is blocked
    // until it is assigned again.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    library(s, tmp.path());
    let id = draft(s, ItemType::Connector, "PLUG-1", "Connectors");
    for (n, x) in [("1", 0.0), ("2", 5.0), ("3", 10.0), ("4", 15.0)] {
        s.harness_commit("pin", |d| {
            pn::add_pin(d, id, n, [x, 0.0, 0.0], 1.0).map(|(_, c)| vec![c])
        })
        .unwrap();
    }
    s.open_harness_part(id).unwrap();
    s.edit_harness_functions(id, |x| x.assign_defaults())
        .unwrap();
    let doc = s.library_doc().unwrap();
    assert!(seized_core::harness_functions::unassigned(doc, id).is_empty());
    let pin = pn::pins(doc, id)[3].id;
    s.edit_harness_functions(id, |x| {
        x.unassign(&[pin]);
        Ok(())
    })
    .unwrap();
    assert_eq!(s.save_harness_parts(&[id], true).unwrap().len(), 1);
    s.harness_window.as_mut().unwrap().part_tab = crate::harness_library_ui::PartTab::Functions;
    h.run_steps(3);
    h.get_by_label("Assign default function definitions")
        .click();
    h.run_steps(3);
    let s = &mut h.state_mut().state;
    assert!(s.save_harness_parts(&[id], true).unwrap().is_empty());
}

#[test]
fn a_relays_contact_index_is_one_for_its_function_and_pins() {
    // HPRT-013: typed at a pin in the part window or at the function in the parts editor.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    library(s, tmp.path());
    let id = draft(s, ItemType::RelayContactor, "K-1", "Relays");
    s.harness_commit("group", |d| pn::add_group(d, id, None).map(|(_, c)| c))
        .unwrap();
    s.harness_commit("pins", |d| pn::add_table_pins(d, id, 2))
        .unwrap();
    let pins: Vec<ObjectId> = pn::pins(s.library_doc().unwrap(), id)
        .iter()
        .map(|p| p.id)
        .collect();
    let of = |s: &AppState, k: usize| s.harness_text(pins[k], pn::INDEX_KEY);
    let no = seized_core::function_definitions::library()
        .definitions
        .iter()
        .find(|d| d.name() == "NO auxiliary contact" && d.point_count() == Some(2))
        .unwrap();
    s.edit_harness_functions(id, |x| x.assign_new(&no.key, &pins))
        .unwrap();
    s.set_harness_text(pins[0], pn::INDEX_KEY, "3").unwrap();
    assert_eq!(of(s, 1), "3");
    let doc = s.library_doc().unwrap();
    let t = seized_core::function_template::templates(doc, id)[0];
    let key = seized_core::function_template::INDEX_KEY;
    assert_eq!(t.props.get(key, 1).and_then(|v| v.as_text()), Some("3"));
    s.set_harness_text(pins[1], pn::INDEX_KEY, "").unwrap();
    assert_eq!(of(s, 0), "");
}

#[test]
fn categories_are_made_and_deleted_in_the_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    library(s, tmp.path());
    part(s, ItemType::Connector, "PLUG-1", "Plugs");
    // HLIB-034: a category with parts is not deleted, an empty one is.
    assert!(s.delete_harness_category("Plugs").is_err());
    s.add_harness_category(&[], "Spare", ItemType::Wire)
        .unwrap();
    h.run_steps(3);
    h.get_by_label("Spare").click_secondary();
    h.run_steps(3);
    h.get_by_label("Delete category").click();
    h.run_steps(3);
    let s = &h.state().state;
    let keys: Vec<String> = s
        .harness_categories()
        .iter()
        .map(hl::Category::key)
        .collect();
    assert_eq!(keys, ["Plugs"]);
}

#[test]
fn every_tab_of_every_kind_of_part_draws_with_named_fields() {
    // `run` checks that no field is without a name for screen readers.
    use crate::harness_library_ui::PartTab;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    library(s, tmp.path());
    let mut made = Vec::new();
    for t in ItemType::ALL {
        let starters = match t {
            ItemType::Wire => ("1 mm²", "2 mm"),
            ItemType::PrefabricatedCable => ("1 m", ""),
            ItemType::RibbonCable => ("20", "1"),
            _ => ("", ""),
        };
        let data = seized_core::harness_part::NewItem {
            number: format!("P-{}", t.key()),
            category: t.label().into(),
            starters: crate::harness_library_ui::starters(starters.0, starters.1, *t).unwrap(),
            ..Default::default()
        };
        made.push(s.create_harness_item(*t, &data).unwrap());
    }
    for id in made {
        for tab in [
            PartTab::General,
            PartTab::Specific,
            PartTab::Functions,
            PartTab::Additional,
            PartTab::Master,
        ] {
            let w = h.state_mut().state.harness_window.as_mut().unwrap();
            w.show_part(Some(id));
            w.part_tab = tab;
            h.run();
        }
    }
}

#[test]
fn master_data_are_chosen_and_the_synchronizer_is_set_up_in_the_windows() {
    // HLIB-024, HLIB-025: the link in the library's menu, the icon only with the integrated
    // synchronizer on, the controller's list.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_parts_database(&tmp.path().join("Company"))
        .unwrap();
    s.create_harness_library(tmp.path(), "Lib", "").unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Synchronizer").is_none());
    h.get_by_label("Library").click();
    h.run_steps(4);
    h.get_by_label("Master data…").click();
    h.run_steps(4);
    h.get_by_label("The master data are in another parts database")
        .click();
    h.run_steps(4);
    h.get_by_label("OK").click();
    h.run_steps(4);
    let s = &mut h.state_mut().state;
    assert!(s.harness_master().is_some());
    s.set_setting(
        seized_core::harness_sync::INTEGRATED_SETTING,
        seized_core::value::Value::Bool(true),
    )
    .unwrap();
    s.harness_window = None;
    h.run_steps(4);
    // The status bar's icon opens the controller.
    h.get_by_label("Synchronizer").click();
    h.run_steps(4);
    assert!(h.query_by_label("No synchronizer is running.").is_none());
    h.get_by_label("Settings").click();
    h.run_steps(4);
    let config = h.state().state.config.root.clone();
    let listed = || {
        seized_store::library_sync::Settings::load(&config)
            .unwrap()
            .libraries
            .len()
    };
    assert_eq!(listed(), 1);
    h.get_by_label("Remove Lib").click();
    h.run_steps(4);
    assert_eq!(listed(), 0);
    h.get_by_label("Add library").click();
    h.run_steps(4);
    h.get_by_label("Lib").click();
    h.run_steps(4);
    assert_eq!(listed(), 1);
}
