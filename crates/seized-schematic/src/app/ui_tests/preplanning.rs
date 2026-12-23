//! Pre-planning through the application (T14.22, ADR-0277): the segment definitions dialog
//! and the navigator.

use super::*;
use crate::picker::NoPicker;
use crate::segment_nav_ui::{DropAs, NewSegment};
use crate::state::Dialog;
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::object::{Object, ObjectId};
use seized_core::planning as pl;
use seized_core::segment_template as st;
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
    // A template is named by its definition, an address without data by its kind.
    let (_, empty) = pl::new_plc_row(doc, m, None).unwrap();
    let main = seized_core::function_definitions::library()
        .definitions
        .iter()
        .find(|d| d.main)
        .unwrap();
    let (_, template) = seized_core::function_template::add(doc, m, &main.key).unwrap();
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
            empty,
            template,
            Change::set(row, pl::ADDRESS_KEY, Value::Text("I0.0".into())),
            pl::link(coil, m),
        ],
    )
    .unwrap();
    s.insert_segment_links(a, &[m]).unwrap();
    h.run_steps(4);
    h.get_by_label_contains("I0.0");
    assert!(h.query_all_by_label("PLC address").count() > 0);
    h.get_by_label(main.name());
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

/// The open segment dialog.
fn segment_dialog(h: &mut Checked) -> &mut crate::segment_dialog_ui::SegmentDialog {
    let Some(Dialog::Segment(d)) = &mut h.state_mut().state.dialog else {
        panic!("the segment's properties are open")
    };
    d
}

/// The text typed into the field named `label`.
fn type_in(h: &mut Checked, label: &str, text: &str) {
    h.get_by_label(label).focus();
    h.run_steps(2);
    h.get_by_label(label).type_text(text);
    h.run_steps(3);
}

#[test]
fn a_segments_properties_show_what_ok_will_store() {
    // PRE-002, PRE-003, PRE-013, PRE-030: complete identifiers, the counter, the template's
    // values and the symbolic address show while typing; Cancel stores nothing.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = navigator(tmp.path());
    let s = &mut h.state_mut().state;
    let a = segment(s, None, Basic::StructureSegment, "Hall");
    let m = segment(s, Some(a), Basic::PlanningObject, "Pump");
    let function = sg::component_key(seized_core::identifier::Block::FunctionDesignation);
    let text = |t: &str| Value::Text(t.into());
    let root = s.project.as_ref().unwrap().root;
    let doc = &s.session().unwrap().doc;
    let (_, mut changes) = st::create(
        doc,
        root,
        &st::Template {
            name: "Drive".into(),
            definition: Basic::PlanningObject.builtin_name(),
            values: [
                ("measurand".to_string(), text("P")),
                (pl::MACRO_ID_FUNCTION_KEY.to_string(), text("7")),
            ]
            .into(),
            ..st::Template::new(st::Kind::Segment, "", "")
        },
    )
    .unwrap();
    changes.push(Change::set(a, function, text("B")));
    changes.push(Change::set(a, pl::SEGMENT_SYMBOLIC_KEY, text("HK1")));
    changes.push(Change::set(m, pl::MACRO_ID_FUNCTION_KEY, text("3")));
    s.segment_system_step("t", changes).unwrap();
    s.open_segment(m);
    h.run_steps(4);
    let label = format!(
        "= {}",
        seized_core::identifier::Block::FunctionDesignation.label()
    );
    type_in(&mut h, &label, "A1");
    h.get_by_label("B.A1");
    // The template by its window: what is empty is filled, what is not stays.
    h.get_by_label("Select a segment template").click();
    h.run_steps(3);
    h.get_by_label("Drive").click();
    h.run_steps(2);
    click_in_dialog(&h, "OK");
    h.run_steps(4);
    let d = segment_dialog(&mut h);
    let o = d.segment().unwrap();
    assert_eq!(o.text(st::SEGMENT_KEY), "Drive");
    assert_eq!(o.text("measurand"), "P");
    assert_eq!(o.text(pl::MACRO_ID_FUNCTION_KEY), "3", "PRE-030");
    // A planned input: the symbolic address follows its component.
    h.get_by_label("PLC").click();
    h.run_steps(3);
    click_in_dialog(&h, "New");
    h.run_steps(3);
    type_in(&mut h, "Symbolic address (single component) 1", "I1");
    h.get_by_label("HK1I1");
    let before = h.state().state.session().unwrap().doc.revision();
    click_in_dialog(&h, "Cancel");
    h.run_steps(3);
    let s = &mut h.state_mut().state;
    assert!(s.dialog.is_none());
    assert_eq!(s.session().unwrap().doc.revision(), before);
    // OK stores all of it as one step.
    s.open_segment(m);
    let Some(Dialog::Segment(mut d)) = s.dialog.take() else {
        panic!()
    };
    let (row, c) = pl::new_plc_row(d.draft.doc(), m, None).unwrap();
    d.draft.apply([c]);
    crate::segment_tabs_ui::set_plc(&mut d, row, pl::ADDRESS_KEY, Some(text("I0.0")));
    d.set_text(function, "A.1");
    assert!(s.apply_segment(&mut d).is_err(), "one identifier per field");
    d.set_text(function, "A1");
    s.apply_segment(&mut d).unwrap();
    assert_eq!(pl::plc_rows(&s.session().unwrap().doc, m).len(), 1);
    // Return: the address stays as a free one.
    let doc = &s.session().unwrap().doc;
    let changes = pl::return_plc_rows(doc, root, &[row]);
    s.segment_system_step("t", changes).unwrap();
    assert!(pl::plc_rows(&s.session().unwrap().doc, m).is_empty());
    let free = s.assignment_rows();
    assert_eq!(free.len(), 1);
    assert_eq!(free[0].address, "I0.0");
}

