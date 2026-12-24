//! T14.25's acceptance: a connector is built in the harness library's windows, from the
//! library to its files, with the mouse and the buttons and no coordinates typed.

use super::harness_window2d::click as draw;
use super::view3d_mouse::click;
use super::*;
use seized_core::harness_library::ItemType;
use seized_core::harness_pins as pn;
use seized_core::object::Document;
use seized_core::parts;
use seized_core::value::Value;
use seized_geom::pt;
use seized_geom::view3d::{Vec3, Viewpoint, v3};

fn press(h: &mut Checked, label: &str) {
    h.get_all_by_role_and_label(Role::Button, label)
        .last()
        .unwrap_or_else(|| panic!("no {label}"))
        .click();
    h.run_steps(4);
}

fn fill(h: &mut Checked, label: &str, text: &str) {
    let field = h.get_by_role_and_label(Role::TextInput, label);
    field.click();
    h.run_steps(2);
    h.get_by_role_and_label(Role::TextInput, label)
        .type_text(text);
    h.run_steps(3);
}

fn look(h: &mut Checked, from: Viewpoint) {
    let v = &mut h.state_mut().state.view3d;
    v.go_to(from.view(), false);
    v.zoom_to(v3(-30.0, -30.0, -30.0), v3(30.0, 30.0, 30.0));
    h.run_steps(3);
}

fn doc(h: &Checked) -> &Document {
    h.state().state.library_doc().unwrap()
}

/// What the next file dialog answers.
fn answer(h: &mut Checked, file: &std::path::Path) {
    h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
        file: Some(file.to_path_buf()),
        ..Default::default()
    });
}

fn at(pin: &seized_core::object::Object) -> Vec3 {
    let c = |key| pin.get(key).and_then(Value::as_dec).unwrap();
    v3(c(pn::X_KEY), c(pn::Y_KEY), c(pn::Z_KEY))
}

#[test]
fn a_connector_is_built_and_exported_through_the_windows() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.state_mut().state.harness_window = Some(crate::harness_library_ui::LibraryWindow::default());
    h.run_steps(3);
    press(&mut h, "Library");
    press(&mut h, "New library…");
    fill(&mut h, "Name", "Plugs");
    press(&mut h, "Create");
    assert!(h.state().state.library_doc().is_ok());

    press(&mut h, "New part…");
    press(&mut h, "Connectors");
    fill(&mut h, "Part number", "PLUG-2");
    fill(&mut h, "or a new category", "Plugs");
    press(&mut h, "Finish");
    let part = parts::find(doc(&h), "PLUG-2", "").unwrap().id;

    // Its body, two pins, the main handle and a mounting point, all by clicks.
    press(&mut h, "3D window");
    look(&mut h, Viewpoint::SouthWest);
    press(&mut h, "Cuboid");
    // A corner, the length, the width, the height.
    for p in [
        v3(-10.0, -5.0, 0.0),
        v3(10.0, -5.0, 0.0),
        v3(10.0, 5.0, 0.0),
    ] {
        click(&mut h, p);
    }
    click(&mut h, v3(10.0, 5.0, 12.0));
    look(&mut h, Viewpoint::Top);
    h.get_by_label("Pins, handles and items").click();
    h.run_steps(6);
    for x in [-5.0, 5.0] {
        press(&mut h, "Pin");
        click(&mut h, v3(x, 0.0, 12.0));
    }
    press(&mut h, "Main handle");
    click(&mut h, v3(0.0, 0.0, 12.0));
    press(&mut h, "Mounting point");
    click(&mut h, v3(8.0, 0.0, 12.0));
    let w = h.state().state.harness_w3d.as_ref().unwrap();
    assert_eq!(w.message, None);
    let pins = pn::pins(doc(&h), part);
    assert_eq!(pins.len(), 2);
    assert!((at(pins[1]) - at(pins[0]) - v3(10.0, 0.0, 0.0)).length() < 1.0);

    let model = tmp.path().join("plug.3mf");
    answer(&mut h, &model);
    h.get_by_label("3D model").click();
    h.run_steps(6);
    press(&mut h, "Export …");
    let (read, _) = seized_io::mesh_formats::read(&model, &Default::default()).unwrap();
    assert!(!read.parts().is_empty());

    // Its symbol, drawn; symbols are derived from bodies for housings only (HPRT-045).
    press(&mut h, "2D windows");
    press(&mut h, "Rectangle");
    for p in [pt(50.0, 50.0), pt(90.0, 50.0), pt(90.0, 80.0)] {
        draw(&mut h, p);
    }
    let w = h.state().state.harness_w2d.as_ref().unwrap();
    assert_eq!((w.message.as_deref(), w.objects().len()), (None, 1));
    press(&mut h, "Close");

    press(&mut h, "Function definitions");
    press(&mut h, "Assign default function definitions");
    assert!(seized_core::harness_functions::unassigned(doc(&h), part).is_empty());

    // It has no description, which is a warning the dialog lets pass.
    press(&mut h, "Save (1)");
    assert!(h.query_by_label_contains("Error:").is_none());
    h.get_by_label("Warning: The part has no description");
    h.get_by_label("Save invalid parts").click();
    h.run_steps(3);
    press(&mut h, "Save");
    assert!(h.state().state.harness_drafts().is_empty());

    let file = tmp.path().join("plugs.shlx");
    answer(&mut h, &file);
    press(&mut h, "Export");
    press(&mut h, "Export library…");
    let text = std::fs::read_to_string(&file).unwrap();
    let f = seized_core::harness_library_exchange::ExportFile::read(&text).unwrap();
    assert_eq!(f.parts.len(), 1);
    assert_eq!(
        seized_core::harness_library::item_type(doc(&h).get(part).unwrap()),
        Some(ItemType::Connector)
    );
}

