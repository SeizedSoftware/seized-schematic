//! The parts catalog portal driven through the client, in-process (T9.13, ADR-0151).

mod people;

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{
    CatalogSearch, DataType, Feedback, NewAccount, PartRequest, PortalAccess, Transport,
};
use seized_core::cloud_access::Role;
use seized_core::command::{Change, Session};
use seized_core::object::Document;
use seized_core::parts;
use seized_core::parts_exchange::{self, LengthUnit};
use seized_core::props::PropertyRegistry;
use seized_core::value::{Lang, MlText, Value};
use seized_server::{CatalogExtra, InProcess};

/// A manufacturer's package: `parts` as (number, type number, description), the first having
/// the second as accessory.
fn package(parts_: &[(&str, &str, &str)]) -> String {
    let mut doc = Document::new();
    let root = parts::new_database("ACME");
    let root_id = root.id;
    doc.insert(root);
    let mut s = Session::new(doc, PropertyRegistry::standard());
    let mut ids = Vec::new();
    for (number, type_number, description) in parts_ {
        let (id, insert) = parts::new_part(&s.doc, root_id, number, "1").unwrap();
        s.commit("part", vec![insert]).unwrap();
        s.commit(
            "values",
            vec![
                Change::set(id, "part.type_number", Value::Text(type_number.to_string())),
                Change::set(id, parts::MANUFACTURER_KEY, Value::Text("ACME".into())),
                Change::set(
                    id,
                    "part.description",
                    Value::MlText(MlText(
                        [(Lang("en".into()), description.to_string())].into(),
                    )),
                ),
            ],
        )
        .unwrap();
        ids.push(id);
    }
    let pkg = parts_exchange::export(&s.doc, &ids, false, LengthUnit::Mm);
    seized_store::parts_xml::to_xml(&pkg)
}

