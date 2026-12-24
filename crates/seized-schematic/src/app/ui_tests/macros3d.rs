//! The structure of 3D macros in the layout space navigator of a macro project: assemblies,
//! placeholder objects, drag and drop, and the properties of its layout spaces.

use super::view3d_mouse::{doc, with_panel};
use super::*;
use seized_core::object::ObjectId;
use seized_core::value::Value;

/// [`with_panel`] with a rail on the panel in a macro project, the navigator open.
fn macro_project(dir: &std::path::Path) -> (Checked, ObjectId, ObjectId) {
    let (mut h, surface) = with_panel(dir);
    let s = &mut h.state_mut().state;
    let kind = seized_core::macro_box::PROJECT_TYPE_SETTING;
    s.set_setting(kind, Value::Text("macro".into())).unwrap();
    let rail = s
        .place_length_item(
            surface,
            seized_core::mechanics3d::LengthKind::MountingRail,
            (35.0, 7.5),
            ((100.0, 400.0), (500.0, 400.0)),
        )
        .unwrap();
    h.state_mut()
        .run("data.layout_spaces_navigator", &mut ActionContext::new());
    h.run_steps(6);
    let space = h.state().state.view3d.layout_space.unwrap();
    (h, space, rail)
}

fn choose(h: &mut Checked, row: &str, command: &str) {
    h.get_by_role_and_label(Role::Button, row).click_secondary();
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, command).click();
    h.run_steps(4);
}

fn at(h: &Checked, row: &str) -> egui::Pos2 {
    h.get_by_role_and_label(Role::Button, row).rect().center()
}

#[test]
fn items_are_attached_by_dragging_them_in_the_tree() {
    // P3D-005: onto the layout space an item stands free, onto another it goes with that.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, space, rail) = macro_project(tmp.path());
    let parent = |h: &Checked| doc(h).get(rail).unwrap().parent.unwrap();
    let panel_side = parent(&h);
    assert_ne!(panel_side, space);
    let world = |h: &Checked| {
        let d = doc(h);
        seized_core::placement3d::world(d, d.get(rail).unwrap())
    };
    let before = world(&h);
    let label = seized_core::layout_space::label(doc(&h).get(space).unwrap());
    let (from, to) = (at(&h, "MP1 Mounting rail"), at(&h, &label));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    h.run_steps(4);
    assert_eq!(parent(&h), space, "{}", h.state().state.status);
    assert!(
        (world(&h).apply(Default::default()) - before.apply(Default::default())).length() < 1e-9
    );
    let (from, to) = (at(&h, "Mounting rail"), at(&h, "MP1 Mounting panel"));
    drag(&mut h, from, to, egui::Modifiers::NONE);
    h.run_steps(4);
    assert_ne!(parent(&h), space, "{}", h.state().state.status);
}

#[test]
fn assemblies_and_placeholder_objects_are_entries_of_the_tree() {
    // P3D-044, P3D-003.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, space, rail) = macro_project(tmp.path());
    choose(&mut h, "MP1 Mounting rail", "Create assembly");
    let node = doc(&h).get(rail).unwrap().parent.unwrap();
    let assembly = |h: &Checked| {
        let all: Vec<ObjectId> = doc(h)
            .iter()
            .filter(|o| seized_core::assembly3d::is(o))
            .map(|o| o.id)
            .collect();
        all
    };
    assert_eq!(assembly(&h), [node], "{}", h.state().state.status);
    assert!(
        h.query_all_by_role_and_label(Role::Image, "Assembly")
            .count()
            > 0
    );
    choose(&mut h, "Assembly", "Break up assembly");
    assert_eq!(assembly(&h), []);
    assert!(doc(&h).get(rail).is_some());

    choose(&mut h, "Mounting rail", "New placeholder object");
    let ph: Vec<_> = doc(&h).of_class(seized_core::placeholder::CLASS).collect();
    assert_eq!((ph.len(), ph[0].parent), (1, Some(space)));
    let data = seized_core::placeholder::Data::of(ph[0]);
    assert_eq!(data.objects, [space, rail]);
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(h.state().state.dialog.is_none());
    let icons = h.query_all_by_role_and_label(Role::Image, "Placeholder object");
    assert!(icons.count() > 0);
    h.get_by_role_and_label(Role::Label, "Placeholder")
        .click_secondary();
    h.run_steps(4);
    let delete = h.get_all_by_role_and_label(Role::Button, "Delete");
    delete.last().unwrap().click();
    h.run_steps(4);
    assert_eq!(doc(&h).of_class(seized_core::placeholder::CLASS).count(), 0);
}

#[test]
fn a_layout_space_gets_its_identifiers_and_macros_in_one_dialog() {
    // P3D-002.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, space, _) = macro_project(tmp.path());
    h.state_mut().state.layout_space_properties(space);
    h.run_steps(4);
    h.get_by_role_and_label(Role::Button, "Structure identifiers")
        .click();
    h.run_steps(4);
    h.get_by(|n| {
        n.role() == Role::TextInput
            && n.label()
                .is_some_and(|l| l.starts_with("Location designation"))
    })
    .focus();
    h.run_steps(2);
    h.event(egui::Event::Text("A7".into()));
    h.run_steps(2);
    h.get_all_by_role_and_label(Role::Button, "OK")
        .last()
        .unwrap()
        .click();
    h.run_steps(4);
    assert!(h.state().state.dialog.is_some());
    let new = h.get_all_by_role_and_label(Role::Button, "New");
    new.last().unwrap().click();
    h.run_steps(3);
    let Some(crate::state::Dialog::LayoutSpace(d)) = &mut h.state_mut().state.dialog else {
        panic!("the dialog is closed");
    };
    d.macros.as_mut().unwrap().more_names[0].name = "Wide".into();
    h.run_steps(2);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(4);
    assert!(h.state().state.dialog.is_none());
    let o = doc(&h).get(space).unwrap();
    assert_eq!(o.text(Block::LocationDesignation.key()), "A7");
    assert_eq!(seized_core::macro3d::space::names(o).len(), 2);
}
