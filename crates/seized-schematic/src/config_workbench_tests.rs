//! The configurator's editors and views as a window shows them (T14.26): actions, libraries
//! and projects, history and pinned pages, marking several objects, notes and the finder.

use crate::actions::tests::{Checked, test_state};
use crate::config_workbench_ui::{self as wb, tests::feeder_model};
use crate::dock::{self, Tab};
use crate::state::AppState;
use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use seized_core::config_action as ca;
use seized_core::config_component::{self as cc, Datum};
use seized_core::config_model::{self as cm, AssemblyKind};
use seized_core::object::ObjectId;
use seized_core::value::Value;

/// `draw` on the state in a window of its own.
fn window<'a>(
    s: Checked,
    draw: impl FnMut(&mut egui::Ui, &mut Checked) + 'a,
) -> Harness<'a, Checked> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 900.0))
        .build_ui_state(draw, s);
    h.run();
    h
}

fn class(s: &AppState, name: &str) -> ObjectId {
    cc::class_named(s.config_doc().unwrap(), name).unwrap().id
}

fn library(s: &AppState) -> ObjectId {
    cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Library)[0].id
}

/// Project P of the feeder model with its root and two feeders.
fn project(s: &mut AppState) -> (ObjectId, ObjectId, ObjectId) {
    let p = s
        .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
        .unwrap();
    let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
    let a = s.drop_config_class(root, "L.Feeder").unwrap();
    let b = s.drop_config_class(root, "L.Feeder").unwrap();
    (p, a, b)
}

fn type_into(h: &mut Harness<'_, Checked>, label: &str, text: &str) {
    let f = h.get_all_by_label(label).last().unwrap();
    f.focus();
    h.run();
    h.get_all_by_label(label).last().unwrap().type_text(text);
    h.run();
}

#[test]
fn an_action_is_made_in_its_editor_and_runs_on_all_marked_objects() {
    // ECC-023, ECM-028: made without a script, on two selected components.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    let (_, a, b) = project(&mut s);
    let l = library(&s);
    let id = s.new_config_action(l, "Faster").unwrap();
    assert!(dock::contains(&s.dock, Tab::ConfigEditor(id)));
    {
        let w = s.workbench().unwrap();
        let d = w.actions.get_mut(&id).unwrap();
        d.for_class = "L.Feeder".into();
        d.count = "1..2".into();
        d.toolbar = true;
    }
    let mut h = window(s, move |ui, s| wb::editor(s, ui, id));
    h.get_by_label("Add command").click();
    h.run();
    h.get_by_label("config.abort_on_error").click();
    h.run();
    h.get_by_label("Add command").click();
    h.run();
    h.get_by_label("config.set_value").scroll_to_me();
    h.run();
    h.get_by_label("config.set_value").click();
    h.run();
    // Its arguments are named after the command's parameters.
    type_into(&mut h, "Component", "=this");
    type_into(&mut h, "Parameter", "Speed");
    type_into(&mut h, "Value", "42");
    h.get_all_by_label("Move up").last().unwrap().click();
    h.run();
    h.get_by_label("Save").click();
    h.run();
    let mut s = h.into_state();
    let calls = ca::calls(s.config_doc().unwrap(), id);
    assert_eq!(calls[0].0, "config.set_value");
    assert_eq!(calls[0].1, ["=this", "Speed", "42"]);
    assert_eq!(calls[1].0, ca::ABORT_ON_ERROR);
    assert!(!s.config_editor_dirty(id));
    // Marked with Ctrl: the project catalog's toolbar button takes both.
    s.select_config(a).unwrap();
    s.mark_config(b).unwrap();
    let mut h = window(s, |ui, s| wb::projects(s, ui));
    h.get_by_label("Faster").click();
    h.run();
    let s = h.into_state();
    // The arguments are read on the first of them.
    assert_eq!(
        cc::value(s.config_doc().unwrap(), a, "Speed").unwrap(),
        Datum::Int(42)
    );
    // A class that is not there is refused where the action is saved.
    let mut s = s;
    s.workbench()
        .unwrap()
        .actions
        .get_mut(&id)
        .unwrap()
        .for_class = "L.None".into();
    assert!(s.save_config_action(id).is_err());
}

