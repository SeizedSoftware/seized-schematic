//! Pre-planning through the application (T14.22, ADR-0277): the segment definitions dialog
//! and the navigator.

use super::*;
use crate::picker::NoPicker;
use crate::segment_nav_ui::{DropAs, NewSegment};
use crate::state::Dialog;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::planning as pl;
use seized_core::segments::{self as sg, Basic, Definition};
use seized_core::value::{MlText, Value};

fn segment(s: &mut AppState, parent: Option<ObjectId>, basic: Basic, d: &str) -> ObjectId {
    s.create_segment(&NewSegment {
        parent,
        definition: basic.builtin_name(),
        designation: d.into(),
    })
    .unwrap()
}

fn designation(s: &AppState, id: ObjectId) -> String {
    let doc = &s.session().unwrap().doc;
    doc.get(id).unwrap().text(sg::DESIGNATION_KEY).to_string()
}

fn names_below(s: &AppState, id: ObjectId) -> Vec<String> {
    sg::children(&s.session().unwrap().doc, id)
        .iter()
        .map(|o| o.text(sg::DESIGNATION_KEY).to_string())
        .collect()
}

/// The harness with a project and the pre-planning navigator open.
fn navigator(dir: &std::path::Path) -> Checked {
    let mut h = harness(dir);
    h.state_mut().state.create_project(dir, "P").unwrap();
    h.state_mut()
        .run("data.preplanning_navigator", &mut ActionContext::new());
    h.run_steps(4);
    h
}

/// Clicks the dialog's button `label`, not the ribbon's.
fn click_in_dialog(h: &Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
}

#[test]
fn definitions_are_made_copied_and_exchanged_without_typing_any_format() {
    // PRE-006: New refuses reserved and bare names; Copy takes the settings; deleting used
    // and built-in definitions is refused; Cancel drops everything, OK stores one step.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = navigator(tmp.path());
    h.state_mut().state.open_segment_definitions().unwrap();
    h.run_steps(4);
    let dialog = |h: &mut Checked| -> crate::segment_definitions_ui::DefinitionsDialog {
        let Some(Dialog::SegmentDefinitions(d)) = &h.state().state.dialog else {
            panic!("the dialog is open")
        };
        d.clone()
    };
    let set_name = |h: &mut Checked, name: &str, basic: Basic| {
        let Some(Dialog::SegmentDefinitions(d)) = &mut h.state_mut().state.dialog else {
            panic!("the dialog is open")
        };
        d.new_name = name.into();
        d.new_basic = basic.code();
        h.run_steps(2);
    };
    for bad in ["Pump", "SeizedSoftware.Pump"] {
        set_name(&mut h, bad, Basic::PlanningObject);
        click_in_dialog(&h, "New");
        h.run_steps(2);
        assert_eq!(dialog(&mut h).drafts.len(), 9, "{bad}");
        assert!(dialog(&mut h).error.is_some());
    }
    set_name(&mut h, "ACME.Pump", Basic::PlanningObject);
    click_in_dialog(&h, "New");
    h.run_steps(3);
    // The tabs: a tab hidden, a property with a default.
    h.get_by_label("Numbering / availability").click();
    h.run_steps(3);
    h.get_by_label("PLC").click();
    h.run_steps(2);
    let d = dialog(&mut h);
    let pump = &d.draft("ACME.Pump").unwrap().definition;
    assert!(!pump.shows(sg::DataTab::Plc) && pump.shows(sg::DataTab::Macro));
    {
        let Some(Dialog::SegmentDefinitions(d)) = &mut h.state_mut().state.dialog else {
            panic!()
        };
        let pump = d.definition_mut("ACME.Pump").unwrap();
        pump.displayed = MlText::single(seized_core::value::Lang::new("en"), "Pump");
        pump.config.properties.push(sg::PropertyRow {
            default: Some(Value::Text("Building".into())),
            ..sg::PropertyRow::new("measurand")
        });
    }
    set_name(&mut h, "ACME.Pump.Large", Basic::Container);
    click_in_dialog(&h, "Copy");
    h.run_steps(3);
    let d = dialog(&mut h);
    let large = &d.draft("ACME.Pump.Large").unwrap().definition;
    assert_eq!(large.basic(), Basic::PlanningObject, "as the copied one");
    assert_eq!(large.config.properties.len(), 1);
    click_in_dialog(&h, "OK");
    h.run_steps(3);
    let s = &mut h.state_mut().state;
    assert!(s.dialog.is_none());
    assert_eq!(sg::definitions(&s.session().unwrap().doc).len(), 11);
    // PRE-006: a new segment takes the default.
    let a = segment(s, None, Basic::StructureSegment, "A");
    let p = s
        .create_segment(&NewSegment {
            parent: Some(a),
            definition: "ACME.Pump".into(),
            designation: "P1".into(),
        })
        .unwrap();
    let doc = &s.session().unwrap().doc;
    assert_eq!(doc.get(p).unwrap().text("measurand"), "Building");
    // Used and built-in definitions stay.
    s.open_segment_definitions().unwrap();
    let Some(Dialog::SegmentDefinitions(mut d)) = s.dialog.take() else {
        panic!()
    };
    for name in ["ACME.Pump", "SeizedSoftware.Substance"] {
        d.selected = vec![name.into()];
        assert!(s.drop_segment_definitions(&mut d).is_err(), "{name}");
    }
    // Exported as XML, deleted, imported again.
    let file = tmp.path().join("definitions.xml");
    s.picker = Box::new(NoPicker {
        file: Some(file.clone()),
        ..NoPicker::default()
    });
    d.selected = vec!["ACME.Pump.Large".into()];
    s.export_segment_definitions(&d).unwrap();
    assert!(std::fs::read_to_string(&file).unwrap().starts_with("<?xml"));
    s.drop_segment_definitions(&mut d).unwrap();
    s.apply_segment_definitions(&mut d).unwrap();
    assert!(sg::definition(&s.session().unwrap().doc, "ACME.Pump.Large").is_none());
    s.import_segment_definitions(&mut d).unwrap();
    s.apply_segment_definitions(&mut d).unwrap();
    let doc = &s.session().unwrap().doc;
    let large = Definition::of(sg::definition(doc, "ACME.Pump.Large").unwrap());
    assert!(!large.do_not_use && large.config.properties.len() == 1);
}

