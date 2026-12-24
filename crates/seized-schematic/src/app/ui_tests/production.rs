//! The production client's window (T14.28, ADR-0295): a test per setting that it does what it
//! says, and the ways through the client.

use super::*;
use crate::prod_client_ui::Page;
use crate::prod_client_ui::tests::{configure, connect, service};
use egui_kittest::kittest::NodeT as _;
use seized_cloud::Client;
use seized_core::prod_admin::INITIAL_ACCESS_CODE;
use seized_core::prod_order::{
    Box3d, BoxKind, NewOrder, OrderData, OrderSource, WorkState, WorkStep, from_rows, template,
};
use seized_core::prod_schemes::{
    Button, ButtonScheme, ColumnScheme, PropertyList, RowHeight, UserSettings,
};

/// The template's order with a second component and wires that share -X1:1, a jumper, and
/// the rails and components as boxes.
fn data() -> OrderData {
    let mut d = from_rows(&template()).unwrap();
    d.components[0].enclosure = "+CAB".into();
    let mut k2 = d.components[0].clone();
    k2.device_tag = "=F1+CAB-K2".into();
    d.components.push(k2);
    d.connections.truncate(1);
    let mut w2 = d.connections[0].clone();
    w2.designation = "W2".into();
    w2.from = "-X1:1".into();
    w2.to = "-K2:A1".into();
    w2.color = "RD".into();
    let mut jumper = w2.clone();
    jumper.designation = "J1".into();
    jumper.kind = seized_core::prod_order::ConnectionKind::Cable;
    jumper.from = "-X2:1".into();
    jumper.to = "-X2:2".into();
    d.connections.extend([w2, jumper]);
    let b = |kind, label: &str, min: [f64; 3], max: [f64; 3], item| Box3d {
        kind,
        label: label.into(),
        space: "+CAB".into(),
        min,
        max,
        item,
        model: None,
    };
    d.layout = vec![
        b(BoxKind::Panel, "MP1", [0.0; 3], [700.0, 900.0, 2.0], None),
        b(
            BoxKind::Device,
            "-K1",
            [100.0, 200.0, 2.0],
            [145.0, 280.0, 60.0],
            Some((WorkStep::Components, 0)),
        ),
    ];
    d
}

/// The client open on order "Cabinet 1" made of `data`, and the administrator's connection.
struct Bench {
    h: Checked,
    client: Client,
    order: String,
}

impl Bench {
    fn new(dir: &std::path::Path, data: OrderData) -> Bench {
        let (server, admin) = service(dir);
        let client = Client::with(server.clone(), &admin);
        let order = client
            .create_order(&NewOrder {
                name: "Cabinet 1".into(),
                source: OrderSource::Data { data },
                workplaces: vec![],
            })
            .unwrap()
            .id;
        let mut h = harness(dir);
        connect(&mut h.state_mut().state, server, admin);
        h.state_mut().state.set_production_mode(true);
        h.run_steps(2);
        Bench { h, client, order }
    }

    fn s(&mut self) -> &mut AppState {
        &mut self.h.state_mut().state
    }

    fn enter(&mut self, step: WorkStep) {
        let id = self.order.clone();
        self.s().production_open_order(&id, step).unwrap();
        self.h.run_steps(3);
    }

    fn user(&mut self, change: impl FnOnce(&mut UserSettings)) {
        change(&mut self.s().production_client.as_mut().unwrap().user);
        self.s().production_save_user().unwrap();
        self.h.run_steps(3);
    }

    /// The administrator's settings changed, as the client reads them on opening an order.
    fn configure(&mut self, change: impl FnOnce(&mut seized_core::prod_admin::ProductionSettings)) {
        configure(&self.client, change);
        self.s().production_refresh().unwrap();
        self.h.run_steps(2);
    }

    fn sees(&self, label: &str) -> bool {
        self.h.query_all_by_label(label).next().is_some()
    }

    fn click(&mut self, label: &str) {
        self.h.get_by_label(label).click();
        self.h.run_steps(3);
    }

    fn select(&mut self, index: usize) {
        self.s().production.as_mut().unwrap().selected = Some(index);
        self.h.run_steps(3);
    }

    fn message(&mut self) -> String {
        let p = self.s().production_client.as_ref().unwrap();
        p.message.clone().unwrap_or_default()
    }

