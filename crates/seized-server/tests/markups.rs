//! Viewer markups driven through the client, in-process (T9.15, ADR-0152).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{
    Account, Grant, ItemKind, NewAccount, NewFolder, NewTeam, Shares, Subject, Transport,
};
use seized_core::cloud_access::{Permission, Role};
use seized_core::markup::{
    DeleteAll, Element, GreenliningEdit, NewGreenlining, NewRedlining, RedliningEdit, Settings,
    Shape, Status, StatusChange, TemplateKind, TemplateText,
};
use seized_core::viewer::{Form, FormPage};
use seized_server::InProcess;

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

fn form(dir: &std::path::Path, name: &str) -> std::path::PathBuf {
    let f = Form {
        project: "Plant".into(),
        pages: vec![FormPage {
            name: "=A1/1".into(),
            svg: "<svg/>".into(),
            texts: vec!["-K1".into()],
        }],
        ..Form::default()
    };
    let path = dir.join(name);
    std::fs::write(&path, serde_json::to_string(&f).unwrap()).unwrap();
    path
}

fn rect() -> Vec<Element> {
    vec![Element {
        shape: Shape::Rectangle,
        page: 0,
        points: vec![(10.0, 10.0), (40.0, 30.0)],
        text: String::new(),
        attachment: None,
    }]
}

struct World {
    _tmp: tempfile::TempDir,
    data: std::path::PathBuf,
    server: Arc<dyn Transport>,
    admin: Client,
    item: String,
    project: String,
}

impl World {
    fn new() -> World {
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
            .unwrap()
            .id;
        let project = admin
            .publish_viewer(&item, &form(tmp.path(), "v1.json"))
            .unwrap()
            .id;
        World {
            _tmp: tmp,
            data,
            server,
            admin,
            item,
            project,
        }
    }

    fn member(&self, email: &str, role: Role) -> (Account, Client) {
        let a = self
            .admin
            .add_account(&NewAccount {
                email: email.into(),
                name: email.into(),
                role,
            })
            .unwrap();
        let c = Client::with(
            self.server.clone(),
            &self.admin.token_for(&a.id, None).unwrap().secret,
        );
        (a, c)
    }

    fn share(&self, grants: &[(Subject, Permission)]) {
        self.admin
            .set_shares(
                &self.item,
                &Shares {
                    internal: grants
                        .iter()
                        .map(|(s, p)| Grant {
                            subject: s.clone(),
                            permission: *p,
                            until: None,
                        })
                        .collect(),
                    ..Shares::default()
                },
            )
            .unwrap();
    }
}

#[test]
fn mails_go_to_members_who_are_still_there() {
    let w = World::new();
    let (bob, _) = w.member("bob@example.com", Role::Designer);
    w.share(&[(Subject::Account(bob.id.clone()), Permission::Edit)]);
    let r = w
        .admin
        .create_redlining(
            &w.project,
            1,
            &NewRedlining {
                description: "Wrong cable".into(),
                elements: rect(),
                assignee: Some(bob.id.clone()),
                ..NewRedlining::default()
            },
        )
        .unwrap();
    // He leaves the company; the red-lining stays his.
    rusqlite::Connection::open(w.data.join("server.db"))
        .unwrap()
        .execute(
            "UPDATE accounts SET state = 'left' WHERE id = ?1",
            [&bob.id],
        )
        .unwrap();
    let change = StatusChange {
        status: Status::Review,
        comment: "Please check".into(),
    };
    w.admin
        .set_redlining_status(&w.project, 1, &r.id, &change)
        .unwrap();
    let mails = w.admin.outbox().unwrap();
    assert!(mails.iter().all(|m| m.to != "bob@example.com"));
}

#[test]
fn whoever_may_not_see_a_redlining_gets_no_mail_about_it() {
    let w = World::new();
    let (bob, _) = w.member("bob@example.com", Role::Designer);
    let shared = |p| [(Subject::Account(bob.id.clone()), p)];
    w.share(&shared(Permission::Edit));
    let new = NewRedlining {
        description: "Wrong cable".into(),
        elements: rect(),
        assignee: Some(bob.id.clone()),
        ..NewRedlining::default()
    };
    let r = w.admin.create_redlining(&w.project, 1, &new).unwrap();
    let to_bob = |status: Status| {
        let change = StatusChange {
            status,
            comment: "Please check".into(),
        };
        w.admin
            .set_redlining_status(&w.project, 1, &r.id, &change)
            .unwrap();
        let mails = w.admin.outbox().unwrap();
        mails.iter().filter(|m| m.to == "bob@example.com").count()
    };
    w.share(&[]);
    assert_eq!(to_bob(Status::Review), 0);
    // CLD-078: who may only view sees those of others not at all.
    w.share(&shared(Permission::View));
    to_bob(Status::Rejected);
    assert_eq!(to_bob(Status::Review), 0);
    w.share(&shared(Permission::Limited));
    to_bob(Status::Rejected);
    assert_eq!(to_bob(Status::Review), 1);
}