#[test]
fn the_catalog_is_searched_paged_and_used_by_members_with_access() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let mut rows = vec![
        ("ACME.V1", "VLV-1", "Valve with fuse"),
        ("ACME.V2", "VLV-2", "Blue valve with fuse"),
        ("ACME.F1", "FS-1", "Fuse holder"),
        ("ACME.V3", "VLV-3", "Valve"),
    ];
    let filler: Vec<(String, String, String)> = (0..46)
        .map(|k| {
            (
                format!("ACME.R{k:02}"),
                format!("R-{k}"),
                "Relay".to_string(),
            )
        })
        .collect();
    rows.extend(
        filler
            .iter()
            .map(|(a, b, c)| (a.as_str(), b.as_str(), c.as_str())),
    );
    let macro_file = tmp.path().join("v1.sschwm");
    std::fs::write(&macro_file, b"macro").unwrap();
    let loaded = seized_server::load_catalog(
        &data,
        &package(&rows),
        &[CatalogExtra {
            number: "ACME.V1".into(),
            variant: "1".into(),
            macro_file: Some(macro_file),
            graphics_3d: true,
            conformant: true,
            data_sheet: Some("https://acme.example/v1".into()),
            ..Default::default()
        }],
        None,
    )
    .unwrap();
    assert_eq!(loaded, 50);
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server.clone(), &token);
    // CLD-042 AC: `valve +fuse -blue` requires fuse and excludes blue.
    let hits = admin
        .search_catalog(&CatalogSearch {
            query: "valve +fuse -blue".into(),
            ..Default::default()
        })
        .unwrap();
    let numbers: Vec<&str> = hits.rows.iter().map(|p| p.number.as_str()).collect();
    assert_eq!(
        numbers,
        vec!["ACME.V1", "ACME.F1"],
        "the valve scores higher"
    );
    // Filters: data types and conformance.
    let with_macro = admin
        .search_catalog(&CatalogSearch {
            data_types: vec![DataType::LogicMacro],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(with_macro.total, 1);
    let v1 = &with_macro.rows[0];
    assert!(seized_core::catalog::offers_macro(v1) && seized_core::catalog::offers_viewer(v1));
    assert_eq!(v1.type_number, "VLV-1");
    assert!(
        admin
            .search_catalog(&CatalogSearch {
                conformant_only: true,
                ..Default::default()
            })
            .unwrap()
            .total
            == 1
    );
    // CLD-045 AC: 50 hits on 20-row pages; select-all takes the 20 shown.
    let page = admin.search_catalog(&CatalogSearch::default()).unwrap();
    assert_eq!((page.total, page.rows.len()), (50, 20));
    let last = admin
        .search_catalog(&CatalogSearch {
            page: 2,
            ..Default::default()
        })
        .unwrap();
    assert_eq!(last.rows.len(), 10);
    // Detail, package and macro.
    assert_eq!(admin.catalog_part(&v1.id).unwrap().number, "ACME.V1");
    let pkg = tmp.path().join("v1.xml");
    admin.catalog_package(&v1.id, &pkg).unwrap();
    let element =
        seized_store::parts_xml::from_xml(&std::fs::read_to_string(&pkg).unwrap()).unwrap();
    assert_eq!(element.name, "parts-package");
    let m = tmp.path().join("got.sschwm");
    admin.catalog_macro(&v1.id, &m).unwrap();
    assert_eq!(std::fs::read(&m).unwrap(), b"macro");
    assert!(
        admin.catalog_macro(&hits.rows[1].id, &m).is_err(),
        "no macro there"
    );
    // Download list.
    admin
        .set_download_list(&[v1.id.clone(), hits.rows[1].id.clone()])
        .unwrap();
    assert_eq!(admin.download_list().unwrap().len(), 2);
    // CLD-049: feedback only with consent.
    let mut f = Feedback {
        kind: "Wrong data".into(),
        text: "The type number is old".into(),
        consent: false,
    };
    assert!(admin.send_feedback(&v1.id, &f).is_err());
    f.consent = true;
    admin.send_feedback(&v1.id, &f).unwrap();
    // CLD-050: a failed search offers a request with the term; the organization sees it.
    let none = admin
        .search_catalog(&CatalogSearch {
            query: "+ZX-9000".into(),
            ..Default::default()
        })
        .unwrap();
    assert_eq!(none.total, 0);
    let mut r = seized_core::catalog::request_from_search("+ZX-9000");
    assert_eq!(r.part_number, "ZX-9000");
    r.manufacturer = "ACME".into();
    assert!(admin.request_part(&r).is_err(), "consent first");
    r.consent = true;
    admin.request_part(&r).unwrap();
    // CLD-041 AC: a member with no portal role uses no portal.
    let member = admin
        .add_account(&NewAccount {
            email: "u@example.com".into(),
            name: "U".into(),
            role: Role::User,
        })
        .unwrap();
    let user = Client::with(
        server.clone(),
        &admin.token_for(&member.id, None).unwrap().secret,
    );
    assert_eq!(user.part_requests().unwrap().len(), 1, "organization-wide");
    assert!(user.portal_access().unwrap().portal);
    admin
        .set_portal_access(
            &member.id,
            &PortalAccess {
                portal: false,
                requests: false,
            },
        )
        .unwrap();
    assert!(!user.portal_access().unwrap().portal);
    assert!(user.search_catalog(&CatalogSearch::default()).is_err());
    assert!(
        user.request_part(&PartRequest {
            manufacturer: "ACME".into(),
            part_number: "X".into(),
            consent: true,
            ..Default::default()
        })
        .is_err()
    );
    // Loading again replaces, it does not double.
    seized_server::load_catalog(&data, &package(&rows[..1]), &[], None).unwrap();
    assert_eq!(
        admin
            .search_catalog(&CatalogSearch::default())
            .unwrap()
            .total,
        50
    );
}

/// A person with the portal, on a server whose catalog has four valves and a fuse.
fn stocked() -> (people::Server, people::Browser) {
    let s = people::Server::open();
    let b = s.person(
        "a@example.com",
        serde_json::json!({"Free": {"name": "Acme"}}),
    );
    let drawing = s.dir().join("valve.dxf");
    std::fs::write(&drawing, b"0\nEOF\n").unwrap();
    let picture = s.dir().join("valve.sschwm");
    std::fs::write(&picture, b"macro").unwrap();
    let extra = |number: &str, dxf: bool, graphics: bool| CatalogExtra {
        number: number.into(),
        variant: "1".into(),
        dxf_file: dxf.then(|| drawing.clone()),
        graphics: graphics.then(|| picture.clone()).into_iter().collect(),
        catalog: "Valves 2026".into(),
        classes: vec!["ECLASS 27-37-10-03".into()],
        ..Default::default()
    };
    // What draws the pictures: the program's answer for one macro.
    let program: seized_server::Run = Arc::new(|args, _| {
        assert_eq!(args[0], "macro-form");
        let form = seized_core::viewer::Form {
            pages: vec![seized_core::viewer::FormPage {
                name: "valve A".into(),
                svg: "<svg/>".into(),
                texts: Vec::new(),
            }],
            ..Default::default()
        };
        let out = std::path::Path::new(&args[3]);
        std::fs::write(out, serde_json::to_vec(&form).unwrap()).map_err(|e| e.to_string())
    });
    seized_server::load_catalog(
        s.dir(),
        &package(&[
            ("V/1", "10 bar", "Valve"),
            ("V:1", "9 bar", "Valve"),
            ("V.3", "10 bar", "Valve"),
            ("F.1", "", "Fuse"),
        ]),
        &[
            extra("V/1", true, true),
            extra("V:1", true, false),
            extra("V.3", false, false),
        ],
        Some(&program),
    )
    .unwrap();
    (s, b)
}

/// The id of the catalog's part `number`.
fn id_of(b: &people::Browser, number: &str) -> String {
    let found = b.get(&format!(
        "/catalog/named?parts={}",
        number.replace('/', "%2F")
    ));
    found[0]["id"].as_str().unwrap().to_string()
}

/// A file as it comes.
fn download(b: &people::Browser, path: &str) -> (u16, Vec<u8>) {
    let a = b.send(
        "GET",
        &format!("{}{path}", seized_core::cloud::API),
        &[("seized-page", "1")],
        Vec::new(),
    );
    (a.status, a.body)
}

/// The mails to the manufacturer: subject and text.
fn mails(s: &people::Server) -> Vec<(String, String)> {
    let c = s.db();
    let mut q = c
        .prepare("SELECT subject, body FROM mail_outbox WHERE recipient = 'data@acme.example'")
        .unwrap();
    q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
        .unwrap()
        .map(Result::unwrap)
        .collect()
}

#[test]
fn a_part_is_seen_with_its_pictures_and_its_data_leaves_in_files() {
    let (s, b) = stocked();
    // CLD-042: what the filters offer, and what they find.
    let filters = b.get("/catalog/filters");
    assert_eq!(filters["catalogs"], serde_json::json!(["Valves 2026"]));
    assert_eq!(filters["manufacturers"], serde_json::json!(["ACME"]));
    let found = b.ok(
        "POST",
        "/catalog/search",
        serde_json::json!({"class": "eclass 27-37-10-03", "catalog": "Valves 2026"}),
    );
    assert_eq!(found["total"], 3);
    // CLD-044: the detail view with the properties, and the pictures only where there are some.
    let (one, two, none) = (id_of(&b, "V/1"), id_of(&b, "V:1"), id_of(&b, "V.3"));
    let detail = b.get(&format!("/catalog/parts/{one}?language=de"));
    assert_eq!(detail["drawn"], true);
    let fields = detail["fields"].as_array().unwrap();
    assert!(fields.iter().any(|f| f["value"] == "10 bar"), "{fields:?}");
    let picture = b.get(&format!("/catalog/parts/{one}/graphics"));
    assert_eq!(picture["pages"][0]["name"], "valve A");
    assert_eq!(b.get(&format!("/catalog/parts/{two}"))["drawn"], false);
    b.refused(
        404,
        "GET",
        &format!("/catalog/parts/{two}/graphics"),
        serde_json::Value::Null,
    );
    // CLD-048: the commercial data of three parts are three rows below the head.
    let (status, csv) = download(&b, &format!("/catalog/commercial?parts={one};{two};{none}"));
    assert_eq!(
        (status, String::from_utf8(csv).unwrap().lines().count()),
        (200, 4)
    );
    // The drawings: one file each though the numbers come to one name, and a readme.
    let (status, file) = download(&b, &format!("/catalog/dxf?parts={one};{two};{none}"));
    assert_eq!(status, 200);
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(file)).unwrap();
    let names: Vec<String> = zip.file_names().map(|n| n.unwrap().into_owned()).collect();
    assert_eq!(names, ["V_1.dxf", "V_1_2.dxf", "readme.txt"]);
    let readme = std::io::read_to_string(zip.by_name("readme.txt").unwrap()).unwrap();
    assert!(
        readme.contains("Without a drawing / ohne Zeichnung: V.3"),
        "{readme}"
    );
    b.refused(
        404,
        "GET",
        &format!("/catalog/dxf?parts={none}"),
        serde_json::Value::Null,
    );
    drop(s);
}