    /// The highest pixel share of `colour` anywhere on the screen's shapes.
    fn paints(&self, colour: egui::Color32) -> bool {
        self.h
            .output()
            .shapes
            .iter()
            .any(|s| uses(&s.shape, colour))
    }
}

fn uses(s: &egui::Shape, colour: egui::Color32) -> bool {
    match s {
        egui::Shape::Vec(v) => v.iter().any(|s| uses(s, colour)),
        egui::Shape::Rect(r) => r.fill == colour,
        egui::Shape::Circle(c) => c.fill == colour,
        _ => false,
    }
}

#[test]
fn a_worker_opens_an_order_and_a_step_by_clicking() {
    // BLD-051: without the administration's code; BLD-041: the check is greyed.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.click("Cabinet 1");
    let page = |b: &mut Bench| b.s().production_client.as_ref().unwrap().page;
    assert_eq!(page(&mut b), Page::Dashboard);
    assert!(b.h.get_by_label("Check").accesskit_node().is_disabled());
    b.click("Components 0/2");
    assert_eq!(page(&mut b), Page::Work);
    b.click("To do -K1");
    let state = |b: &mut Bench| b.s().production.as_ref().unwrap().order.data.components[0].state;
    assert_eq!(state(&mut b), WorkState::Done);
    assert!(b.sees("Installed -K1"));
}

#[test]
fn dark_design_and_red_accent_show_and_go_with_the_client() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    let look = |b: &Bench| {
        let v = &b.h.ctx.global_style().visuals;
        (v.dark_mode, v.selection.bg_fill)
    };
    let (dark, blue) = look(&b);
    assert!(!dark, "light is the default");
    b.user(|u| u.red = true);
    let red = look(&b).1;
    assert_ne!(red, blue);
    b.user(|u| u.dark = true);
    assert!(look(&b).0);
    assert_eq!(look(&b).1, red, "the accent in both designs");
    b.s().set_production_mode(false);
    b.h.run_steps(3);
    assert_ne!(look(&b).1, red, "the editor has its own colours");
}

#[test]
fn the_row_height_changes_the_rows() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    let gap = |b: &Bench| {
        let y = |l: &str| b.h.get_by_label(l).rect().center().y;
        y("To do =F1+CAB-K2") - y("To do -K1")
    };
    b.user(|u| u.row_height = RowHeight::Small);
    let small = gap(&b);
    b.user(|u| u.row_height = RowHeight::Large);
    assert!((gap(&b) - small - 14.0).abs() < 0.5, "32 instead of 18");
}

#[test]
fn the_status_icons_have_two_styles() {
    // BLD-035: discs, or squares filled as far as the item is done.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    b.s().production_click(0).unwrap();
    b.h.run_steps(2);
    let green = egui::Color32::from_rgb(0x2e, 0x8b, 0x57);
    let circle = |b: &Bench| {
        b.h.output()
            .shapes
            .iter()
            .any(|s| matches!(&s.shape, egui::Shape::Circle(c) if c.fill == green))
    };
    assert!(circle(&b));
    b.user(|u| u.alternative_icons = true);
    assert!(!circle(&b) && b.paints(green), "a green square instead");
}

#[test]
fn the_language_is_the_workshops_until_the_client_is_left() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    assert!(b.sees("Leave production"));
    b.user(|u| u.language = "de".into());
    assert!(!b.sees("Leave production"));
    assert_eq!(b.s().i18n.lang(), "de");
    // Changing it back follows the application again; so does leaving.
    b.user(|u| u.language = String::new());
    assert_eq!(b.s().i18n.lang(), "en");
    b.user(|u| u.language = "de".into());
    b.s().set_production_mode(false);
    assert_eq!(b.s().i18n.lang(), "en");
}

#[test]
fn switches_show_their_text_or_the_icon_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    let width = |b: &Bench| b.h.get_by_label("Multi view").rect().width();
    let with = width(&b);
    b.user(|u| u.button_text = false);
    assert!(width(&b) < with / 2.0, "{} {with}", width(&b));
    b.click("Multi view");
    assert!(b.sees("On no rail"));
}

