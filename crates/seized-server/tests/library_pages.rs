//! What the parts library's page asks of the server (T14.31; spec CLD-060 to CLD-069).

mod people;

use people::{Browser, Server};
use seized_core::command::{Change, Session};
use seized_core::object::Document;
use seized_core::parts;
use seized_core::parts_exchange::{self, LengthUnit};
use seized_core::props::PropertyRegistry;
use seized_core::value::Value as Stored;
use seized_server::CatalogExtra;
use serde_json::{Value, json};

/// An organization whose main administrator is a Designer of everything.
fn designer(s: &Server) -> Browser {
    s.person("ada@example.com", json!({"Free": {"name": "Acme"}}))
}

fn element(b: &Browser, kind: &str, key: &str, content: Value) -> Value {
    b.ok(
        "POST",
        "/library/elements",
        json!({"kind": kind, "key": key, "content": content}),
    )
}

fn properties(pairs: &[(&str, &str)]) -> Value {
    let map: serde_json::Map<String, Value> =
        pairs.iter().map(|(k, v)| ((*k).into(), json!(v))).collect();
    json!({ "properties": map })
}

fn path(e: &Value, what: &str) -> String {
    format!("/library/elements/{}{what}", e["id"].as_str().unwrap())
}

/// A package of `list`: part numbers, each an accessory of the first, with a type number.
fn package(list: &[(&str, &str)]) -> String {
    let mut doc = Document::new();
    let root = parts::new_database("Maker");
    let root_id = root.id;
    doc.insert(root);
    let mut s = Session::new(doc, PropertyRegistry::standard());
    let mut ids = Vec::new();
    for (number, type_number) in list {
        let (id, insert) = parts::new_part(&s.doc, root_id, number, "1").unwrap();
        s.commit("part", vec![insert]).unwrap();
        let mut values = vec![Change::set(
            id,
            "part.type_number",
            Stored::Text((*type_number).into()),
        )];
        if let Some(first) = ids.first() {
            values.push(Change::set(
                id,
                "part.part_is_accessory",
                Stored::Bool(true),
            ));
            let (_, row) = seized_core::part_structure::ACCESSORIES.add(
                &s.doc,
                *first,
                &[
                    (
                        seized_core::part_structure::ACC_PART_KEY,
                        Stored::Text((*number).into()),
                    ),
                    (
                        seized_core::part_structure::ACC_VARIANT_KEY,
                        Stored::Text("1".into()),
                    ),
                ],
            );
            values.push(row);
        }
        s.commit("values", values).unwrap();
        ids.push(id);
    }
    seized_store::parts_xml::to_xml(&parts_exchange::export(&s.doc, &ids, false, LengthUnit::Mm))
}

/// Sends a file as the page does.
fn sent(b: &Browser, method: &str, path: &str, body: &[u8]) -> Value {
    let path = format!("{}{path}", seized_core::cloud::API);
    let a = b.send(method, &path, &[("seized-page", "1")], body.to_vec());
    let text = String::from_utf8_lossy(&a.body);
    assert!(
        (200..300).contains(&a.status),
        "{path}: {} {text}",
        a.status
    );
    serde_json::from_str(&text).unwrap()
}