#[test]
fn redlining_rights_workflow_and_mails() {
    let w = World::new();
    let p = &w.project;
    let (ada, ada_c) = w.member("ada@example.com", Role::Designer);
    let (bob, bob_c) = w.member("bob@example.com", Role::Designer);
    let (gus, gus_c) = w.member("gus@example.com", Role::Guest);
    w.share(&[
        (Subject::Account(ada.id.clone()), Permission::Edit),
        (Subject::Account(bob.id.clone()), Permission::Edit),
        (Subject::Account(gus.id.clone()), Permission::View),
    ]);
    let r = ada_c
        .create_redlining(
            p,
            1,
            &NewRedlining {
                description: "Wrong cable".into(),
                elements: rect(),
                ..NewRedlining::default()
            },
        )
        .unwrap();
    assert_eq!(r.status, Status::Draft);
    assert_eq!(r.read_by, vec![ada.id.clone()]);
    // CLD-078 AC: a non-creator cannot delete a Draft red-lining, nor change it.
    assert!(bob_c.delete_redlining(p, 1, &r.id).is_err());
    assert!(
        bob_c
            .edit_redlining(
                p,
                1,
                &r.id,
                &RedliningEdit {
                    description: Some("x".into()),
                    ..RedliningEdit::default()
                }
            )
            .is_err()
    );
    // CLD-071: a Guest with View sees only own markups.
    assert_eq!(bob_c.markups(p, 1).unwrap().redlinings.len(), 1);
    assert!(gus_c.markups(p, 1).unwrap().redlinings.is_empty());
    // Read marks are per member.
    bob_c.mark_redlining(p, 1, &r.id, true).unwrap();
    let seen = ada_c.markups(p, 1).unwrap().redlinings[0].read_by.clone();
    assert_eq!(seen.len(), 2);
    bob_c.mark_redlining(p, 1, &r.id, false).unwrap();
    bob_c.mark_all_read(p, 1).unwrap();
    assert_eq!(ada_c.markups(p, 1).unwrap().redlinings[0].read_by.len(), 2);
    // Recipients must have the project (CLD-080).
    let (outsider, _) = w.member("out@example.com", Role::User);
    let refused = ada_c
        .edit_redlining(
            p,
            1,
            &r.id,
            &RedliningEdit {
                notify: Some(vec![outsider.id.clone()]),
                ..RedliningEdit::default()
            },
        )
        .unwrap_err();
    assert!(refused.contains("share it first"), "{refused}");
    ada_c
        .edit_redlining(
            p,
            1,
            &r.id,
            &RedliningEdit {
                assignee: Some(Some(bob.id.clone())),
                ..RedliningEdit::default()
            },
        )
        .unwrap();
    // Review mails the owner (the admin uploaded it) and the assignee.
    let review = ada_c
        .set_redlining_status(
            p,
            1,
            &r.id,
            &StatusChange {
                status: Status::Review,
                comment: "Please check".into(),
            },
        )
        .unwrap();
    assert_eq!(review.history.len(), 2);
    let mails = w.admin.outbox().unwrap();
    let mut to: Vec<&str> = mails.iter().map(|m| m.to.as_str()).collect();
    to.sort_unstable();
    assert_eq!(to, vec!["a@example.com", "bob@example.com"]);
    // Out of Draft nobody deletes it, the creator included.
    assert!(ada_c.delete_redlining(p, 1, &r.id).is_err());
    // CLD-079 AC: rejecting sends one mail to the creator.
    let before = seized_server::take_mails(&w.data).unwrap().len();
    assert_eq!(before, 2);
    bob_c
        .set_redlining_status(
            p,
            1,
            &r.id,
            &StatusChange {
                status: Status::Rejected,
                comment: String::new(),
            },
        )
        .unwrap();
    let rejected = seized_server::take_mails(&w.data).unwrap();
    assert_eq!(rejected.len(), 1);
    assert_eq!(rejected[0].to, "ada@example.com");
    assert!(seized_server::take_mails(&w.data).unwrap().is_empty());
    // A Draft red-lining its creator deletes.
    let d = ada_c
        .create_redlining(
            p,
            1,
            &NewRedlining {
                description: "Typo".into(),
                elements: rect(),
                ..NewRedlining::default()
            },
        )
        .unwrap();
    ada_c.delete_redlining(p, 1, &d.id).unwrap();
    // Delete all: administrators only, by kind.
    assert!(
        ada_c
            .delete_markups(
                p,
                1,
                DeleteAll {
                    redlinings: true,
                    greenlinings: true
                }
            )
            .is_err()
    );
    assert_eq!(
        w.admin
            .delete_markups(
                p,
                1,
                DeleteAll {
                    redlinings: true,
                    greenlinings: false
                }
            )
            .unwrap(),
        1
    );
    assert!(w.admin.markups(p, 1).unwrap().redlinings.is_empty());
}