#[test]
fn compact_buttons_put_the_rare_ones_in_a_menu() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    assert!(b.sees("Pin angle"));
    b.user(|u| u.compact_buttons = true);
    assert!(!b.sees("Pin angle"));
    assert!(b.sees("Zoom in") || b.sees("+"));
    b.click("More");
    assert!(b.sees("Pin angle"));
}

#[test]
fn undocking_and_the_extra_areas_follow_their_settings() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    assert!(b.sees("Undock") && !b.sees("Overview"));
    b.user(|u| {
        u.undock = false;
        u.overview_areas = true;
    });
    assert!(!b.sees("Undock") && b.sees("Overview"));
    // A drag upwards in the layers cuts the top away.
    let at =
        b.h.get_by_role_and_label(egui::Role::Image, "Clipping")
            .rect()
            .center();
    b.h.drag_at(at);
    b.h.run_steps(1);
    b.h.hover_at(at - egui::vec2(0.0, 30.0));
    b.h.run_steps(1);
    b.h.drop_at(at - egui::vec2(0.0, 30.0));
    b.h.run_steps(2);
    assert!(b.s().production3d.clip > 0.0);
}

#[test]
fn shortcut_keys_work_once_switched_on() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    b.select(0);
    let state = |b: &mut Bench| b.s().production.as_ref().unwrap().order.data.components[0].state;
    b.h.key_press(egui::Key::I);
    b.h.run_steps(2);
    assert_eq!(state(&mut b), WorkState::Open, "off by default");
    b.user(|u| u.shortcuts = true);
    b.h.key_press(egui::Key::I);
    b.h.run_steps(2);
    assert_eq!(state(&mut b), WorkState::Done);
    b.select(0);
    b.h.key_press(egui::Key::D);
    b.h.run_steps(2);
    assert!(!b.s().production_dimensions().is_empty());
    b.h.key_press(egui::Key::F11);
    b.h.run_steps(2);
    assert!(b.s().production3d.covers() && !b.sees("Mark several"));
    b.h.key_press(egui::Key::Escape);
    b.h.run_steps(2);
    assert!(b.sees("Mark several"));
}

#[test]
fn the_colour_field_and_the_chain_colours_show_beside_the_text() {
    // BLD-045: the wire's colour; BLD-040: two connections on one terminal in its colour,
    // hidden by a filter other than the chain's.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.configure(|s| {
        s.schemes.columns = vec![ColumnScheme {
            step: WorkStep::Connections,
            name: "Chains".into(),
            columns: ["Source", "Target", "Colour", "Chain"]
                .map(String::from)
                .into(),
        }];
    });
    b.enter(WorkStep::Connections);
    let [r, g, bl, a] = seized_core::connection_data::rgba("RD").unwrap();
    let wire: egui::Color32 = egui::Rgba::from_rgba_unmultiplied(r, g, bl, a).into();
    assert!(!b.paints(wire));
    b.user(|u| u.workflow.colour_field = true);
    assert!(b.paints(wire));
    let chain = egui::ecolor::Hsva::new(0.0, 0.75, 0.8, 1.0).into();
    assert!(!b.paints(chain), "the default scheme has no chain column");
    b.user(|u| u.workflow.column_scheme = [(WorkStep::Connections, "Chains".into())].into());
    assert!(b.paints(chain));
    b.s().production.as_mut().unwrap().connections.text = "X1".into();
    b.h.run_steps(2);
    assert!(!b.paints(chain));
}

#[test]
fn tag_parts_details_lists_and_buttons_follow_the_users_choice() {
    // BLD-045 and BLD-047: the property list, the button scheme with its overflow, the
    // simplified connection details and the shown parts of device tags.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.configure(|s| {
        s.schemes.properties = vec![PropertyList {
            step: WorkStep::Components,
            name: "Buying".into(),
            properties: ["Part number", "Order number", "ERP number", "Weight"]
                .map(String::from)
                .into(),
        }];
        s.schemes.buttons = vec![ButtonScheme {
            step: WorkStep::Components,
            name: "Few".into(),
            actions: vec![Button::Install],
            more: vec![Button::Lock, Button::Properties],
        }];
    });
    b.enter(WorkStep::Components);
    b.select(1);
    assert!(b.sees("=F1+CAB-K2") && b.sees("Lock") && !b.sees("Weight"));
    b.user(|u| {
        let of = |n: &str| [(WorkStep::Components, n.to_string())].into();
        u.workflow.property_list = of("Buying");
        u.workflow.button_scheme = of("Few");
        u.workflow.hidden_tag_parts = ["=".to_string(), "+".to_string()].into();
    });
    let cells = b.s().production_work_list()[1].1.cells.clone();
    assert_eq!(cells[0], "-K2");
    assert!(b.sees("Weight") && !b.sees("Lock"));
    b.click("More actions");
    b.click("Lock");
    assert_eq!(b.s().production.as_ref().unwrap().order.locks.len(), 1);
    b.enter(WorkStep::Connections);
    b.select(0);
    let full = b.s().production_details().len();
    b.user(|u| u.workflow.simplified_connections = true);
    assert!(b.s().production_details().len() < full);
}

