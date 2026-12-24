//! The order service driven through the client, in-process (T12.11, ADR-0213; spec BLD-028,
//! BLD-029).

use std::sync::Arc;

use seized_cloud::Client;
use seized_core::cloud::{ItemKind, NewAccount, NewFolder, Transport};
use seized_core::cloud_access::Role;
use seized_core::prod_order::{
    Bulk, BulkRequest, NewOrder, NewSeries, OrderSource, OrderStatus, template,
};
use seized_server::InProcess;

struct Org {
    _tmp: tempfile::TempDir,
    work: std::path::PathBuf,
    designer: Client,
    user: Client,
    guest: Client,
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
        Client::with(
            server.clone(),
            &admin.token_for(&a.id, None).unwrap().secret,
        )
    };
    Org {
        designer: member("d@example.com", Role::Designer),
        user: member("u@example.com", Role::User),
        guest: member("g@example.com", Role::Guest),
        work,
        _tmp: tmp,
    }
}

fn rows() -> OrderSource {
    OrderSource::Rows { rows: template() }
}

#[test]
fn an_order_in_use_cannot_be_bulk_renamed() {
    // BLD-028 AC: opened by a user it shows in use; a bulk rename is refused.
    let o = org();
    let a = o
        .designer
        .create_order(&NewOrder {
            name: "Cabinet 1".into(),
            source: rows(),
            workplaces: vec!["Bench 3".into()],
        })
        .unwrap();
    assert_eq!(a.data.rails.len(), 2);
    let b = o
        .designer
        .create_order(&NewOrder {
            name: "Cabinet 2".into(),
            source: rows(),
            workplaces: vec![],
        })
        .unwrap();
    let list = o.user.orders().unwrap();
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].status, OrderStatus::Created);
    assert_eq!(list[0].workplaces, ["Bench 3"]);
    o.user.open_order(&a.id).unwrap();
    let list = o.designer.orders().unwrap();
    assert!(list[0].in_use_by.is_some(), "the green dot");
    // Someone else cannot open it meanwhile.
    assert!(o.designer.open_order(&a.id).is_err());
    let rename = BulkRequest {
        ids: vec![a.id.clone(), b.id.clone()],
        action: Bulk::Rename {
            names: vec!["X".into(), "Y".into()],
        },
    };
    let err = o.designer.bulk_orders(&rename).unwrap_err();
    assert!(err.contains("in use"), "{err}");
    assert_eq!(
        o.designer.order(&b.id).unwrap().name,
        "Cabinet 2",
        "nothing changed"
    );
    // Closed, the bulk actions go through.
    o.user.close_order(&a.id).unwrap();
    o.designer.bulk_orders(&rename).unwrap();
    o.designer
        .bulk_orders(&BulkRequest {
            ids: vec![a.id.clone()],
            action: Bulk::AssignWorkplace {
                workplace: "Bench 4".into(),
            },
        })
        .unwrap();
    assert_eq!(
        o.designer.order(&a.id).unwrap().workplaces,
        ["Bench 3", "Bench 4"]
    );
    o.designer
        .bulk_orders(&BulkRequest {
            ids: vec![b.id.clone()],
            action: Bulk::Delete,
        })
        .unwrap();
    assert_eq!(o.designer.orders().unwrap().len(), 1);
    // Users work on orders but do not manage them; guests do neither.
    assert!(
        o.user
            .create_order(&NewOrder {
                name: "Z".into(),
                source: rows(),
                workplaces: vec![],
            })
            .is_err()
    );
    assert!(o.guest.orders().is_err());
}

#[test]
fn a_series_has_at_most_thirty_orders() {
    // BLD-029 AC: 31 are refused; a spreadsheet off the template is refused.
    let o = org();
    let series = |count| NewSeries {
        base: "Line".into(),
        count,
        source: rows(),
        names: vec!["First".into()],
        workplaces: vec!["Bench 1".into()],
    };
    let err = o.designer.create_order_series(&series(31)).unwrap_err();
    assert!(err.contains("30"), "{err}");
    assert!(o.designer.orders().unwrap().is_empty());
    let made = o.designer.create_order_series(&series(3)).unwrap();
    let names: Vec<&str> = made.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(names, ["First", "Line 02", "Line 03"]);
    assert_eq!(made[0].workplaces, ["Bench 1"]);
    assert!(made[1].workplaces.is_empty());
    let mut bad = template();
    bad[0].swap(0, 1);
    assert!(
        o.designer
            .create_order(&NewOrder {
                name: "Bad".into(),
                source: OrderSource::Rows { rows: bad },
                workplaces: vec![],
            })
            .is_err()
    );
}

