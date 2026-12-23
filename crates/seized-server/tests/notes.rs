//! Instructions, comments and tags of orders driven through the client, in-process (T12.16,
//! ADR-0213; spec BLD-032, BLD-033, BLD-034).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::Transport;
use seized_core::mail::MailFile;
use seized_core::prod_admin::{INITIAL_ACCESS_CODE, SettingsChange};
use seized_core::prod_notes::{INSTRUCTION_HEADER, MailComments, Tag, TagRequest};
use seized_core::prod_order::{NewOrder, OrderSource, WorkStep, template};
use seized_core::prod_work::{ItemRef, WorkAction};
use seized_server::InProcess;

#[test]
fn a_comments_screenshot_is_mailed_and_instructions_and_tags_follow_their_rules() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server, &token);
    let a = admin
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap();
    // BLD-032: instructions from the template; one needs a confirmation.
    let rows: Vec<Vec<String>> = vec![
        INSTRUCTION_HEADER.map(String::from).to_vec(),
        ["Order", "", "", "", "Wear gloves", "y"]
            .map(String::from)
            .to_vec(),
    ];
    let o = admin.import_instructions(&a.id, rows).unwrap();
    assert_eq!(o.instructions.len(), 1);
    admin.open_order(&a.id).unwrap();
    let read = |confirm| WorkAction::ReadInstruction { index: 0, confirm };
    assert!(admin.order_work(&a.id, &read(false)).is_err());
    admin.order_work(&a.id, &read(true)).unwrap();
    // BLD-033: a comment with a screenshot, mailed: the outbox holds the file.
    let shot = MailFile {
        name: "screenshot.png".into(),
        data: vec![1, 2, 3, 4],
    };
    let k1 = ItemRef {
        step: WorkStep::Components,
        index: 0,
    };
    admin
        .order_work(
            &a.id,
            &WorkAction::Comment {
                target: Some(k1),
                text: "Loose coil".into(),
                files: vec![shot.clone()],
                at: 5,
            },
        )
        .unwrap();
    let mail = MailComments {
        indexes: vec![0],
        to: "lead@example.com".into(),
    };
    assert!(
        admin.mail_order_comments(&a.id, &mail).is_err(),
        "no mail server configured"
    );
    let mut s = admin.production_settings(INITIAL_ACCESS_CODE).unwrap();
    s.mail.address = "smtp.example.com".into();
    s.mail.port = 587;
    s.mail.from = "orders@example.com".into();
    s.tags_enabled = true;
    s.tags = vec![Tag {
        name: "Check".into(),
        graphic: "flag".into(),
    }];
    admin
        .set_production_settings(
            INITIAL_ACCESS_CODE,
            &SettingsChange {
                settings: s.clone(),
                new_access_code: None,
            },
        )
        .unwrap();
    admin.mail_order_comments(&a.id, &mail).unwrap();
    let out = seized_server::take_mails(&data).unwrap();
    let m = out.iter().find(|m| m.to == "lead@example.com").unwrap();
    assert_eq!(m.attachments, [shot]);
    assert!(m.body.contains("Loose coil"));
    // BLD-034: a sixth tag is refused; a defined tag goes on an item.
    s.tags = ["A", "B", "C", "D", "E", "F"]
        .iter()
        .map(|n| Tag {
            name: (*n).into(),
            graphic: String::new(),
        })
        .collect();
    assert!(
        admin
            .set_production_settings(
                INITIAL_ACCESS_CODE,
                &SettingsChange {
                    settings: s,
                    new_access_code: None,
                },
            )
            .is_err()
    );
    let o = admin
        .tag_order_items(
            &a.id,
            &TagRequest {
                items: vec![k1],
                tag: "Check".into(),
                on: true,
            },
        )
        .unwrap();
    assert!(o.tags["components:0"].contains("Check"));
    assert!(
        admin
            .tag_order_items(
                &a.id,
                &TagRequest {
                    items: vec![k1],
                    tag: "Unknown".into(),
                    on: true,
                },
            )
            .is_err()
    );
}
