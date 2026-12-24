//! Project storage driven through the client, in-process (T9.9, ADR-0148).

use std::path::{Path, PathBuf};
use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{
    ExternalGrant, Grant, ItemKind, NewAccount, NewFolder, NewTeam, Shares, Subject, Transport,
};
use seized_core::cloud_access::{External, Permission, Role};
use seized_server::{InProcess, Options};
use serde_json::json;

/// A project backup as the desktop writes one: a project database with the backup's
/// description among its package files, and `marker` to tell contents apart.
fn backup(dir: &Path, name: &str, marker: &str) -> PathBuf {
    let path = dir.join(name);
    let mut db = seized_store::ProjectDb::create(&path).unwrap();
    db.add_basic_file(
        ".package/backup.toml",
        b"project = \"Plant\"\nsubdirectory = \"\"\ndescription = \"\"\ncreated_by = \"Ada\"\ncreated_at = 0\n",
    )
    .unwrap();
    db.add_basic_file("documents/marker.txt", marker.as_bytes())
        .unwrap();
    drop(db);
    path
}

fn text_file(dir: &Path, name: &str, content: &[u8]) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, content).unwrap();
    path
}

/// The blobs stored, without the directory of uploads in progress.
fn blobs(data: &Path) -> usize {
    std::fs::read_dir(data.join("blobs"))
        .unwrap()
        .filter(|e| e.as_ref().unwrap().path().is_file())
        .count()
}

struct Org {
    _tmp: tempfile::TempDir,
    data: PathBuf,
    work: PathBuf,
    server: Arc<dyn Transport>,
    admin: Client,
    designer: Client,
    designer_id: String,
    user: Client,
    user_id: String,
    guest: Client,
    guest_id: String,
    second: Client,
    second_id: String,
    team: String,
}

fn org() -> Org {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let work = tmp.path().join("work");
    std::fs::create_dir_all(&work).unwrap();
    let admin_token = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server.clone(), &admin_token);
    let member = |email: &str, role: Role| {
        let a = admin
            .add_account(&NewAccount {
                email: email.into(),
                name: email.into(),
                role,
            })
            .unwrap();
        let t = admin.token_for(&a.id, None).unwrap().secret;
        (Client::with(server.clone(), &t), a.id)
    };
    let (designer, designer_id) = member("d@example.com", Role::Designer);
    let (user, user_id) = member("u@example.com", Role::User);
    let (guest, guest_id) = member("g@example.com", Role::Guest);
    let (second, second_id) = member("e@example.com", Role::Designer);
    let team = admin
        .add_team(&NewTeam {
            name: "Viewers".into(),
            members: vec![user_id.clone()],
        })
        .unwrap()
        .id;
    Org {
        _tmp: tmp,
        data,
        work,
        server,
        admin,
        designer,
        designer_id,
        user,
        user_id,
        guest,
        guest_id,
        second,
        second_id,
        team,
    }
}

fn folder(c: &Client, parent: Option<&str>, name: &str) -> String {
    c.add_folder(&NewFolder {
        parent: parent.map(str::to_string),
        name: name.into(),
    })
    .unwrap()
    .id
}

#[test]
fn a_second_upload_replaces_the_first_and_only_backups_are_projects() {
    // CLD-030 AC: two uploads of one project leave only the second.
    let o = org();
    let f = folder(&o.designer, None, "Machines");
    let first = backup(&o.work, "a.sschbak", "first");
    let second = backup(&o.work, "b.sschbak", "second");
    let item = o
        .designer
        .upload(&f, ItemKind::Project, "Plant.sschbak", &first)
        .unwrap();
    assert_eq!(item.owner, o.designer_id);
    assert_eq!(item.permission, Some(Permission::Edit));
    let again = o
        .designer
        .upload(&f, ItemKind::Project, "Plant.sschbak", &second)
        .unwrap();
    assert_eq!(again.id, item.id);
    assert_ne!(again.sha256, item.sha256);
    assert_eq!(o.designer.items().unwrap().len(), 1);
    assert_eq!(blobs(&o.data), 1, "the first content is gone");
    let back = o.work.join("back.sschbak");
    o.designer.download(&item.id, &back).unwrap();
    assert_eq!(
        std::fs::read(&back).unwrap(),
        std::fs::read(&second).unwrap()
    );
    // Anything else is no project; as a file it is taken.
    let pdf = text_file(&o.work, "manual.pdf", b"%PDF-1.4 manual");
    let refused = o
        .designer
        .upload(&f, ItemKind::Project, "manual.pdf", &pdf)
        .unwrap_err();
    assert!(refused.contains("project backups"), "{refused}");
    o.designer
        .upload(&f, ItemKind::File, "manual.pdf", &pdf)
        .unwrap();
    // A Guest uploads nothing.
    assert!(o.guest.upload(&f, ItemKind::File, "x.txt", &pdf).is_err());
}