#[test]
fn libraries_and_projects_have_an_editor_with_a_drawn_graph() {
    // ECM-004, ECM-005, ECC-009.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    let m = s
        .new_config_assembly(AssemblyKind::Library, "M", &["L".into()])
        .unwrap();
    s.open_config_editor(m).unwrap();
    let mut h = window(s, move |ui, s| wb::editor(s, ui, m));
    h.get_by_label("Reuse").click();
    h.run();
    h.get_by_label("Project-special library").click();
    h.run();
    h.get_by_label("Imported libraries").click();
    h.run();
    // Base comes along with L, and cannot be taken off alone.
    assert!(h.query_by_label("⚙ Base (needed)").is_some());
    for n in ["Library M", "Library L", "Library Base"] {
        assert!(h.query_by_label(n).is_some(), "{n} is drawn");
    }
    h.get_by_label("Directly imported only").click();
    h.run();
    assert!(
        h.query_by_label("Library Base").is_none(),
        "not imported directly"
    );
    h.get_by_label("Save").click();
    h.run();
    let mut s = h.into_state();
    let doc = s.config_doc().unwrap();
    assert_eq!(cm::tier(doc.get(m).unwrap()), Some(cm::Tier::Project));
    // Two projects with a project-special library: Check model warns.
    for p in ["P1", "P2"] {
        s.new_config_assembly(AssemblyKind::Project, p, &["M".into()])
            .unwrap();
    }
    let found = seized_core::config_maintenance::validate(s.config_doc().unwrap());
    assert!(found.iter().any(|p| p.text.contains("P1, P2 use it")));
    // A library in use stays, a project goes after the confirmation.
    assert!(s.delete_config_objects(&[m]).is_err());
    let p1 = cm::assemblies(s.config_doc().unwrap(), AssemblyKind::Project)[0].id;
    s.workbench().unwrap().confirm_delete = vec![(p1, true)];
    let mut h = window(s, |ui, s| wb::projects(s, ui));
    h.get_by_label("Delete").click();
    h.run();
    let doc = h.state().config_doc().unwrap();
    assert!(doc.get(p1).is_none());
}

#[test]
fn pages_are_pinned_remembered_and_left_out_and_the_history_goes_back() {
    // ECC-027, ECC-030.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    let (feeder, group) = (class(&s, "L.Feeder"), class(&s, "L.FunctionGroup"));
    s.open_config_editor(feeder).unwrap();
    let mut h = window(s, move |ui, s| wb::editor(s, ui, feeder));
    h.get_by_label("Pin").click();
    h.run();
    h.get_by_label("Parameters").click();
    h.run();
    // General is still there beside Parameters.
    assert!(h.query_by_label("Superclass").is_some());
    assert!(h.query_by_label("Attach parameter").is_some());
    let mut s = h.into_state();
    s.close_config_editor(feeder);
    s.open_config_editor(feeder).unwrap();
    let mut h = window(s, move |ui, s| wb::editor(s, ui, feeder));
    assert!(h.query_by_label("Attach parameter").is_some(), "remembered");
    let mut s = std::mem::replace(h.state_mut(), test_state(tmp.path()));
    // Ctrl+Shift while it opens: no page, then the first.
    s.close_config_editor(feeder);
    s.open_config_editor(feeder).unwrap();
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 900.0))
        .build_ui_state(
            move |ui: &mut egui::Ui, s: &mut Checked| {
                if s.config_workbench.is_some() {
                    wb::editor(s, ui, feeder);
                }
            },
            test_state(tmp.path()),
        );
    h.event(egui::Event::ModifiersChanged(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
    ));
    *h.state_mut() = s;
    h.run();
    assert!(h.query_by_label("Attach parameter").is_none());
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run();
    h.get_by_label("Show the page").click();
    h.run();
    assert!(h.query_by_label("Superclass").is_some());
    let mut s = h.into_state();
    // Back and forward over the editors the focus went to.
    s.open_config_editor(group).unwrap();
    let mut h = window(s, |ui, s| wb::libraries(s, ui));
    for id in [feeder, group] {
        h.state_mut().focused_tab = Some(Tab::ConfigEditor(id));
        h.run();
    }
    h.get_by_label("Previous editor").click();
    h.run();
    let focused = |s: &Checked| {
        let mut d = s.dock.clone();
        d.find_active_focused().map(|(_, t)| *t)
    };
    assert_eq!(focused(h.state()), Some(Tab::ConfigEditor(feeder)));
    h.get_by_label("Next editor").click();
    h.run();
    assert_eq!(focused(h.state()), Some(Tab::ConfigEditor(group)));
}

