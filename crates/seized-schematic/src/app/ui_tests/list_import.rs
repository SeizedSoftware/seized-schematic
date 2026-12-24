//! Importing device and wiring lists (T14.12; MFG-034, MFG-035).

use super::panel_layout::part;
use super::*;
use seized_core::list_import::{self as li, Kind};
use seized_core::sync::{Action, Status};
pub(super) use seized_core::value::Value;

const LIST: &str = "Project: part number";

fn click(h: &mut Checked, label: &str) {
    h.get_all_by_label(label).last().unwrap().click();
    h.run_steps(4);
}

pub(super) fn write_list(
    dir: &std::path::Path,
    sheets: &[(&str, &[&[&str]])],
) -> std::path::PathBuf {
    let file = dir.join("devices.xlsx");
    let sheets: Vec<(&str, Vec<Vec<String>>)> = sheets
        .iter()
        .map(|(n, rows)| {
            let cells = |r: &&[&str]| r.iter().map(|c| c.to_string()).collect();
            (*n, rows.iter().map(cells).collect())
        })
        .collect();
    std::fs::write(&file, seized_io::list_file::write_xlsx(&sheets)).unwrap();
    file
}

/// A project and a parts database, and a file chooser that answers `file`.
fn prepared(dir: &std::path::Path, file: std::path::PathBuf) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.create_project(dir, "P").unwrap();
    s.create_parts_database(&dir.join("Parts")).unwrap();
    s.picker = Box::new(crate::picker::NoPicker {
        file: Some(file),
        ..Default::default()
    });
    h
}

/// Part `number` with the function template of a coil.
pub(super) fn coil_part(s: &mut crate::state::AppState, number: &str, more: &[(&str, Value)]) {
    part(s, number, more);
    let library = seized_core::function_definitions::library();
    let exact = |d: &&seized_core::function_definitions::Definition| {
        !d.general && d.main && d.key.contains("/coil/coil_2")
    };
    let coil = &library.definitions.iter().find(exact).unwrap().key;
    let db = &mut s.parts.as_mut().unwrap().session;
    let id = seized_core::parts::find(&db.doc, number, "").unwrap().id;
    let (_, c) = seized_core::function_template::add(&db.doc, id, coil).unwrap();
    db.commit("t", vec![c]).unwrap();
}

fn sync(h: &mut Checked) -> &mut crate::list_import_ui::Synchronisation {
    let d = h.state_mut().state.list_import.as_mut().unwrap();
    d.synchronisation.as_mut().expect("the window is open")
}

