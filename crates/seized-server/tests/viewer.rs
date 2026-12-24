//! The web project viewer driven through the client, in-process (T9.14, ADR-0147).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{Grant, ItemKind, NewAccount, NewFolder, Shares, Subject, Transport};
use seized_core::cloud_access::{Permission, Role};
use seized_core::viewer::{Form, FormPage, Tier};
use seized_server::InProcess;

/// A project backup as the desktop writes one.
fn backup(dir: &std::path::Path) -> std::path::PathBuf {
    let path = dir.join("p.sschbak");
    let mut db = seized_store::ProjectDb::create(&path).unwrap();
    db.add_basic_file(
        ".package/backup.toml",
        b"project = \"Plant\"\nsubdirectory = \"\"\ndescription = \"\"\ncreated_by = \"Ada\"\ncreated_at = 0\n",
    )
    .unwrap();
    drop(db);
    path
}

fn form(dir: &std::path::Path, name: &str, texts: &[&str]) -> std::path::PathBuf {
    let f = Form {
        project: "Plant".into(),
        pages: vec![
            FormPage {
                name: "=A1/1".into(),
                svg: "<svg/>".into(),
                texts: texts.iter().map(|t| t.to_string()).collect(),
            },
            FormPage {
                name: "=A1/2".into(),
                svg: "<svg/>".into(),
                texts: vec!["-K1".into()],
            },
        ],
        models: Vec::new(),
    };
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(&f).unwrap()).unwrap();
    path
}

#[test]
fn versions_search_sharing_and_tiers() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server.clone(), &token);
    let folder = admin
        .add_folder(&NewFolder {
            parent: None,
            name: "Machines".into(),
        })
        .unwrap();
    let item = admin
        .upload(
            &folder.id,
            ItemKind::Project,
            "Plant.sschbak",
            &backup(tmp.path()),
        )
        .unwrap();
    // CLD-074: the first publish makes the viewer project with version 1.
    let v1 = admin
        .publish_viewer(&item.id, &form(tmp.path(), "v1.json", &["-X1.2", "Motor"]))
        .unwrap();
    assert_eq!(v1.name, "Plant");
    assert_eq!(v1.current().unwrap().number, 1);
    assert!(admin.items().unwrap()[0].published);
    // CLD-072 AC: searching "x1" finds "X1.2".
    let hits = admin.viewer_search(&v1.id, "x1", None).unwrap();
    assert_eq!(hits.len(), 1);
    assert_eq!(hits[0].texts, vec!["-X1.2"]);
    // CLD-074 AC: a second version keeps the first in the older versions.
    let v2 = admin
        .publish_viewer(&item.id, &form(tmp.path(), "v2.json", &["-X2.1"]))
        .unwrap();
    assert_eq!(v2.current().unwrap().number, 2);
    assert_eq!(v2.older().len(), 1);
    assert_eq!(v2.older()[0].number, 1);
    assert!(admin.viewer_search(&v1.id, "x1", None).unwrap().is_empty());
    assert_eq!(admin.viewer_search(&v1.id, "x1", Some(1)).unwrap().len(), 1);
    let back = tmp.path().join("back.json");
    admin.viewer_form(&v1.id, 1, &back).unwrap();
    let f: Form = serde_json::from_str(&std::fs::read_to_string(&back).unwrap()).unwrap();
    assert_eq!(f.pages[0].texts, vec!["-X1.2", "Motor"]);
    // Anything but a form is refused.
    let junk = tmp.path().join("junk.json");
    std::fs::write(&junk, b"{}").unwrap();
    assert!(admin.publish_viewer(&item.id, &junk).is_err());
    // CLD-071, CLD-075: shared as the data-management item is; a Guest with View sees it.
    let member = admin
        .add_account(&NewAccount {
            email: "g@example.com".into(),
            name: "G".into(),
            role: Role::Guest,
        })
        .unwrap();
    let guest = Client::with(
        server.clone(),
        &admin.token_for(&member.id, None).unwrap().secret,
    );
    assert!(guest.viewer_projects().unwrap().is_empty());
    admin
        .set_shares(
            &item.id,
            &Shares {
                internal: vec![Grant {
                    subject: Subject::Account(member.id.clone()),
                    permission: Permission::View,
                    until: None,
                }],
                external: Vec::new(),
            },
        )
        .unwrap();
    assert_eq!(guest.viewer_projects().unwrap().len(), 1);
    assert_eq!(guest.viewer_search(&v1.id, "k1", None).unwrap().len(), 1);
    assert!(guest.delete_viewer_version(&v1.id, 2).is_err());
    // Revoking removes access (CLD-075).
    admin.set_shares(&item.id, &Shares::default()).unwrap();
    assert!(guest.viewer_projects().unwrap().is_empty());
    // CLD-076 AC: deleting the latest version makes the one before it current.
    let after = admin.delete_viewer_version(&v1.id, 2).unwrap();
    assert_eq!(after.current().unwrap().number, 1);
    assert!(after.older().is_empty());
    // Deleting the project keeps the archive in data management.
    admin.delete_viewer_project(&v1.id).unwrap();
    assert!(admin.viewer_projects().unwrap().is_empty());
    let items = admin.items().unwrap();
    assert_eq!(items.len(), 1);
    assert!(!items[0].published);
    // CLD-070 AC: in the demo tier nothing is added.
    assert_eq!(admin.viewer_tier().unwrap(), Tier::Free);
    seized_server::set_tier(&data, "Acme", Tier::Demo).unwrap();
    assert_eq!(admin.viewer_tier().unwrap(), Tier::Demo);
    let refused = admin
        .publish_viewer(&item.id, &form(tmp.path(), "v3.json", &["x"]))
        .unwrap_err();
    assert!(refused.contains("demo"), "{refused}");
}

