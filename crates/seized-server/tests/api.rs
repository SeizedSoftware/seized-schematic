//! The server driven through the client, in-process (ADR-0146): every request goes through the
//! router, the token check, the handlers and JSON as over the network, without sockets.

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{NewAccount, NewFolder, NewTeam};
use seized_core::cloud_access::Role;

#[test]
fn members_teams_tokens_and_folders() {
    let tmp = tempfile::tempdir().unwrap();
    let admin_token = seized_server::init(tmp.path(), "Acme", "admin@example.com", "Admin")
        .unwrap()
        .secret;
    let server: Arc<dyn seized_core::cloud::Transport> =
        Arc::new(seized_server::InProcess::new(tmp.path()).unwrap());
    let client = |token: &str| Client::with(server.clone(), token);
    let admin = client(&admin_token);
    let me = admin.me().unwrap();
    assert_eq!(me.organization_name, "Acme");
    assert_eq!(me.account.role, Some(Role::Admin));
    // A wrong token is refused.
    assert!(client("nonsense").me().is_err());
    // The administrator adds a designer and a guest, each with a token.
    let designer = admin
        .add_account(&NewAccount {
            email: "d@example.com".into(),
            name: "Dana".into(),
            role: Role::Designer,
        })
        .unwrap();
    let guest = admin
        .add_account(&NewAccount {
            email: "g@example.com".into(),
            name: "Gil".into(),
            role: Role::Guest,
        })
        .unwrap();
    assert!(
        admin
            .add_account(&NewAccount {
                email: "d@example.com".into(),
                name: "Twice".into(),
                role: Role::User,
            })
            .is_err(),
        "one member per e-mail"
    );
    let d = client(&admin.token_for(&designer.id, None).unwrap().secret);
    let g = client(&admin.token_for(&guest.id, None).unwrap().secret);
    assert_eq!(d.me().unwrap().account.name, "Dana");
    // Only administrators add members; an expired token is refused.
    assert!(
        d.add_account(&NewAccount {
            email: "x@example.com".into(),
            name: "X".into(),
            role: Role::User,
        })
        .is_err()
    );
    let old = admin.token_for(&designer.id, Some(1)).unwrap();
    assert!(client(&old.secret).me().is_err());
    // Teams group members.
    let team = admin
        .add_team(&NewTeam {
            name: "Panel".into(),
            members: vec![designer.id.clone(), guest.id.clone()],
        })
        .unwrap();
    assert_eq!(admin.teams().unwrap()[0].members.len(), 2);
    assert_eq!(team.name, "Panel");
    // A designer creates folders, unique among siblings; a guest cannot, but sees them.
    let top = d
        .add_folder(&NewFolder {
            parent: None,
            name: "Machines".into(),
        })
        .unwrap();
    assert!(
        d.add_folder(&NewFolder {
            parent: None,
            name: "Machines".into(),
        })
        .is_err()
    );
    d.add_folder(&NewFolder {
        parent: Some(top.id.clone()),
        name: "Press 1".into(),
    })
    .unwrap();
    assert!(
        g.add_folder(&NewFolder {
            parent: None,
            name: "Mine".into(),
        })
        .is_err()
    );
    // Its name is one a file could have, as a renamed folder's is.
    for name in ["", " ", "..", "a/b", "a\\b", "a\nb"] {
        assert!(
            d.add_folder(&NewFolder {
                parent: None,
                name: name.into(),
            })
            .is_err(),
            "{name:?}"
        );
    }
    assert_eq!(g.folders().unwrap().len(), 2);
}
