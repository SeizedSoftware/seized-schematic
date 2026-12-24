//! The part editor of the browser (T14.31; CLD-039), driven as browsers drive it.

mod people;

use people::{Browser, Server, id};
use serde_json::{Value, json};

struct Db {
    s: Server,
    admin: Browser,
    guest: Browser,
    id: String,
}

impl Db {
    fn new() -> Db {
        let s = Server::open();
        let admin = s.company_of("Acme", "a@example.com");
        let me = id(&admin.member("a@example.com"));
        let guest = s.member(&admin, "g@example.com");
        for (who, role) in [
            (me, "Designer"),
            (id(&admin.member("g@example.com")), "User"),
        ] {
            admin.ok(
                "POST",
                "/members/roles",
                json!({"members": [who], "roles": {"DataManagement": role}}),
            );
        }
        let id = id(&admin.ok(
            "POST",
            "/parts-databases",
            json!({"name": "Company", "description": ""}),
        ));
        let db = Db {
            s,
            admin,
            guest,
            id,
        };
        for number in ["SIE.1", "SIE.CLIP"] {
            db.admin.ok(
                "POST",
                &db.path("/parts"),
                json!({"number": number, "variant": "1", "properties": {}}),
            );
        }
        db
    }

    fn path(&self, rest: &str) -> String {
        format!("/parts-databases/{}{rest}", self.id)
    }

    fn sheet(&self, number: &str, language: &str) -> Value {
        self.admin.get(&self.path(&format!(
            "/sheet?number={number}&variant=1&language={language}"
        )))
    }

    fn change(&self, number: &str, steps: Value) -> (u16, Value) {
        let revision = self.sheet(number, "en")["revision"].clone();
        self.admin.call(
            "PUT",
            &self.path("/sheet"),
            json!({"number": number, "variant": "1", "revision": revision, "steps": steps}),
        )
    }
}

fn field<'a>(fields: &'a Value, key: &str) -> Vec<&'a Value> {
    fields
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["key"] == key)
        .collect()
}

fn table<'a>(sheet: &'a Value, tab: &str) -> &'a Value {
    sheet["tables"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["tab"] == tab)
        .unwrap()
}