#[test]
fn an_order_from_a_project_backup_in_data_management() {
    // BLD-029: source A, a project archive stored in data management.
    use seized_core::command::Change;
    use seized_core::object::Object;
    use seized_core::value::Value;
    let o = org();
    let env = seized_store::project_file::FixedEnv {
        user: "ada".into(),
        host: "pc".into(),
    };
    let dir = o.work.join("projects");
    std::fs::create_dir_all(&dir).unwrap();
    let mut p = seized_store::project_file::create_as(&dir, "Plant", "ada", &env).unwrap();
    let mut f = Object::new(seized_core::function::CLASS);
    f.parent = Some(p.root);
    for (k, v) in [
        (
            seized_core::identifier::Block::Device.key(),
            Value::Text("K1".into()),
        ),
        (seized_core::function::MAIN_KEY, Value::Bool(true)),
    ] {
        f.props.insert_raw(k, 0, v);
    }
    p.session
        .commit_system("k1", vec![Change::Insert(f)])
        .unwrap();
    // The same device in a layout space, drawn with a model of its own (BLD-042).
    let (space, c) = seized_core::layout_space::create(&p.session.doc, p.root, "S1", "").unwrap();
    p.session.commit("space", vec![c]).unwrap();
    use seized_geom::{model3d::Model, view3d::v3};
    let model = Model::cuboid(v3(0.0, 0.0, 0.0), v3(45.0, 80.0, 60.0));
    let hash = seized_store::models::store(&p.path, &model).unwrap();
    let mut item = seized_core::placement3d::new_item(
        space,
        "K1",
        &hash,
        &seized_geom::model3d::Rigid::IDENTITY,
        "",
    );
    item.props.insert_raw(
        seized_core::identifier::Block::Device.key(),
        0,
        Value::Text("K1".into()),
    );
    p.session
        .commit_system("item", vec![Change::Insert(item)])
        .unwrap();
    let path = p.path.clone();
    drop(p);
    let backup = o.work.join("Plant.sschbak");
    seized_store::backup::back_up(
        &path,
        &backup,
        &seized_store::backup::BackupOptions {
            projects_dir: dir.clone(),
            ..Default::default()
        },
        &env,
    )
    .unwrap();
    let folder = o
        .designer
        .add_folder(&NewFolder {
            name: "Projects".into(),
            parent: None,
        })
        .unwrap()
        .id;
    let item = o
        .designer
        .upload(&folder, ItemKind::Project, "Plant.sschbak", &backup)
        .unwrap();
    let order = o
        .designer
        .create_order(&NewOrder {
            name: "Plant 1".into(),
            source: OrderSource::Item { id: item.id },
            workplaces: vec![],
        })
        .unwrap();
    assert_eq!(order.data.project, "Plant");
    let tags: Vec<&str> = order
        .data
        .components
        .iter()
        .map(|c| c.device_tag.as_str())
        .collect();
    assert_eq!(tags.len(), 1);
    assert!(tags[0].ends_with("K1"), "{tags:?}");
    // The workshop fetches the model the project had; a stranger's hash gives nothing.
    assert_eq!(order.data.models().into_iter().collect::<Vec<_>>(), [&hash]);
    let to = o.work.join(format!("{hash}.szm"));
    o.user.order_model(&hash, &to).unwrap();
    assert_eq!(
        seized_store::models::load_in(&o.work, &hash).unwrap(),
        model
    );
    assert!(o.user.order_model(&"0".repeat(64), &to).is_err());
    assert!(o.guest.order_model(&hash, &to).is_err());
    let absent = "1".repeat(64);
    assert_eq!(
        o.designer.missing_order_models(&[&hash, &absent]).unwrap(),
        [absent.as_str()]
    );
    // A file under another model's name is refused.
    assert!(o.designer.send_order_model(&absent, &to).is_err());
}

#[test]
fn a_large_cabinets_order_is_taken() {
    // Its wire routes alone are more than the two megabytes other requests may hold.
    let o = org();
    let mut data = seized_core::prod_order::from_rows(&template()).unwrap();
    let route = seized_core::prod_order::Route3d {
        space: "S1".into(),
        points: (0..100)
            .map(|k| [f64::from(k) + 0.123, 456.789, 12.345])
            .collect(),
        diameter: 2.8,
    };
    let wire = data.connections[0].clone();
    data.connections = (0..2000)
        .map(|k| {
            let mut w = wire.clone();
            w.designation = k.to_string();
            w.route = Some(route.clone());
            w
        })
        .collect();
    let order = o
        .designer
        .create_order(&NewOrder {
            name: "Large".into(),
            source: OrderSource::Data { data },
            workplaces: vec![],
        })
        .unwrap();
    assert_eq!(
        o.user.order(&order.id).unwrap().data.connections.len(),
        2000
    );
}