#[test]
fn greenlinings_notifiers_templates_and_versions() {
    let w = World::new();
    let p = &w.project;
    let (ada, ada_c) = w.member("ada@example.com", Role::Designer);
    let (bob, bob_c) = w.member("bob@example.com", Role::Designer);
    // A team of 101 members, and a small one.
    let mut big = Vec::new();
    for k in 0..101 {
        big.push(w.member(&format!("m{k}@example.com"), Role::User).0.id);
    }
    let big = w
        .admin
        .add_team(&NewTeam {
            name: "Everyone".into(),
            members: big,
        })
        .unwrap();
    let small = w
        .admin
        .add_team(&NewTeam {
            name: "Review".into(),
            members: vec![bob.id.clone()],
        })
        .unwrap();
    w.share(&[
        (Subject::Account(ada.id.clone()), Permission::Edit),
        (Subject::Account(bob.id.clone()), Permission::Edit),
        (Subject::Team(big.id.clone()), Permission::View),
        (Subject::Team(small.id.clone()), Permission::View),
    ]);
    // CLD-081: the creator's default makes it private; AC: invisible to another Designer.
    ada_c
        .set_markup_settings(&Settings {
            green_private: true,
            ..Settings::default()
        })
        .unwrap();
    let g = ada_c
        .create_greenlining(
            p,
            1,
            &NewGreenlining {
                private: None,
                elements: rect(),
            },
        )
        .unwrap();
    assert!(g.private);
    assert!(bob_c.markups(p, 1).unwrap().greenlinings.is_empty());
    assert_eq!(w.admin.markups(p, 1).unwrap().greenlinings.len(), 1);
    // Made public, another Designer sees and edits it, and becomes its last editor; deleting
    // it stays the creator's.
    ada_c
        .edit_greenlining(
            p,
            1,
            &g.id,
            &GreenliningEdit {
                private: Some(false),
                elements: None,
            },
        )
        .unwrap();
    let edited = bob_c
        .edit_greenlining(
            p,
            1,
            &g.id,
            &GreenliningEdit {
                private: None,
                elements: Some(rect()),
            },
        )
        .unwrap();
    assert_eq!(edited.editor, bob.id);
    assert!(bob_c.delete_greenlining(p, 1, &g.id).is_err());
    // CLD-080 AC: a team of 101 members cannot be a notification target.
    let refused = w
        .admin
        .add_notifier(p, &Subject::Team(big.id.clone()))
        .unwrap_err();
    assert!(refused.contains("100"), "{refused}");
    let n = w
        .admin
        .add_notifier(p, &Subject::Team(small.id.clone()))
        .unwrap();
    assert_eq!(n.teams, vec![small.id.clone()]);
    // Only Share may change the routing.
    assert!(
        bob_c
            .add_notifier(p, &Subject::Account(ada.id.clone()))
            .is_ok()
    );
    // Blocking: one's own; unblocking: the owner or an administrator.
    bob_c.block_notifications(p).unwrap();
    assert!(bob_c.unblock_notifications(p, &bob.id).is_err());
    let r = ada_c
        .create_redlining(
            p,
            1,
            &NewRedlining {
                description: "Check".into(),
                elements: rect(),
                ..NewRedlining::default()
            },
        )
        .unwrap();
    ada_c
        .set_redlining_status(
            p,
            1,
            &r.id,
            &StatusChange {
                status: Status::Review,
                comment: String::new(),
            },
        )
        .unwrap();
    // The owner only: Bob, the small team's member, blocked himself; Ada changed it.
    let mails = seized_server::take_mails(&w.data).unwrap();
    assert_eq!(
        mails.iter().map(|m| m.to.as_str()).collect::<Vec<_>>(),
        vec!["a@example.com"]
    );
    let n = w.admin.unblock_notifications(p, &bob.id).unwrap();
    assert!(n.blocked.is_empty());
    // Organization-wide templates; Guests may not write them.
    let t = ada_c
        .create_markup_template(&TemplateText {
            kind: TemplateKind::Description,
            text: "Wrong wire colour".into(),
        })
        .unwrap();
    assert_eq!(bob_c.markup_templates().unwrap(), vec![t.clone()]);
    let (_, guest) = w.member("g@example.com", Role::Guest);
    assert!(
        guest
            .create_markup_template(&TemplateText {
                kind: TemplateKind::Comment,
                text: "No".into(),
            })
            .is_err()
    );
    bob_c.delete_markup_template(&t.id).unwrap();
    assert!(ada_c.markup_templates().unwrap().is_empty());
    // Markups belong to their version: a new version starts empty, and deleting it leaves
    // version 1 current with its own (CLD-076).
    let v2 = w
        .admin
        .publish_viewer(&w.item, &form(w._tmp.path(), "v2.json"))
        .unwrap();
    assert_eq!(v2.current().unwrap().number, 2);
    assert!(w.admin.markups(p, 2).unwrap().redlinings.is_empty());
    w.admin
        .create_redlining(
            p,
            2,
            &NewRedlining {
                description: "On 2".into(),
                elements: rect(),
                ..NewRedlining::default()
            },
        )
        .unwrap();
    w.admin.delete_viewer_version(p, 2).unwrap();
    let kept = w.admin.markups(p, 1).unwrap();
    assert_eq!(kept.redlinings.len(), 1);
    assert_eq!(kept.greenlinings.len(), 1);
    assert!(w.admin.markups(p, 2).is_err());
}
