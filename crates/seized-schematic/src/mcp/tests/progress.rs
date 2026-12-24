//! Long operations with progress and cancellation (MCP-012).

use super::*;

/// The project's pages and the server for a client on standard input with every right.
fn headless(s: &mut AppState, dir: &std::path::Path, pages: usize) {
    plant(s, dir);
    let st = s.structure_of(None);
    for _ in 1..pages {
        let n = s.suggest_page_name(&st);
        s.create_page_in(&n, seized_core::PageType::SchematicMultiLine, "", &st)
            .unwrap();
    }
    all_rights(s);
}

fn all_rights(s: &mut AppState) {
    s.settings
        .set("user.mcp.stdio_profile", Value::Text("external".into()))
        .unwrap();
}

fn call(name: &str, args: J) -> J {
    json!({"jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": {
        "name": name, "arguments": args, "_meta": {"progressToken": "t"}}})
}

fn cancel() -> J {
    json!({"jsonrpc": "2.0", "method": "notifications/cancelled", "params": {"requestId": 5}})
}

/// Sends `lines` at once: the progress of request 5 as `(done, total)`, and its answer.
fn told(s: &mut AppState, lines: &[J]) -> (Vec<(u64, u64)>, J) {
    let text: Vec<String> = lines.iter().map(J::to_string).collect();
    let out = serve_text(s, &text.join("\n"));
    let steps = out
        .iter()
        .filter(|m| m["method"] == "notifications/progress")
        .map(|m| {
            let p = &m["params"];
            assert_eq!(p["progressToken"], "t");
            (
                p["progress"].as_u64().unwrap(),
                p["total"].as_u64().unwrap(),
            )
        })
        .collect();
    let answer = out.iter().find(|m| m["id"] == 5).unwrap_or(&J::Null);
    (steps, answer["result"].clone())
}

#[test]
fn an_export_tells_each_page_and_a_cancelled_one_writes_nothing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    headless(&mut s, tmp.path(), 3);
    let file = tmp.path().join("out").join("plant.pdf");
    let images = tmp.path().join("images");
    let pdf = call(
        "export",
        json!({"TYPE": "PDFPROJECTSCHEME", "EXPORTFILE": file.display().to_string()}),
    );
    let png = call(
        "export",
        json!({"TYPE": "GRAPHICPROJECT", "DESTINATIONPATH": images.display().to_string()}),
    );
    for (msg, made) in [(&pdf, &file), (&png, &images)] {
        let (steps, r) = told(&mut s, &[msg.clone(), cancel()]);
        assert_eq!(steps, [(1, 3)], "{r}");
        assert_eq!(r["structuredContent"]["error"], "cancelled", "{r}");
        assert!(!made.exists());
        let (steps, r) = told(&mut s, std::slice::from_ref(msg));
        assert_eq!(steps, [(1, 3), (2, 3), (3, 3)], "{r}");
        assert_eq!(r["isError"], false, "{r}");
        assert!(made.exists());
    }
    let entries = s.audit_entries();
    let stopped = entries.iter().filter(|e| e["outcome"] == "cancelled");
    assert_eq!(stopped.count(), 2);
}

#[test]
fn the_reports_tell_each_type_and_are_taken_back_when_cancelled() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    headless(&mut s, tmp.path(), 1);
    let before = pages(&s);
    use seized_core::report;
    for (name, report_type) in [
        ("0001", report::TABLE_OF_CONTENTS),
        ("0002", report::DEVICE_TAG_LIST),
    ] {
        let new = crate::reports_ui::NewReport {
            report_type: report_type.into(),
            start: String::new(),
            structure: Vec::new(),
            form: None,
            settings: Default::default(),
            template: None,
            embedded: None,
            source_project: String::new(),
        };
        s.save_template(&new.to_template(name.into()), false)
            .unwrap();
    }
    let all = call("reports", json!({"TYPE": "PROJECT"}));
    let (steps, r) = told(&mut s, &[all.clone(), cancel()]);
    assert_eq!(steps, [(1, 2)], "{r}");
    assert_eq!(r["structuredContent"]["error"], "cancelled");
    assert_eq!(pages(&s), before, "the first report's pages are gone again");
    let (steps, r) = told(&mut s, &[all]);
    assert_eq!(steps, [(1, 2), (2, 2)], "{r}");
    assert!(pages(&s) > before);
}

#[test]
fn a_cancelled_generation_leaves_the_project_that_was_open() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    crate::config_generate_ui::tests::three_pages(&mut s, tmp.path());
    plant(&mut s, tmp.path());
    all_rights(&mut s);
    let steps_before = steps(&s);
    let hello = json!({"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": PROTOCOL, "capabilities": {"elicitation": {}},
        "clientInfo": {"name": "x", "version": "1"}}});
    let project = s.config_doc().map(|d| {
        use seized_core::config_model as cm;
        cm::name(cm::assemblies(d, cm::AssemblyKind::Project)[0]).to_string()
    });
    let generate = call(
        "config.generate_schematic",
        json!({"project": project, "folder": tmp.path().display().to_string(), "name": "Made"}),
    );
    // The client's user allows it, then the agent cancels.
    let yes = json!({"jsonrpc": "2.0", "id": "ask-5",
        "result": {"action": "accept", "content": {"allow": true}}});
    let made = tmp
        .path()
        .join(format!("Made.{}", seized_store::project_file::PROJECT_EXT));
    let (told_steps, r) = told(
        &mut s,
        &[hello.clone(), generate.clone(), yes.clone(), cancel()],
    );
    assert_eq!(told_steps.len(), 1, "{r}");
    assert_eq!(r["structuredContent"]["error"], "cancelled", "{r}");
    assert_eq!(s.project_tree()["project"], "Plant");
    assert_eq!(steps(&s), steps_before, "with its undo history");
    assert!(!made.exists());
    let (told_steps, r) = told(&mut s, &[hello, generate, yes]);
    assert_eq!(told_steps.last(), Some(&(3, 3)), "{r}");
    assert_eq!(s.project_tree()["project"], "Made", "{r}");
}
