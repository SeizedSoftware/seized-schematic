//! Dictionaries on a server and texts excluded from translation in the running application
//! (TRN-001, TRN-004, TRN-014, ADR-0262).

use super::*;
use seized_core::dictionary as dict;
use seized_core::value::Value;
use seized_store::sql_server::{Login, Server};

/// A server nobody runs: port 1 of this computer refuses at once.
fn nowhere() -> Server {
    Server {
        server: "127.0.0.1,1".into(),
        catalog: "Texts".into(),
        login: Login::Server,
        user: "sa".into(),
        password: "not to be stored".into(),
        ..Server::default()
    }
}

#[test]
fn a_server_dictionary_that_does_not_answer_is_asked_once() {
    // TRN-001, ADR-0262: the reason shows in the dialog, without a new connection in every
    // frame; the file dictionary stays there to go back to.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    let file = tmp.path().join("Texts.sdict");
    s.create_dictionary(&file).unwrap();
    assert!(s.use_dictionary_server(&nowhere()).is_err());
    assert!(
        !s.dictionary_on_server(),
        "a server that fails is not taken"
    );
    for (k, v) in [
        (dict::SOURCE_SETTING, dict::SOURCE_SERVER),
        (dict::SQL_SERVER_SETTING, "127.0.0.1,1"),
        (dict::SQL_CATALOG_SETTING, "Texts"),
        (dict::SQL_LOGIN_SETTING, "server"),
        (dict::SQL_USER_SETTING, "sa"),
    ] {
        s.set_setting(k, Value::Text(v.into())).unwrap();
    }
    let e = s.dictionary().err().unwrap();
    assert!(e.contains("password"), "{e}");
    s.ask_dictionary();
    h.run();
    h.get_by_label("SQL Server settings…");
    h.get_by_label("Local file").click();
    h.run();
    let s = &mut h.state_mut().state;
    assert!(!s.dictionary_on_server());
    assert!(s.dictionary().is_ok(), "the file again");
}

#[test]
fn the_dictionary_path_takes_path_variables_and_the_recent_list_is_emptied() {
    // TRN-001: fifteen entries at most; "Delete entries" keeps the current one.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let s = &mut h.state_mut().state;
    for n in 0..17 {
        s.create_dictionary(&tmp.path().join(format!("D{n}.sdict")))
            .unwrap();
    }
    let recent = |s: &AppState| s.settings.text(dict::RECENT_SETTING).lines().count();
    assert_eq!(recent(s), 15);
    let vars = s.project_path_vars();
    let (name, _) = vars
        .names()
        .find(|(_, v)| std::path::Path::new(v) == tmp.path())
        .expect("a variable for the project's folder");
    let raw = format!("$({name})/D3.sdict");
    s.open_dictionary_file(&raw).unwrap();
    assert_eq!(s.settings.text(dict::CURRENT_SETTING), raw, "kept as typed");
    s.clear_recent_dictionaries().unwrap();
    assert_eq!(s.settings.text(dict::RECENT_SETTING), raw);
}

#[test]
fn an_excluded_fragment_is_let_in_again_from_the_text_dialog() {
    // TRN-004: the fragment shows below the text; its button takes it out.
    use seized_core::text;
    use seized_core::value::MlText;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    project_with_pages(&mut h, tmp.path(), &["1"]);
    let page = h.state().state.selected_page.unwrap();
    let lang = h.state().state.source_lang();
    let mut o = seized_core::object::Object::new("text");
    o.props.insert_raw(
        text::CONTENT_KEY,
        0,
        Value::MlText(MlText::single(lang, "Motor xKa")),
    );
    let excluded = dict::fragments_value(&o, text::CONTENT_KEY, 0, &["xKa".to_string()]);
    let (id, change) = text::new_text(
        page,
        seized_geom::pt(100.0, 100.0),
        [
            (text::CONTENT_KEY, o.get(text::CONTENT_KEY).unwrap().clone()),
            (dict::EXCLUDED_FRAGMENTS_KEY, excluded.unwrap()),
        ],
    );
    let s = &mut h.state_mut().state;
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit("text", vec![change])
        .unwrap();
    s.open_text(id);
    h.run();
    h.get_by_label("xKa  ×").click();
    h.run();
    h.get_by_role_and_label(Role::Window, "Text properties")
        .get_by_label("OK")
        .click();
    h.run();
    let doc = &h.state().state.session().unwrap().doc;
    let left = dict::fragments(doc.get(id).unwrap(), text::CONTENT_KEY, 0);
    assert!(left.is_empty(), "{left:?}");
}
