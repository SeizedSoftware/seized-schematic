//! The fixes check messages offer and what `explain` says (MCP-007).

use super::*;
use seized_core::check::numbers as n;
use seized_core::command::Change;
use seized_core::function;
use seized_core::object::ObjectId;

const COIL: &str = "electrical_engineering/coils_contacts_and_protective_circuits/coil/coil_2_connection_points/coil_general";
const TERMINAL: &str = "electrical_engineering/terminals_and_plugs/terminal/terminals_2_connection_points/terminal_general_2_connection_points";

fn call(s: &mut AppState, session: &str, name: &str, args: J) -> J {
    let r = body(&s.handle_mcp_http(&request(Some("W"), Some(session), tool(name, args))));
    r["result"]["structuredContent"].clone()
}

/// A device on `page`, placed as an agent places it, then `set` on it.
fn device(
    s: &mut AppState,
    w: &str,
    page: ObjectId,
    (tag, definition): (&str, &str),
    x: f64,
    set: &[(&'static str, Value)],
) -> ObjectId {
    let r = call(
        s,
        w,
        "symbol.place",
        json!({"page": page.0.to_string(), "library": "IEC_Symbol", "number": 17,
            "x": x, "y": 180, "device_identifier": tag}),
    );
    let id = ObjectId::parse(r["id"].as_str().unwrap()).unwrap();
    let cs = std::iter::once((
        seized_core::connection::DEFINITION_KEY,
        Value::Text(definition.into()),
    ))
    .chain(set.iter().cloned())
    .map(|(k, v)| Change::set(id, k, v))
    .collect();
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit("set", cs)
        .unwrap();
    id
}

fn messages(s: &mut AppState, w: &str, number: u32) -> Vec<J> {
    let r = call(s, w, "checks.run", json!({"numbers": [number]}));
    r["messages"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .clone()
}

/// Every fix of the first message `number` takes that message away, each run as one batch
/// and undone again; returns the fixes' titles.
fn each_fix_works(s: &mut AppState, w: &str, number: u32) -> Vec<String> {
    let before = messages(s, w, number);
    let m = before
        .first()
        .unwrap_or_else(|| panic!("{number} is not raised"));
    let fixes = m["fixes"].as_array().unwrap();
    assert!(!fixes.is_empty(), "{number} offers no fix: {m}");
    let mut titles = Vec::new();
    for f in fixes {
        s.handle_mcp_http(&request(
            Some("W"),
            Some(w),
            tool("batch", json!({"calls": f["calls"]})),
        ));
        while s.step_mcp() {}
        let done = finished(s);
        assert_eq!(done["result"]["isError"], false, "{f}: {done}");
        let after = messages(s, w, number);
        assert!(after.len() < before.len(), "{f} left {after:?}");
        call(s, w, "history.undo", json!({}));
        assert_eq!(messages(s, w, number).len(), before.len());
        titles.push(f["title"].as_str().unwrap().to_string());
    }
    titles
}

#[test]
fn the_fixes_of_a_message_take_it_away() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (page, _) = two_clients(&mut s, tmp.path(), 0);
    let w = session(&mut s, "W");
    // Two coils of one tag.
    device(&mut s, &w, page, ("K1", COIL), 60.0, &[]);
    device(&mut s, &w, page, ("K1", COIL), 80.0, &[]);
    let t = each_fix_works(&mut s, &w, 15001);
    assert!(t[0].contains("K2"), "{t:?}");
    // A device without a main function.
    let aux = (function::MAIN_KEY, Value::Bool(false));
    device(&mut s, &w, page, ("K7", COIL), 100.0, &[aux]);
    each_fix_works(&mut s, &w, 6003);
    // Lower case letters in the tag, where only capitals may be.
    device(&mut s, &w, page, ("k9", COIL), 120.0, &[]);
    s.settings
        .set("project.devices.uppercase", Value::Bool(true))
        .unwrap();
    each_fix_works(&mut s, &w, 15004);
    // Two terminals 1 in one strip.
    let one = (
        seized_core::terminal::DESIGNATION_KEY,
        Value::Text("1".into()),
    );
    device(
        &mut s,
        &w,
        page,
        ("X1", TERMINAL),
        140.0,
        std::slice::from_ref(&one),
    );
    device(&mut s, &w, page, ("X1", TERMINAL), 160.0, &[one]);
    let t = each_fix_works(&mut s, &w, n::TERMINAL_DUPLICATE);
    assert!(t[0].ends_with('2'), "{t:?}");
}

#[test]
fn a_connection_a_number_and_a_block_property_are_explained() {
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    let (page, _) = two_clients(&mut s, tmp.path(), 0);
    let w = session(&mut s, "W");
    let k = device(&mut s, &w, page, ("K12", COIL), 60.0, &[]);
    let e = call(&mut s, &w, "explain", json!({"id": k.0.to_string()}));
    assert_eq!(e["numbering"]["before_the_counter"], "K", "{e}");
    assert_eq!(e["numbering"]["counter"], 12);
    // A block property: its format and what it read.
    use seized_core::block_format as bf;
    let format = bf::BlockFormat::of_property(seized_core::identifier::Block::Device.key());
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit(
            "format",
            vec![Change::SetProp {
                id: k,
                key: bf::FORMAT_KEY.into(),
                slot: 1,
                value: Some(Value::Text(format.to_text())),
            }],
        )
        .unwrap();
    let e = call(
        &mut s,
        &w,
        "explain",
        json!({"id": k.0.to_string(), "property": bf::VALUE_KEY, "index": 1}),
    );
    assert_eq!(e["value"], "K12", "{e}");
    assert_eq!(e["how"], "block_format");
    assert_eq!(e["reads"][0]["text"], "K12");
    assert_eq!(e["reads"][0]["objects"][0], k.0.to_string());
    // A coil below it is joined by a connection; its colour comes from a definition point.
    let r = call(
        &mut s,
        &w,
        "symbol.place",
        json!({"page": page.0.to_string(), "library": "IEC_Symbol", "number": 17,
            "x": 60, "y": 120, "device_identifier": "K13"}),
    );
    assert!(r["id"].is_string(), "{r}");
    let doc = &s.session().unwrap().doc;
    let c = seized_core::connection::connections(doc)
        .next()
        .expect("a connection")
        .0
        .id
        .0
        .to_string();
    let r = call(
        &mut s,
        &w,
        "connection.set",
        json!({"ids": [c], "color": "BK"}),
    );
    let e = call(&mut s, &w, "explain", json!({"id": c}));
    let x = &e["connection"];
    assert_eq!(x["course_mm"].as_array().map(Vec::len), Some(1), "{r} {e}");
    let point = &x["definition_points"][0];
    assert!(point.is_string(), "{r} {e}");
    let color = x["values"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["value"] == "BK")
        .unwrap();
    assert_eq!(color["from"], "definition_point");
    assert_eq!(&color["id"], point);
    assert!(x["numbering"]["scheme"].is_string());
}