#[test]
fn column_widths_are_kept_when_the_administrator_allows_resizing() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    let drag = |b: &mut Bench| {
        let title = b.h.get_by_label("Part number").rect();
        let tag = b.h.get_by_label("Device tag").rect();
        // The separator is between the two titles, beside the next column's start.
        let at = egui::pos2(title.left() - 4.0, tag.center().y);
        b.h.hover_at(at);
        b.h.run_steps(1);
        b.h.drag_at(at);
        b.h.run_steps(1);
        b.h.hover_at(at + egui::vec2(60.0, 0.0));
        b.h.run_steps(2);
        b.h.drop_at(at + egui::vec2(60.0, 0.0));
        b.h.run_steps(3);
        b.h.get_by_label("Part number").rect().left() - title.left()
    };
    assert!(drag(&mut b).abs() < 1.0, "fixed");
    b.configure(|s| s.workflow.column_resizing = true);
    b.h.run_steps(3);
    assert!(drag(&mut b) > 40.0);
    let kept = b
        .s()
        .production_client
        .as_ref()
        .unwrap()
        .user
        .column_widths
        .clone();
    assert!(kept.contains_key("components:Device tag"), "{kept:?}");
    // They are there the next time.
    b.s().set_production_mode(true);
    let again = &b.s().production_client.as_ref().unwrap().user.column_widths;
    assert_eq!(*again, kept);
}

#[test]
fn an_idle_user_is_signed_out() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.configure(|s| s.workflow.auto_logout_minutes = Some(1));
    b.enter(WorkStep::Components);
    b.s().production_unlock(INITIAL_ACCESS_CODE).unwrap();
    let later = |b: &mut Bench, seconds: f64| {
        let t = b.h.ctx.input(|i| i.time) + seconds;
        b.h.input_mut().time = Some(t);
        b.h.run_steps(2);
    };
    later(&mut b, 50.0);
    b.h.hover_at(egui::pos2(300.0, 300.0));
    b.h.run_steps(2);
    later(&mut b, 50.0);
    assert!(b.s().production.is_some(), "the mouse moved in between");
    later(&mut b, 61.0);
    assert!(b.s().production.is_none());
    assert!(
        b.s()
            .production_client
            .as_ref()
            .unwrap()
            .admin_code
            .is_none()
    );
    assert!(b.message().starts_with("Signed out"), "{}", b.message());
    let orders = b.client.orders().unwrap();
    assert!(orders[0].in_use_by.is_none(), "the order is free again");
}

#[test]
fn the_two_messages_are_asked_and_said() {
    // BLD-046: "already installed" and "connection type finished".
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    b.click("To do -K1");
    b.click("Installed -K1");
    let state = |b: &mut Bench| b.s().production.as_ref().unwrap().order.data.components[0].state;
    assert_eq!(state(&mut b), WorkState::Done, "asked first");
    b.click("Set back");
    assert_eq!(state(&mut b), WorkState::Open);
    b.configure(|s| s.workflow.messages.already_installed = false);
    b.click("To do -K1");
    b.click("Installed -K1");
    assert_eq!(state(&mut b), WorkState::Open, "without a question");
    b.enter(WorkStep::Connections);
    b.click("Wires");
    b.s().production_install(0, None).unwrap();
    assert_eq!(b.message(), "");
    b.s().production_install(1, None).unwrap();
    assert_eq!(b.message(), "Wires: finished. Next type: Cables");
    let v = b.s().production.as_ref().unwrap();
    assert!(v.lists_cables() && v.selected == Some(2));
}

