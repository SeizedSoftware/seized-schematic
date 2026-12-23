//! Workplaces and the wire-fabrication machine driven through the client, in-process
//! (T12.19, ADR-0213; spec BLD-048).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::Transport;
use seized_core::prod_admin::{INITIAL_ACCESS_CODE, SettingsChange};
use seized_core::prod_devices::{Device, Interface, Workplace};
use seized_core::prod_order::{NewOrder, OrderSource, template};
use seized_server::InProcess;

#[test]
fn workplaces_sign_in_with_their_pin_and_the_machine_file_gives_holders() {
    let tmp = tempfile::tempdir().unwrap();
    let data = tmp.path().join("server");
    let token = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
        .unwrap()
        .secret;
    let server: Arc<dyn Transport> = Arc::new(InProcess::new(&data).unwrap());
    let admin = Client::with(server, &token);
    assert!(admin.workplace_sign_in(1, "").is_err(), "switched off");
    let mut s = admin.production_settings(INITIAL_ACCESS_CODE).unwrap();
    s.workplaces.enabled = true;
    s.workplaces.pin_protection = true;
    s.workplaces.list = vec![
        Workplace {
            id: 1,
            name: "Bench 1".into(),
            pin: "4321".into(),
            devices: vec![Device {
                interface: Interface::Printer,
                name: "Labels".into(),
                address: "10.0.0.5".into(),
            }],
        },
        Workplace {
            id: 2,
            name: "Bench 2".into(),
            pin: String::new(),
            devices: vec![],
        },
    ];
    let mut dup = s.clone();
    dup.workplaces.list[1].pin = "4321".into();
    let change = |settings| SettingsChange {
        settings,
        new_access_code: None,
    };
    assert!(
        admin
            .set_production_settings(INITIAL_ACCESS_CODE, &change(dup))
            .is_err(),
        "PINs are unique"
    );
    let stored = admin
        .set_production_settings(INITIAL_ACCESS_CODE, &change(s))
        .unwrap();
    assert_eq!(stored.workplaces.lacking_pins(), [2]);
    // BLD-048 AC: without its PIN a protected workplace cannot be signed in.
    assert!(admin.workplace_sign_in(2, "").is_err());
    assert!(admin.workplace_sign_in(1, "0000").is_err());
    let w = admin.workplace_sign_in(1, "4321").unwrap();
    assert_eq!((w.name.as_str(), w.devices.len()), ("Bench 1", 1));
    // The machine's CSV gives the order's wires their holders.
    let o = admin
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap();
    assert!(admin.order_holders(&o.id, "W1;H1").is_err(), "not open");
    admin.open_order(&o.id).unwrap();
    let r = admin.order_holders(&o.id, "W1;H1\nW7;H2\n").unwrap();
    assert_eq!(
        (r.assigned, r.unknown.as_slice()),
        (1, ["W7".to_string()].as_slice())
    );
    assert_eq!(admin.order(&o.id).unwrap().data.connections[0].holder, "H1");
}