#[test]
fn a_style_is_copied_and_deleted_with_the_keyboard() {
    // HLIB-038: Copy makes "… copy"; Del removes the selected style.
    use seized_core::harness_style as st;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_harness_library(tmp.path(), "Lib", "").unwrap();
    s.harness_window = Some(crate::harness_library_ui::LibraryWindow::default());
    h.run_steps(3);
    h.get_by_label("Style library").click();
    h.run_steps(6);
    press(&mut h, "Material");
    fill(&mut h, "Name", "Brass");
    press(&mut h, "OK");
    press(&mut h, "Copy");
    let names = |h: &Checked| -> Vec<String> {
        st::styles(doc(h), st::MATERIAL_CLASS)
            .iter()
            .map(|o| o.text(st::NAME_KEY).to_string())
            .collect()
    };
    assert_eq!(names(&h), ["Brass", "Brass copy"]);
    h.get_by_label("Brass").click();
    h.run_steps(3);
    h.key_press(egui::Key::Delete);
    h.run_steps(3);
    assert_eq!(names(&h), ["Brass copy"]);
    // The hatch editor with all its fields; `run` finds any without a name.
    press(&mut h, "Hatch");
    fill(&mut h, "Name", "Shrink");
    for field in ["Outline", "First line", "Second line"] {
        h.get_by_role_and_label(Role::CheckBox, field).click();
        h.run_steps(3);
    }
    h.run();
    press(&mut h, "OK");
    assert_eq!(st::styles(doc(&h), st::HATCH_CLASS).len(), 1);
}

#[test]
fn a_library_style_comes_along_into_the_project() {
    // HPRJ-075: a protection looks as assigned without the library it was chosen from.
    use crate::style_ui::{Editing, Home, Target};
    use seized_core::harness_style as st;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    s.create_harness_library(tmp.path(), "Lib", "").unwrap();
    let brass = st::Material {
        diffuse: [0.7, 0.55, 0.15],
        ..Default::default()
    };
    s.save_style(&Editing::Material {
        target: Target::New,
        name: "Brass".into(),
        material: brass.clone(),
    })
    .unwrap();
    let on = seized_core::object::Object::new(seized_core::harness_protection::CLASS);
    let id = on.id;
    Home::Project
        .commit(s, vec![seized_core::command::Change::Insert(on)])
        .unwrap();
    for _ in 0..2 {
        s.assign_style(Home::Project, id, st::MATERIAL_CLASS, "Brass")
            .unwrap();
    }
    s.harness_library = None;
    let doc = s.project_doc().unwrap();
    assert_eq!(st::styles(doc, st::MATERIAL_CLASS).len(), 1);
    assert_eq!(st::material_of(doc, doc.get(id).unwrap()), Some(brass));
}