#[test]
fn every_tab_of_a_part_is_edited() {
    let db = Db::new();
    // Properties, those with several values sorted among themselves.
    let (status, answer) = db.change(
        "SIE.1",
        json!([{"Set": {"row": "", "values": {
            "part.generic_product_group": "electrical_engineering",
            "part.erp_pdm_number_n[1]": "A", "part.erp_pdm_number_n[2]": "B",
        }}}]),
    );
    assert_eq!(status, 200, "{answer}");
    let (status, answer) = db.change(
        "SIE.1",
        json!([
            {"Order": {"row": "", "key": "part.erp_pdm_number_n", "slots": [2, 0, 1]}},
            {"Set": {"row": "", "values": {"part.erp_pdm_number_n[2]": "C"}}},
        ]),
    );
    assert_eq!(status, 200, "{answer}");
    let sheet = db.sheet("SIE.1", "de");
    let numbers: Vec<&str> = field(&sheet["properties"], "part.erp_pdm_number_n")
        .iter()
        .map(|f| f["value"].as_str().unwrap())
        .collect();
    assert_eq!(numbers, ["B", "C", "A"]);
    // Names are in the page's language, and a list offers the groups of the discipline.
    let number = &field(&sheet["properties"], "part.part_number")[0];
    assert_eq!(
        (&number["name"], &number["read_only"]),
        (&json!("Artikelnummer"), &json!(true))
    );
    let group = &field(&sheet["properties"], "part.product_group")[0];
    assert!(group["choices"].as_array().unwrap().len() > 5);

    // Rows: a function template, accessories, a drilling pattern; added, filled and moved in
    // one step after another of the same Save.
    let found = db.admin.get("/function-definitions?find=coil");
    let definition = &found[0]["key"];
    let (status, answer) = db.change(
        "SIE.1",
        json!([
            {"Add": {"tab": "Templates", "row": "new-1", "definition": definition}},
            {"Set": {"row": "new-1", "values": {"func_tpl.connection_point_designations[1]": "A1"}}},
            {"Add": {"tab": "Accessories", "row": "new-2"}},
            {"Set": {"row": "new-2", "values": {"part_acc.part_number_name": "SIE.CLIP", "part_acc.variant": "1"}}},
            {"Add": {"tab": "Accessories", "row": "new-3"}},
            {"Set": {"row": "new-3", "values": {"part_acc.part_number_name": "SIE.MARK", "part_acc.variant": "1"}}},
            {"Move": {"row": "new-3", "up": true}},
            {"Add": {"tab": "Drilling", "row": "new-4"}},
            {"Set": {"row": "new-4", "values": {"drill_ref.name_drilling_pattern": "Two holes"}}},
        ]),
    );
    assert_eq!(status, 200, "{answer}");
    let sheet = db.sheet("SIE.1", "en");
    let labels = |tab: &str| -> Vec<String> {
        table(&sheet, tab)["rows"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["label"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(labels("Accessories"), ["SIE.MARK (1)", "SIE.CLIP (1)"]);
    assert_eq!(labels("Drilling"), ["Two holes"]);
    assert_eq!(labels("Templates").len(), 1);
    let row = &table(&sheet, "Accessories")["rows"][0]["id"];
    assert_eq!(db.change("SIE.1", json!([{"Remove": {"row": row}}])).0, 200);
    assert_eq!(
        table(&db.sheet("SIE.1", "en"), "Accessories")["rows"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn a_refused_step_leaves_the_part_as_it_was() {
    // CLD-039 AC: a part flagged as accessory refuses to accept child accessories.
    let db = Db::new();
    let (status, answer) = db.change(
        "SIE.CLIP",
        json!([
            {"Set": {"row": "", "values": {"part.part_is_accessory": "yes"}}},
            {"Add": {"tab": "Accessories", "row": "new-1"}},
        ]),
    );
    assert_eq!(status, 400);
    assert!(
        answer["error"]
            .as_str()
            .unwrap()
            .contains("cannot have accessories"),
        "{answer}"
    );
    assert_eq!(db.sheet("SIE.CLIP", "en")["accessory"], false);
    // A row of another part, an unknown property and a value that is none.
    for (step, why) in [
        (
            json!({"Remove": {"row": "0190a0a0-0000-7000-8000-000000000000"}}),
            "The row is gone",
        ),
        (
            json!({"Set": {"row": "", "values": {"part.nothing": "1"}}}),
            "is no property",
        ),
        (
            json!({"Set": {"row": "", "values": {"part.erp_pdm_number_n[99]": "1"}}}),
            "is no property",
        ),
        (
            json!({"Add": {"tab": "Templates", "row": "n", "definition": "none"}}),
            "No function definition",
        ),
    ] {
        let (status, answer) = db.change("SIE.1", json!([step]));
        assert_eq!(status, 400, "{answer}");
        assert!(answer["error"].as_str().unwrap().contains(why), "{answer}");
    }
}

#[test]
fn a_change_made_on_an_older_revision_is_refused() {
    let db = Db::new();
    let old = db.sheet("SIE.1", "en")["revision"].clone();
    assert_eq!(
        db.change(
            "SIE.1",
            json!([{"Set": {"row": "", "values": {"part.type_number": "1"}}}])
        )
        .0,
        200
    );
    let (status, _) = db.admin.call(
        "PUT",
        &db.path("/sheet"),
        json!({"number": "SIE.1", "variant": "1", "revision": old, "steps": []}),
    );
    assert_eq!(status, 409);
}

#[test]
fn accessory_placements_are_records_with_rows() {
    let db = Db::new();
    db.admin
        .ok("POST", &db.path("/placements"), json!({"name": "Lateral"}));
    let again = db
        .admin
        .call("POST", &db.path("/placements"), json!({"name": "Lateral"}));
    assert_eq!(again.0, 400);
    let revision = db.sheet("SIE.1", "en")["revision"].clone();
    db.admin.ok(
        "PUT",
        &db.path("/placements"),
        json!({"name": "Lateral", "revision": revision, "steps": [
            {"Add": {"tab": "Placement", "row": "n"}},
            {"Set": {"row": "n", "values": {"acc_item.installation_variant": "2"}}},
        ]}),
    );
    let all = db.admin.get(&db.path("/placements"));
    assert_eq!(all[0]["table"]["rows"].as_array().unwrap().len(), 1);
    // The accessory rows of parts offer it.
    let sheet = db.sheet("SIE.1", "en");
    let offered = &field(
        &table(&sheet, "Accessories")["blank"],
        "part_acc.accessory_placement",
    )[0]["choices"];
    assert_eq!(offered[0]["value"], "Lateral");
    db.admin
        .ok("DELETE", &db.path("/placements?name=Lateral"), json!(null));
    assert_eq!(db.admin.get(&db.path("/placements")), json!([]));
}

#[test]
fn only_who_may_upload_changes_a_part_and_other_organizations_see_none() {
    let db = Db::new();
    let sheet = db.path("/sheet?number=SIE.1&variant=1");
    assert_eq!(db.guest.call("GET", &sheet, json!(null)).0, 200);
    for (method, path, body) in [
        (
            "PUT",
            "/sheet",
            json!({"number": "SIE.1", "variant": "1", "revision": 3, "steps": []}),
        ),
        ("POST", "/placements", json!({"name": "X"})),
        (
            "PUT",
            "/placements",
            json!({"name": "X", "revision": 3, "steps": []}),
        ),
        ("DELETE", "/placements?name=X", json!(null)),
    ] {
        assert_eq!(
            db.guest.call(method, &db.path(path), body).0,
            403,
            "{method} {path}"
        );
    }
    let other = db.s.company_of("Other", "o@example.com");
    other.ok(
        "POST",
        "/members/roles",
        json!({"members": [id(&other.member("o@example.com"))], "roles": {"DataManagement": "Admin"}}),
    );
    assert_eq!(other.call("GET", &sheet, json!(null)).0, 404);
    assert_eq!(
        other.call("GET", &db.path("/placements"), json!(null)).0,
        404
    );
}
