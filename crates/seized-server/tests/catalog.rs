//! The parts catalog portal driven through the client, in-process (T9.13, ADR-0151).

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