#[test]
fn updating_an_order_in_check_mode_is_refused() {
    // BLD-030 AC; a moved device is listed as "must be moved" in the Modifications step.
    use seized_core::prod_order::{
        ModificationKind, OrderSettings, UpdateRequest, WorkStep, template,
    };
    let o = org();
    // An order whose -K1 is installed already.
    let mut data = seized_core::prod_order::from_rows(&template()).unwrap();
    data.components[0].state = seized_core::prod_order::WorkState::Done;
    // Check mode needs an installed connection (BLD-041).
    data.connections[0].state = seized_core::prod_order::WorkState::Done;
    let a = o
        .designer
        .create_order(&NewOrder {
            name: "Cabinet".into(),
            source: OrderSource::Data { data },
            workplaces: vec![],
        })
        .unwrap();
    o.designer
        .order_settings(
            &a.id,
            &OrderSettings {
                check_mode: Some(true),
                modification_mode: Some(true),
            },
        )
        .unwrap();
    let mut moved = template();
    moved[3][4] = "+CAB2".into();
    let update = UpdateRequest {
        source: OrderSource::Rows { rows: moved },
        preview: false,
    };
    let err = o.designer.update_order(&a.id, &update).unwrap_err();
    assert!(err.contains("check mode"), "{err}");
    o.designer
        .order_settings(
            &a.id,
            &OrderSettings {
                check_mode: Some(false),
                ..Default::default()
            },
        )
        .unwrap();
    // The review before the update changes nothing.
    let before = o.designer.order(&a.id).unwrap();
    let review = UpdateRequest {
        preview: true,
        ..update.clone()
    };
    assert_eq!(o.designer.update_order(&a.id, &review).unwrap().moved, 1);
    assert_eq!(o.designer.order(&a.id).unwrap(), before);
    let sum = o.designer.update_order(&a.id, &update).unwrap();
    assert_eq!(sum.moved, 1);
    let order = o.designer.order(&a.id).unwrap();
    assert_eq!(order.modifications[0].kind, ModificationKind::Move);
    assert_eq!(order.modifications[0].to, "+CAB2");
    // The Modifications step and the others lock each other.
    o.user
        .enter_order_step(&a.id, WorkStep::Modifications)
        .unwrap();
    let err = o
        .designer
        .enter_order_step(&a.id, WorkStep::Components)
        .unwrap_err();
    assert!(err.contains("modifications"), "{err}");
    o.user.leave_order_step(&a.id).unwrap();
    o.designer
        .enter_order_step(&a.id, WorkStep::Components)
        .unwrap();
    // Users work in steps but do not switch modes.
    assert!(
        o.user
            .order_settings(&a.id, &OrderSettings::default())
            .is_err()
    );
}

#[test]
fn work_needs_the_order_open() {
    // BLD-035: the status is set by whoever has the order open; locks keep others out.
    use seized_core::prod_order::{WorkState, WorkStep};
    use seized_core::prod_work::{Filter, ItemRef, WorkAction};
    let o = org();
    let a = o
        .designer
        .create_order(&NewOrder {
            name: "Cabinet".into(),
            source: rows(),
            workplaces: vec![],
        })
        .unwrap();
    let click = WorkAction::Click {
        item: ItemRef {
            step: WorkStep::RailsAndDucts,
            index: 0,
        },
        filter: Filter::default(),
    };
    assert!(o.user.order_work(&a.id, &click).is_err(), "not open");
    o.user.open_order(&a.id).unwrap();
    let answer = o.user.order_work(&a.id, &click).unwrap();
    assert_eq!(answer.order.data.rails[0].state, WorkState::Done);
    assert_eq!(
        answer.next,
        Some(ItemRef {
            step: WorkStep::RailsAndDucts,
            index: 1
        })
    );
    assert!(
        o.designer.order_work(&a.id, &click).is_err(),
        "someone else's"
    );
    assert_eq!(
        o.designer.orders().unwrap()[0].status,
        OrderStatus::InProgress
    );
}

