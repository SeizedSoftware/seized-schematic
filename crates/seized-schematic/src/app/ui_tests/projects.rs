//! Projects, pages, revisions and working together in the interface (T14.16).

use egui_kittest::kittest::NodeT;
use seized_core::object::ObjectId;
use seized_core::value::Value;
use seized_store::project_file::OpenMode;

use super::*;

/// The program as a user of another computer runs it.
fn instance_of(dir: &std::path::Path, user: &str) -> Checked {
    let mut h = harness(dir);
    let s = &mut h.state_mut().state;
    s.env = Box::new(FixedEnv {
        user: user.into(),
        host: format!("{user}-pc"),
    });
    for (key, value) in [("name", user), ("email", &format!("{user}@example.com"))] {
        s.set_setting(
            &format!("user.identity.{key}"),
            Value::Text(value.to_string()),
        )
        .unwrap();
    }
    h
}

fn page_name(h: &Checked, id: ObjectId) -> String {
    let doc = &h.state().state.session().unwrap().doc;
    doc.get(id).unwrap().text("page_name").to_string()
}

/// The Page name field of the Page properties dialog; the property overview may show one too.
fn name_field(h: &Checked) -> egui_kittest::Node<'_> {
    let window = h
        .get_by_role_and_label(Role::Window, "Page properties")
        .rect();
    h.get_all_by_role_and_label(Role::TextInput, "Page name")
        .find(|n| window.contains_rect(n.rect()))
        .expect("the dialog's field")
}

/// Every open page closed and what they locked released, as the next refresh does.
fn put_down(h: &mut Checked) {
    let s = &mut h.state_mut().state;
    crate::dock::prune_pages(&mut s.dock, |_| false);
    s.refresh_shared();
    h.run_steps(3);
}

#[test]
fn two_instances_edit_one_project() {
    // T14.16: Anna's and Bert's programs have one project open. Different pages are edited
    // at the same time; a page Anna edits opens greyed for Bert, who sees who has it, and
    // is his after a refresh once Anna is done.
    let tmp = tempfile::tempdir().unwrap();
    let mut anna = instance_of(&tmp.path().join("a"), "anna");
    project_with_pages(&mut anna, tmp.path(), &["1", "2"]);
    let path = anna.state().state.project.as_ref().unwrap().path.clone();
    let pages: Vec<ObjectId> = {
        let s = anna.state().state.session().unwrap();
        page::pages(&s.doc, &seized_core::page::PageStructure::default())
            .iter()
            .map(|p| p.id())
            .collect()
    };
    let (p1, p2) = (pages[0], pages[1]);
    put_down(&mut anna);
    let mut bert = instance_of(&tmp.path().join("b"), "bert");
    bert.state_mut()
        .state
        .open_project(&path, OpenMode::Default)
        .unwrap();
    put_down(&mut bert);

    let properties = |h: &mut Checked, id: ObjectId| {
        h.state_mut().state.edit_properties(vec![id]).unwrap();
        h.run_steps(4);
    };
    let rename = |h: &mut Checked, name: &str| {
        let field = name_field(h);
        field.focus();
        field.type_text(name);
        h.run_steps(3);
        h.get_by_role_and_label(Role::Button, "OK").click();
        h.run_steps(4);
    };
    // Different pages at the same time.
    properties(&mut anna, p1);
    properties(&mut bert, p2);
    rename(&mut anna, "a");
    rename(&mut bert, "b");
    put_down(&mut anna);
    put_down(&mut bert);
    put_down(&mut anna);
    let (one, two) = (page_name(&anna, p1), page_name(&bert, p2));
    assert!(one.contains('a') && two.contains('b'), "{one} {two}");
    assert_eq!(page_name(&anna, p2), two);
    assert_eq!(page_name(&bert, p1), one);

    // The same page: Bert sees it greyed, with Anna named.
    properties(&mut anna, p1);
    properties(&mut bert, p1);
    let ok = |h: &Checked| {
        !h.get_by_role_and_label(Role::Button, "OK")
            .accesskit_node()
            .is_disabled()
    };
    assert!(ok(&anna) && !ok(&bert));
    assert!(name_field(&bert).accesskit_node().is_disabled());
    bert.get_by_label_contains("Open for viewing only: held by anna");
    bert.get_by_role_and_label(Role::Window, "Conflict");
    rename(&mut anna, "x");
    put_down(&mut anna);
    let renamed = page_name(&anna, p1);
    assert_ne!(renamed, one);

    // Anna is done: a refresh shows her change and gives Bert the fields.
    bert.get_all_by_role_and_label(Role::Button, "Refresh")
        .next()
        .unwrap()
        .click();
    bert.run_steps(6);
    assert!(ok(&bert));
    assert!(bert.state().state.conflict.is_none());
    let field = name_field(&bert);
    assert_eq!(field.value().as_deref(), Some(renamed.as_str()));
    rename(&mut bert, "y");
    assert_ne!(page_name(&bert, p1), renamed);
}

#[test]
fn a_conflict_is_written_about_to_the_users_chosen() {
    // PRJ-056 acceptance: the e-mail column of two users gives a mail with two recipients.
    use seized_core::command::{Conflict, Holder};
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let holder = |name: &str| Holder {
        name: name.into(),
        email: format!("{name}@example.com"),
        ..Holder::default()
    };
    h.state_mut().state.conflict = Some(crate::multi_user_ui::ConflictWindow::new(Conflict {
        holders: vec![holder("anna"), holder("carl")],
        objects: Vec::new(),
    }));
    h.run();
    let send = |h: &Checked| {
        h.get_by_role_and_label(Role::Button, "Send e-mail message")
            .accesskit_node()
            .is_disabled()
    };
    assert!(send(&h), "nobody is chosen yet");
    h.get_by_label("carl").click();
    h.run();
    assert!(!send(&h));
    let chosen = |h: &Checked| h.state().state.conflict.as_ref().unwrap().selected.len();
    assert_eq!(chosen(&h), 1);
    h.get_by_role_and_label(Role::Button, "E-mail").click();
    h.run();
    assert_eq!(chosen(&h), 2);
}