#[test]
fn a_sheet_with_a_title_is_imported_and_its_parts_assigned() {
    // MFG-035: the sheet and the row of the names chosen; a part found by its order number,
    // another chosen by hand; what is not in the list stays.
    let tmp = tempfile::tempdir().unwrap();
    let file = write_list(
        tmp.path(),
        &[
            ("Notes", &[&["nothing"]]),
            (
                "List",
                &[
                    &["Devices of cabinet 1"],
                    &["Device tag", "Part number", "Order"],
                    &["-K1", "", "3RT-1"],
                    &["-K2", "OLD.1", ""],
                    &["-K3", "", " "],
                ],
            ),
        ],
    );
    let mut h = prepared(tmp.path(), file);
    let s = &mut h.state_mut().state;
    let order = ("part.order_number", Value::Text("3RT-1".into()));
    coil_part(s, "SIE.3RT", &[order]);
    coil_part(s, "NEW.1", &[]);
    s.open_list_import(Kind::Devices);
    h.run_steps(4);
    click(&mut h, "Choose the data source");
    click(&mut h, "Table");
    click(&mut h, "List");
    h.state_mut().state.list_import.as_mut().unwrap().layout = li::Layout {
        headers: 2,
        names: 2,
    };
    h.run_steps(3);

    // The field "Order" is not assigned yet: New takes it up.
    click(&mut h, "Edit…");
    click(&mut h, "New");
    click(&mut h, "Property 3");
    click(&mut h, "Order number");
    click(&mut h, "OK");
    let d = h.state().state.list_import.as_ref().unwrap();
    assert!(d.assignment.is_none() && d.error.is_none(), "{:?}", d.error);
    let stored = h.state().state.list_import_schemes(Kind::Devices);
    let field = stored["Default"].value.fields.last().unwrap();
    assert_eq!(
        (field.external.as_str(), field.property.as_str()),
        ("Order", li::ORDER_NUMBER)
    );

    click(&mut h, "Synchronize…");
    assert_eq!(h.query_all_by_label(LIST).count(), 1);
    let lines: Vec<usize> = sync(&mut h)
        .read
        .lines
        .iter()
        .map(|l| l.record.line)
        .collect();
    assert_eq!(lines, [3, 4, 5], "rows of the sheet");
    assert!(sync(&mut h).read.lines[1].unknown_part().is_some());
    click(&mut h, "Assign parts");
    let part_of = |h: &mut Checked, k: usize| {
        let p = sync(h).read.lines[k].part.clone();
        p.map(|(n, _)| n)
    };
    assert_eq!(part_of(&mut h, 0).as_deref(), Some("SIE.3RT"));
    assert_eq!(part_of(&mut h, 1), None, "no such part");

    // The part of K2 chosen by hand.
    click(&mut h, "Choose the part -K2");
    let db = h.state().state.parts.as_ref().unwrap();
    let new = seized_core::parts::find(&db.session.doc, "NEW.1", "")
        .unwrap()
        .id;
    let (_, ed) = sync(&mut h).chooser.as_mut().expect("the chooser is open");
    ed.sel = Some(crate::parts_editor::Sel::Record(new));
    h.run_steps(3);
    click(&mut h, "OK");
    assert_eq!(part_of(&mut h, 1).as_deref(), Some("NEW.1"));
    // K3 has neither part nor definition: it is left out.
    let r = &mut sync(&mut h).rows[2];
    r.action = Action::None;
    click(&mut h, "OK");
    let s = &h.state().state;
    assert!(s.list_import.is_none(), "{:?}", s.list_import);
    let doc = &s.session().unwrap().doc;
    let devices: Vec<(String, Vec<String>)> = seized_core::function::devices(doc, &s.completion())
        .into_iter()
        .map(|d| {
            let f = doc.get(d.main.unwrap()).unwrap();
            (d.tag, li::part_numbers(doc, f))
        })
        .collect();
    let expected = [("-K1", "SIE.3RT"), ("-K2", "NEW.1")];
    let expected: Vec<_> = expected
        .map(|(t, p)| (t.to_string(), vec![p.to_string()]))
        .to_vec();
    assert_eq!(devices, expected);
}

#[test]
fn the_objects_of_a_building_model_become_devices() {
    // MFG-035: an IFC file as the data source; each property of its objects is a column.
    let tmp = tempfile::tempdir().unwrap();
    let file = tmp.path().join("cabinet.ifc");
    std::fs::write(
        &file,
        "ISO-10303-21;
HEADER;
FILE_SCHEMA(('IFC4'));
ENDSEC;
DATA;
#1=IFCAXIS2PLACEMENT3D($,$,$);
#2=IFCLOCALPLACEMENT($,#1);
#3=IFCBUILDINGELEMENTPROXY('a1',$,'Relay',$,$,#2,$,'-K1',$);
#4=IFCPROPERTYSINGLEVALUE('Article',$,IFCLABEL('SIE.3RT'),$);
#5=IFCPROPERTYSET('p1',$,'Electrical',$,(#4));
#6=IFCRELDEFINESBYPROPERTIES('r1',$,$,$,(#3),#5);
ENDSEC;
END-ISO-10303-21;
",
    )
    .unwrap();
    let mut h = prepared(tmp.path(), file);
    let s = &mut h.state_mut().state;
    coil_part(s, "SIE.3RT", &[]);
    let mut schemes = s.list_import_schemes(Kind::Devices);
    let field = |external: &str, property: &str| li::Field {
        external: external.into(),
        property: property.into(),
    };
    schemes.get_mut("Default").unwrap().value.fields =
        vec![field("Tag", li::DT), field("Article", li::PART_NUMBER)];
    let text = seized_core::numbering::write_schemes(&schemes);
    s.set_setting(Kind::Devices.setting(), Value::Text(text))
        .unwrap();
    s.open_list_import(Kind::Devices);
    h.run_steps(4);
    click(&mut h, "Excel");
    click(&mut h, "IFC");
    click(&mut h, "Choose the data source");
    click(&mut h, "Synchronize…");
    let s = sync(&mut h);
    assert_eq!(s.rows[0].status, Status::New);
    assert_eq!(s.rows[0].name, "-K1");
    click(&mut h, "OK");
    let s = &h.state().state;
    assert!(s.list_import.is_none(), "{:?}", s.list_import);
    let doc = &s.session().unwrap().doc;
    assert_eq!(
        seized_core::function::devices(doc, &s.completion()).len(),
        1
    );
}