#[test]
fn order_information_and_the_help_page_show_when_set() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.click("Cabinet 1");
    assert!(!b.sees("Last changed") && !b.sees("Help"));
    b.configure(|s| {
        s.workflow.order_information = true;
        s.help_url = "https://help.example.com".into();
    });
    assert!(b.sees("Last changed") && b.sees("Help"));
}

#[test]
fn elements_are_edited_and_added_in_the_window() {
    // BLD-038, BLD-046: only for a spreadsheet's order with the advanced settings on.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    b.select(0);
    assert!(!b.sees("Edit") && !b.sees("Add element"));
    b.s().production_close_order().unwrap();
    b.configure(|s| {
        s.workflow.edit_properties = true;
        s.workflow.add_elements = true;
    });
    b.enter(WorkStep::Components);
    b.select(0);
    b.click("Edit");
    let field =
        b.h.get_by_role_and_label(egui::Role::TextInput, "Part number");
    field.focus();
    field.type_text("X");
    b.h.run_steps(2);
    b.click("Apply");
    let part = b.s().production.as_ref().unwrap().order.data.components[0]
        .part
        .clone();
    assert!(part.contains('X'), "{part}");
    assert!(b.sees("Edited"), "the marker");
    b.click("Add element");
    let field =
        b.h.get_by_role_and_label(egui::Role::TextInput, "Device tag");
    field.focus();
    field.type_text("-K9");
    b.h.run_steps(2);
    b.click("Apply");
    assert!(b.sees("To do -K9"));
}

#[test]
fn tags_go_on_items_while_the_administrator_has_them_on() {
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    b.select(0);
    assert!(!b.sees("Tags"));
    b.configure(|s| {
        s.tags_enabled = true;
        s.tags = vec![seized_core::prod_notes::Tag {
            name: "Loose".into(),
            graphic: crate::icons::ui::WARNING.into(),
        }];
    });
    b.click("Tags");
    b.click("Loose");
    assert_eq!(b.s().production.as_ref().unwrap().order.tags.len(), 1);
}

#[test]
fn the_administrator_works_through_the_settings_form() {
    // BLD-050: opened with the code, changed, saved; a wrong one says why.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.s().production_unlock(INITIAL_ACCESS_CODE).unwrap();
    b.h.run_steps(2);
    b.click("Settings");
    b.click("Workflow");
    b.click("Smart filter");
    b.click("Save");
    assert!(
        b.s()
            .production_client
            .as_ref()
            .unwrap()
            .workflow
            .workflow
            .smart_filter
    );
    assert_eq!(b.message(), "The settings are saved.");
    for section in [
        "General",
        "Mail server",
        "Editing elements",
        "Column schemes",
        "Property lists",
        "Button schemes",
        "Tags",
        "Workplaces",
    ] {
        b.click(section);
        b.click(section);
    }
    b.click("Column schemes");
    b.click("Add scheme Components");
    b.click("Remove Status");
    b.click("Save");
    let schemes = &b.s().production_client.as_ref().unwrap().workflow.schemes;
    assert_eq!(
        schemes.columns(WorkStep::Components, None),
        ["Device tag", "Part number", "Location"]
    );
}

#[test]
fn orders_are_managed_and_monitored_in_the_window() {
    // BLD-028, BLD-029, BLD-030, BLD-049.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.s().production_unlock(INITIAL_ACCESS_CODE).unwrap();
    b.h.run_steps(2);
    b.click("Manage orders");
    b.h.get_by_role_and_label(egui::Role::CheckBox, "Cabinet 1")
        .click();
    b.h.run_steps(2);
    b.click("Rename…");
    let field = b.h.get_by_role_and_label(egui::Role::TextInput, "Name");
    field.focus();
    field.type_text("0");
    b.h.run_steps(2);
    b.click("Rename");
    let name = b.client.orders().unwrap()[0].name.clone();
    assert!(name.contains('0') && name.len() == 10, "{name}");
    b.click("Open in monitoring");
    assert!(b.sees("Overall"));
    // An order in use is left alone.
    b.enter(WorkStep::Components);
    b.click("Manage orders");
    assert!(b.h.get_by_label("Rename…").accesskit_node().is_disabled());
    let id = b.order.clone();
    b.s().monitor_order(&id).unwrap();
    b.h.run_steps(3);
    assert!(b.sees("Overall") && b.sees("Processing time: 0:00"));
}

