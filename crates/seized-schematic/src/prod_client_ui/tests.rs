//! The production client against an order service in the same process.

use std::path::Path;
use std::sync::Arc;

use super::work::EditDialog;
use crate::actions::tests::{Checked, test_state};
use crate::state::AppState;
use seized_core::cloud::{NewAccount, Transport};
use seized_core::cloud_access::Role;
use seized_core::prod_admin::{INITIAL_ACCESS_CODE, ProductionSettings, SettingsChange};
use seized_core::prod_order::{NewOrder, OrderSource, WorkState, WorkStep, template};

#[path = "../../../seized-server/tests/support/mail_server.rs"]
mod mail_server;

/// An order service in `dir`, and its administrator's token.
pub fn service(dir: &std::path::Path) -> (Arc<dyn Transport>, String) {
    let data = dir.join("server");
    let admin = seized_server::init(&data, "Acme", "admin@example.com", "Admin")
        .unwrap()
        .secret;
    let server = Arc::new(seized_server::InProcess::new(&data).unwrap());
    (server, admin)
}

/// The program's state connected to `server` with `token`.
pub fn connected(dir: &std::path::Path, server: Arc<dyn Transport>, token: String) -> Checked {
    let mut s = test_state(dir);
    connect(&mut s, server, token);
    s
}

pub fn connect(s: &mut AppState, server: Arc<dyn Transport>, token: String) {
    s.cloud_transport = Some(server);
    crate::cloud_ui::save_connection(
        &s.config.root,
        &crate::cloud_ui::Connection {
            url: "https://orders.example.com".into(),
            token,
        },
    )
    .unwrap();
}

impl AppState {
    /// Opens order `id` for work in `step`.
    pub fn production_open_order(&mut self, id: &str, step: WorkStep) -> Result<(), String> {
        self.production_open(id)?;
        self.production_enter(step)
    }
}

/// Changes the production settings.
pub fn configure(client: &seized_cloud::Client, change: impl FnOnce(&mut ProductionSettings)) {
    let mut settings = client.production_settings(INITIAL_ACCESS_CODE).unwrap();
    change(&mut settings);
    client
        .set_production_settings(
            INITIAL_ACCESS_CODE,
            &SettingsChange {
                settings,
                new_access_code: None,
            },
        )
        .unwrap();
}

#[test]
fn a_non_admin_user_cannot_open_order_management() {
    // BLD-051 AC; a Designer with the access code works the overview and the work list.
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let admin = seized_cloud::Client::with(server.clone(), &admin);
    let token = |role: Role, email: &str| {
        let a = admin
            .add_account(&NewAccount {
                email: email.into(),
                name: email.into(),
                role,
            })
            .unwrap();
        admin.token_for(&a.id, None).unwrap().secret
    };
    admin
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap();
    let mut s = test_state(tmp.path());
    s.cloud_transport = Some(server);
    let connect = |s: &mut crate::state::AppState, token: String| {
        crate::cloud_ui::save_connection(
            &s.config.root,
            &crate::cloud_ui::Connection {
                url: "https://orders.example.com".into(),
                token,
            },
        )
        .unwrap();
    };
    connect(&mut s, token(Role::User, "u@example.com"));
    s.set_production_mode(true);
    assert!(s.open_order_management().is_err(), "no access code yet");
    assert!(s.production_unlock(INITIAL_ACCESS_CODE).is_err(), "a user");
    assert!(s.open_order_management().is_err());
    assert!(s.open_production_settings().is_err());
    // A Designer with the code.
    connect(&mut s, token(Role::Designer, "d@example.com"));
    assert!(s.production_unlock("1111").is_err(), "a wrong code");
    s.production_unlock(INITIAL_ACCESS_CODE).unwrap();
    s.open_order_management().unwrap();
    let orders = s.production_client.as_ref().unwrap().orders.clone();
    assert_eq!(orders[0].name, "Cabinet 1");
    s.production_open_order(&orders[0].id, WorkStep::Components)
        .unwrap();
    let rows = s.production_work_list();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].1.item, "-K1");
    assert_eq!(rows[0].1.state, WorkState::Open);
    s.production_open_order(&orders[0].id, WorkStep::RailsAndDucts)
        .unwrap();
    assert_eq!(s.production_work_list().len(), 2);
    s.open_production_settings().unwrap();
    assert!(s.production_client.as_ref().unwrap().settings.is_some());
    s.set_production_mode(false);
    assert!(s.production.is_none());
}