#[test]
fn a_selection_aid_narrows_the_manufacturers_parts() {
    use seized_core::cloud::{Criterion, Selector, SelectorWay};
    let (s, b) = stocked();
    let aid = |way| Selector {
        id: "valves".into(),
        manufacturer: "ACME".into(),
        name: "Valves".into(),
        description: String::new(),
        way,
    };
    // Only pages reached safely are configurators.
    let e = seized_server::load_selectors(
        s.dir(),
        &[aid(SelectorWay::Configurator("http://acme.example".into()))],
    );
    assert!(e.unwrap_err().contains("https"));
    let guide = aid(SelectorWay::Guide(vec![Criterion {
        name: "Pressure".into(),
        property: "part.type_number".into(),
    }]));
    assert_eq!(seized_server::load_selectors(s.dir(), &[guide]).unwrap(), 1);
    assert_eq!(b.get("/catalog/selectors")[0]["name"], "Valves");
    // CLD-043: the parts that say something about the criterion, its values by size.
    let ask = |values| b.ok("POST", "/catalog/selectors/valves", values);
    let start = ask(serde_json::json!({}));
    assert_eq!(start["total"], 3, "{start}");
    let values = serde_json::json!(["9 bar", "10 bar"]);
    assert_eq!(start["questions"][0]["values"], values);
    let one = ask(serde_json::json!({"values": {"part.type_number": "9 bar"}}));
    assert_eq!(
        (&one["total"], &one["rows"][0]["number"]),
        (&1.into(), &"V:1".into())
    );
    assert_eq!(
        one["questions"][0]["values"], values,
        "the answer can change"
    );
}