#[test]
fn a_series_is_created_while_the_window_goes_on() {
    // BLD-029.
    use crate::prod_client_ui::admin::{Dialog, Source};
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    let table = tmp.path().join("order.csv");
    let rows: Vec<String> = template().iter().map(|r| r.join(";")).collect();
    std::fs::write(&table, rows.join("\n")).unwrap();
    b.s().production_unlock(INITIAL_ACCESS_CODE).unwrap();
    b.s().open_order_management().unwrap();
    let mut d = Dialog::New {
        name: "Row".into(),
        source: Source::Spreadsheet(Some(table)),
        series: true,
        count: 3,
        names: String::new(),
        workplaces: vec![],
        stored: vec![],
    };
    assert!(b.s().production_confirm(&mut d).unwrap());
    let begun = std::time::Instant::now();
    while b.message() != "The series was created" {
        assert!(begun.elapsed().as_secs() < 20, "never finished");
        std::thread::sleep(std::time::Duration::from_millis(20));
        b.h.run_steps(1);
    }
    assert_eq!(b.client.orders().unwrap().len(), 4);
}

/// The connections of `data` led through +CAB, the component a real part model, and a hole.
fn routed(dir: &std::path::Path) -> (OrderData, std::path::PathBuf) {
    use seized_core::prod_order::{Hole3d, ModelAt, Point3d, Route3d};
    use seized_geom::{model3d::Model, view3d::v3};
    // A wedge, so that it is told from the part's box.
    let part = Model {
        positions: vec![
            v3(0.0, 0.0, 0.0),
            v3(45.0, 0.0, 0.0),
            v3(0.0, 80.0, 0.0),
            v3(0.0, 0.0, 58.0),
        ],
        triangles: vec![[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]],
        ..Model::default()
    };
    let project = dir.join("sent.ssch");
    let hash = seized_store::models::store(&project, &part).unwrap();
    let models = seized_store::models::models_dir(&project);
    let mut d = data();
    d.layout[1].model = Some(ModelAt {
        hash,
        at: [100.0, 200.0, 2.0],
        turn: [1.0, 0.0, 0.0, 0.0],
    });
    let space = || "+CAB".to_string();
    d.connections[0].color = "BK".into();
    d.connections[0].route = Some(Route3d {
        space: space(),
        points: vec![
            [120.0, 280.0, 40.0],
            [120.0, 400.0, 40.0],
            [500.0, 400.0, 40.0],
        ],
        diameter: 3.0,
    });
    d.connections[0].ends = [
        Some(Point3d {
            space: space(),
            at: [120.0, 280.0, 40.0],
        }),
        None,
    ];
    d.connections[1].route = Some(Route3d {
        space: space(),
        points: vec![[300.0, 100.0, 40.0], [600.0, 100.0, 40.0]],
        diameter: 3.0,
    });
    d.holes = vec![Hole3d {
        space: space(),
        from: [110.0, 210.0, 0.0],
        to: [110.0, 210.0, 2.0],
        diameter: 4.0,
        item: Some((WorkStep::Components, 0)),
    }];
    (d, models)
}

