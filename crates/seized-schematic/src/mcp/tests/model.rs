//! Working on configurator models (MCP-007, MCP-008).

use super::*;

/// The MCP server on with one agent of profile `external`; its session.
fn agent(s: &mut AppState) -> String {
    s.settings.set(ENABLED_SETTING, Value::Bool(true)).unwrap();
    s.settings
        .set(TOKENS_SETTING, Value::Text("writer W external\n".into()))
        .unwrap();
    s.poll_mcp();
    session(s, "W")
}

fn call(s: &mut AppState, session: &str, name: &str, args: J) -> J {
    let r = body(&s.handle_mcp_http(&request(Some("W"), Some(session), tool(name, args))));
    r["result"]["structuredContent"].clone()
}

#[test]
fn formulas_forms_and_models_are_checked_with_line_and_column() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (_, motor, _) = crate::config_commands_ui::tests::model(&mut s, tmp.path());
    let w = agent(&mut s);
    let first = |r: &J| {
        let p = &r["problems"][0];
        (p["line"].as_u64().unwrap(), p["column"].as_u64().unwrap())
    };
    let r = call(&mut s, &w, "config.validate", json!({"formula": "=$A + 1"}));
    assert_eq!(r, json!({"ok": true, "problems": []}));
    // The second line's `*` has nothing before it.
    let r = call(
        &mut s,
        &w,
        "config.validate",
        json!({"formula": "=$A +\n  * 2"}),
    );
    assert_eq!(r["ok"], false);
    assert_eq!(first(&r), (2, 3), "{r}");
    let bad = "<uis>\n  <form id='a' title='A'><blink/></form>\n</uis>";
    let r = call(&mut s, &w, "config.validate", json!({"form_ui": bad}));
    assert_eq!(first(&r), (2, 26), "{r}");
    assert!(r["problems"][0]["text"].as_str().unwrap().contains("blink"));
    // The whole model: clean, then with a formula that does not read.
    let r = call(&mut s, &w, "config.validate", json!({}));
    assert_eq!(r["ok"], true, "{r}");
    let (_, mut c) = seized_core::config_component::add_parameter(
        s.config_doc().unwrap(),
        motor,
        "C",
        "Integer",
        "",
        "0",
    )
    .unwrap();
    // As a model file of an older version may hold it: the program takes no such formula.
    if let seized_core::command::Change::Insert(o) = &mut c {
        let key = seized_core::config_component::FORMULA_KEY;
        o.props.insert_raw(key, 0, Value::Text("=$A + )".into()));
    }
    s.config_commit("C", vec![c]).unwrap();
    let r = call(&mut s, &w, "config.validate", json!({"within": "L.Motor"}));
    assert_eq!(first(&r), (1, 7), "{r}");
    assert_eq!(r["problems"][0]["object"], "L.Motor.C");
    assert_eq!(r["problems"][0]["severity"], "error");
    let r = call(&mut s, &w, "config.validate", json!({"within": "L.Lamp"}));
    assert_eq!(r["ok"], true, "{r}");
}