#[test]
fn the_tree_shows_what_belongs_to_a_segment_and_its_display_format() {
    // PRE-011, EDT-054: the display format of the definition, PLC addresses, links, and the
    // non-assigned detailed planning with its commands.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = navigator(tmp.path());
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "Hall");
    let m = segment(s, Some(a), Basic::PlanningObject, "M1");
    let doc = &s.session().unwrap().doc;
    let (row, change) = pl::new_plc_row(doc, m, None).unwrap();
    let page = s
        .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
        .unwrap();
    let coil = s
        .place_symbol(
            page,
            seized_geom::pt(60.0, 200.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
    s.segment_system_step(
        "t",
        vec![
            change,
            Change::set(row, pl::ADDRESS_KEY, Value::Text("I0.0".into())),
            pl::link(coil, m),
        ],
    )
    .unwrap();
    s.insert_segment_links(a, &[m]).unwrap();
    h.run_steps(4);
    h.get_by_label_contains("I0.0");
    h.get_by_label("Link");
    assert!(h.query_by_label("Non-assigned detailed planning").is_none());
    // The definition's own text.
    let s = &mut h.state_mut().state;
    let doc = &s.session().unwrap().doc;
    let o = sg::definition(doc, &Basic::PlanningObject.builtin_name()).unwrap();
    let (id, mut d) = (o.id, Definition::of(o));
    d.format = seized_core::block_format::BlockFormat {
        elements: vec![
            seized_core::block_format::Element::Separator {
                text: "Drive ".into(),
            },
            seized_core::block_format::Element::Property(
                seized_core::block_format::PropertyElement {
                    path: Vec::new(),
                    key: sg::DESIGNATION_KEY.into(),
                    slot: 0,
                    options: Default::default(),
                },
            ),
        ],
        ..Default::default()
    }
    .to_text();
    let changes = sg::set_definition(doc, id, &d);
    s.segment_system_step("t", changes).unwrap();
    h.run_steps(4);
    h.get_by_label("Drive M1");
    // The segment deleted: its function is left over, and Disconnect takes the name away.
    let s = &mut h.state_mut().state;
    s.delete_segments(&[a]).unwrap();
    h.run_steps(4);
    assert!(
        h.query_all_by_label("Non-assigned detailed planning")
            .count()
            > 0
    );
    let s = &mut h.state_mut().state;
    s.disconnect_detailed(&[coil]).unwrap();
    h.run_steps(4);
    assert!(h.query_by_label("Non-assigned detailed planning").is_none());
    assert!(h.state().state.session().unwrap().doc.get(coil).is_some());
}

#[test]
fn segments_are_dragged_copied_linked_and_renamed_in_the_tree() {
    // PRE-011, PRE-012, PRE-018: dragging moves, with Ctrl it copies, with Ctrl+Shift it
    // links; a structure segment is refused below a planning object.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = navigator(tmp.path());
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "North");
    let b = segment(s, None, Basic::StructureSegment, "South");
    let m = segment(s, Some(a), Basic::PlanningObject, "M1");
    h.run_steps(4);
    let at = |h: &Checked, label: &str| h.get_by_label(label).rect().center();
    let (from, to) = (at(&h, "M1"), at(&h, "South"));
    super::drag(&mut h, from, to, egui::Modifiers::NONE);
    assert_eq!(names_below(&h.state().state, b), ["M1"]);
    assert!(names_below(&h.state().state, a).is_empty());
    h.run_steps(4);
    let (from, to) = (at(&h, "M1"), at(&h, "North"));
    super::drag(&mut h, from, to, egui::Modifiers::COMMAND);
    assert_eq!(names_below(&h.state().state, a), ["M1"], "copied");
    assert_eq!(names_below(&h.state().state, b), ["M1"]);
    let s = &mut h.state_mut().state;
    s.drop_segments(a, &[m], DropAs::Link).unwrap();
    assert!(s.drop_segments(m, &[a], DropAs::Move).is_err());
    let doc = &s.session().unwrap().doc;
    assert_eq!(sg::links_to(doc, m).len(), 1);
    // Copy and Paste raise a number that is taken; Duplicate raises all.
    s.copy_segments(&[m]).unwrap();
    s.paste_segments(b).unwrap();
    assert_eq!(names_below(s, b), ["M1", "M2"]);
    let copy = s.duplicate_segments(&[b]).unwrap()[0];
    assert_eq!(names_below(s, copy), ["M2", "M3"]);
    // A list cell typed in place, and a designation renamed.
    s.set_segment_cell(b, sg::DESCRIPTION_KEY, "The south hall")
        .unwrap();
    s.rename_segment(b, "East").unwrap();
    assert_eq!(designation(s, b), "East");
    let doc = &s.session().unwrap().doc;
    assert!(matches!(
        doc.get(b).unwrap().get(sg::DESCRIPTION_KEY),
        Some(Value::MlText(_))
    ));
    s.preplanning_nav.mode.list = true;
    h.run_steps(4);
    assert!(h.query_all_by_value("The south hall").count() > 0);
}

