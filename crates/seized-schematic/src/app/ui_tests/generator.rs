//! The project generator used by hand (T14.28): a typical written, published and generated
//! with nothing but the window.

use super::*;
use crate::bld_area_ui::{Area, Nav};
use egui_kittest::kittest::NodeT;
use seized_core::bld::TypicalKind;
use seized_core::bld_rules::{Binding, Status};
use seized_core::value::Value;

/// The project generator open in `area`, with a page macro in the macro collection.
fn generator(dir: &std::path::Path, area: Area) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    crate::config_generate_ui::tests::macros(s, dir);
    let folder = Value::Text(dir.display().to_string());
    s.set_setting(crate::macro_ui::DIR_SETTING, folder).unwrap();
    s.open_generator(area).unwrap();
    s.generator.as_mut().unwrap().store = dir.join("g.sbld").display().to_string();
    h.run_steps(4);
    h
}

fn click(h: &mut Checked, label: &str) {
    h.get_all_by_label(label)
        .last()
        .unwrap_or_else(|| panic!("{label} is not shown"))
        .click();
    h.run_steps(4);
    no_message(h);
}

fn no_message(h: &Checked) {
    let messages = &h.state().state.generator.as_ref().unwrap().messages;
    assert!(messages.is_empty(), "{messages:?}");
}

/// Replaces the text of the field named `label` and leaves it.
fn fill(h: &mut Checked, label: &str, text: &str) {
    let field = |h: &Checked, act: &dyn Fn(egui_kittest::Node<'_>)| {
        let mut all = h.get_all_by_label(label);
        let node = all
            .rfind(|n| {
                let role = n.accesskit_node().role();
                matches!(role, Role::TextInput | Role::MultilineTextInput)
            })
            .unwrap_or_else(|| panic!("no field {label}"));
        act(node);
    };
    field(h, &|n| n.focus());
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    field(h, &|n| n.type_text(text));
    h.run_steps(2);
    h.key_press(egui::Key::Tab);
    h.run_steps(4);
    no_message(h);
}

/// Chooses `option` in the list box named `label`.
fn choose(h: &mut Checked, label: &str, option: &str) {
    h.get_all_by_role_and_label(Role::ComboBox, label)
        .last()
        .unwrap_or_else(|| panic!("no list {label}"))
        .click();
    h.run_steps(3);
    click(h, option);
}

fn library(h: &Checked) -> seized_core::bld::Library {
    h.state().state.stored_library("Machines").unwrap()
}

#[test]
fn a_typical_is_authored_entirely_in_the_window() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = generator(tmp.path(), Area::Authoring);
    fill(&mut h, "Name", "Machines");
    click(&mut h, "Create");

    // A macro typical with a variable that decides whether its page is generated.
    click(&mut h, Nav::Kind(TypicalKind::Macro).label());
    fill(&mut h, "Name", "Feeder");
    click(&mut h, "Create");
    for v in ["Motor", "Spare"] {
        fill(&mut h, "Variable", v);
        click(&mut h, "New variable");
    }
    // The new one's details are open.
    choose(&mut h, "Data type", "boolean");
    fill(&mut h, "Default value", "=Motor != ''");
    click(&mut h, "Motor");
    click(&mut h, "Mandatory");
    click(&mut h, "Add macro…");
    click(&mut h, "Motors");
    click(&mut h, "OK");
    click(&mut h, "1. Motors.sschpm A");
    choose(&mut h, "Status", "Depends on a formula");
    fill(&mut h, "Generated when", "=Spare");
    choose(&mut h, "Title", "Formula");
    fill(&mut h, "Title", "='Feeder ' + Motor");
    let t = library(&h).editing.typicals[0].clone();
    assert!(t.variables[0].mandatory);
    assert_eq!(t.variables[1].default, "=Motor != ''");
    assert_eq!(t.macros[0].status, Status::Dependent("=Spare".into()));
    assert_eq!(
        t.macros[0].bindings.get("Title"),
        Some(&Binding::Formula("='Feeder ' + Motor".into()))
    );
    // A new name reaches the formulas that read the variable (BLD-019).
    click(&mut h, "Motor");
    fill(&mut h, "Variable name", "Drive");
    let t = library(&h).editing.typicals[0].clone();
    assert_eq!(t.variables[1].default, "=Drive != ''");
    assert_eq!(
        t.macros[0].bindings.get("Title"),
        Some(&Binding::Formula("='Feeder ' + Drive".into()))
    );

    // The configurator that asks for it.
    click(&mut h, Nav::Kind(TypicalKind::Configurator).label());
    fill(&mut h, "Name", "Line");
    click(&mut h, "Create");
    click(&mut h, "Add elements…");
    click(&mut h, "Feeder (Macro Typicals)");
    click(&mut h, "Add");
    assert_eq!(library(&h).editing.typicals[1].elements.len(), 1);
    click(&mut h, Nav::Libraries.label());
    click(&mut h, "Machines");
    click(&mut h, "Publish");
    assert_eq!(library(&h).versions.len(), 1);

    // It generates: a new project, the answer, the page.
    let s = &mut h.state_mut().state;
    let out = tmp.path().join("out");
    std::fs::create_dir_all(&out).unwrap();
    let folder = Value::Text(out.display().to_string());
    s.set_setting("user.projects_dir", folder).unwrap();
    s.open_generator(Area::Generation).unwrap();
    h.run_steps(4);
    click(&mut h, "Version 1");
    fill(&mut h, "Name", "Plant");
    click(&mut h, "Create and continue");
    click(&mut h, "Line");
    fill(&mut h, "Drive *", "M1");
    h.get_by_label("Generate").click();
    h.run_steps(4);
    let s = &h.state().state;
    assert_eq!(s.status, "The project is generated");
    let pages = s.page_order();
    assert_eq!(pages.len(), 1);
    let doc = s.project_doc().unwrap();
    let en = seized_core::value::Lang::new("en");
    let page = PageRef(doc.get(pages[0]).unwrap());
    assert_eq!(page.description(&en, &en), "Feeder M1");
}

#[test]
fn the_formula_editor_offers_variables_and_names_an_error() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = generator(tmp.path(), Area::Authoring);
    fill(&mut h, "Name", "Machines");
    click(&mut h, "Create");
    click(&mut h, Nav::Kind(TypicalKind::Macro).label());
    fill(&mut h, "Name", "Feeder");
    click(&mut h, "Create");
    for v in ["Motor", "Label"] {
        fill(&mut h, "Variable", v);
        click(&mut h, "New variable");
    }
    click(&mut h, "Default value: Formula editor");
    let window = "Formula editor: Default value";
    assert!(h.query_by_label(window).is_some());
    let editor = h.get_all_by_role(Role::MultilineTextInput).last().unwrap();
    editor.focus();
    h.run_steps(2);
    let editor = h.get_all_by_role(Role::MultilineTextInput).last().unwrap();
    editor.type_text("=Mo");
    h.run_steps(2);
    let ctrl = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;
    h.key_press_modifiers(ctrl, egui::Key::Space);
    h.run_steps(3);
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    click(&mut h, "OK");
    assert!(h.query_by_label(window).is_none());
    assert_eq!(
        library(&h).editing.typicals[0].variables[1].default,
        "=Motor"
    );
}
