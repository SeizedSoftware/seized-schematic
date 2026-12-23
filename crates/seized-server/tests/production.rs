//! The production administration driven through the client, in-process (T12.13, ADR-0213;
//! spec BLD-050, BLD-051).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{NewAccount, Transport};
use seized_core::cloud_access::Role;
use seized_core::prod_admin::{Cleanup, INITIAL_ACCESS_CODE, SettingsChange};
use seized_core::prod_order::{NewOrder, OrderSource, template};
use seized_server::InProcess;

fn org() -> (tempfile::TempDir, Client, Client) {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let admin_token = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server.clone(), &admin_token);
    let a = admin
        .add_account(&NewAccount {
            email: "u@example.com".into(),
            name: "User".into(),
            role: Role::User,
        })
        .unwrap();
    let user = Client::with(server, &admin.token_for(&a.id, None).unwrap().secret);
    (tmp, admin, user)
}

#[test]
fn a_non_admin_cannot_open_the_administration() {
    // BLD-051 AC: a user, even with the code, does not get in; the code is checked.
    let (_tmp, admin, user) = org();
    assert!(user.production_unlock(INITIAL_ACCESS_CODE).is_err());
    assert!(user.production_settings(INITIAL_ACCESS_CODE).is_err());
    assert!(admin.production_unlock("9999").is_err());
    admin.production_unlock(INITIAL_ACCESS_CODE).unwrap();
    // Users read the help URL only.
    assert_eq!(user.production_help().unwrap().help_url, "");
}

#[test]
fn settings_keep_their_rules() {
    // BLD-050 AC: an access code under 4 characters and a clean-up without a limit are
    // refused; the mail password never comes back.
    let (_tmp, admin, user) = org();
    let mut s = admin.production_settings(INITIAL_ACCESS_CODE).unwrap();
    s.help_url = "https://help.example.com".into();
    s.mail.address = "smtp.example.com".into();
    s.mail.port = 587;
    s.mail.password = "secret".into();
    let short = SettingsChange {
        settings: s.clone(),
        new_access_code: Some("123".into()),
    };
    assert!(
        admin
            .set_production_settings(INITIAL_ACCESS_CODE, &short)
            .unwrap_err()
            .contains("4")
    );
    let mut unlimited = s.clone();
    unlimited.cleanup = Cleanup {
        max_orders: None,
        idle_days: None,
    };
    assert!(
        admin
            .set_production_settings(
                INITIAL_ACCESS_CODE,
                &SettingsChange {
                    settings: unlimited,
                    new_access_code: None,
                },
            )
            .is_err()
    );
    let stored = admin
        .set_production_settings(
            INITIAL_ACCESS_CODE,
            &SettingsChange {
                settings: s,
                new_access_code: Some("2468".into()),
            },
        )
        .unwrap();
    assert_eq!(stored.mail.password, "", "never sent back");
    assert!(admin.production_unlock(INITIAL_ACCESS_CODE).is_err());
    admin.production_unlock("2468").unwrap();
    assert_eq!(
        user.production_help().unwrap().help_url,
        "https://help.example.com"
    );
    // A clean-up keeping one order removes the others not in use.
    for name in ["A", "B", "C"] {
        admin
            .create_order(&NewOrder {
                name: name.into(),
                source: OrderSource::Rows { rows: template() },
                workplaces: vec![],
            })
            .unwrap();
    }
    let mut keep_one = admin.production_settings("2468").unwrap();
    keep_one.cleanup = Cleanup {
        max_orders: Some(1),
        idle_days: None,
    };
    admin
        .set_production_settings(
            "2468",
            &SettingsChange {
                settings: keep_one,
                new_access_code: None,
            },
        )
        .unwrap();
    assert_eq!(admin.production_cleanup("2468").unwrap().len(), 2);
    assert_eq!(admin.orders().unwrap().len(), 1);
    assert!(admin.production_cleanup("0000").is_err());
}