#[test]
fn connection_edits_follow_the_rules() {
    // BLD-037, BLD-038: ends installed one after the other; a locked property refused; the
    // rules change only while nobody works on the order.
    use seized_core::prod_admin::{INITIAL_ACCESS_CODE, SettingsChange};
    use seized_core::prod_order::{WorkState, WorkStep};
    use seized_core::prod_schemes::EditRules;
    use seized_core::prod_work::{End, ItemRef, WorkAction};
    let o = org();
    let a = o
        .designer
        .create_order(&NewOrder {
            name: "Cabinet".into(),
            source: rows(),
            workplaces: vec![],
        })
        .unwrap();
    let mut settings = o.designer.production_settings(INITIAL_ACCESS_CODE).unwrap();
    settings.workflow.edit_properties = true;
    settings.workflow.edit_rules.insert(
        WorkStep::Connections,
        EditRules {
            ranges: Default::default(),
            locked: vec!["Cross-section".into()],
        },
    );
    let store = |settings| {
        o.designer.set_production_settings(
            INITIAL_ACCESS_CODE,
            &SettingsChange {
                settings,
                new_access_code: None,
            },
        )
    };
    let stored = store(settings).unwrap();
    o.user.open_order(&a.id).unwrap();
    let mut other = stored.clone();
    other.workflow.edit_rules.clear();
    assert!(store(other).is_err(), "someone works on it");
    let mut smart = stored;
    smart.workflow.smart_filter = true;
    store(smart).unwrap();
    let end = |e| WorkAction::End {
        index: 0,
        end: e,
        filter: Default::default(),
    };
    let after = o.user.order_work(&a.id, &end(End::Source)).unwrap();
    assert_eq!(after.order.data.connections[0].state, WorkState::Partial);
    let after = o.user.order_work(&a.id, &end(End::Target)).unwrap();
    assert_eq!(after.order.data.connections[0].state, WorkState::Done);
    let wire = ItemRef {
        step: WorkStep::Connections,
        index: 0,
    };
    let edit = |property: &str| WorkAction::Edit {
        items: vec![wire],
        property: property.into(),
        value: "2.5".into(),
    };
    assert!(o.user.order_work(&a.id, &edit("Cross-section")).is_err());
    let after = o.user.order_work(&a.id, &edit("Designation")).unwrap();
    assert!(seized_core::prod_work::edited(&after.order, wire));
    assert_eq!(after.order.history.len(), 1);
    assert!(after.order.history[0].at > 0, "the server's time");
}

#[test]
fn checking_and_monitoring() {
    // BLD-041 AC: two clicks mark a connection correction required; nothing else changes
    // while checking. BLD-049: the work is in the monitoring.
    use seized_core::prod_order::{OrderSettings, WorkState};
    use seized_core::prod_work::{End, WorkAction};
    let o = org();
    let a = o
        .designer
        .create_order(&NewOrder {
            name: "Cabinet".into(),
            source: rows(),
            workplaces: vec![],
        })
        .unwrap();
    let check_on = OrderSettings {
        check_mode: Some(true),
        ..Default::default()
    };
    assert!(
        o.designer.order_settings(&a.id, &check_on).is_err(),
        "nothing installed"
    );
    o.user.open_order(&a.id).unwrap();
    o.user
        .order_work(
            &a.id,
            &WorkAction::Whole {
                index: 0,
                filter: Default::default(),
            },
        )
        .unwrap();
    o.designer.order_settings(&a.id, &check_on).unwrap();
    let check = WorkAction::Check { index: 0 };
    o.user.order_work(&a.id, &check).unwrap();
    let after = o.user.order_work(&a.id, &check).unwrap();
    assert_eq!(after.order.data.connections[0].state, WorkState::Faulty);
    assert_eq!(
        o.designer.orders().unwrap()[0].status,
        OrderStatus::CheckMode
    );
    assert!(
        o.user
            .order_work(
                &a.id,
                &WorkAction::End {
                    index: 0,
                    end: End::Source,
                    filter: Default::default(),
                }
            )
            .is_err(),
        "no regular work while checking"
    );
    let m = o.designer.monitoring(0, i64::MAX / 2).unwrap();
    assert_eq!(m.counts.orders, 1);
    assert_eq!(
        m.counts.connections, 3,
        "one installation and two check clicks"
    );
    assert_eq!(m.recent_orders[0].name, "Cabinet");
    let csv = o.designer.order_report(&a.id).unwrap();
    assert!(csv.contains("connections,-K1:A1 - -X1:1,,Faulty"), "{csv}");
    assert!(o.user.monitoring(0, 1).is_err(), "administrators only");
}