#[test]
fn a_segments_definition_changes_and_a_macro_carries_it_with_its_template() {
    // PRE-005: change segment definition; PRE-019 acceptance: a macro of a segment with
    // children gives the same tree elsewhere, with its segment template.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = crate::actions::tests::test_state(tmp.path());
    s.create_project(tmp.path(), "P").unwrap();
    let a = segment(&mut s, None, Basic::StructureSegment, "Plant");
    let m = segment(&mut s, Some(a), Basic::PlanningObject, "M1");
    let root = s.project.as_ref().unwrap().root;
    let mut own = Definition::builtin(Basic::PlanningObject);
    own.name = "ACME.Drive".into();
    let (_, change) = sg::new_definition(root, &own);
    s.segment_system_step("t", vec![change]).unwrap();
    s.change_segment_definition(&[m], "ACME.Drive").unwrap();
    let doc = &s.session().unwrap().doc;
    assert_eq!(doc.get(m).unwrap().text(sg::DEFINITION_KEY), "ACME.Drive");
    assert!(
        s.change_segment_definition(&[a], "ACME.Drive").is_err(),
        "another basic kind"
    );
    let t = s.template_from_segment(m).unwrap();
    s.assign_template(m, t).unwrap();
    let file = tmp.path().join("plant.sschppm");
    s.picker = Box::new(NoPicker {
        file: Some(file.clone()),
        ..NoPicker::default()
    });
    assert!(s.save_segments_as_macro(&[a], "One plant").unwrap());
    let mut s = crate::actions::tests::test_state(tmp.path());
    s.create_project(tmp.path(), "Q").unwrap();
    let b = segment(&mut s, None, Basic::StructureSegment, "Site");
    let made = s.insert_preplanning_macro(b, &file).unwrap();
    assert_eq!(designation(&s, made[0]), "Plant");
    assert_eq!(names_below(&s, made[0]), ["M1"]);
    let doc = &s.session().unwrap().doc;
    assert_eq!(seized_core::segment_template::templates(doc).len(), 1);
    let own = Definition::of(sg::definition(doc, "ACME.Drive").unwrap());
    assert!(own.do_not_use, "copied along, so not offered");
}
