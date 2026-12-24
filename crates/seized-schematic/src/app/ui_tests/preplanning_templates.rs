//! Segment templates in the program (T14.22; PRE-030 to PRE-032).

use super::*;
use crate::segment_dialog_ui::Tab;
use crate::segment_nav_ui::NewSegment;
use crate::state::Dialog;
use seized_core::object::ObjectId;
use seized_core::page::PageType;
use seized_core::segment_graphics as graphics;
use seized_core::segment_template::{self as st, Kind, Template};
use seized_core::segments::{self as sg, Basic, DataTab};
use seized_core::value::Value;
use seized_geom::pt;

fn project(dir: &std::path::Path) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    crate::dock::toggle_panel(
        &mut s.dock,
        &mut s.flyouts,
        crate::dock::Tab::SegmentTemplates,
    );
    h.run_steps(4);
    h
}

fn object() -> String {
    Basic::PlanningObject.builtin_name()
}

fn make(s: &mut AppState, t: &Template) -> ObjectId {
    let root = s.project.as_ref().unwrap().root;
    let (id, ch) = st::create(&s.session().unwrap().doc, root, t).unwrap();
    s.segment_system_step("t", ch).unwrap();
    id
}

fn template(name: &str) -> Template {
    Template::new(Kind::Segment, name, &object())
}

fn segment(s: &mut AppState, parent: Option<ObjectId>, basic: Basic, d: &str) -> ObjectId {
    s.create_segment(&NewSegment {
        parent,
        definition: basic.builtin_name(),
        designation: d.into(),
    })
    .unwrap()
}

fn stored(h: &Checked, name: &str) -> Template {
    let doc = &h.state().state.session().unwrap().doc;
    st::read(doc, st::find(doc, name).unwrap())
}

#[test]
fn the_template_dialog_has_the_tabs_of_its_segments() {
    // PRE-030, PRE-031: name, subordinate templates by the chooser, a PLC address.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = project(tmp.path());
    let s = &mut h.state_mut().state;
    make(s, &template("Valve"));
    make(s, &template("Sensor"));
    s.new_template(Kind::Segment, &object()).unwrap();
    h.run_steps(4);
    h.get_by_label("Identifying name").focus();
    h.run_steps(2);
    let s = &mut h.state_mut().state;
    let Some(Dialog::Segment(d)) = &mut s.dialog else {
        panic!("the dialog")
    };
    d.template.as_mut().unwrap().template.name = "Loop".into();
    h.run_steps(2);
    h.get_by_label("New…").click();
    h.run_steps(3);
    // The rows of the tree and of the chooser carry the same name.
    h.get_all_by_label("Sensor").last().unwrap().click();
    h.run_steps(2);
    h.get_by_label("Move right").click();
    h.run_steps(2);
    h.get_by_label("Sensor ×");
    h.get_all_by_label("OK").last().unwrap().click();
    h.run_steps(3);
    let Some(Dialog::Segment(d)) = &mut h.state_mut().state.dialog else {
        panic!("the dialog")
    };
    d.tab = Tab::Data(DataTab::Plc);
    h.run_steps(3);
    h.get_all_by_label("New").last().unwrap().click();
    h.run_steps(3);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let t = stored(&h, "Loop");
    assert_eq!(t.children, ["Sensor"]);
    assert_eq!(t.held.len(), 1);
    assert_eq!(t.held[0].class, seized_core::planning::PLC_CLASS);
    let doc = &h.state().state.session().unwrap().doc;
    assert_eq!(
        doc.of_class(sg::CLASS).count(),
        0,
        "the stand-in is not stored"
    );
}

#[test]
fn a_pipe_class_has_its_properties_and_parts() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = project(tmp.path());
    h.state_mut()
        .state
        .new_template(Kind::PipeClass, "")
        .unwrap();
    h.run_steps(4);
    h.get_by_label("Nominal pressure level").focus();
    h.run_steps(2);
    h.get_by_label("Nominal pressure level").type_text("PN 16");
    h.run_steps(2);
    h.get_by_label("Parts");
    h.get_by_label("OK").click();
    h.run_steps(3);
    let t = stored(&h, "Pipe class1");
    assert_eq!(
        t.values[st::NOMINAL_PRESSURE_KEY],
        Value::Text("PN 16".into())
    );
}

#[test]
fn removed_subordinate_templates_are_asked_about() {
    // PRE-030: Update segments.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = project(tmp.path());
    let s = &mut h.state_mut().state;
    make(s, &template("Valve"));
    let mut t = template("Loop");
    t.children = vec!["Valve".into()];
    let id = make(s, &t);
    let a = segment(s, None, Basic::StructureSegment, "A");
    let made = s.segment_from_template(a, id).unwrap();
    t.children.clear();
    let ch = st::update(&s.session().unwrap().doc, id, &t).unwrap();
    s.segment_system_step("t", ch).unwrap();
    s.update_template_segments(&[id]).unwrap();
    h.run_steps(4);
    let below = |h: &Checked| sg::children(&h.state().state.session().unwrap().doc, made).len();
    assert_eq!(below(&h), 1);
    h.get_all_by_label("Delete").last().unwrap().click();
    h.run_steps(3);
    assert_eq!(below(&h), 0);
}

#[test]
fn a_template_dropped_on_a_page_makes_and_places_a_segment() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = project(tmp.path());
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "A");
    let page = s
        .create_page("1", PageType::PrePlanning, "", "", "")
        .unwrap();
    s.open_page(page);
    s.preplanning_nav.selected = vec![a];
    let t = make(s, &template("Valve"));
    s.drop_template_on_page(t).unwrap();
    for p in [pt(20.0, 20.0), pt(60.0, 60.0)] {
        s.pick_point(page, p, false).unwrap();
    }
    let doc = &s.session().unwrap().doc;
    let made = sg::children(doc, a)[0];
    assert_eq!(made.text(st::SEGMENT_KEY), "Valve");
    assert_eq!(graphics::placements_of(doc, made.id).len(), 1);
}

#[test]
fn the_list_types_what_a_template_presets() {
    // PRE-031: the default columns, edited in place.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = project(tmp.path());
    let s = &mut h.state_mut().state;
    make(s, &template("Valve"));
    s.template_nav.mode.list = true;
    h.run_steps(4);
    for title in [
        "Template name",
        "Template description",
        "Location designation",
    ] {
        h.get_by_label(title);
    }
    h.get_by_label("Valve");
}