#[test]
fn feedback_and_requests_reach_the_manufacturer_the_operator_named() {
    let (s, b) = stocked();
    let part = id_of(&b, "V/1");
    let feedback = serde_json::json!({"kind": "Wrong data", "text": "<b>old</b>", "consent": true});
    let request = |number: &str| serde_json::json!({"manufacturer": "acme", "part_number": number, "consent": true});
    // Without a contact both stay with the operator.
    b.ok(
        "POST",
        &format!("/catalog/parts/{part}/feedback"),
        feedback.clone(),
    );
    let kept = b.ok("POST", "/catalog/requests", request("X.1"));
    assert_eq!(kept["status"], "Requested");
    assert!(seized_server::set_catalog_contact(s.dir(), "ACME", "no address").is_err());
    seized_server::set_catalog_contact(s.dir(), "ACME", "data@acme.example").unwrap();
    b.ok("POST", &format!("/catalog/parts/{part}/feedback"), feedback);
    let sent = b.ok(
        "POST",
        "/catalog/requests",
        request("X.2\r\nBcc: x@example.com"),
    );
    assert_eq!(sent["status"], "Forwarded");
    let mails = mails(&s);
    assert_eq!(mails.len(), 2);
    for (subject, body) in &mails {
        assert!(!subject.contains(['\r', '\n']), "{subject:?}");
        assert!(
            body.contains("a@example.com") && !body.contains("<b>"),
            "{body}"
        );
    }
    // CLD-050: the operator says what became of a request; its organization sees it.
    let id = kept["id"].as_str().unwrap();
    seized_server::set_request_status(s.dir(), id, "Delivered").unwrap();
    let list = b.get("/catalog/requests");
    let one = list.as_array().unwrap().iter().find(|r| r["id"] == id);
    assert_eq!(one.unwrap()["status"], "Delivered");
    assert_eq!(seized_server::catalog_messages(s.dir()).unwrap().len(), 4);
}