#[test]
fn the_3d_view_shows_the_parts_own_models_the_wires_and_the_holes() {
    // BLD-037, BLD-042.
    use crate::prod_scene::{DARK_WIRE, SELECTED, Side, send_models};
    let tmp = tempfile::tempdir().unwrap();
    let (data, models) = routed(tmp.path());
    let mut b = Bench::new(tmp.path(), data.clone());
    send_models(&b.client, &data, &models).unwrap();
    b.enter(WorkStep::Connections);
    let loaded = std::time::Instant::now();
    while b.s().production_scene().1.is_empty() {
        assert!(loaded.elapsed().as_secs() < 20, "the model never came");
        std::thread::sleep(std::time::Duration::from_millis(20));
        b.h.run_steps(1);
    }
    // The panel is a box, the part its own model.
    let (meshes, placed) = b.s().production_scene();
    assert_eq!(placed.len(), 1);
    assert!(placed[0].own_colors);
    let count =
        |m: &[seized_geom::view3d::Mesh], c: [f32; 4]| m.iter().filter(|m| m.color == c).count();
    assert_eq!(count(&meshes, SELECTED), 0);
    // Cut open, the model is cut as well.
    b.s().production3d.clip = 0.5;
    let (cut, placed) = b.s().production_scene();
    assert!(placed.is_empty());
    let top = cut
        .iter()
        .flat_map(|m| &m.positions)
        .fold(0.0_f64, |t, p| t.max(p.z));
    assert!(top <= 30.0 + 1e-6, "{top}");
    b.s().production3d.clip = 0.0;

    // The black wire turns red once selected, unless switched off.
    b.select(0);
    assert_eq!(count(&b.s().production_scene().0, DARK_WIRE), 2);
    b.s().production3d.dark_wires = false;
    assert_eq!(count(&b.s().production_scene().0, DARK_WIRE), 0);
    b.s().production3d.dark_wires = true;

    // Both ends are marked: the first by its point, the second by the end of the route.
    let names: Vec<String> = b
        .s()
        .production_connection_marks(0.0)
        .into_iter()
        .filter_map(|m| match m {
            crate::viewport3d::Mark3d::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect();
    let w = &data.connections[0];
    assert_eq!(names, [w.from.clone(), w.to.clone()]);
    b.click("Go to source");
    b.click("Animation");
    assert!(b.s().production3d.animated.is_some());
    b.s().production_zoom_end(Side::Target).unwrap();

    // The holes show on demand, those of the selected component highlighted.
    b.enter(WorkStep::Components);
    b.select(0);
    let before = count(&b.s().production_scene().0, SELECTED);
    b.click("Drill holes");
    assert_eq!(count(&b.s().production_scene().0, SELECTED), before + 1);
}

#[test]
fn a_connection_without_a_route_is_shown_between_its_devices() {
    // BLD-037: orders from a table have no routes; the source -K1 is in the layout.
    use crate::prod_scene::Side;
    let tmp = tempfile::tempdir().unwrap();
    let mut d = data();
    d.connections[0].from = format!("{}:13", d.components[0].device_tag);
    let mut b = Bench::new(tmp.path(), d);
    b.enter(WorkStep::Connections);
    b.select(0);
    let w = b.s().production_wire().unwrap().clone();
    let at = b.s().production_end(&w, Side::Source).unwrap();
    assert_eq!([at.x, at.y, at.z], [122.5, 240.0, 60.0]);
    assert!(b.s().production_end(&w, Side::Target).is_none());
    let refused = b.s().production_zoom_end(Side::Target).unwrap_err();
    assert_eq!(refused, "This end is not in the layout space shown");
}

#[test]
fn the_workshop_looks_at_the_page_an_item_is_drawn_on() {
    // BLD-036: the page as the project drew it, for an order made from the open project.
    let tmp = tempfile::tempdir().unwrap();
    let mut b = Bench::new(tmp.path(), data());
    b.enter(WorkStep::Components);
    b.select(0);
    assert!(!b.sees("Show schematic page"), "a spreadsheet has none");
    let s = b.s();
    crate::config_generate_ui::tests::macros(s, tmp.path());
    let page = s.page_order()[0];
    let mut f = seized_core::object::Object::new(seized_core::function::CLASS);
    f.parent = Some(page);
    let tag = seized_core::identifier::Block::Device.key();
    f.props
        .insert_raw(tag, 0, seized_core::value::Value::Text("K9".into()));
    f.props.insert_raw(
        seized_core::function::MAIN_KEY,
        0,
        seized_core::value::Value::Bool(true),
    );
    let session = &mut s.project.as_mut().unwrap().session;
    session
        .commit_system("k9", vec![seized_core::command::Change::Insert(f)])
        .unwrap();
    let id = s.create_production_order("Drawn", vec![]).unwrap();
    let order = b.client.order(&id).unwrap();
    assert_eq!(order.data.pages.len(), 1);
    b.order = id;
    b.enter(WorkStep::Components);
    b.select(0);
    b.click("Show schematic page");
    // The picture comes from the server on a thread of its own.
    for _ in 0..100 {
        b.h.run_steps(1);
        if b.sees("Whole page") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(b.sees("Whole page"));
}