#[test]
fn an_archive_over_the_limit_is_refused() {
    // CLD-030 AC: a larger archive is rejected (here with a 1 kB limit standing in for 2 GB).
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
        .unwrap()
        .secret;
    let server = Arc::new(
        InProcess::with(
            &data,
            Options {
                max_upload: 1024,
                ..Options::default()
            },
        )
        .unwrap(),
    );
    let c = Client::with(server, &token);
    let f = folder(&c, None, "Machines");
    let big = text_file(tmp.path(), "big.bin", &[7u8; 4096]);
    let refused = c.upload(&f, ItemKind::File, "big.bin", &big).unwrap_err();
    assert!(refused.contains("limited to 1024"), "{refused}");
    assert!(c.items().unwrap().is_empty());
    assert_eq!(blobs(&data), 0, "nothing of it is kept");
    let small = text_file(tmp.path(), "small.bin", &[7u8; 1000]);
    c.upload(&f, ItemKind::File, "small.bin", &small).unwrap();
}

#[test]
fn visibility_roles_publishing_and_deleting_for_everyone() {
    let o = org();
    let f = folder(&o.designer, None, "Machines");
    let p = backup(&o.work, "p.sschbak", "p");
    let item = o
        .designer
        .upload(&f, ItemKind::Project, "Plant.sschbak", &p)
        .unwrap();
    // CLD-030: creator, grantees and administrators see a project; nobody else does.
    assert!(o.user.items().unwrap().is_empty());
    let seen = o.admin.items().unwrap();
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].permission, None);
    assert!(o.admin.download(&item.id, &o.work.join("x")).is_err());
    // Edit through a team reaches the member, capped by their role (CLD-029).
    o.designer
        .set_shares(
            &item.id,
            &Shares {
                internal: vec![
                    Grant {
                        subject: Subject::Team(o.team.clone()),
                        permission: Permission::Edit,
                        until: None,
                    },
                    Grant {
                        subject: Subject::Account(o.guest_id.clone()),
                        permission: Permission::Edit,
                        until: None,
                    },
                ],
                ..Shares::default()
            },
        )
        .unwrap();
    let mine = o.user.items().unwrap();
    assert_eq!(mine[0].permission, Some(Permission::Limited));
    assert!(o.user.download(&item.id, &o.work.join("x")).is_err());
    assert_eq!(o.user.shares(&item.id).unwrap().internal.len(), 2);
    // CLD-033 AC: a Guest may open but not publish.
    assert_eq!(
        o.guest.items().unwrap()[0].permission,
        Some(Permission::View)
    );
    assert!(o.guest.publish(&item.id).is_err());
    assert!(o.guest.shares(&item.id).is_err(), "nor see the share list");
    // This server runs without the program that draws projects.
    let refused = o.designer.publish(&item.id).unwrap_err();
    assert!(refused.contains("without the program"), "{refused}");
    // A new upload needs publishing again.
    let again = o
        .designer
        .upload(&f, ItemKind::Project, "Plant.sschbak", &p)
        .unwrap();
    assert!(!again.published);
    // CLD-034 AC: after deletion a grantee's list no longer shows it.
    assert!(o.user.delete_item(&item.id).is_err());
    o.designer.delete_item(&item.id).unwrap();
    assert!(o.user.items().unwrap().is_empty());
    assert!(o.guest.items().unwrap().is_empty());
    assert_eq!(blobs(&o.data), 0);
}

