//! Importing pre-planning data (T14.22; PRE-037, API-054).

use super::*;
use seized_core::segment_import as si;
use seized_core::segments::{self as sg, Basic};
use seized_core::sync::{Action, Status};
use seized_core::value::Value;

/// A workbook with a sheet of notes and the list on its second sheet.
fn workbook(dir: &std::path::Path, rows: &[[&str; 3]]) -> std::path::PathBuf {
    let cells = |r: &[&str]| r.iter().map(|c| c.to_string()).collect::<Vec<_>>();
    let mut list = vec![cells(&["Area", "Motor", "Text"])];
    list.extend(rows.iter().map(|r| cells(r)));
    let file = dir.join("motors.xlsx");
    let sheets = [("Notes", vec![cells(&["nothing"])]), ("List", list)];
    std::fs::write(&file, seized_io::list_file::write_xlsx(&sheets)).unwrap();
    file
}

fn scheme() -> si::Scheme {
    let field = |external: &str, level, basic: Basic, property: &str, identifying| si::Field {
        external: external.into(),
        level,
        definition: basic.builtin_name(),
        property: property.into(),
        identifying,
        filter: String::new(),
    };
    let object = Basic::PlanningObject;
    si::Scheme {
        fields: vec![
            field(
                "Area",
                1,
                Basic::StructureSegment,
                sg::DESIGNATION_KEY,
                true,
            ),
            field("Motor", 2, object, sg::DESIGNATION_KEY, true),
            field("Text", 2, object, sg::TECHNICAL_KEY, false),
        ],
    }
}

fn store_scheme(s: &mut crate::state::AppState) {
    let mut schemes = seized_core::numbering::Schemes::new();
    schemes.insert(
        "Motors".to_string(),
        seized_core::numbering::Scheme {
            description: "Motor list".into(),
            value: scheme(),
        },
    );
    let text = seized_core::numbering::write_schemes(&schemes);
    s.set_setting(si::SCHEMES_SETTING, Value::Text(text))
        .unwrap();
}

fn count(s: &crate::state::AppState) -> usize {
    s.session().unwrap().doc.of_class(sg::CLASS).count()
}

fn click(h: &mut Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(4);
}

#[test]
fn a_sheet_is_chosen_synchronised_and_applied() {
    // PRE-037 acceptance: three new rows and a changed one, applied as chosen.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let file = workbook(tmp.path(), &[["A1", "M1", "Pump"]]);
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    let root = s.project.as_ref().unwrap().root;
    store_scheme(s);
    s.picker = Box::new(crate::picker::NoPicker {
        file: Some(file),
        ..Default::default()
    });
    s.open_import(root);
    h.run_steps(4);
    h.get_by_label("Choose the data source").click();
    h.run_steps(4);
    h.get_by_label("Table").click();
    h.run_steps(4);
    click(&mut h, "List");
    click(&mut h, "Synchronize…");
    assert_eq!(h.query_all_by_label("Full designation").count(), 1);
    click(&mut h, "OK");
    let s = &mut h.state_mut().state;
    assert!(s.segment_import.is_none(), "{}", s.status);
    assert_eq!(count(s), 2);

    workbook(
        tmp.path(),
        &[
            ["A1", "M1", "Fan"],
            ["A1", "M2", "Pump"],
            ["A1", "M3", "Pump"],
            ["A1", "M4", "Pump"],
        ],
    );
    s.open_import(root);
    h.run_steps(4);
    h.get_by_label("Choose the data source").click();
    h.run_steps(4);
    h.get_by_label("Table").click();
    h.run_steps(4);
    click(&mut h, "List");
    click(&mut h, "Overwrite existing planning objects");
    click(&mut h, "Synchronize…");
    let s = &mut h.state_mut().state;
    let rows = &mut s
        .segment_import
        .as_mut()
        .unwrap()
        .synchronisation
        .as_mut()
        .unwrap()
        .rows;
    let of = |st: Status| rows.iter().filter(|r| r.status == st).count();
    assert_eq!((of(Status::New), of(Status::Changed)), (3, 1));
    let changed = rows.iter().find(|r| r.status == Status::Changed).unwrap();
    assert_eq!(
        changed.changed,
        [(sg::TECHNICAL_KEY.to_string(), "Pump".to_string())]
    );
    assert_eq!(changed.line, Some(2));
    // One of the new ones is left out.
    rows.last_mut().unwrap().action = Action::None;
    click(&mut h, "OK");
    let s = &h.state().state;
    assert_eq!(count(s), 4);
    let doc = &s.session().unwrap().doc;
    let m1 = doc
        .of_class(sg::CLASS)
        .find(|o| o.text(sg::DESIGNATION_KEY) == "M1");
    let text = m1
        .unwrap()
        .get(sg::TECHNICAL_KEY)
        .unwrap()
        .display(&s.display_format());
    assert_eq!(text, "Fan");
}

#[test]
fn a_field_assignment_is_made_without_typing_keys() {
    // PRE-037: schemes managed in the window, definition and property chosen by name.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    let root = s.project.as_ref().unwrap().root;
    s.open_import(root);
    h.run_steps(4);
    click(&mut h, "Edit…");
    h.get_by_label("Scheme name").focus();
    h.run_steps(2);
    h.get_by_label("Scheme name").type_text("Tanks");
    h.run_steps(3);
    click(&mut h, "New scheme");
    click(&mut h, "New");
    h.get_by_label("External field 1").focus();
    h.run_steps(2);
    h.get_by_label("External field 1").type_text("Tank");
    h.run_steps(3);
    h.get_by_label("Property 1").click();
    h.run_steps(4);
    click(&mut h, "Designation");
    click(&mut h, "OK");
    let a = h.state().state.segment_import.as_ref().unwrap();
    assert!(
        a.assignment.is_some(),
        "no identifying property: it stays open"
    );
    h.get_by_label("Identifying 1").click();
    h.run_steps(3);
    click(&mut h, "OK");
    let s = &h.state().state;
    let d = s.segment_import.as_ref().unwrap();
    assert!(d.assignment.is_none());
    assert_eq!(d.scheme.as_deref(), Some("Tanks"));
    let schemes: seized_core::numbering::Schemes<si::Scheme> =
        seized_core::numbering::read_schemes(&s.settings.text(si::SCHEMES_SETTING));
    let f = &schemes["Tanks"].value.fields[0];
    assert_eq!((f.external.as_str(), f.level), ("Tank", 1));
    assert_eq!(f.property, sg::DESIGNATION_KEY);
    assert!(f.identifying);
}

#[test]
fn the_action_reads_a_named_sheet_and_updates_only() {
    // API-054 acceptance: header 1 and update only 1 make no new objects.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let file = workbook(tmp.path(), &[["A1", "M1", "Pump"], ["A1", "M2", "Fan"]]);
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    store_scheme(s);
    let run = |s: &mut crate::state::AppState, update: &str| {
        let mut c = seized_core::action::ActionContext::from([
            ("FILE", file.to_str().unwrap()),
            ("SCHEME", "Motors"),
            ("TABLE", "List"),
            ("HEADER", "1"),
            ("UPDATEONLY", update),
        ]);
        s.run_action(None, "ImportPrePlanningData", &mut c)
    };
    run(s, "1").unwrap();
    assert_eq!(count(s), 0);
    run(s, "0").unwrap();
    assert_eq!(count(s), 3);
}