#[test]
fn a_component_is_derived_replaced_and_overridden() {
    // ECM-008.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    let l = library(&s);
    for (n, ps) in [("Pump", vec!["Power", "Flow"]), ("Motor", vec!["Power"])] {
        let id = s.new_config_class(l, n, "L.FunctionGroup").unwrap();
        for p in ps {
            let c = cc::add_parameter(s.config_doc().unwrap(), id, p, "Integer", "", "1")
                .unwrap()
                .1;
            s.config_commit("t", vec![c]).unwrap();
        }
    }
    let feeder = class(&s, "L.Feeder");
    let (m, c) = cc::add_installed(s.config_doc().unwrap(), feeder, "Drive", "L.Pump").unwrap();
    s.config_commit("t", vec![c]).unwrap();
    for (p, v) in [("Power", "5"), ("Flow", "6")] {
        let c = cc::set_installed_value(s.config_doc().unwrap(), m, p, v).unwrap();
        s.config_commit("t", vec![c]).unwrap();
    }
    // New mechatronic component > L.Feeder: a name is asked for, wrong ones are refused.
    s.workbench().unwrap().deriving = Some(wb::Deriving {
        parent: l,
        superclass: "L.Feeder".into(),
        name: String::new(),
        is_abstract: false,
        comment: "for long parts".into(),
    });
    let mut h = window(s, |ui, s| wb::libraries(s, ui));
    h.get_by_label("Create").click();
    h.run();
    assert!(
        h.state()
            .config_workbench
            .as_ref()
            .unwrap()
            .deriving
            .is_some()
    );
    h.state_mut()
        .workbench()
        .unwrap()
        .deriving
        .as_mut()
        .unwrap()
        .name = "LongFeeder".into();
    h.run();
    h.get_by_label("Create").click();
    h.run();
    let mut s = h.into_state();
    let long = class(&s, "L.LongFeeder");
    assert!(dock::contains(&s.dock, Tab::ConfigEditor(long)));
    // Its inherited drive gets a value of its own; the other stays the feeder's.
    let pages = |s: &mut AppState, id| {
        s.workbench().unwrap().pages.entry(id).or_default().current = 2;
    };
    pages(&mut s, long);
    let mut h = window(s, move |ui, s| wb::editor(s, ui, long));
    h.get_by_label("Set values here").click();
    h.run();
    h.get_by_label("Drive – Values").click();
    h.run();
    type_into(&mut h, "Power", "9");
    h.get_by_label("Save").click();
    h.run();
    let mut s = h.into_state();
    let values = |s: &AppState, name: &str| {
        let doc = s.config_doc().unwrap();
        let c = cc::class_named(doc, name).unwrap();
        cc::effective_values(doc, c, cc::installed(doc, c)[0])
            .into_iter()
            .map(|(n, _, t)| format!("{n}={t}"))
            .collect::<Vec<_>>()
    };
    assert_eq!(values(&s, "L.LongFeeder"), ["Flow=6", "Power=9"]);
    // The feeder's drive becomes a motor: what a motor has too stays set.
    s.open_config_editor(feeder).unwrap();
    pages(&mut s, feeder);
    let mut h = window(s, move |ui, s| wb::editor(s, ui, feeder));
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .next()
        .unwrap()
        .click();
    h.run();
    h.get_all_by_label("L.Motor").last().unwrap().click();
    h.run();
    h.get_by_label("Save").click();
    h.run();
    let s = h.into_state();
    assert_eq!(values(&s, "L.Feeder"), ["Power=5"]);
}

#[test]
fn a_project_opens_alone_and_in_a_window_of_its_own() {
    // ECC-030, ECM-005.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    s.new_config_assembly(AssemblyKind::Library, "Other", &["Base".into()])
        .unwrap();
    let (p, ..) = project(&mut s);
    let q = s
        .new_config_assembly(AssemblyKind::Project, "Q", &["Other".into()])
        .unwrap();
    s.open_config_project(p, false).unwrap();
    let mut h = window(s, |ui, s| {
        ui.columns(2, |c| {
            wb::projects(s, &mut c[0]);
            wb::libraries(s, &mut c[1]);
        });
    });
    // P with L, neither Q nor the library P does not import.
    assert!(h.query_all_by_label("Feeder").count() > 0);
    assert!(h.query_by_label("Q").is_none());
    assert_eq!(h.query_all_by_label("Other").count(), 1, "only its tick");
    let s = h.state_mut();
    s.open_config_project(q, true).unwrap();
    s.open_config_project(q, true).unwrap();
    let floating = s
        .dock
        .iter_all_tabs()
        .filter(|(at, t)| !at.surface.is_main() && **t == Tab::ConfigProject(q))
        .count();
    assert_eq!(floating, 1, "opened once, in a window");
    s.set_config_perspective(wb::SYNCHRONIZATION).unwrap();
    assert!(dock::contains(&s.dock, Tab::ConfigExchange));
    assert!(dock::contains(&s.dock, Tab::ConfigLog));
}