#[test]
fn clicking_rail_one_installs_it_and_opens_rail_two() {
    // BLD-035 AC through the client and the order service; BLD-036 AC: the multi view's
    // rail node marks every child.
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    // The template with Rail and Strip columns: two terminals of -X1 on rail R1.
    let mut rows = template();
    rows[0].extend(["Rail".to_string(), "Strip".to_string()]);
    for r in rows.iter_mut().skip(1) {
        r.extend([String::new(), String::new()]);
    }
    for tag in ["-X1:1", "-X1:2"] {
        let mut r = template()[3].clone();
        r[1] = tag.into();
        r[2] = "TB-2.5".into();
        r.extend(["R1".to_string(), "-X1".to_string()]);
        rows.push(r);
    }
    let id = client
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows },
            workplaces: vec![],
        })
        .unwrap()
        .id;
    let mut s = connected(tmp.path(), server, admin);
    s.set_production_mode(true);
    s.production_open_order(&id, WorkStep::RailsAndDucts)
        .unwrap();
    s.production_click(0).unwrap();
    let v = s.production.as_ref().unwrap();
    assert_eq!(v.order.data.rails[0].state, WorkState::Done);
    assert_eq!(v.selected, Some(1), "rail 2 opens");
    // The multi view: R1 with its two terminals, installed at once.
    s.production_open_order(&id, WorkStep::Components).unwrap();
    s.production_rail_node(0, WorkState::Done).unwrap();
    let v = s.production.as_ref().unwrap();
    let done: Vec<&str> = v
        .order
        .data
        .components
        .iter()
        .filter(|c| c.state == WorkState::Done)
        .map(|c| c.device_tag.as_str())
        .collect();
    assert_eq!(done, ["-X1:1", "-X1:2"]);
    // The strip view lists the strip's terminals; the scan finds them by part.
    s.production.as_mut().unwrap().view = crate::prod_order_ui::ListView::Strips;
    assert_eq!(s.production_work_list().len(), 2);
    assert_eq!(s.production_search("TB-2.5").unwrap(), 2);
    // BLD-043: the same code steps to the second hit, then restores the list.
    assert_eq!(s.production_search("TB-2.5").unwrap(), 2);
    assert_eq!(s.production_search("TB-2.5").unwrap(), 0);
    assert!(s.production.as_ref().unwrap().hits.is_none());
    // A lock keeps the item for its holder.
    s.production_lock(0, true).unwrap();
    assert_eq!(
        s.production.as_ref().unwrap().order.locks.len(),
        1,
        "locked"
    );
}

#[test]
fn connections_install_by_ends_and_locked_properties_are_read_only() {
    // BLD-037 AC: source then target, partially then fully installed; BLD-038 AC: a
    // locked property is read-only in the edit dialog.
    use seized_core::prod_schemes::EditRules;
    use seized_core::prod_work::End;
    use seized_core::prod_work::ItemRef;
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    let id = client
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap()
        .id;
    configure(&client, |settings| {
        settings.workflow.edit_properties = true;
        settings.workflow.edit_rules.insert(
            WorkStep::Connections,
            EditRules {
                ranges: [("Colour".to_string(), vec!["BK".into(), "BU".into()])].into(),
                locked: vec!["Cross-section".into()],
            },
        );
    });
    let mut s = connected(tmp.path(), server, admin);
    s.set_production_mode(true);
    s.production_open_order(&id, WorkStep::Connections).unwrap();
    s.production_install(0, Some(End::Source)).unwrap();
    assert_eq!(s.production_work_list()[0].1.state, WorkState::Partial);
    s.production_install(0, Some(End::Target)).unwrap();
    assert_eq!(s.production_work_list()[0].1.state, WorkState::Done);
    let w1 = ItemRef {
        step: WorkStep::Connections,
        index: 0,
    };
    let mut d = EditDialog {
        step: WorkStep::Connections,
        items: vec![w1],
        typed: Default::default(),
    };
    let fields = s.production_edit_fields(&d);
    let field = |p: &str| fields.iter().find(|f| f.property == p).unwrap().clone();
    assert!(!field("Cross-section").editable, "locked: read-only");
    assert_eq!(field("Cross-section").value, "1.5");
    assert!(field("Designation").editable);
    assert_eq!(field("Colour").choices, ["BK", "BU"]);
    d.typed.insert("Designation".into(), "W7".into());
    s.production_apply_edit(&d).unwrap();
    assert!(s.production_edit(vec![w1], "Cross-section", "2.5").is_err());
    assert!(
        s.production_edit(vec![w1], "Colour", "RD").is_err(),
        "no value of the range"
    );
    let o = &s.production.as_ref().unwrap().order;
    assert_eq!(o.data.connections[0].designation, "W7");
    assert!(seized_core::prod_work::edited(o, w1));
}

