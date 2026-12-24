//! Cloud parts databases driven through the client, in-process (T9.10, ADR-0149).

use std::collections::BTreeMap;
use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{Accessories, NewAccount, NewRevisionedFile, PartEdit, Transport};
use seized_core::cloud_access::Role;
use seized_server::InProcess;
use seized_store::parts_store::PartsDb;

fn edit(number: &str, props: &[(&str, &str)]) -> PartEdit {
    PartEdit {
        number: number.into(),
        variant: "1".into(),
        properties: props
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect::<BTreeMap<_, _>>(),
        language: String::new(),
    }
}

#[test]
fn parts_databases_are_created_edited_in_the_server_and_kept_in_revisions() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server.clone(), &token);
    let user = {
        let a = admin
            .add_account(&NewAccount {
                email: "u@example.com".into(),
                name: "U".into(),
                role: Role::User,
            })
            .unwrap();
        Client::with(
            server.clone(),
            &admin.token_for(&a.id, None).unwrap().secret,
        )
    };
    // CLD-038: created online, empty, at revision 1; Users read but do not change.
    let db = admin
        .create_parts_database(&NewRevisionedFile {
            name: "Company".into(),
            description: "Our parts".into(),
        })
        .unwrap();
    assert_eq!(db.revision, 1);
    assert!(admin.cloud_parts(&db.id).unwrap().is_empty());
    assert_eq!(user.parts_databases().unwrap().len(), 1);
    assert!(
        user.create_cloud_part(&db.id, &edit("X", &[])).is_err(),
        "a User changes no parts database"
    );
    // CLD-039: a part needs its number; properties are read by their own parsers.
    assert!(admin.create_cloud_part(&db.id, &edit(" ", &[])).is_err());
    let r2 = admin
        .create_cloud_part(
            &db.id,
            &edit("SIE.3RT2015", &[("part.type_number", "3RT2015-1BB41")]),
        )
        .unwrap();
    assert_eq!(r2.revision, 2);
    admin
        .create_cloud_part(
            &db.id,
            &edit("SIE.CLIP", &[("part.part_is_accessory", "yes")]),
        )
        .unwrap();
    let rows = admin.cloud_parts(&db.id).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().any(|r| r.number == "SIE.CLIP" && r.accessory));
    // Accessories: a main part takes them; an accessory refuses its own (CLD-039 AC).
    admin
        .set_cloud_accessories(
            &db.id,
            &Accessories {
                number: "SIE.3RT2015".into(),
                variant: "1".into(),
                accessories: vec![("SIE.CLIP".into(), "1".into())],
            },
        )
        .unwrap();
    let refused = admin
        .set_cloud_accessories(
            &db.id,
            &Accessories {
                number: "SIE.CLIP".into(),
                variant: "1".into(),
                accessories: vec![("SIE.3RT2015".into(), "1".into())],
            },
        )
        .unwrap_err();
    assert!(refused.contains("cannot have accessories"), "{refused}");
    // The file at the current revision carries all of it.
    let current = admin.parts_databases().unwrap().remove(0);
    let local = tmp.path().join("local.spdb");
    admin
        .download_parts_database(&db.id, current.revision, &local)
        .unwrap();
    {
        let p = PartsDb::open(&local, true).unwrap();
        let part = seized_core::parts::find(&p.session.doc, "SIE.3RT2015", "1").unwrap();
        assert_eq!(part.text("part.type_number"), "3RT2015-1BB41");
        assert_eq!(
            seized_core::part_structure::ACCESSORIES
                .of(&p.session.doc, part.id)
                .len(),
            1
        );
    }
    // An old revision is refused, so a file and its revision always agree.
    assert!(
        admin
            .download_parts_database(&db.id, current.revision - 1, &local)
            .is_err()
    );
    // ADR-0149: an upload names its base; one based on an old revision is refused.
    admin
        .change_cloud_part(&db.id, &edit("SIE.3RT2015", &[("part.type_number", "NEW")]))
        .unwrap();
    let stale = admin
        .upload_parts_database(&db.id, current.revision, &local)
        .unwrap_err();
    assert!(stale.contains("changed meanwhile"), "{stale}");
    let now = admin.parts_databases().unwrap().remove(0).revision;
    let overwritten = admin.upload_parts_database(&db.id, now, &local).unwrap();
    assert_eq!(overwritten.revision, now + 1);
    // Anything but a parts database is refused.
    let other = tmp.path().join("other.bin");
    std::fs::write(&other, b"not a database").unwrap();
    assert!(
        admin
            .upload_parts_database(&db.id, overwritten.revision, &other)
            .is_err()
    );
    admin.delete_cloud_part(&db.id, "SIE.CLIP", "1").unwrap();
    assert_eq!(admin.cloud_parts(&db.id).unwrap().len(), 1);
    // Old revisions' blobs are gone: one blob for one database.
    let blobs = std::fs::read_dir(data.join("blobs"))
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().is_file())
        .count();
    assert_eq!(blobs, 1);
}
