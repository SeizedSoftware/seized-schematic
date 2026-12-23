//! What a caller must not reach: more than their token gives, another organization's data, or
//! the machines around the server.

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{NewAccount, NewFolder, NewTeam, Transport};
use seized_core::cloud_access::Role;
use seized_server::InProcess;

struct Server {
    _tmp: tempfile::TempDir,
    transport: Arc<dyn Transport>,
    /// The administrators of two organizations on the server.
    acme: Client,
    other: Client,
}

fn server() -> Server {
    let tmp = tempfile::tempdir().unwrap();
    let [acme, other] = ["Acme", "Other"].map(|org| {
        seized_server::init(tmp.path(), org, "a@example.com", "Ada")
            .unwrap()
            .secret
    });
    let transport: Arc<dyn Transport> = Arc::new(InProcess::new(tmp.path()).unwrap());
    Server {
        _tmp: tmp,
        acme: Client::with(transport.clone(), &acme),
        other: Client::with(transport.clone(), &other),
        transport,
    }
}

impl Server {
    fn client(&self, token: &str) -> Client {
        Client::with(self.transport.clone(), token)
    }
}

fn in_an_hour() -> i64 {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    i64::try_from(now.as_secs()).unwrap() + 3600
}

#[test]
fn a_token_creates_none_that_outlives_it() {
    let s = server();
    let end = in_an_hour();
    let short = s.client(&s.acme.new_token(Some(end)).unwrap().secret);
    for expires in [None, Some(end + 1)] {
        let e = short.new_token(expires).unwrap_err();
        assert!(e.contains("outlive"), "{expires:?}: {e}");
    }
    assert_eq!(short.new_token(Some(end)).unwrap().expires, Some(end));
    // Nor through the administrator's way, for themselves or for a member they add.
    let me = short.me().unwrap().account.id;
    let member = short
        .add_account(&NewAccount {
            email: "b@example.com".into(),
            name: "Bo".into(),
            role: Role::Admin,
        })
        .unwrap()
        .id;
    for account in [&me, &member] {
        let e = short.token_for(account, None).unwrap_err();
        assert!(e.contains("outlive"), "{e}");
        assert!(short.token_for(account, Some(end)).is_ok());
    }
    // A token without end still creates any.
    assert_eq!(s.acme.new_token(None).unwrap().expires, None);
    assert_eq!(s.acme.token_for(&member, None).unwrap().expires, None);
}

#[test]
fn a_folder_goes_only_below_one_of_its_own_organization() {
    let s = server();
    let folder = |c: &Client, parent: Option<&str>, name: &str| {
        c.add_folder(&NewFolder {
            parent: parent.map(Into::into),
            name: name.into(),
        })
    };
    let theirs = folder(&s.other, None, "Plant").unwrap();
    let e = folder(&s.acme, Some(&theirs.id), "Mine").unwrap_err();
    assert!(e.contains("No such folder"), "{e}");
    // A folder that does not exist answers the same, so theirs does not show.
    assert_eq!(folder(&s.acme, Some("nowhere"), "Mine").unwrap_err(), e);
    assert!(s.acme.folders().unwrap().is_empty());
    s.other.delete_folder(&theirs.id).unwrap();
}

#[test]
fn a_refused_team_leaves_nothing_behind() {
    let s = server();
    let me = s.acme.me().unwrap().account.id;
    let e = s
        .acme
        .add_team(&NewTeam {
            name: "Panel".into(),
            members: vec![me.clone(), me],
        })
        .unwrap_err();
    assert!(e.contains("listed twice"), "{e}");
    assert!(s.acme.teams().unwrap().is_empty());
}