#[test]
fn the_macro_tab_offers_what_the_macro_holds() {
    // PRE-015: the macro's placeholder objects and value sets are read from its file; a
    // value set fills all variables; a value may name a property instead.
    use seized_core::planning_macro::{Planned, planned};
    let tmp = tempfile::tempdir().unwrap();
    let mut h = navigator(tmp.path());
    let s = &mut h.state_mut().state;
    let file = tmp.path().join("Starter.sschwm");
    macro_with_placeholder(&file, "Power", &[("Small", "5.5"), ("Large", "11")]);
    let a = segment(s, None, Basic::StructureSegment, "Hall");
    let m = segment(s, Some(a), Basic::PlanningObject, "Pump");
    let name = s.macro_name(&file);
    let c = Change::set(m, pl::MACRO_KEY, Value::Text(name));
    s.segment_system_step("t", vec![c]).unwrap();
    s.open_segment(m);
    h.run_steps(3);
    h.get_by_label("Macro").click();
    h.run_steps(4);
    h.get_by_label("Power");
    h.get_by_role_and_label(egui::accesskit::Role::ComboBox, "Motor")
        .click();
    h.run_steps(3);
    h.get_by_label("Large").click();
    h.run_steps(3);
    let d = segment_dialog(&mut h);
    let p = planned(d.segment().unwrap());
    assert_eq!(p["Motor"].set, "Large");
    assert_eq!(p["Motor"].values["Power"], Planned::Text("11".into()));
    // The macro saved again with another value: taken when the dialog opens.
    let mut d = d.clone();
    let s = &mut h.state_mut().state;
    s.apply_segment(&mut d).unwrap();
    std::fs::remove_file(&file).unwrap();
    macro_with_placeholder(&file, "Power", &[("Large", "15")]);
    s.open_segment(m);
    segment_dialog(&mut h).tab = crate::segment_dialog_ui::Tab::Data(sg::DataTab::Macro);
    h.run_steps(4);
    let p = planned(segment_dialog(&mut h).segment().unwrap());
    assert_eq!(p["Motor"].values["Power"], Planned::Text("15".into()));
}

/// Writes the window macro `file` with one placeholder object "Motor".
fn macro_with_placeholder(file: &std::path::Path, variable: &str, sets: &[(&str, &str)]) {
    use seized_core::placeholder::{self, Data, ValueSet, Variable};
    let data = Data {
        variables: vec![Variable {
            name: variable.into(),
            modifiable: true,
        }],
        sets: sets
            .iter()
            .map(|(n, v)| ValueSet {
                name: n.to_string(),
                values: [(variable.to_string(), v.to_string())].into(),
            })
            .collect(),
        ..Data::default()
    };
    let page = Object::new(seized_core::props::class::PAGE);
    let (_, c) = placeholder::new(page.id, seized_geom::pt(0.0, 0.0), "Motor", &data);
    let Change::Insert(o) = c else { unreachable!() };
    seized_store::macro_file::save(
        file,
        seized_store::macro_file::NewVariant {
            name: "Starter",
            kind: seized_core::macros::Kind::Window,
            variant: &seized_core::macros::Variant::new('A'),
            elements: vec![o],
            dts: &Default::default(),
            page: None,
            preview: None,
        },
        false,
    )
    .unwrap();
}

