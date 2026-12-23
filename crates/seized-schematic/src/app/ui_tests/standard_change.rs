//! The change of standard in the running application (TRN-031…038, ADR-0263).

use std::collections::BTreeMap;
use std::path::Path;

use super::*;
use crate::actions::tests::test_state;
use crate::standard_change_ui::{From, Step, Wizard};
use seized_core::check;
use seized_core::object::Document;
use seized_core::standard_change::{MasterKind, Rotation, Scheme, Status};
use seized_core::value::Value;
use seized_store::basic_project::CreateOptions;

/// The wizard on the open project, writing into `dir`.
fn wizard(s: &mut AppState, dir: &Path, name: &str) -> Wizard {
    s.open_standard_change().unwrap();
    let mut w = s.standard_change.take().unwrap();
    w.target_dir = dir.display().to_string();
    w.target_name = name.into();
    w
}

fn doc(s: &AppState) -> &Document {
    &s.session().unwrap().doc
}

/// The messages of a check run over the whole project.
fn checked(s: &mut AppState) -> Vec<String> {
    s.run_check("Default", true).unwrap();
    doc(s)
        .of_class(check::MESSAGE_CLASS)
        .map(|o| {
            let (number, ..) = check::message_of(o);
            format!("{number} {}", check::text_of(o, |t| t.to_string()))
        })
        .collect()
}

/// The project's connections by the device tags and connection points they join.
fn connections(s: &AppState) -> Vec<(String, String)> {
    let doc = doc(s);
    let end = |e: Option<seized_core::connection::End>| {
        e.map(|e| {
            let tag = doc
                .get(e.function)
                .map(|o| o.text(seized_core::identifier::Block::Device.key()))
                .unwrap_or_default();
            format!("{tag}:{}", e.point)
        })
        .unwrap_or_default()
    };
    let mut v: Vec<(String, String)> = seized_core::connection::connections(doc)
        .map(|c| {
            let (a, b) = (end(c.source()), end(c.target()));
            if a <= b { (a, b) } else { (b, a) }
        })
        .collect();
    v.sort();
    v
}