#[test]
fn a_copy_for_an_older_version_is_a_separate_entry() {
    // CLD-032 AC: downgrade produces a separate archive entry marked with its format.
    let o = org();
    let f = folder(&o.designer, None, "Machines");
    let p = backup(&o.work, "p.sschbak", "p");
    let item = o
        .designer
        .upload(&f, ItemKind::Project, "Plant.sschbak", &p)
        .unwrap();
    let copy = o.designer.older(&item.id, 1).unwrap();
    assert_eq!(copy.name, "Plant (format 1).sschbak");
    assert_eq!(copy.format, Some(1));
    assert_ne!(copy.id, item.id);
    assert_eq!(o.designer.items().unwrap().len(), 2);
    let back = o.work.join("older.sschbak");
    o.designer.download(&copy.id, &back).unwrap();
    assert_eq!(
        seized_store::ProjectDb::schema_version_at(&back).unwrap(),
        1
    );
    assert!(o.designer.older(&item.id, 7).is_err());
    assert!(o.designer.older(&copy.id, 1).is_err(), "not from a copy");
    // Generating again replaces the earlier copy.
    o.designer.older(&item.id, 1).unwrap();
    assert_eq!(o.designer.items().unwrap().len(), 2);
}

#[test]
fn a_copy_for_an_older_version_replaces_no_project_of_somebody_else() {
    let o = org();
    let f = folder(&o.designer, None, "Machines");
    let plant = backup(&o.work, "p.sschbak", "p");
    let own = backup(&o.work, "q.sschbak", "q");
    let upload =
        |c: &Client, name: &str, file: &Path| c.upload(&f, ItemKind::Project, name, file).unwrap();
    let item = upload(&o.designer, "Plant.sschbak", &plant);
    let other = upload(&o.second, "Plant (format 1).sschbak", &own);
    assert!(o.designer.older(&item.id, 1).is_err());
    assert_eq!(o.second.items().unwrap()[0].id, other.id);
    o.second
        .download(&other.id, &o.work.join("back.sschbak"))
        .unwrap();
    o.second.delete_item(&other.id).unwrap();
    // One's own goes, with its file.
    upload(&o.designer, "Plant (format 1).sschbak", &own);
    let copy = o.designer.older(&item.id, 1).unwrap();
    assert_eq!(copy.format, Some(1));
    assert_eq!(blobs(&o.data), 2);
}

#[test]
fn what_the_viewer_showed_goes_with_the_project() {
    let o = org();
    let form = |text: &str| {
        let page = json!({"name": "1", "svg": "<svg/>", "texts": [text]});
        let form = json!({"project": "Plant", "pages": [page], "models": []});
        text_file(&o.work, "form.json", form.to_string().as_bytes())
    };
    let p = backup(&o.work, "p.sschbak", "p");
    let published = |folder: &str| {
        let item = o
            .designer
            .upload(folder, ItemKind::Project, "Plant.sschbak", &p)
            .unwrap();
        o.designer.publish_viewer(&item.id, &form("one")).unwrap();
        o.designer.publish_viewer(&item.id, &form("two")).unwrap();
        assert_eq!(blobs(&o.data), 3);
        item
    };
    let f = folder(&o.designer, None, "Machines");
    let item = published(&f);
    o.designer.delete_item(&item.id).unwrap();
    assert_eq!(blobs(&o.data), 0);
    published(&f);
    o.designer.delete_folder(&f).unwrap();
    assert_eq!(blobs(&o.data), 0);
}