#[test]
fn a_pdf_is_read_only_or_for_archiving() {
    // PAGE-047 acceptance: with PDF/A the read-only option is disabled.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    h.state_mut()
        .run("project.export_pdf", &mut ActionContext::new());
    h.run();
    h.get_by_label("General").click();
    h.run();
    let read_only = |h: &Checked| {
        h.get_by_role_and_label(Role::CheckBox, "Read-only")
            .accesskit_node()
            .is_disabled()
    };
    assert!(!read_only(&h));
    h.get_by_role_and_label(Role::CheckBox, "Read-only").click();
    h.run();
    h.get_by_label("Archiving format PDF/A-1b").click();
    h.run();
    assert!(read_only(&h));
    let Some(Dialog::ExportPdf(d)) = &h.state().state.dialog else {
        panic!("the dialog is open");
    };
    assert!(d.values.pdfa && !d.values.read_only);
}

#[test]
fn a_parts_scheme_takes_properties_of_the_function_templates() {
    // PRJ-064: the source object chosen, its properties marked and added as one, a column
    // moved to the beginning.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_parts_database(&tmp.path().join("Parts")).unwrap();
    s.dialog = Some(Dialog::ExternalEdit(Box::new(
        s.external_edit_dialog(true, Vec::new()),
    )));
    h.run();
    h.get_by_label("Scheme settings").click();
    h.run();
    // The window takes the size of the settings and is centered again a frame later.
    h.run_steps(2);
    h.get_by_role_and_label(Role::ComboBox, "Source object")
        .click();
    h.run();
    h.get_by_label("Function templates").click();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Find").focus();
    h.run();
    h.get_by_role_and_label(Role::TextInput, "Find")
        .type_text("technical");
    h.run();
    h.get_by_label("Technical characteristics").click();
    h.run();
    h.get_by_role_and_label(Role::Button, "Add").click();
    h.run();
    let label = "Function templates / Technical characteristics";
    h.get_by_label(label).click();
    h.run();
    h.get_by_role_and_label(Role::Button, "To beginning")
        .click();
    h.run();
    let Some(Dialog::ExternalEdit(d)) = &h.state().state.dialog else {
        panic!("the dialog is open");
    };
    let columns = &d.edited.as_ref().unwrap().columns;
    assert_eq!(
        columns[0],
        format!("99:{}", seized_core::function_template::TECHNICAL_KEY),
        "{columns:?}"
    );
}

#[test]
fn copied_properties_are_pasted_in_the_property_overview() {
    // UI-032: from one page to another by the pop-up menu of a property's name; the page
    // keeps its own name, and one undo takes everything back.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1", "2"]);
    let s = &mut h.state_mut().state;
    let pages: Vec<ObjectId> = {
        let doc = &s.session().unwrap().doc;
        seized_core::page::pages(doc, &s.page_structure)
            .iter()
            .map(|p| p.id())
            .collect()
    };
    let lang = s.lang.clone();
    let text = seized_core::value::MlText::single(lang.clone(), "Motor control");
    s.set_property(
        &[pages[0]],
        "page_description",
        0,
        Some(Value::MlText(text)),
    )
    .unwrap();
    h.get_by_label("All").click();
    h.run();
    for (page, item) in [
        (pages[0], "Copy properties"),
        (pages[1], "Paste properties / values"),
    ] {
        h.state_mut().state.focus_page(page);
        h.run();
        h.get_all_by_role_and_label(Role::Button, "Page description")
            .last()
            .unwrap()
            .click_secondary();
        h.run();
        h.get_by_label(item).click();
        h.run();
    }
    let description = |h: &Checked| {
        let doc = &h.state().state.session().unwrap().doc;
        let v = doc.get(pages[1]).unwrap().get("page_description").cloned();
        seized_core::external_edit::cell(v.as_ref(), &lang)
    };
    assert_eq!(description(&h), "Motor control");
    assert_eq!(page_name(&h, pages[1]), "2");
    h.state_mut().state.undo(1).unwrap();
    assert_eq!(description(&h), "");
}

#[test]
fn the_extended_log_is_marked_and_switched_off_in_the_status_bar() {
    // UI-012: "+" while commands are logged; what they were given is not.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    h.run();
    assert!(h.query_by_role_and_label(Role::Button, "+").is_none());
    let s = &mut h.state_mut().state;
    s.set_setting(crate::state::EXTENDED_LOG_SETTING, Value::Bool(true))
        .unwrap();
    let mut c = ActionContext::from([
        ("DataSourceType", "1"),
        ("SqlServer", "db01"),
        ("SqlLogin", "1"),
        ("SqlUserName", "u"),
        ("SqlPassword", "secret"),
    ]);
    s.run_action(None, "SetPartsDataSource", &mut c).unwrap();
    let log = s.system_log.as_ref().expect("the log is open");
    let entries = log.entries(Some(log.session())).unwrap();
    let texts: Vec<String> = entries.into_iter().map(|e| e.text).collect();
    assert!(
        texts
            .iter()
            .any(|t| t.starts_with("SetPartsDataSource (") && t.contains("SqlPassword")),
        "{texts:?}"
    );
    assert!(!texts.concat().contains("secret"));
    h.run();
    h.get_by_role_and_label(Role::Button, "+").click();
    h.run();
    let s = &h.state().state;
    assert!(!s.settings.bool(crate::state::EXTENDED_LOG_SETTING));
}