#[test]
fn the_viewer_application_and_its_shortcuts_are_served() {
    use tower::ServiceExt;
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    seized_server::init(&data, "Acme", "a@example.com", "Ada").unwrap();
    let router = seized_server::router(&data).unwrap();
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let get = |uri: &str| {
        let req = axum::http::Request::get(uri)
            .body(axum::body::Body::empty())
            .unwrap();
        rt.block_on(async {
            let r = router.clone().oneshot(req).await.unwrap();
            let status = r.status().as_u16();
            let body = axum::body::to_bytes(r.into_body(), usize::MAX)
                .await
                .unwrap();
            (status, String::from_utf8_lossy(&body).into_owned())
        })
    };
    let (status, page) = get("/viewer/");
    assert_eq!(status, 200);
    assert!(page.contains("viewer.js"));
    assert!(get("/viewer/viewer.js").1.contains("/viewer/shortcuts"));
    // CLD-073 AC: pressing 3 opens the 3D area: the table the page loads says so.
    let (status, table) = get("/api/v1/viewer/shortcuts");
    assert_eq!(status, 200);
    let table: Vec<seized_core::viewer::Shortcut> = serde_json::from_str(&table).unwrap();
    assert!(
        table
            .iter()
            .any(|s| s.key == "3" && s.command == seized_core::viewer::Command::Model3d)
    );
    assert_eq!(get("/viewer/sw.js").0, 200);
    assert_eq!(get("/viewer/model3d.js").0, 200);
    assert_eq!(get("/viewer/markup.js").0, 200);
    // CLD-082 AC: the cube table the 3D area loads turns a corner into an isometric view.
    let (status, cube) = get("/api/v1/viewer/cube");
    assert_eq!(status, 200);
    let cube: Vec<(
        seized_core::markup::CubeTarget,
        [f64; 3],
        seized_core::markup::ViewKind,
    )> = serde_json::from_str(&cube).unwrap();
    assert_eq!(cube.len(), 26);
    assert!(cube.iter().any(|(t, _, k)| t.x != 0
        && t.y != 0
        && t.z != 0
        && *k == seized_core::markup::ViewKind::Isometric));
    assert_eq!(get("/viewer").0, 308);
}