#[test]
fn sharing_stays_within_the_sharers_permission_and_external_links_end() {
    let o = org();
    let f = folder(&o.designer, None, "Machines");
    let pdf = text_file(&o.work, "manual.pdf", b"%PDF-1.4 manual");
    let item = o
        .designer
        .upload(&f, ItemKind::File, "manual.pdf", &pdf)
        .unwrap();
    // A grantee with Edit until a date shares within it (CLD-029 chain sharing).
    let until = 4_000_000_000;
    o.designer
        .set_shares(
            &item.id,
            &Shares {
                internal: vec![Grant {
                    subject: Subject::Account(o.second_id.clone()),
                    permission: Permission::Edit,
                    until: Some(until),
                }],
                ..Shares::default()
            },
        )
        .unwrap();
    let mut wanted = o.second.shares(&item.id).unwrap();
    wanted.internal.push(Grant {
        subject: Subject::Account(o.user_id.clone()),
        permission: Permission::View,
        until: None,
    });
    assert!(o.second.set_shares(&item.id, &wanted).is_err());
    wanted.internal.last_mut().unwrap().until = Some(until - 1);
    o.second.set_shares(&item.id, &wanted).unwrap();
    assert_eq!(o.user.items().unwrap().len(), 1);
    // External recipients get a link, shown once; a kept recipient keeps theirs.
    wanted.external = vec![
        ExternalGrant {
            email: "Buyer@Example.com".into(),
            access: External::Download,
            until: None,
            link: None,
        },
        ExternalGrant {
            email: "late@example.com".into(),
            access: External::Download,
            until: Some(1),
            link: None,
        },
    ];
    let applied = o.designer.set_shares(&item.id, &wanted).unwrap();
    let buyer = applied.external[0].link.clone().unwrap();
    let late = applied.external[1].link.clone().unwrap();
    assert_eq!(applied.external[0].email, "buyer@example.com");
    let stranger = Client::with(o.server.clone(), "");
    let got = o.work.join("got.pdf");
    stranger.follow_link(&buyer, &got).unwrap();
    assert_eq!(std::fs::read(&got).unwrap(), b"%PDF-1.4 manual");
    // CLD-037 AC: after its end date an external link stops working.
    let gone = stranger.follow_link(&late, &got).unwrap_err();
    assert!(gone.contains("expired"), "{gone}");
    let reapplied = o
        .designer
        .set_shares(&item.id, &o.designer.shares(&item.id).unwrap())
        .unwrap();
    assert!(reapplied.external.iter().all(|e| e.link.is_none()));
    stranger.follow_link(&buyer, &got).unwrap();
    // CLD-029: a recipient with View sees the file and its details, and does not get it.
    let mut fewer = o.designer.shares(&item.id).unwrap();
    fewer.external[0].access = External::View;
    o.designer.set_shares(&item.id, &fewer).unwrap();
    assert!(stranger.follow_link(&buyer, &got).is_err());
    // Removing the recipient ends the link.
    o.designer.set_shares(&item.id, &Shares::default()).unwrap();
    assert!(stranger.follow_link(&buyer, &got).is_err());
    assert!(stranger.follow_link("nonsense", &got).is_err());
}

#[test]
fn folders_are_renamed_moved_and_deleted_by_the_rules() {
    let o = org();
    let a = folder(&o.designer, None, "A");
    let b_in_a = folder(&o.designer, Some(&a), "B");
    let b = folder(&o.designer, None, "B");
    // CLD-035 AC: moving onto a target holding a same-named folder is refused.
    let refused = o.designer.move_folder(&b, Some(&a)).unwrap_err();
    assert!(refused.contains("already holds"), "{refused}");
    assert!(
        o.designer.move_folder(&a, Some(&b_in_a)).is_err(),
        "below itself"
    );
    o.designer.rename_folder(&b, "C").unwrap();
    o.designer.move_folder(&b, Some(&a)).unwrap();
    assert!(
        o.designer.rename_folder(&b, "B").is_err(),
        "a sibling has it"
    );
    assert!(
        o.user.rename_folder(&b, "D").is_err(),
        "a User manages no folders"
    );
    // A folder holding someone else's project is not the designer's to move or delete.
    let p = backup(&o.work, "p.sschbak", "p");
    o.second
        .upload(&b, ItemKind::Project, "Theirs.sschbak", &p)
        .unwrap();
    assert!(o.designer.move_folder(&a, None).is_err());
    assert!(o.designer.delete_folder(&a).is_err());
    let removed = o.second.delete_folder(&a);
    assert!(removed.is_ok(), "{removed:?}");
    let removed = removed.unwrap();
    assert_eq!((removed.folders, removed.projects), (3, 1));
    assert!(o.designer.folders().unwrap().is_empty());
    assert!(o.second.items().unwrap().is_empty());
    assert_eq!(blobs(&o.data), 0);
}