#[test]
fn a_screenshot_attached_to_a_comment_goes_out_with_its_mail() {
    // BLD-033 AC through the client; BLD-032: confirmation before read.
    use seized_core::prod_notes::INSTRUCTION_HEADER;
    use seized_core::prod_work::ItemRef;
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    let id = client
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap()
        .id;
    client
        .import_instructions(
            &id,
            vec![
                INSTRUCTION_HEADER.map(String::from).to_vec(),
                ["Order", "", "", "", "Wear gloves", "y"]
                    .map(String::from)
                    .to_vec(),
            ],
        )
        .unwrap();
    let (port, talk) = mail_server::mail_server(false);
    configure(&client, |settings| {
        settings.mail.address = "127.0.0.1".into();
        settings.mail.port = port;
        settings.mail.from = "orders@example.com".into();
    });
    let mut s = connected(tmp.path(), server, admin);
    s.set_production_mode(true);
    s.production_open_order(&id, WorkStep::Components).unwrap();
    assert!(s.production_read_instruction(0, false).is_err());
    s.production_read_instruction(0, true).unwrap();
    let shot = tmp.path().join("screenshot.png");
    std::fs::write(&shot, [0x89, b'P', b'N', b'G']).unwrap();
    let k1 = ItemRef {
        step: WorkStep::Components,
        index: 0,
    };
    let shot = super::notes::file(&shot).unwrap();
    s.production_comment(Some(k1), "Loose coil", vec![shot])
        .unwrap();
    s.production_mail_comments(vec![0], "lead@example.com")
        .unwrap();
    let told = talk.join().unwrap();
    assert!(told.contains("RCPT TO:<lead@example.com>"), "{told}");
    assert!(told.contains("filename=\"screenshot.png\""), "{told}");
    assert!(told.contains("iVBORw=="), "{told}");
}

#[test]
fn two_check_clicks_mark_correction_required_and_monitoring_is_for_administrators() {
    // BLD-041 AC through the client; BLD-049: the monitoring behind the access code.
    use seized_core::prod_order::OrderSettings;
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    let id = client
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap()
        .id;
    let mut s = connected(tmp.path(), server, admin);
    s.set_production_mode(true);
    s.production_open_order(&id, WorkStep::Connections).unwrap();
    s.production_install(0, None).unwrap();
    client
        .order_settings(
            &id,
            &OrderSettings {
                check_mode: Some(true),
                ..Default::default()
            },
        )
        .unwrap();
    s.production_open_order(&id, WorkStep::Connections).unwrap();
    assert_eq!(s.production_work_list().len(), 1);
    s.production_check(0).unwrap();
    s.production_check(0).unwrap();
    assert_eq!(s.production_work_list()[0].1.state, WorkState::Faulty);
    assert!(
        s.open_monitoring(7).is_err(),
        "the administration is closed"
    );
    s.production_unlock(INITIAL_ACCESS_CODE).unwrap();
    s.open_monitoring(7).unwrap();
    let m = s
        .production_client
        .as_ref()
        .unwrap()
        .monitoring
        .clone()
        .unwrap();
    assert_eq!(m.data.counts.connections, 3);
}

#[test]
fn a_protected_workplace_signs_in_with_its_pin_and_labels_use_the_separator() {
    // BLD-048 and BLD-039 AC through the client; the machine file gives holders.
    use seized_core::prod_devices::{Separator, Workplace};
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    configure(&client, |settings| {
        settings.workplaces.enabled = true;
        settings.workplaces.pin_protection = true;
        settings.workplaces.list = vec![Workplace {
            id: 7,
            name: "Bench 7".into(),
            pin: "2468".into(),
            devices: vec![],
        }];
    });
    let id = client
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap()
        .id;
    let mut s = connected(tmp.path(), server, admin);
    s.set_production_mode(true);
    assert!(s.production_sign_in(7, "").is_err(), "no PIN");
    s.production_sign_in(7, "2468").unwrap();
    assert_eq!(
        s.production_client
            .as_ref()
            .unwrap()
            .workplace
            .as_ref()
            .unwrap()
            .name,
        "Bench 7"
    );
    s.production_open_order(&id, WorkStep::Connections).unwrap();
    s.production_client.as_mut().unwrap().user.labels.separator = Separator::Custom('#');
    assert_eq!(s.production_label_data(&[0]).unwrap(), "-K1:A1#-X1:1\n");
    let csv = tmp.path().join("machine.csv");
    std::fs::write(&csv, "Wire;Holder\nW1;H4\n").unwrap();
    assert_eq!(s.production_machine_file(&csv).unwrap().assigned, 1);
    assert_eq!(
        s.production.as_ref().unwrap().order.data.connections[0].holder,
        "H4"
    );
}