#[test]
fn scripts_read_and_plan_placeholder_values_and_subordinate_templates() {
    // NEWS-028: the value of a variable in the selected value set, of a segment too; the
    // subordinate templates of a segment template.
    use seized_core::action::RESULT;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = navigator(tmp.path());
    let s = &mut h.state_mut().state;
    let run = |s: &mut AppState, id: &str, params: &[(&str, &str)]| {
        let mut c = params.iter().fold(ActionContext::new(), |mut c, (k, v)| {
            c.set(k, *v);
            c
        });
        s.run_action(None, id, &mut c).map(|()| c)
    };
    let file = tmp.path().join("Starter.sschwm");
    macro_with_placeholder(&file, "Power", &[("Small", "5.5"), ("Large", "11")]);
    let a = segment(s, None, Basic::StructureSegment, "Hall");
    let m = segment(s, Some(a), Basic::PlanningObject, "Pump");
    let name = s.macro_name(&file);
    let c = Change::set(m, pl::MACRO_KEY, Value::Text(name));
    s.segment_system_step("t", vec![c]).unwrap();
    let full = sg::full_designation(
        &s.session().unwrap().doc,
        s.session().unwrap().doc.get(m).unwrap(),
    );
    let motor = [("ObjectId", full.as_str()), ("Placeholder", "Motor")];
    let power = [motor[0], motor[1], ("Variable", "Power")];
    assert!(
        run(s, "GetPlaceholderValue", &power).is_err(),
        "nothing planned"
    );
    run(
        s,
        "SetPlaceholderValue",
        &[motor[0], motor[1], ("ValueSet", "Large")],
    )
    .unwrap();
    let got = run(s, "GetPlaceholderValue", &power).unwrap();
    assert_eq!(got.get(RESULT), Some("11"));
    assert_eq!(got.get("ValueSet"), Some("Large"));
    // A value of its own is of no value set.
    let own = [power[0], power[1], power[2], ("Value", "7")];
    run(s, "SetPlaceholderValue", &own).unwrap();
    let got = run(s, "GetPlaceholderValue", &power).unwrap();
    assert_eq!(got.get(RESULT), Some("7"));
    assert_eq!(got.get("ValueSet"), Some(""));
    let none = [motor[0], motor[1], ("ValueSet", "Huge")];
    assert!(run(s, "SetPlaceholderValue", &none).is_err());

    let root = s.project.as_ref().unwrap().root;
    for name in ["Line", "Pump", "Valve"] {
        let t = st::Template::new(
            st::Kind::Segment,
            name,
            &Basic::PlanningObject.builtin_name(),
        );
        let (_, c) = st::create(&s.session().unwrap().doc, root, &t).unwrap();
        s.segment_system_step("t", c).unwrap();
    }
    let below = [("Name", "Line"), ("Templates", "Valve; Pump")];
    run(s, "SetSubordinateTemplates", &below).unwrap();
    let got = run(s, "GetSubordinateTemplates", &below[..1]).unwrap();
    assert_eq!(got.get(RESULT), Some("Valve;Pump"));
    let missing = [("Name", "Line"), ("Templates", "Nothing")];
    assert!(run(s, "SetSubordinateTemplates", &missing).is_err());
}

#[test]
fn a_segments_pages_show_its_data_and_are_previewed() {
    // PRE-014: a field of the plot frame shows the segment of the page: the one it is
    // assigned to, or the graphically first one placed on it. The preview shows both.
    use seized_core::plot_frame::{Field, PlotFrame, Source};
    use seized_core::segment_graphics as graphics;
    use seized_geom::{Shape, pt};
    let tmp = tempfile::tempdir().unwrap();
    let mut h = navigator(tmp.path());
    let s = &mut h.state_mut().state;
    let hall = segment(s, None, Basic::StructureSegment, "Hall");
    let yard = segment(s, None, Basic::StructureSegment, "Yard");
    let kind = seized_core::PageType::PrePlanning;
    let page = s.create_page("1", kind, "", "", "").unwrap();
    let mut frame = PlotFrame::clone(&seized_core::plot_frame::built_in()[0]);
    frame.fields = vec![Field {
        at: pt(0.0, 0.0),
        height: 2.5,
        source: Source::Segment(sg::DESIGNATION_KEY.into()),
    }];
    frame.name = "Segments".into();
    let doc = &s.session().unwrap().doc;
    let mut changes = seized_core::plot_frame::store_copy(doc, &frame).unwrap();
    changes.push(Change::set(
        page,
        "plot_frame_name",
        Value::Text("Segments".into()),
    ));
    changes.push(pl::set_pages(hall, &[page]));
    s.segment_system_step("t", changes).unwrap();
    let shown = |s: &AppState| {
        let doc = &s.session().unwrap().doc;
        let page = seized_core::page::PageRef(doc.get(page).unwrap());
        let fmt = s.display_format();
        let view =
            seized_io::scene::frame_view(doc, &page, &s.page_structure, None, &fmt, None, &|t| {
                t.to_string()
            });
        view.fields[0].2.clone()
    };
    assert_eq!(shown(s), "Hall");
    let doc = &s.session().unwrap().doc;
    let shape = Shape::Rectangle {
        corner: pt(20.0, 100.0),
        width: 40.0,
        height: 40.0,
        angle: 0.0,
    };
    let changes = graphics::place(doc, yard, page, shape).unwrap();
    s.segment_system_step("t", changes).unwrap();
    assert_eq!(shown(s), "Yard");
    for (id, marks) in [(hall, 0), (yard, 1)] {
        s.preview_ids = vec![id];
        let pages = s.object_preview();
        assert_eq!(pages.len(), 1);
        assert_eq!((pages[0].0, pages[0].1.len()), (page, marks));
    }
}