fn text_of(sheet: &Value, key: &str) -> String {
    sheet["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == key)
        .unwrap_or_else(|| panic!("no field {key}"))["value"]
        .as_str()
        .unwrap()
        .into()
}

#[test]
fn a_part_is_edited_on_its_sheet_and_its_versions_are_kept() {
    let s = Server::open();
    let b = designer(&s);
    let part = element(
        &b,
        "Part",
        "P.1",
        properties(&[
            ("part.type_number", "T1"),
            ("part.active_power", "3 furlongs"),
        ]),
    );
    assert_eq!(part["version"], "0.1");
    let sheet = b.get(&path(&part, "/sheet?language=en"));
    assert_eq!(text_of(&sheet, "part.type_number"), "T1");
    // What nobody can read is shown, and stays until somebody corrects it.
    assert_eq!(text_of(&sheet, "part.active_power"), "3 furlongs");
    let set = |stamp: &Value, key: &str, value: &str| {
        json!({"language": "en", "stamp": stamp,
            "steps": [{"Set": {"row": "", "values": {key: value}}}]})
    };
    let after = b.ok(
        "PUT",
        &path(&part, "/sheet"),
        set(&sheet["stamp"], "part.type_number", "T2"),
    );
    assert_eq!(after["content"]["properties"]["part.type_number"], "T2");
    assert_eq!(
        after["content"]["properties"]["part.active_power"],
        "3 furlongs"
    );
    assert!(!after["problems"].as_array().unwrap().is_empty());
    // Two at the same part: the second is told instead of undoing the first.
    b.refused(
        409,
        "PUT",
        &path(&part, "/sheet"),
        set(&sheet["stamp"], "part.type_number", "T3"),
    );
    let sheet = b.get(&path(&part, "/sheet"));
    let after = b.ok(
        "PUT",
        &path(&part, "/sheet"),
        set(&sheet["stamp"], "part.active_power", "3 kW"),
    );
    assert_eq!(after["problems"], json!([]));
    // CLD-062: releases and the draft after them have numbers.
    let one = b.ok("POST", &path(&part, "/release"), json!({}));
    assert_eq!(one["version"], "1.0");
    let edited = b.ok(
        "PUT",
        &path(&part, ""),
        properties(&[("part.type_number", "T4")]),
    );
    assert_eq!(edited["version"], "1.1");
    let history = b.get(&path(&part, "/history"));
    let versions: Vec<&str> = history
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["version"].as_str().unwrap())
        .collect();
    assert_eq!(versions, ["1.1", "1.0"]);
    // Discarding goes back to the release and its number.
    let back = b.ok("POST", &path(&part, "/discard"), json!({}));
    assert_eq!(back["version"], "1.0");
}