#[test]
fn labels_and_wires_go_to_the_workplaces_devices() {
    // BLD-039: printer, range and copies; BLD-048: the machine's address; BLD-028: orders
    // sent from the management.
    use seized_core::prod_devices::{Device, Interface, Workplace};
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    let folder = |name: &str| {
        let dir = tmp.path().join(name);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    };
    let (labels, wires) = (folder("labels"), folder("wires"));
    let device = |interface, name: &str, at: &Path| Device {
        interface,
        name: name.into(),
        address: at.display().to_string(),
    };
    configure(&client, |settings| {
        settings.workplaces.enabled = true;
        settings.workplaces.list = vec![Workplace {
            id: 7,
            name: "Bench 7".into(),
            pin: String::new(),
            devices: vec![
                device(Interface::Printer, "Labels 7", &labels),
                device(Interface::WireFabrication, "Cutter", &wires),
            ],
        }];
    });
    let id = client
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows: template() },
            workplaces: vec![],
        })
        .unwrap()
        .id;
    let mut s = connected(tmp.path(), server, admin);
    s.set_production_mode(true);
    let sent = |dir: &Path| -> Vec<String> {
        std::fs::read_dir(dir)
            .unwrap()
            .map(|f| std::fs::read_to_string(f.unwrap().path()).unwrap())
            .collect()
    };
    s.spooler = std::rc::Rc::new(crate::spool::testing::Recording::default());
    s.production_open_order(&id, WorkStep::Connections).unwrap();
    use seized_core::prod_schemes::Button;
    assert!(!s.production_buttons().0.contains(&Button::PrintLabels));
    s.production_sign_in(7, "").unwrap();
    let (shown, _) = s.production_buttons();
    assert!(shown.contains(&Button::PrintLabels) && shown.contains(&Button::SendToMachine));

    let mut d = s.production_print_dialog(vec![0]);
    d.copies = 2;
    assert_eq!(s.production_print(&d).unwrap(), 2);
    assert_eq!(sent(&labels), ["-K1:A1;-X1:1\n-K1:A1;-X1:1\n"]);
    d.range = "2".into();
    assert!(s.production_print(&d).is_err(), "there is one label");
    // A printer of the system gets the labels drawn.
    d.range.clear();
    d.printer = d.printers.last().cloned();
    assert_eq!(s.production_print(&d).unwrap(), 2);
    assert_eq!(sent(&labels).len(), 1);

    let machine = s.production_machines().remove(0);
    s.production_send_wires(&machine, None).unwrap();
    assert!(sent(&wires)[0].contains("W1;-K1:A1;-X1:1;"));
    s.production_unlock(INITIAL_ACCESS_CODE).unwrap();
    s.open_order_management().unwrap();
    let machines = s
        .production_client
        .as_ref()
        .unwrap()
        .manage
        .machines
        .clone();
    assert_eq!(machines, std::slice::from_ref(&machine));
    s.production_send_orders(&machine, &[id]).unwrap();
    assert_eq!(sent(&wires).len(), 2);
}

#[test]
fn selecting_a_scheme_changes_the_columns_at_once_and_the_smart_filter_narrows() {
    // BLD-045 and BLD-046 AC through the client; the choice is kept on this computer.
    use seized_core::prod_schemes::{ColumnScheme, FilterField};
    let tmp = tempfile::tempdir().unwrap();
    let (server, admin) = service(tmp.path());
    let client = seized_cloud::Client::with(server.clone(), &admin);
    configure(&client, |settings| {
        settings.workflow.smart_filter = true;
        settings.schemes.columns = vec![ColumnScheme {
            step: WorkStep::Components,
            name: "Short".into(),
            columns: vec!["Device tag".into(), "Location".into()],
        }];
    });
    let mut rows = template();
    let base = rows[3].clone();
    rows.truncate(3);
    for (tag, enclosure, site) in [("-K1", "+A", "P1"), ("-K2", "+B", "P2")] {
        let mut r = base.clone();
        r[1] = tag.into();
        r[4] = enclosure.into();
        r[5] = site.into();
        rows.push(r);
    }
    let id = client
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: OrderSource::Rows { rows },
            workplaces: vec![],
        })
        .unwrap()
        .id;
    let mut s = connected(tmp.path(), server, admin);
    s.set_production_mode(true);
    s.production_open_order(&id, WorkStep::Components).unwrap();
    assert_eq!(s.production_work_list()[0].1.cells.len(), 4, "default");
    s.production_choose("Short", |w| &mut w.column_scheme)
        .unwrap();
    assert_eq!(s.production_work_list()[0].1.cells, ["-K1", "+A"]);
    // The choice outlives the session.
    s.set_production_mode(true);
    assert_eq!(
        s.production_client
            .as_ref()
            .unwrap()
            .user
            .workflow
            .column_scheme[&WorkStep::Components],
        "Short"
    );
    s.production_open_order(&id, WorkStep::Components).unwrap();
    assert_eq!(
        s.production_filter_choices(FilterField::MountingSite),
        ["P1", "P2"]
    );
    s.production.as_mut().unwrap().filter.enclosure = Some("+B".into());
    assert_eq!(
        s.production_filter_choices(FilterField::MountingSite),
        ["P2"]
    );
}
