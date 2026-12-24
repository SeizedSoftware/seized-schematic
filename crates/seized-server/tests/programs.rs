//! The desktop program and the command line at the server (T14.30, ADR-0301, ADR-0322):
//! signing in without a page and through one, the services of the organization, and the
//! improvement program's reports.

mod people;

use people::{PASSWORD, Server};
use seized_cloud::Client;
use seized_core::cloud_accounts::{Product, Step};
use seized_core::usage::Report;
use serde_json::json;

#[test]
fn a_program_signs_in_with_a_password_and_chooses_the_organization() {
    // CLD-003 AC, at the desktop: with two organizations it asks, with one it goes on.
    let s = Server::open();
    let program = Client::with(s.server.clone(), "");
    let ada = s.company_of("Plant", "ada@example.com");
    let one = program
        .sign_in("ada@example.com", PASSWORD, "Desktop")
        .unwrap();
    assert_eq!(one.session.step, Step::Ready);

    let serial = s.company("Works", "w");
    ada.ok(
        "POST",
        "/organizations/join",
        json!({"serial": serial, "customer": "w"}),
    );
    let two = program
        .sign_in("ada@example.com", PASSWORD, "Desktop")
        .unwrap();
    assert_eq!(two.session.step, Step::Choose);
    let works = two.session.identity.unwrap().organizations;
    let works = works.iter().find(|o| o.name == "Works").unwrap();
    let program = program.with_token(&two.secret.unwrap());
    assert!(program.folders().is_err());
    let ready = program.choose_organization(&works.organization).unwrap();
    assert_eq!(ready.step, Step::Ready);
    assert_eq!(program.me().unwrap().organization_name, "Works");
    assert!(
        program
            .tiles()
            .unwrap()
            .iter()
            .any(|t| t.product == Product::UserManagement)
    );

    program.sign_out().unwrap();
    assert!(program.me().is_err());
    let e = program
        .sign_in("ada@example.com", "wrong", "Desktop")
        .unwrap_err();
    assert!(e.contains("password"), "{e}");
}

#[test]
fn a_program_with_two_factors_sends_the_code() {
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let (_, recovery) = ada.enroll();
    let program = Client::with(s.server.clone(), "");
    let begun = program
        .sign_in("ada@example.com", PASSWORD, "Desktop")
        .unwrap();
    assert_eq!(begun.session.step, Step::Code);
    let program = program.with_token(&begun.secret.unwrap());
    assert!(program.sign_in_code("000000").is_err());
    let session = program.sign_in_code(&recovery[0]).unwrap();
    assert_eq!(session.step, Step::Ready);
    assert_eq!(program.me().unwrap().organization_name, "Plant");
}

#[test]
fn a_program_signs_in_through_the_browser() {
    let s = Server::open();
    let ada = s.company_of("Plant", "ada@example.com");
    let program = Client::with(s.server.clone(), "");
    let device = program.start_device("Desktop on lab-3").unwrap();
    assert_eq!(program.poll_device(&device).unwrap(), None);
    let path = format!("/identity/devices/{}", device.code);
    assert_eq!(ada.get(&path)["name"], "Desktop on lab-3");
    ada.prove();
    ada.ok("POST", &path, json!(null));
    let signed = program.poll_device(&device).unwrap().unwrap();
    assert_eq!(signed.session.step, Step::Ready);
    let program = program.with_token(&signed.secret.unwrap());
    assert_eq!(program.me().unwrap().organization_name, "Plant");
    // Once.
    assert!(program.poll_device(&device).is_err());
}

#[test]
fn usage_reports_come_without_a_sign_in_and_nobody_reads_them_over_the_network() {
    // CLD-006.
    let s = Server::open();
    let program = Client::with(s.server.clone(), "");
    let report = Report {
        machine: "7f3a".into(),
        commands: [("page.new".to_string(), [("ribbon".to_string(), 2)].into())].into(),
        ..Report::default()
    };
    program.send_usage(&report).unwrap();
    let kept = seized_server::usage_reports(s.dir()).unwrap();
    assert_eq!(serde_json::from_str::<Report>(&kept[0]).unwrap(), report);
    let ada = s.company_of("Plant", "ada@example.com");
    ada.refused(405, "GET", "/usage", json!(null));
    // The server looks at it too: a name is no part of a report.
    for bad in [
        json!({"machine": "7f3a", "settings": ["Acme GmbH"]}),
        json!({"machine": "7f3a", "user": "ada"}),
    ] {
        let mut whole = serde_json::to_value(&report).unwrap();
        for (k, v) in bad.as_object().unwrap() {
            whole[k] = v.clone();
        }
        let (status, _) = ada.call("POST", "/usage", whole);
        assert!((400..500).contains(&status), "{status}");
    }
    assert_eq!(seized_server::usage_reports(s.dir()).unwrap().len(), 1);
}

#[test]
fn the_server_says_that_it_works() {
    let s = Server::open();
    assert_eq!(s.browser().get("/health"), json!({"status": "ok"}));
}