#[test]
fn notes_are_edited_as_text_and_as_a_word_document() {
    // ECC-028.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    let feeder = class(&s, "L.Feeder");
    let body = "<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\">\
        <w:body><w:p><w:r><w:t>Check the belt</w:t></w:r></w:p></w:body></w:document>";
    let docx = seized_io::list_file::zip(&[("word/document.xml", body.as_bytes().to_vec())]);
    std::fs::write(tmp.path().join("belt.docx"), docx).unwrap();
    std::fs::write(tmp.path().join("hints.txt"), "Oil it").unwrap();
    s.add_config_document(feeder, "belt.docx").unwrap();
    s.add_config_document(feeder, "hints.txt").unwrap();
    s.workbench().unwrap().selected = Some(feeder);
    let mut h = window(s, |ui, s| wb::properties(s, ui));
    h.get_by_label("Notes").click();
    h.run();
    type_into(&mut h, "Paragraph 1", " daily");
    h.get_by_label("Save document").click();
    h.run();
    h.get_by_label("hints").click();
    h.run();
    type_into(&mut h, "Paragraph 1", " well");
    h.get_by_label("Save document").click();
    h.run();
    let read = |n: &str| std::fs::read(tmp.path().join(n)).unwrap();
    let text = String::from_utf8(read("hints.txt")).unwrap();
    assert!(text.contains(" well") && text.len() == 11, "{text}");
    let p = seized_io::note_docx::paragraphs(&read("belt.docx")).unwrap();
    assert!(p[0].0.contains(" daily"), "{p:?}");
    // A type taken off the list opens in its own application only.
    let mut s = h.into_state();
    s.settings
        .set(
            seized_core::config_prefs::TEXT_TYPES_SETTING,
            Value::Text("md".into()),
        )
        .unwrap();
    let mut h = window(s, |ui, s| wb::properties(s, ui));
    if h.query_by_label("Name or document").is_none() {
        h.get_by_label("Notes").click();
        h.run();
    }
    h.get_by_label("hints").click();
    h.run();
    assert!(h.query_by_label("Paragraph 1").is_none());
}

#[test]
fn the_finder_keeps_what_was_searched_and_sorts_by_column() {
    // ECC-034.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    for text in ["Feeder", "(?=M)\\w+|F\\w+"] {
        let f = &mut s.workbench().unwrap().finder;
        f.query.text = text.into();
        f.query.regex = true;
        f.kinds = vec![seized_core::config_finder::Kind::Class];
        s.run_config_find(None).unwrap();
    }
    let f = &mut s.workbench().unwrap().finder;
    assert_eq!(f.history, ["(?=M)\\w+|F\\w+", "Feeder"]);
    let names = |f: &wb::Finder| f.results.iter().map(|r| r.name.clone()).collect::<Vec<_>>();
    assert_eq!(names(f), ["Feeder", "FunctionGroup", "Machine"]);
    f.marked[2] = true;
    f.sort_by(0);
    assert_eq!(names(f), ["Machine", "FunctionGroup", "Feeder"]);
    assert_eq!(f.marked, [true, false, false], "the marks go along");
    // By type: Feeder derives from L.Machine, the others from the system's component.
    f.sort_by(3);
    assert_eq!(names(f)[0], "Feeder");
}

#[test]
fn the_model_and_the_perspective_are_there_after_a_restart() {
    // ECM-002, ECC-025: they were kept in memory only, never in the settings file.
    let tmp = tempfile::tempdir().unwrap();
    let model = tmp.path().join("m.sscm");
    let mut s = test_state(tmp.path());
    s.open_configurator().unwrap();
    s.switch_model(&model, false).unwrap();
    s.set_config_perspective(wb::SYNCHRONIZATION).unwrap();
    drop(s);
    let mut s = test_state(tmp.path());
    s.open_configurator().unwrap();
    let w = s.config_workbench.as_ref().unwrap();
    assert_eq!(w.perspective, wb::SYNCHRONIZATION);
    assert!(w.model.is_some());
    assert_eq!(
        s.settings.text(wb::HISTORY_SETTING),
        model.display().to_string()
    );
}

