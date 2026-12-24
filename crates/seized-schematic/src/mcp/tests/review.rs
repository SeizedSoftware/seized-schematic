//! Checkpoints saved with the project and the review of steps that build on each other
//! (MCP-011).

use super::*;
use seized_core::object::ObjectId;
use seized_store::project_file::OpenMode;

fn call(s: &mut AppState, session: &str, name: &str, args: J) -> J {
    let r = s.handle_mcp_http(&request(Some("W"), Some(session), tool(name, args)));
    body(&r)["result"]["structuredContent"].clone()
}

/// A text of `page` written by the agent, with its id.
fn text(s: &mut AppState, session: &str, page: ObjectId, k: usize) -> String {
    let r = call(
        s,
        session,
        "page.add_text",
        add_text(&page, k)["arguments"].clone(),
    );
    r["id"].as_str().unwrap().to_string()
}

fn write(s: &mut AppState, session: &str, id: &str, text: &str) {
    let r = call(
        s,
        session,
        "object.set_property",
        json!({"id": id, "key": seized_core::text::CONTENT_KEY, "value": text}),
    );
    assert!(r["error"].is_null(), "{r}");
}

/// The last step made.
fn last(s: &AppState) -> u64 {
    s.session().unwrap().history.top_seq()
}

fn decisions(s: &mut AppState, session: &str) -> Vec<String> {
    call(s, session, "checkpoint.review", json!({"name": "cp"}))["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x["decision"].as_str().unwrap().to_string())
        .collect()
}

#[test]
fn a_checkpoint_survives_closing_the_project() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (page, _) = two_clients(&mut s, tmp.path(), 0);
    let w = session(&mut s, "W");
    let kept = text(&mut s, &w, page, 1);
    let deleted = text(&mut s, &w, page, 2);
    let r = call(&mut s, &w, "checkpoint.set", json!({"name": "cp"}));
    assert_eq!(r["saved"], true, "{r}");
    write(&mut s, &w, &kept, "changed");
    call(&mut s, &w, "objects.delete", json!({"ids": [deleted]}));
    text(&mut s, &w, page, 3);

    let path = s.project_path().unwrap();
    s.open_project(&path, OpenMode::Default).unwrap();
    assert!(steps(&s).is_empty(), "a new undo history");
    let list = call(&mut s, &w, "checkpoint.list", json!({}));
    assert_eq!(list["checkpoints"][0]["name"], "cp", "{list}");
    assert!(list["checkpoints"][0]["steps_after"].is_null(), "{list}");
    let d = call(&mut s, &w, "checkpoint.diff", json!({"name": "cp"}));
    assert_eq!(d["all_steps_known"], false);
    for what in ["created", "changed", "deleted"] {
        // Not the page: its modification date changes with the second the steps fall in.
        let objects = d["diff"][what].as_array().unwrap();
        let texts = objects.iter().filter(|o| o["class"] == "text").count();
        assert_eq!(texts, 1, "{what}: {d}");
    }
    // Whose work it was is not known any more, so the user is asked.
    let revert = tool("checkpoint.revert", json!({"name": "cp"}));
    let r = s.handle_mcp_http(&request(Some("W"), Some(&w), revert));
    assert_eq!(r.status, 0, "held");
    s.answer_mcp(true);
    assert_eq!(contents(&s, page), ["Device 1", "Device 2"]);
    assert_eq!(steps(&s).len(), 1);
    s.undo(1).unwrap();
    assert_eq!(contents(&s, page), ["Device 3", "changed"]);
    // Set again under its name it replaces the old one, and deleted it leaves no files.
    call(&mut s, &w, "checkpoint.set", json!({"name": "cp"}));
    let folder = s.project.as_ref().unwrap().db_path();
    let folder = folder.parent().unwrap().join("checkpoints");
    let files = || std::fs::read_dir(&folder).unwrap().count();
    assert_eq!(files(), 2);
    call(&mut s, &w, "checkpoint.delete", json!({"name": "cp"}));
    assert_eq!(files(), 0);
    let list = call(&mut s, &w, "checkpoint.list", json!({}));
    assert_eq!(list["checkpoints"], json!([]));
}

#[test]
fn rejecting_a_step_takes_what_builds_on_it_and_leaves_what_later_steps_set() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (page, _) = two_clients(&mut s, tmp.path(), 0);
    let w = session(&mut s, "W");
    let a = text(&mut s, &w, page, 1);
    call(&mut s, &w, "checkpoint.set", json!({"name": "cp"}));
    write(&mut s, &w, &a, "one");
    let one = last(&s);
    write(&mut s, &w, &a, "two");
    let two = last(&s);
    let b = text(&mut s, &w, page, 2);
    let made = last(&s);
    write(&mut s, &w, &b, "B");
    let c = text(&mut s, &w, page, 3);
    // The first of two values is overtaken: nothing to take back, and the second stays.
    let before = last(&s);
    assert!(s.reject_steps(&[one]).unwrap().is_empty());
    assert_eq!(last(&s), before);
    assert!(contents(&s, page).contains(&"two".to_string()));
    // Without the second either, the text is as it was before both.
    s.reject_steps(&[two]).unwrap();
    assert!(contents(&s, page).contains(&"Device 1".to_string()));
    // The text's creation takes its change along, and nothing else.
    let along = s.reject_steps(&[made]).unwrap();
    assert_eq!(along, ["Agent writer: object.set_property"]);
    assert_eq!(contents(&s, page), ["Device 1", "Device 3"]);
    assert_eq!(
        decisions(&mut s, &w),
        ["rejected", "rejected", "rejected", "rejected", "pending"]
    );
    // Undone, the rejected steps are up for review again.
    s.undo(1).unwrap();
    assert_eq!(
        decisions(&mut s, &w),
        ["rejected", "rejected", "pending", "pending", "pending"]
    );
    s.redo(1).unwrap();
    // What the user built on a step keeps it.
    let id = ObjectId(c.parse().unwrap());
    let lang = s.lang.clone();
    let mine = seized_core::value::MlText::single(lang, "mine");
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit(
            "Edit text",
            vec![seized_core::command::Change::SetProp {
                id,
                key: seized_core::text::CONTENT_KEY.into(),
                slot: 0,
                value: Some(Value::MlText(mine)),
            }],
        )
        .unwrap();
    s.open_review("writer", "cp").unwrap();
    let rows = s.review_rows();
    assert_eq!(rows.len(), 1);
    let e = s.reject_steps(&[rows[0].seq]).unwrap_err();
    assert!(e.contains("Edit text"), "{e}");
    assert!(contents(&s, page).contains(&"mine".to_string()));
}

#[test]
fn an_agent_is_told_what_the_user_decided() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (page, _) = two_clients(&mut s, tmp.path(), 0);
    let w = session(&mut s, "W");
    text(&mut s, &w, page, 1);
    let first = last(&s);
    text(&mut s, &w, page, 2);
    let second = last(&s);
    s.take_notifications(&w);
    s.accept_step(first);
    s.reject_steps(&[second]).unwrap();
    let told: Vec<J> = s
        .take_notifications(&w)
        .into_iter()
        .filter(|n| n["method"] == "notifications/message")
        .map(|n| n["params"]["data"].clone())
        .collect();
    let label = "Agent writer: page.add_text";
    assert_eq!(
        told,
        [
            json!({"step": first, "label": label, "decision": "accepted"}),
            json!({"step": second, "label": label, "decision": "rejected"}),
        ]
    );
}