/// Every delivered IEC sample converts to NFPA and passes the check run, its connections
/// all there (the acceptance of T14.17).
#[test]
fn the_iec_samples_convert_to_nfpa_and_pass_the_check_run() {
    use seized_core::symbol_starter::Standard;
    let tmp = tempfile::tempdir().unwrap();
    let files = crate::delivered_content::sample_files(tmp.path());
    let mut converted = 0;
    let mut failed = Vec::new();
    for file in files {
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let mut s = test_state(tmp.path());
        s.create_project_from_basic(tmp.path(), &name, &file, &CreateOptions::default())
            .unwrap();
        let iec = seized_core::project_symbols::libraries(doc(&s))
            .iter()
            .any(|l| {
                seized_core::symbol_starter::catalogue::twin(&l.name, Standard::Nfpa)
                    .is_some_and(|(from, _)| from == Standard::Iec)
            });
        if !iec {
            continue;
        }
        converted += 1;
        s.update_connections(true).unwrap();
        assert_eq!(checked(&mut s), Vec::<String>::new(), "{name} itself");
        let before = connections(&s);
        let mut w = wizard(&mut s, tmp.path(), &format!("{name} NFPA"));
        w.set_rotation(Rotation::Ccw90);
        s.prepare_standard_change(&mut w).unwrap();
        for r in &w.libraries {
            assert_eq!(r.status, Status::Ok, "{name}: {}", r.source);
        }
        s.finish_standard_change(&mut w).unwrap();
        assert!(s.errors.is_empty(), "{:?}", s.errors);
        let left: Vec<String> = seized_core::project_symbols::libraries(doc(&s))
            .into_iter()
            .map(|l| l.name)
            .filter(|l| l.starts_with("IEC_"))
            // Single-line symbols are delivered once, for every standard.
            .filter(|l| l != seized_core::symbol_starter::SINGLE_LINE_NAME)
            .collect();
        assert_eq!(left, Vec::<String>::new(), "{name}: {}", s.status);
        assert_eq!(connections(&s), before, "{name}: {}", s.status);
        failed.extend(checked(&mut s).iter().map(|m| format!("{name}: {m}")));
    }
    assert!(converted > 0);
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Two projects: `source` open, and a basic project with settings `values`.
fn with_basic(s: &mut AppState, dir: &Path, values: &[(&str, Value)]) -> std::path::PathBuf {
    s.create_project(dir, "Base").unwrap();
    for (k, v) in values {
        s.set_setting(k, v.clone()).unwrap();
    }
    let mut set = s.page_schemes.clone();
    set.create(
        "From the base",
        "",
        seized_core::scheme::SchemeOrigin::Project,
        BTreeMap::from([(
            "blocks".to_string(),
            Value::Text("location_designation:identifying".into()),
        )]),
    )
    .unwrap();
    s.save_scheme_set(&set).unwrap();
    let file = dir.join("Base.sschb");
    s.save_basic_project(&file).unwrap();
    s.close_project();
    s.create_project(dir, "P").unwrap();
    s.create_page(
        "1",
        seized_core::PageType::SchematicMultiLine,
        "",
        "Z1",
        "A1",
    )
    .unwrap();
    file
}

#[test]
fn turning_towards_nfpa_preselects_the_libraries_until_turned_back() {
    // TRN-033: the preset, and that a choice of the user's own stays.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    s.create_project(tmp.path(), "P").unwrap();
    let mut w = wizard(&mut s, tmp.path(), "T");
    assert!(!w.steps().contains(&Step::Symbols), "nothing individual");
    let row = w
        .master
        .iter()
        .position(|r| r.kind == MasterKind::SymbolLibrary)
        .unwrap();
    w.set_rotation(Rotation::Ccw90);
    assert!(w.master[row].individual);
    assert_eq!(
        w.master[row].new_name,
        seized_core::symbol_starter::NFPA_NAME
    );
    assert!(w.steps().contains(&Step::Symbols));
    w.set_rotation(Rotation::None);
    assert_eq!(w.master[row].new_name, "");
    w.set_rotation(Rotation::Ccw90);
    w.master[row].new_name = "Mine".into();
    w.set_rotation(Rotation::None);
    assert_eq!(w.master[row].new_name, "Mine");
}

#[test]
fn the_target_takes_structure_and_numbering_of_the_basic_project() {
    // TRN-037, TRN-038: schemes, signs, device structures and formats; the source keeps its
    // own.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let sign = "project.structure.sign_user_defined";
    let base = with_basic(
        &mut s,
        tmp.path(),
        &[
            (sign, Value::Text("~".into())),
            (
                seized_core::numbering::IDENTIFIER_SET_SETTING,
                Value::Text("NFPA 79".into()),
            ),
        ],
    );
    let mut w = wizard(&mut s, tmp.path(), "T");
    assert!(
        s.take_structure(&mut w, From::Basic).is_err(),
        "none chosen"
    );
    w.basic_project = "$(PROJECTS)/none.sschb".into();
    assert!(s.prepare_standard_change(&mut w).is_err(), "no such file");
    w.basic_project = base.display().to_string();
    s.prepare_standard_change(&mut w).unwrap();
    let scheme = w
        .page_schemes
        .get("From the base")
        .expect("the basic project's scheme is offered")
        .clone();
    s.take_structure(&mut w, From::Basic).unwrap();
    s.take_numbering(&mut w, From::Basic).unwrap();
    assert_eq!(w.identifier_set, "NFPA 79");
    w.structure.scheme_name = scheme.name.clone();
    w.structure.scheme = crate::state::page_scheme_of(&scheme).unwrap();
    let source = s.project.as_ref().unwrap().path.clone();
    s.finish_standard_change(&mut w).unwrap();
    assert_eq!(s.settings.text(sign), "~");
    assert_eq!(
        s.settings.text("project.structure.page_scheme"),
        "From the base"
    );
    assert!(
        s.page_schemes.get("From the base").is_some(),
        "the target has the scheme"
    );
    let page = seized_core::page::pages(doc(&s), &s.page_structure)[0].full_name(&s.page_structure);
    assert_eq!(page, "+A1/1", "a page identified by its location alone");
    s.open_project_confirmed(&source, seized_store::project_file::OpenMode::Default)
        .unwrap();
    assert!(s.page_schemes.get("From the base").is_none());
    assert_eq!(s.settings.text(sign), "#");
}

#[test]
fn the_targets_devices_are_renumbered_by_their_group() {
    // TRN-038: the group formats of the step, a group not numbered online left alone.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let file = crate::delivered_content::sample_files(tmp.path()).remove(0);
    s.create_project_from_basic(tmp.path(), "P", &file, &CreateOptions::default())
        .unwrap();
    let tags = |s: &AppState| -> Vec<String> {
        let mut v: Vec<String> = doc(s)
            .of_class(seized_core::function::CLASS)
            .map(|o| {
                o.text(seized_core::identifier::Block::Device.key())
                    .to_string()
            })
            .collect();
        v.sort();
        v
    };
    let before = tags(&s);
    let mut w = wizard(&mut s, tmp.path(), "T");
    w.renumber = true;
    for (key, g) in &mut w.formats.groups {
        g.enabled = key == "general";
        for e in &mut g.format.elements {
            if let seized_core::numbering::Element::Counter(c) = e {
                c.start = 501;
            }
        }
    }
    s.finish_standard_change(&mut w).unwrap();
    let after = tags(&s);
    assert_eq!(after.len(), before.len());
    assert_ne!(after, before, "{}", s.status);
    let new = after.iter().filter(|t| t.contains("50")).count();
    assert!(new > 0, "{after:?}");
    assert!(
        after.iter().any(|t| before.contains(t) && !t.is_empty()),
        "terminals keep theirs: {after:?}"
    );
}

#[test]
fn delivered_schemes_are_files_and_an_edited_one_is_stored() {
    // TRN-036: the shipped folder, the editor's import and its check on picking.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    s.create_project(tmp.path(), "P").unwrap();
    let mut w = wizard(&mut s, tmp.path(), "T");
    let files: Vec<_> = std::fs::read_dir(s.assignment_schemes_dir())
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    assert_eq!(
        files.len(),
        seized_core::standard_change::delivered_schemes().len()
    );
    for f in &files {
        Scheme::from_toml(&std::fs::read_to_string(f).unwrap()).unwrap();
    }
    w.set_rotation(Rotation::Ccw90);
    s.prepare_standard_change(&mut w).unwrap();
    let mut e = s.open_scheme_editor(&w, 0);
    assert!(e.error.is_none(), "{:?}", e.error);
    assert!(!e.statuses.is_empty());
    assert!(e.statuses.iter().all(|x| *x == Status::Ok));
    // A symbol of another function is flagged, and the row says so.
    let (a, b) = e.libraries.clone().unwrap();
    let first = a.symbols[&e.scheme.rows[0].source].clone();
    let other = b
        .symbols
        .values()
        .find(|x| x.function != first.function)
        .unwrap();
    let p = crate::standard_change_ui::schemes::Picking {
        row: 0,
        target: true,
        find: String::new(),
        selected: None,
    };
    e.take_symbol(&p, other.number, w.rotation);
    e.recheck(w.rotation);
    assert_eq!(e.statuses[0], Status::DifferentFunction);
    e.take_symbol(&p, first.number, w.rotation);
    e.recheck(w.rotation);
    assert_eq!(e.statuses[0], Status::Ok, "in the variant that fits");
    e.scheme.name = "Ours".into();
    w.take_scheme(&e.scheme);
    assert_eq!(w.libraries[0].scheme().unwrap().name, "Ours");
    s.finish_standard_change(&mut w).unwrap();
    s.open_stored_assignments();
    let d = s.stored_assignments.take().unwrap();
    assert_eq!(d.schemes.len(), 1);
    assert_eq!(d.statuses, [Status::Ok]);
    assert!(d.master.iter().any(|m| m.individual));
}

#[test]
fn a_replacement_comes_from_a_file_anywhere() {
    // TRN-034: the target gets the definition with the name.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    s.create_project(tmp.path(), "P").unwrap();
    s.create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
        .unwrap();
    let mut frame = seized_core::plot_frame::built_in()[0].clone();
    frame.name = "House frame".into();
    let file = tmp.path().join(format!(
        "House frame.{}",
        seized_core::plot_frame::EXTENSION
    ));
    std::fs::write(&file, frame.to_toml().unwrap()).unwrap();
    let mut w = wizard(&mut s, tmp.path(), "T");
    let row = w
        .master
        .iter()
        .position(|r| r.kind == MasterKind::PlotFrame)
        .unwrap();
    w.master[row].new_name = "Nowhere".into();
    assert!(s.finish_standard_change(&mut w).is_err(), "no such frame");
    let item = seized_store::master_data_store::read_file(&file)
        .unwrap()
        .unwrap();
    w.take_file(row, item);
    s.finish_standard_change(&mut w).unwrap();
    assert!(seized_core::plot_frame::project_copy(doc(&s), "House frame").is_some());
    assert_eq!(
        s.settings
            .text(seized_core::plot_frame::STANDARD_FRAME_SETTING),
        "House frame"
    );
}

#[test]
fn the_wizard_goes_through_its_steps() {
    // TRN-031: every page of the wizard, its dialogs and the editor drawn; Next skips no step.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    h.state_mut().state.open_standard_change().unwrap();
    h.run();
    for step in ["Rotation/flipping", "Master data", "Structure", "Numbering"] {
        h.get_by_role_and_label(Role::Window, "Change of standard")
            .get_by_label("Next")
            .click();
        h.run();
        let w = h.state().state.standard_change.as_ref().unwrap();
        assert_eq!(w.error, None);
        assert_eq!(
            format!("{:?}", w.step),
            step.split('/').next().unwrap().replace(" d", "D")
        );
    }
    h.get_by_label("Numbering formats…").click();
    h.run();
    h.get_by_role_and_label(Role::Window, "Numbering formats of the target project")
        .get_by_label("OK")
        .click();
    h.run();
    let w = h.state_mut().state.standard_change.as_mut().unwrap();
    assert!(w.formats_dialog.is_none());
    w.step = Step::Structure;
    h.run();
    h.get_by_label("Other…").click();
    h.run();
    h.get_by_role_and_label(Role::Window, "Extended project structure")
        .get_by_label("OK")
        .click();
    h.run();
    let w = h.state_mut().state.standard_change.as_mut().unwrap();
    w.step = Step::Rotation;
    h.run();
    h.get_by_label("90 degrees counter-clockwise").click();
    h.run();
    h.get_by_role_and_label(Role::Window, "Change of standard")
        .get_by_label("Symbols")
        .click();
    h.run();
    h.get_by_label("Scheme…").click();
    h.run();
    h.get_by_role_and_label(Role::Window, "Symbol assignment scheme")
        .get_by_label("New row")
        .click();
    h.run();
    let e = h
        .state()
        .state
        .standard_change
        .as_ref()
        .unwrap()
        .editor
        .as_ref()
        .unwrap();
    assert!(e.selected.is_some());
    h.get_by_role_and_label(Role::Window, "Symbol assignment scheme")
        .get_by_label("Cancel")
        .click();
    h.run();
    assert!(
        h.state()
            .state
            .standard_change
            .as_ref()
            .unwrap()
            .editor
            .is_none()
    );
}