#[test]
fn a_placement_has_rows_and_a_document_has_no_sheet() {
    let s = Server::open();
    let b = designer(&s);
    let placement = element(&b, "Placement", "Door", json!({}));
    let sheet = b.get(&path(&placement, "/sheet"));
    let tab = &sheet["table"]["tab"];
    let key = sheet["table"]["blank"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["read_only"] == false && f["choices"] == json!([]) && f["yes_no"] == false)
        .unwrap()["key"]
        .clone();
    b.ok(
        "PUT",
        &path(&placement, "/sheet"),
        json!({"language": "en", "stamp": sheet["stamp"], "steps": [
            {"Add": {"tab": tab, "row": "new-1", "definition": ""}},
            {"Set": {"row": "new-1", "values": {key.as_str().unwrap(): "2"}}}]}),
    );
    let sheet = b.get(&path(&placement, "/sheet"));
    let rows = sheet["table"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let field = rows[0]["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["key"] == key)
        .unwrap();
    assert!(field["value"].as_str().unwrap().starts_with('2'), "{field}");
    let list = element(&b, "AccessoryList", "Clips", json!({}));
    b.refused(400, "GET", &path(&list, "/sheet"), Value::Null);
}

#[test]
fn a_package_goes_into_a_collection() {
    let s = Server::open();
    let b = designer(&s);
    let post = |query: &str, xml: &str| {
        sent(
            &b,
            "POST",
            &format!("/library/packages?{query}"),
            xml.as_bytes(),
        )
    };
    let done = post(
        "name=New&release=true",
        &package(&[("A.1", "T1"), ("A.2", "T2")]),
    );
    assert_eq!(done["parts"], 2);
    assert_eq!(done["invalid"], json!([]));
    assert_eq!(done["collection"]["parts"], json!(["A.1", "A.2"]));
    let found = b.ok(
        "POST",
        "/library/search",
        json!({"kind": "Part", "released_only": true}),
    );
    assert_eq!(found.as_array().unwrap().len(), 2);
    // CLD-064 AC: an unknown unit gives an Invalid element, which is not released.
    let odd = package(&[("A.3", "T3")]).replace(
        "type_number=\"T3\"",
        "type_number=\"T3\" active_power=\"3 furlongs\"",
    );
    let id = done["collection"]["id"].as_str().unwrap();
    let more = post(&format!("collection={id}&release=true"), &odd);
    assert_eq!(more["invalid"].as_array().unwrap().len(), 1, "{more}");
    assert_eq!(more["collection"]["parts"], json!(["A.1", "A.2", "A.3"]));
    let drafts = b.ok(
        "POST",
        "/library/search",
        json!({"kind": "Part", "valid": false}),
    );
    assert_eq!(drafts[0]["key"], "A.3");
}

#[test]
fn a_catalog_part_brings_what_belongs_to_it_and_keeps_the_librarys_own() {
    let s = Server::open();
    let b = designer(&s);
    let macro_file = s.dir().join("valve.sschwm");
    std::fs::write(&macro_file, b"macro").unwrap();
    seized_server::load_catalog(
        s.dir(),
        &package(&[("VALVE/1", "V1"), ("CLIP.1", "C1"), ("CLIP.2", "C2")]),
        &[CatalogExtra {
            number: "VALVE/1".into(),
            variant: "1".into(),
            macro_file: Some(macro_file),
            ..Default::default()
        }],
        None,
    )
    .unwrap();
    // CLD-061 AC: four characters ask nobody.
    let asked = |text: &str| b.get(&format!("/library/portal?text={text}"));
    assert_eq!(asked("VALV")["total"], 0);
    let hit = asked("VALVE");
    assert_eq!(hit["total"], 1, "{hit}");
    let id = hit["rows"][0]["id"].as_str().unwrap();
    element(
        &b,
        "Part",
        "VALVE/1",
        properties(&[("part.type_number", "old"), ("part.order_number", "ours")]),
    );
    let offer = b.get(&format!("/library/catalog/{id}"));
    assert_eq!(offer["has_macro"], true);
    let offered = offer["parts"].as_array().unwrap();
    assert_eq!(offered.len(), 3);
    let main = offered.iter().find(|p| p["number"] == "VALVE/1").unwrap();
    assert_eq!(main["required"], true);
    assert_eq!(main["overwrites"], json!(["Type number: old → V1"]));
    let done = b.ok(
        "POST",
        &format!("/library/catalog/{id}"),
        json!({"parts": ["CLIP.1"], "macros": true, "manufacturer": true}),
    );
    assert_eq!(done["parts"], 2);
    let all = b.ok("POST", "/library/search", json!({}));
    let find = |key: &str| all.as_array().unwrap().iter().find(|e| e["key"] == key);
    let valve = &find("VALVE/1").unwrap()["content"];
    assert_eq!(valve["properties"]["part.type_number"], "V1");
    assert_eq!(valve["properties"]["part.order_number"], "ours");
    assert_eq!(
        valve["entries"],
        json!([{"part": "CLIP.1", "variant": "1"}])
    );
    assert!(find("CLIP.2").is_none());
    let file = valve["properties"]["part.schematic_macro"]
        .as_str()
        .unwrap();
    assert_eq!(file, "VALVE_1.sschwm");
    let document = &find(file).unwrap()["content"];
    assert_eq!(document["properties"]["library.origin"], "catalog");
}

#[test]
fn the_storage_in_use_is_shown_by_product() {
    let s = Server::open();
    let b = designer(&s);
    sent(&b, "PUT", "/library/documents/sheet.txt", b"12345");
    let used = b.get("/organization/storage");
    assert_eq!(used["total"], 5);
    assert!(used["limit"].as_u64().unwrap() > 5);
    let library = used["products"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p[0] == "Library")
        .unwrap();
    assert_eq!(library[1], 5);
}

#[test]
fn filters_and_columns_belong_to_the_member() {
    let s = Server::open();
    let b = designer(&s);
    b.ok(
        "PUT",
        "/library/filters",
        json!({"name": "Mine & yours", "search": {"text": "valve"}}),
    );
    b.ok(
        "DELETE",
        "/library/filters?name=Mine%20%26%20yours",
        Value::Null,
    );
    assert_eq!(b.get("/library/filters"), json!([]));
    let wanted = json!({"comma": true, "places": 1, "columns": ["part.type_number"]});
    b.ok("PUT", "/library/settings", wanted.clone());
    assert_eq!(b.get("/library/settings"), wanted);
}