#[test]
fn a_class_in_the_catalog_takes_the_mouse() {
    // A drag source laid over the row took every click: neither selecting, opening nor the
    // context menu worked for classes.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    let feeder = class(&s, "L.Feeder");
    // Steps short enough for two clicks to be a double-click.
    let mut h = Harness::builder()
        .with_size(egui::vec2(1100.0, 900.0))
        .with_step_dt(0.02)
        .build_ui_state(|ui: &mut egui::Ui, s: &mut Checked| wb::libraries(s, ui), s);
    h.run();
    // By position, as a mouse does: by its label the click would go to the row itself.
    let at = h.get_by_label("Feeder").rect().center();
    let mouse = |h: &mut Harness<'_, Checked>, button, pressed| {
        h.event(egui::Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    };
    h.event(egui::Event::PointerMoved(at));
    h.step();
    for pressed in [true, false] {
        mouse(&mut h, egui::PointerButton::Primary, pressed);
    }
    h.step();
    let w = h.state().config_workbench.as_ref().unwrap();
    assert_eq!(w.selected, Some(feeder));
    for pressed in [true, false] {
        mouse(&mut h, egui::PointerButton::Primary, pressed);
    }
    h.run();
    assert!(dock::contains(&h.state().dock, Tab::ConfigEditor(feeder)));
    for pressed in [true, false] {
        mouse(&mut h, egui::PointerButton::Secondary, pressed);
    }
    h.run();
    assert!(
        h.query_by_label("New component from").is_some() || h.query_by_label("Delete…").is_some()
    );
}

#[test]
fn a_component_editor_sets_levels_interfaces_and_removes_what_it_defines() {
    // ECC-008, ECM-024 (the interface view), ECM-012 (the type picker), ECM-016.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    feeder_model(&mut s, tmp.path());
    let l = library(&s);
    for n in ["ISensor", "IPart"] {
        let id = s.new_config_class(l, n, cc::MECHATRONIC).unwrap();
        s.config_commit("t", vec![cc::set_interface(id, true)])
            .unwrap();
    }
    let feeder = class(&s, "L.Feeder");
    s.open_config_editor(feeder).unwrap();
    let mut h = window(s, move |ui, s| wb::editor(s, ui, feeder));
    h.get_by_label("Interfaces").click();
    h.run();
    h.get_by_label("Add interface").click();
    h.run();
    h.get_by_label("L.ISensor").click();
    h.run();
    h.get_by_label("Parameters").click();
    h.run();
    h.get_by_label("Add parameter").click();
    h.run();
    // The new row's type is chosen among all types, found by the filter.
    let before = h.state_mut().config_draft(feeder).unwrap().parameters.len();
    h.get_all_by_role_and_label(Role::ComboBox, "Type")
        .last()
        .unwrap()
        .click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Filter").focus();
    h.get_by_role_and_label(Role::TextInput, "Filter")
        .type_text("time_of");
    h.run();
    assert!(h.query_by_label("Boolean").is_none(), "filtered out");
    h.get_by_label("TIME_OF_DAY").click();
    h.run();
    let d = h.state_mut().config_draft(feeder).unwrap();
    assert_eq!(d.parameters.len(), before);
    assert_eq!(d.parameters.last().unwrap().ty, "TIME_OF_DAY");
    h.state_mut().save_config_editor(feeder).unwrap();
    let doc = h.state().config_doc().unwrap();
    let c = doc.get(feeder).unwrap();
    assert_eq!(cc::interfaces(c), ["L.ISensor"]);
    let last = cc::parameters(doc, c).len();
    // Removed again, with Save.
    h.run();
    h.get_all_by_label("Remove").last().unwrap().click();
    h.run();
    h.state_mut().save_config_editor(feeder).unwrap();
    let doc = h.state().config_doc().unwrap();
    assert_eq!(
        cc::parameters(doc, doc.get(feeder).unwrap()).len(),
        last - 1
    );
    // Its superclass is the level: which others may go into it is set there.
    let level = cc::level_of(doc, doc.get(feeder).unwrap()).unwrap().id;
    let mut s = h.into_state();
    s.open_config_editor(level).unwrap();
    let mut h = window(s, move |ui, s| wb::editor(s, ui, level));
    let was = h
        .state_mut()
        .config_draft(level)
        .unwrap()
        .level
        .clone()
        .unwrap();
    h.get_by_label("Top level").click();
    h.run();
    let now = h.state_mut().config_draft(level).unwrap().level.clone();
    assert_eq!(now.unwrap().top, !was.top);
}