#[test]
fn an_agent_builds_a_form_and_runs_commands_and_actions() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (l, ..) = crate::config_commands_ui::tests::model(&mut s, tmp.path());
    let w = agent(&mut s);
    // A document that breaks the schema is refused and named; a good one is written.
    let bad = "<uis>\n<form id='main' title='Main'><col/></form></uis>";
    let r = call(
        &mut s,
        &w,
        "config.set_form_ui",
        json!({"class": "L.Motor", "form_ui": bad}),
    );
    assert!(
        r["message"].as_str().unwrap().contains("line 2, column"),
        "{r}"
    );
    let good = "<uis><form id='main' title='Main'/></uis>";
    let r = call(
        &mut s,
        &w,
        "config.set_form_ui",
        json!({"class": "L.Motor", "form_ui": good}),
    );
    assert_eq!(r["form_ui"], good, "{r}");
    let r = call(&mut s, &w, "config.form_ui", json!({"class": "L.Motor"}));
    assert_eq!(r["form_ui"], good);
    assert_eq!(r["problems"], json!([]));
    assert_eq!(r["parameters"][0], json!({"name": "A", "type": "Integer"}));
    // A command with typed arguments, one of them a formula.
    let r = call(
        &mut s,
        &w,
        "config.commands",
        json!({"text": "config.set_value"}),
    );
    let c = &r["commands"][0];
    assert_eq!(c["command"], "config.set_value", "{r}");
    assert_eq!(c["parameters"][2]["name"], "Value");
    let r = call(
        &mut s,
        &w,
        "config.run_command",
        json!({"command": "config.set_value", "arguments": ["=this", "A", 4], "components": ["P.Motor1"]}),
    );
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(r["components"][0]["parameters"]["A"], 4);
    // A command that fails is a failed call.
    let r = call(
        &mut s,
        &w,
        "config.run_command",
        json!({"command": "config.set_value", "arguments": ["P.Motor1", "Nope", 4]}),
    );
    assert_eq!(r["error"], "failed", "{r}");
    // One that needs the window is not run.
    let r = call(
        &mut s,
        &w,
        "config.run_command",
        json!({"command": "config.open_popup", "arguments": ["x"]}),
    );
    assert!(
        r["message"]
            .as_str()
            .unwrap()
            .contains("without the window"),
        "{r}"
    );
    // A sequence action, with what of it failed.
    use seized_core::config_action as ca;
    let doc = s.config_doc().unwrap().clone();
    let (a, c) = ca::add_action(&doc, l, "Prepare", "Prepare motor", "L.Motor", "1").unwrap();
    s.config_commit("action", vec![c]).unwrap();
    for args in [["=this", "B", "=$A * 2"], ["=this", "Nope", "1"]] {
        let doc = s.config_doc().unwrap().clone();
        let c = ca::add_call(&doc, a, "config.set_value", &args.map(String::from)).unwrap();
        s.config_commit("call", vec![c]).unwrap();
    }
    let r = call(
        &mut s,
        &w,
        "config.commands",
        json!({"component": "P.Motor1"}),
    );
    assert_eq!(r["actions"][0]["label"], "Prepare motor", "{r}");
    assert_eq!(r["actions"][0]["calls"].as_array().unwrap().len(), 2);
    let r = call(
        &mut s,
        &w,
        "config.run_command",
        json!({"action": "Prepare motor", "components": ["P.Motor1"]}),
    );
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["failures"].as_array().unwrap().len(), 1);
    assert_eq!(r["components"][0]["parameters"]["B"], 8);
}

#[test]
fn an_agent_generates_plc_code_and_is_told_the_files_and_the_log() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    crate::config_text_ui::tests::plc_program(&mut s, tmp.path());
    let w = agent(&mut s);
    let args = json!({"project": "P", "discipline": "Prog"});
    let mut structure = args.clone();
    structure["structure_only"] = json!(true);
    let r = call(&mut s, &w, "config.generate_discipline", structure);
    let lines = r["structure"].as_array().unwrap();
    assert!(lines[0].as_str().unwrap().contains("OB1"), "{r}");
    assert!(lines[1].as_str().unwrap().starts_with("    Fb"), "{r}");
    let before = s.config_workbench.as_ref().unwrap().log.actions.len();
    let r = call(&mut s, &w, "config.generate_discipline", args.clone());
    let file = r["files"][0].as_str().unwrap();
    assert_eq!(
        std::fs::read_to_string(file).unwrap(),
        "CALL \"Axis\",\"Fb\"(Release:=TRUE);\n"
    );
    assert_eq!(r["log"][0]["text"], "Generate code: Prog", "{r}");
    // The user's log has it too.
    let log = &s.config_workbench.as_ref().unwrap().log;
    assert_eq!(log.actions.len(), before + 1);
    // Again it would replace files: the user is asked.
    let held = s.handle_mcp_http(&request(
        Some("W"),
        Some(&w),
        tool("config.generate_discipline", args),
    ));
    assert_eq!(held.status, 0, "held for the user");
    let answer = s.answer_mcp(true).unwrap();
    assert_eq!(body(&answer)["result"]["isError"], false);
    let r = call(
        &mut s,
        &w,
        "config.generate_discipline",
        json!({"project": "P", "discipline": "Nope"}),
    );
    assert!(r["message"].as_str().unwrap().contains("Prog"), "{r}");
}

#[test]
fn an_agent_generates_the_layout_spaces_of_a_project() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    crate::config_layout3d_ui::tests::two_spaces(&mut s, tmp.path());
    s.create_project(tmp.path(), "Plant").unwrap();
    let w = agent(&mut s);
    let args = json!({"project": "P", "discipline": "layout3d"});
    let r = call(&mut s, &w, "config.generate_discipline", args.clone());
    let spaces = r["layout_spaces"].as_array().unwrap();
    assert_eq!(spaces.len(), 2, "{r}");
    assert_eq!(spaces[0]["component"], "P.Space1", "{r}");
    assert!(
        spaces[0]["items"].as_u64().unwrap() > 0,
        "the enclosure: {r}"
    );
    // What the space is, for an agent that finds it.
    let e = call(&mut s, &w, "explain", json!({"id": spaces[0]["id"]}));
    assert_eq!(e["generated_by"]["component"], "P.Space1", "{e}");
    let mut structure = args;
    structure["structure_only"] = json!(true);
    let r = call(&mut s, &w, "config.generate_discipline", structure);
    assert!(r["structure"].to_string().contains("P.Space1"), "{r}");
}
