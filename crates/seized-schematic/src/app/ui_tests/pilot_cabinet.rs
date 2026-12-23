//! The pilot cabinet: one small but complete control cabinet (a direct-on-line motor
//! starter) built the way a user builds it, through the running application's frame loop,
//! from the first page to the reports. Unit tests prove each requirement alone; this proves
//! they add up to a project.

use super::*;
use seized_core::symbol::{Direction, VariantName};

const LIB: &str = "IEC_Symbol";

/// Places symbol `number` of the delivered library at each point of `at` (mm), giving each
/// placement the displayed device tag `dt` in its properties dialog when one is named.
fn place(h: &mut Checked, number: u32, at: &[(f32, f32)], dt: Option<&str>) {
    place_points(h, number, at, dt, &[]);
}

/// Types `text` over the content of the dialog's text field labelled `label`; "\n" in it
/// is the line break of a field of several lines, Ctrl+Enter.
fn overtype(h: &mut Checked, role: Role, label: &str, text: &str) {
    h.get_by_role_and_label(role, label).focus();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run();
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Enter);
            h.run();
        }
        h.get_by_role_and_label(role, label).type_text(line);
        h.run();
    }
}

/// As `place`; placement `n` also takes the connection point designations
/// `designations[n]` (one per line) when there is such an entry.
fn place_points(
    h: &mut Checked,
    number: u32,
    at: &[(f32, f32)],
    dt: Option<&str>,
    designations: &[&str],
) {
    h.state_mut()
        .state
        .start_placing(LIB.into(), number, VariantName::A, Vec::new())
        .unwrap();
    h.run();
    for (n, (x, y)) in at.iter().enumerate() {
        click_page_at(h, *x, *y);
        assert!(
            matches!(h.state().state.dialog, Some(Dialog::Component(_))),
            "symbol {number} at ({x}, {y}): the properties dialog follows the placement; status {:?}, tool {:?}",
            h.state().state.status,
            h.state().state.tools.active
        );
        if let Some(dt) = dt {
            overtype(h, Role::TextInput, "Displayed DT", dt);
        }
        if let Some(d) = designations.get(n) {
            overtype(
                h,
                Role::MultilineTextInput,
                "Connection point designation",
                d,
            );
        }
        h.get_by_role_and_label(Role::Button, "OK").click();
        h.run();
        assert!(
            h.state().state.dialog.is_none(),
            "symbol {number} at ({x}, {y}): OK closes the dialog; status {:?}",
            h.state().state.status
        );
    }
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(!h.state().state.tools.active.is_running());
}

/// Inserts a connection symbol (`action`: a T-node, an angle) at `at`, turned to the
/// variant whose connection points face `sides` the way the user turns it: Ctrl held
/// and the mouse moved until the variant in hand is the wanted one.
fn junction(h: &mut Checked, action: &str, at: (f32, f32), sides: &[Direction]) {
    use seized_core::connection_symbol as cs;
    h.state_mut().run(action, &mut ActionContext::new());
    h.run();
    let in_hand = |h: &Checked| match &h.state().state.tools.active {
        crate::tools::Tool::PlaceConnectionSymbol { choice, .. } => {
            let lib = cs::library();
            let v = &lib.symbols[&choice.number].variants[&choice.variant];
            let mut d: Vec<Direction> = v.points.iter().map(|p| p.direction).collect();
            d.sort_by_key(|d| *d as u8);
            d
        }
        other => panic!("{action}: a connection symbol is in hand, not {other:?}"),
    };
    let mut wanted = sides.to_vec();
    wanted.sort_by_key(|d| *d as u8);
    let mut pointer = h.state().state.canvas.screen_of(egui::pos2(at.0, at.1));
    let ctrl = egui::Modifiers::COMMAND;
    h.input_mut()
        .events
        .push(egui::Event::ModifiersChanged(ctrl));
    h.input_mut()
        .events
        .push(egui::Event::PointerMoved(pointer));
    h.step();
    for turn in 0.. {
        if in_hand(h) == wanted {
            break;
        }
        assert!(turn < 8, "{action} at {at:?}: no variant faces {sides:?}");
        pointer.x += if turn % 2 == 0 { 45.0 } else { -45.0 };
        h.input_mut()
            .events
            .push(egui::Event::ModifiersChanged(ctrl));
        h.input_mut()
            .events
            .push(egui::Event::PointerMoved(pointer));
        h.step();
    }
    click_page_at(h, at.0, at.1);
    assert!(
        h.state().state.dialog.is_none(),
        "{action}: placed without a prompt by default"
    );
    h.key_press(egui::Key::Escape);
    h.run();
    assert!(!h.state().state.tools.active.is_running());
}

/// Every connection as "source > target", sorted.
fn wiring(h: &Checked) -> Vec<String> {
    let mut rows: Vec<String> = h
        .state()
        .state
        .connection_rows()
        .iter()
        .map(|r| format!("{} > {}", r.source, r.target))
        .collect();
    rows.sort();
    rows
}

/// The parts of the pilot: number, description, manufacturer, width, height and depth.
const PARTS: [[&str; 6]; 4] = [
    [
        "SW-3P-25A",
        "Main switch 3-pole 25 A",
        "ACME",
        "54",
        "90",
        "70",
    ],
    [
        "MPS-4A",
        "Motor protection switch 2.5-4 A",
        "ACME",
        "45",
        "90",
        "85",
    ],
    [
        "CON-9A-230",
        "Contactor 9 A, coil 230 V AC",
        "ACME",
        "45",
        "80",
        "80",
    ],
    [
        "MOT-1K5",
        "Three-phase motor 1.5 kW",
        "Motora",
        "180",
        "180",
        "300",
    ],
];

/// The open window whose title starts with `title`.
fn window<'h>(h: &'h Checked, title: &'h str) -> egui_kittest::Node<'h> {
    h.get_by(move |n| n.role() == Role::Window && n.label().is_some_and(|l| l.starts_with(title)))
}

/// New on parts management's main node `node`, then `values` typed over the new record's
/// properties, each found by its name among all of them.
fn new_record(h: &mut Checked, node: &str, values: &[(&str, &str)]) {
    const TITLE: &str = "Parts management";
    window(h, TITLE)
        .get_all_by_label(node)
        .next()
        .unwrap()
        .click_secondary();
    h.run_steps(3);
    h.get_all_by_label("New").last().unwrap().click();
    h.run_steps(3);
    window(h, TITLE).get_by_label("All").click();
    window(h, TITLE)
        .get_all_by_label("List")
        .last()
        .unwrap()
        .click();
    h.run_steps(2);
    let overtype = |h: &mut Checked, name: &str, value: &str| {
        // The last: parts management has a Find of its own above the properties' one.
        fn field<'h>(h: &'h Checked, name: &'h str) -> egui_kittest::Node<'h> {
            window(h, TITLE)
                .get_all_by_role_and_label(Role::TextInput, name)
                .last()
                .unwrap()
        }
        field(h, name).focus();
        h.step();
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.step();
        field(h, name).type_text(value);
        h.step();
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
    };
    for (name, value) in values {
        overtype(h, "Find", name);
        overtype(h, name, value);
        let message = &h.state().state.parts_editor.as_ref().unwrap().message;
        assert_eq!(*message, None, "{name} {value}");
    }
}

/// A new parts database, and in parts management the pilot's parts, each made with New on
/// the Parts node and filled in on its Properties tab.
fn create_parts(h: &mut Checked, dir: &std::path::Path) {
    h.state_mut().state.picker = Box::new(crate::picker::NoPicker {
        file: Some(dir.join("Pilot parts")),
        ..Default::default()
    });
    h.state_mut()
        .run("tools.parts_database", &mut ActionContext::new());
    h.run();
    h.get_by_label("New…").click();
    h.run();
    h.get_by_label("OK").click();
    h.run();
    assert!(h.state().state.dialog.is_none(), "the database is chosen");

    h.state_mut().run("master.parts", &mut ActionContext::new());
    h.run_steps(8);
    // A part names its manufacturer by an address of the database.
    for manufacturer in ["ACME", "Motora"] {
        new_record(
            h,
            "Manufacturers / suppliers",
            &[("Short name", manufacturer)],
        );
    }
    for [number, description, manufacturer, width, height, depth] in PARTS {
        let values = [
            ("Part number", number),
            ("Description", description),
            ("Manufacturer", manufacturer),
            ("Width", width),
            ("Height", height),
            ("Depth", depth),
        ];
        new_record(h, "Parts", &values);
    }
    window(h, "Parts management")
        .get_by_label("Close window")
        .click();
    h.run();
    assert!(h.state().state.parts_editor.is_none());
    let db = h.state_mut().state.parts_database().unwrap();
    for [number, description, manufacturer, width, ..] in PARTS {
        let p = seized_core::parts::find(&db.session.doc, number, "")
            .unwrap_or_else(|| panic!("{number} is in the parts database"));
        assert_eq!(p.text(seized_core::parts::MANUFACTURER_KEY), manufacturer);
        assert_eq!(
            p.get(seized_core::part_data::WIDTH_KEY),
            Some(&seized_core::value::Value::Dec(width.parse().unwrap())),
            "{number}: {description}"
        );
    }
}

/// Double-clicks device `dt` at `at` on the project's page `page` (0 the first) and gives
/// it part `number` on the Parts tab, through the part selection.
fn choose_part(h: &mut Checked, page: usize, at: (f32, f32), dt: &str, number: &str) {
    let id = h.state().state.open_pages()[page];
    h.state_mut().state.open_page(id);
    h.run();
    double_click_page_at(h, at.0, at.1);
    let Some(Dialog::Component(d)) = &h.state().state.dialog else {
        panic!("{dt}: a double-click opens the device's properties")
    };
    let id = d.id;
    window(h, "Properties").get_by_label("Parts").click();
    h.run_steps(4);
    window(h, "Properties")
        .get_all_by_label("…")
        .next()
        .unwrap()
        .click();
    h.run_steps(8);
    window(h, "Part selection").get_by_label("List").click();
    h.run_steps(8);
    window(h, "Part selection").get_by_label(number).click();
    h.run_steps(4);
    window(h, "Part selection").get_by_label("OK").click();
    h.run_steps(8);
    h.get_by_label("OK").click();
    h.run();
    let s = &h.state().state;
    assert!(s.dialog.is_none(), "{dt}: OK closes the dialog");
    let rows = seized_core::part_reference::rows(&s.session().unwrap().doc, id);
    assert_eq!(rows.len(), 1, "{dt}");
    assert_eq!(rows[0].number, number, "{dt}");
}

/// The pilot cabinet drawn through the frame loop: the main and control circuits and the
/// motor cable.
fn draw(dir: &std::path::Path) -> Checked {
    let mut h = harness(dir);
    {
        let s = &mut h.state_mut().state;
        s.create_project(dir, "Pilot").unwrap();
        s.create_page(
            "1",
            PageType::SchematicMultiLine,
            "Main circuit",
            "M1",
            "CAB",
        )
        .unwrap();
    }
    h.run();

    // The main circuit, top to bottom (page Y points up): supply terminals, main switch,
    // motor protection, the contactor's three main contacts, motor terminals, motor.
    let poles = |y: f32| [(80.0, y), (84.0, y), (88.0, y)];
    place(&mut h, 23, &poles(240.0), Some("-X1"));
    place(&mut h, 36, &[(80.0, 216.0)], None);
    place(&mut h, 17, &[(80.0, 184.0)], None);
    place_points(
        &mut h,
        7,
        &poles(152.0),
        Some("-K1"),
        &["1\n2", "3\n4", "5\n6"],
    );
    place(&mut h, 23, &poles(120.0), Some("-X2"));
    place(&mut h, 19, &[(84.0, 88.0)], None);
    let main = [
        "-K1:1 > -Q2:2",
        "-K1:2 > -X2:1",
        "-K1:3 > -Q2:4",
        "-K1:4 > -X2:2",
        "-K1:5 > -Q2:6",
        "-K1:6 > -X2:3",
        "-M1:U1 > -X2:1",
        "-M1:V1 > -X2:2",
        "-M1:W1 > -X2:3",
        "-Q1:1 > -X1:1",
        "-Q1:2 > -Q2:1",
        "-Q1:3 > -X1:2",
        "-Q1:4 > -Q2:3",
        "-Q1:5 > -X1:3",
        "-Q1:6 > -Q2:5",
    ];
    assert_eq!(
        wiring(&h),
        main,
        "the three phases run from supply to motor"
    );

    // The control circuit on its own page: fuse, stop, start with the contactor's
    // latching contact beside it, the coil.
    h.state_mut()
        .state
        .create_page(
            "2",
            PageType::SchematicMultiLine,
            "Control circuit",
            "M1",
            "CAB",
        )
        .unwrap();
    h.run();
    place(&mut h, 14, &[(120.0, 240.0)], None);
    place(&mut h, 9, &[(120.0, 216.0)], None);
    place(&mut h, 8, &[(120.0, 184.0)], None);
    place(&mut h, 1, &[(120.0, 144.0)], Some("-K1"));
    place_points(&mut h, 4, &[(140.0, 184.0)], Some("-K1"), &["13\n14"]);
    // The latching contact bridges the start button: a T-node above and below it on the
    // main path, an angle at each corner of the branch.
    junction(
        &mut h,
        "insert.t_node",
        (120.0, 196.0),
        &[Direction::Up, Direction::Down, Direction::Right],
    );
    junction(
        &mut h,
        "insert.angle",
        (140.0, 196.0),
        &[Direction::Left, Direction::Down],
    );
    junction(
        &mut h,
        "insert.t_node",
        (120.0, 164.0),
        &[Direction::Up, Direction::Down, Direction::Right],
    );
    junction(
        &mut h,
        "insert.angle",
        (140.0, 164.0),
        &[Direction::Left, Direction::Up],
    );
    let control = [
        "-F1:2 > -S1:11",
        "-K1:13 > -S1:12",
        "-K1:14 > -S2:14",
        "-K1:A1 > -S2:14",
        "-S1:12 > -S2:13",
    ];
    let mut all: Vec<&str> = main.iter().chain(&control).copied().collect();
    all.sort_unstable();
    assert_eq!(
        wiring(&h),
        all,
        "stop, start and the latching contact feed the coil"
    );

    // The motor cable: a cable definition line across the three conductors between the
    // motor terminals and the motor.
    {
        let first = h.state().state.open_pages()[0];
        h.state_mut().state.open_page(first);
        h.run();
        h.state_mut().run("insert.cable", &mut ActionContext::new());
        h.run();
        click_page_at(&mut h, 76.0, 100.0);
        click_page_at(&mut h, 92.0, 100.0);
        assert!(
            h.state().state.dialog.is_some(),
            "the line's properties follow, with its cable tab: {:?}",
            h.state().state.status
        );
        h.get_by_role_and_label(Role::Button, "OK").click();
        h.run();
        h.key_press(egui::Key::Escape);
        h.run();
    }

    h
}

/// The pilot cabinet up to its parts: drawn, then parts for the switching devices and the
/// motor.
pub(super) fn build(dir: &std::path::Path) -> Checked {
    let mut h = draw(dir);
    create_parts(&mut h, dir);
    for (page, at, dt, number) in [
        (0, (80.0, 216.0), "-Q1", "SW-3P-25A"),
        (0, (80.0, 184.0), "-Q2", "MPS-4A"),
        (1, (120.0, 144.0), "-K1", "CON-9A-230"),
        (0, (84.0, 88.0), "-M1", "MOT-1K5"),
    ] {
        choose_part(&mut h, page, at, dt, number);
    }
    h
}

#[test]
fn a_motor_starter_from_first_page_to_reports() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = build(tmp.path());

    // Reports, with the delivered forms (ADR-0191): nothing was set up for them. Each is
    // one page; what stands on it is read back from the page's texts.
    let mut report_pages = Vec::new();
    for report_type in [
        seized_core::report_terminals::TERMINAL_DIAGRAM,
        seized_core::report_connections::CONNECTION_LIST,
        seized_core::report::DEVICE_TAG_LIST,
        seized_core::report::TABLE_OF_CONTENTS,
        seized_core::report::PARTS_LIST,
        seized_core::report_connections::CABLE_DIAGRAM,
    ] {
        let new = crate::reports_ui::NewReport {
            report_type: report_type.into(),
            start: String::new(),
            structure: Vec::new(),
            form: None,
            settings: Default::default(),
            template: None,
            embedded: None,
            source_project: String::new(),
        };
        let s = &mut h.state_mut().state;
        let blocks = s
            .generate_report(&new)
            .unwrap_or_else(|e| panic!("{report_type}: {e}"));
        let pages = seized_core::report::pages_of(&s.session().unwrap().doc, blocks[0]);
        assert_eq!(pages.len(), 1, "{report_type}");
        report_pages.push(pages[0].id);
    }
    h.run();
    let texts = |h: &Checked, page: seized_core::object::ObjectId| -> Vec<String> {
        let s = &h.state().state;
        let doc = &s.session().unwrap().doc;
        doc.children(page)
            .filter_map(|o| {
                o.get(seized_core::text::CONTENT_KEY)
                    .and_then(seized_core::value::Value::as_ml)
                    .and_then(|m| m.get_exact(&s.lang))
                    .map(str::to_string)
            })
            .collect()
    };
    let terminal_diagram = texts(&h, report_pages[0]);
    for want in ["=M1+CAB-X2", "=M1+CAB-K1:4", "=M1+CAB-M1:V1"] {
        assert!(
            terminal_diagram.iter().any(|t| t == want),
            "the terminal diagram names {want}: {terminal_diagram:?}"
        );
    }
    let connection_list = texts(&h, report_pages[1]);
    for want in ["=M1+CAB-S1:12", "=M1+CAB-X2:3", "=M1+CAB-K1:A1"] {
        assert!(
            connection_list.iter().any(|t| t == want),
            "the connection list names {want}: {connection_list:?}"
        );
    }
    // Every conductor of the motor cable runs from the strip to the motor.
    let cable_diagram = texts(&h, report_pages[5]);
    for row in [
        ["=M1+CAB-W1", "=M1+CAB-X2:1", "=M1+CAB-M1:U1"],
        ["=M1+CAB-W1", "=M1+CAB-X2:2", "=M1+CAB-M1:V1"],
        ["=M1+CAB-W1", "=M1+CAB-X2:3", "=M1+CAB-M1:W1"],
    ] {
        assert!(
            cable_diagram.windows(3).any(|w| w == row),
            "the cable diagram has the row {row:?}: {cable_diagram:?}"
        );
    }
    let parts_list = texts(&h, report_pages[4]);
    for want in [
        "=M1+CAB-K1",
        "CON-9A-230",
        "Contactor 9 A, coil 230 V AC",
        "Motora",
    ] {
        assert!(
            parts_list.iter().any(|t| t == want),
            "the parts list names {want}: {parts_list:?}"
        );
    }
    let contents = texts(&h, report_pages[3]);
    for want in ["=M1+CAB/2", "Control circuit", "Terminal diagram"] {
        assert!(
            contents.iter().any(|t| t == want),
            "the table of contents names {want}: {contents:?}"
        );
    }

    // The check run finds what is really open (the supply side, the PE conductor, the
    // coil's return, the parts not yet chosen) and nothing else: terminals are named by
    // their designation and a strip is not reported for repeating its connection points.
    use seized_core::action::Channel;
    use seized_core::check;
    let app = h.state_mut();
    let mut c = ActionContext::from([("TYPE", "PROJECT")]);
    app.state
        .run_action(Some(Channel::CommandLine), "check", &mut c)
        .unwrap();
    let doc = &app.state.session().unwrap().doc;
    let messages = |number: u32| {
        let mut texts: Vec<String> = doc
            .of_class(check::MESSAGE_CLASS)
            .filter(|o| check::message_of(o).0 == number)
            .map(|o| check::text_of(o, |t| t.to_string()))
            .collect();
        texts.sort();
        texts
    };
    assert_eq!(
        messages(5001),
        [
            "Connection point 1 of -F1 is not connected",
            "Connection point 1 of -X1:1 is not connected",
            "Connection point 1 of -X1:2 is not connected",
            "Connection point 1 of -X1:3 is not connected",
            "Connection point A2 of -K1 is not connected",
            "Connection point PE of -M1 is not connected",
        ]
    );
    assert_eq!(
        messages(15005),
        [""; 0],
        "no terminal is a duplicate contact"
    );
    assert_eq!(
        messages(11001).len(),
        10,
        "the fuse, the buttons, the terminals and the cable still want their parts"
    );

    // The schematic and its reports as one PDF. PILOT_OUT keeps it where a person can look at it.
    let out = std::env::var_os("PILOT_OUT")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| tmp.path().to_path_buf());
    let pdf = out.join("pilot.pdf");
    let mut c = ActionContext::from([
        ("TYPE", "PDFPROJECTSCHEME"),
        ("EXPORTFILE", pdf.to_str().unwrap()),
    ]);
    app.state
        .run_action(Some(Channel::CommandLine), "export", &mut c)
        .unwrap();
    assert_eq!(lopdf::Document::load(&pdf).unwrap().get_pages().len(), 8);

    // MCP-004 AC: an agent reads the cabinet as typed data. It lists the pages, finds the
    // motor protection switch by its device tag, and reads a terminal with units.
    let s = &app.state;
    let project = s
        .read_model_resource(crate::mcp_read::PROJECT_URI)
        .unwrap()
        .unwrap();
    let pages: Vec<&str> = project["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap())
        .collect();
    assert!(pages.contains(&"=M1+CAB/1"), "{pages:?}");
    assert_eq!(pages.len(), 8, "two schematic pages and six report pages");
    let found = s
        .query_objects(&serde_json::json!({
            "device_tag": "-Q2",
            "fields": ["function_definition_key"],
        }))
        .unwrap();
    assert_eq!(found["total"], 1);
    assert_eq!(found["items"][0]["device_tag"], "=M1+CAB-Q2");
    assert!(
        found["items"][0]["fields"]["function_definition_key"]["text"]
            .as_str()
            .unwrap()
            .contains("motor_overload_switch")
    );
    let terminals = s
        .query_objects(&serde_json::json!({"device_tag": "-X1"}))
        .unwrap();
    assert_eq!(terminals["total"], 3, "one function per terminal");
    let id = terminals["items"][0]["id"].as_str().unwrap();
    let terminal = s
        .read_model_resource(&format!("{}{id}", crate::mcp_read::OBJECT_URI))
        .unwrap()
        .unwrap();
    let prop = |key: &str| {
        terminal["properties"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["key"] == key)
            .unwrap()
            .clone()
    };
    assert_eq!(prop("device_identifier")["value"], "X1");
    let geometry = prop("geometry");
    assert_eq!(geometry["value"]["unit"], "mm", "{geometry}");
    assert!(geometry["value"]["shape"].is_object(), "{geometry}");

    // MCP-012 AC: a full check on the pilot project reports progress and cancels cleanly.
    let s = &mut app.state;
    let caller = crate::mcp::Caller {
        client: "pilot".into(),
        session: "pilot".into(),
        profile: seized_core::action::Effect::Read,
        can_ask: false,
    };
    let call = serde_json::json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": {
        "name": "checks.run", "arguments": {}, "_meta": {"progressToken": "pilot"}}});
    let messages_before = s
        .session()
        .unwrap()
        .doc
        .of_class(check::MESSAGE_CLASS)
        .count();
    assert_eq!(s.mcp_message(&caller, &call), crate::mcp::Reply::Running);
    let total = s.mcp_running.as_ref().unwrap().progress().1;
    let mut progress = 0;
    while s.step_mcp() {
        progress += s
            .take_notifications("pilot")
            .iter()
            .filter(|n| n["method"] == "notifications/progress")
            .count();
    }
    assert_eq!(progress, total, "every class reported");
    let done: serde_json::Value = serde_json::from_slice(
        &s.mcp_finished
            .as_ref()
            .unwrap()
            .answered
            .as_ref()
            .unwrap()
            .body,
    )
    .unwrap();
    assert!(
        done["result"]["structuredContent"]["messages"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["number"] == 11001),
        "the parts still missing are reported"
    );
    // Run again and cancel after the first class: cancelled, nothing stored.
    assert_eq!(s.mcp_message(&caller, &call), crate::mcp::Reply::Running);
    s.step_mcp();
    s.end_batch(Err("cancelled by the user".into()));
    let cancelled: serde_json::Value = serde_json::from_slice(
        &s.mcp_finished
            .as_ref()
            .unwrap()
            .answered
            .as_ref()
            .unwrap()
            .body,
    )
    .unwrap();
    assert_eq!(
        cancelled["result"]["structuredContent"]["error"],
        "cancelled"
    );
    assert_eq!(
        s.session()
            .unwrap()
            .doc
            .of_class(check::MESSAGE_CLASS)
            .count(),
        messages_before
    );
}

/// Types `values` over the numbers of the open context menu, whose last fields they are,
/// `after` more following them.
fn menu_numbers(h: &mut Checked, values: &[f64], after: usize) {
    for (k, v) in values.iter().enumerate() {
        let field = |h: &mut Checked, text: Option<&str>| {
            let all: Vec<_> = h.get_all_by_role(Role::SpinButton).collect();
            let node = &all[all.len() - after - values.len() + k];
            match text {
                None => node.focus(),
                Some(t) => node.type_text(t),
            }
        };
        field(h, None);
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(2);
        field(h, Some(&v.to_string()));
        h.run_steps(2);
        h.key_press(egui::Key::Tab);
        h.run_steps(2);
    }
}

/// The pilot's 3D layout through the layout space navigator: an enclosure, on its mounting
/// panel two rails between wire ducts, the switching devices on the upper rail, the
/// terminal strips on the lower one.
fn build_layout(h: &mut Checked) {
    use seized_core::mechanics3d::LengthKind;
    h.state_mut()
        .run("data.layout_spaces_navigator", &mut ActionContext::new());
    h.run_steps(8);
    h.get_by_label("New layout space").click();
    h.run_steps(8);
    let space = h.state().state.view3d.layout_space.expect("it opens");
    let doc = |h: &Checked| h.state().state.session().unwrap().doc.clone();
    let name = seized_core::layout_space::label(doc(h).get(space).unwrap());
    // By role: a counter in the properties can show the same number.
    h.get_by_role_and_label(Role::Button, &name)
        .click_secondary();
    h.run_steps(8);
    h.get_by_label("Enclosure").click();
    h.run_steps(8);
    assert!(
        !seized_core::placement3d::items_in(&doc(h), space).is_empty(),
        "the enclosure stands: {:?}",
        h.state().state.status
    );

    // Millimetres on the mounting panel, 750 wide and 950 high.
    for (kind, profile, from, to) in [
        (
            LengthKind::WireDuct,
            (40.0, 60.0),
            (60.0, 800.0),
            (690.0, 800.0),
        ),
        (
            LengthKind::WireDuct,
            (40.0, 60.0),
            (60.0, 520.0),
            (690.0, 520.0),
        ),
        (
            LengthKind::WireDuct,
            (40.0, 60.0),
            (60.0, 240.0),
            (690.0, 240.0),
        ),
        (
            LengthKind::WireDuct,
            (40.0, 60.0),
            (40.0, 220.0),
            (40.0, 820.0),
        ),
        (
            LengthKind::MountingRail,
            (35.0, 7.5),
            (80.0, 660.0),
            (670.0, 660.0),
        ),
        (
            LengthKind::MountingRail,
            (35.0, 7.5),
            (80.0, 380.0),
            (670.0, 380.0),
        ),
    ] {
        let before = seized_core::placement3d::items_in(&doc(h), space).len();
        h.get_by_label("Mounting surface: Front").click_secondary();
        h.run_steps(8);
        let chosen = crate::mechanics3d_ui::LENGTH_KINDS
            [h.state().state.logic_ui.mechanics.length_kind]
            .label();
        if chosen != kind.label() {
            // The menu's choice, not an item of that kind ("MP1 Mounting rail").
            h.get_by(|n| n.label().is_some_and(|l| l.starts_with(chosen)))
                .click();
            h.run_steps(8);
            h.get_all_by_label(kind.label()).last().unwrap().click();
            h.run_steps(8);
        }
        menu_numbers(h, &[profile.0, profile.1, from.0, from.1, to.0, to.1], 2);
        h.get_by_label("Place").click();
        h.run_steps(8);
        assert_eq!(
            seized_core::placement3d::items_in(&doc(h), space).len(),
            before + 1,
            "{kind:?} {from:?}: {:?}",
            h.state().state.status
        );
    }
}

/// Places devices `tags` side by side with the 3D mounting layout navigator, `gap` apart
/// and the first at `start`, on rail `rail` (0 the upper one).
fn place_on_rail(h: &mut Checked, rail: usize, tags: &[&str], start: (f64, f64), gap: f64) {
    let space = h.state().state.view3d.layout_space.unwrap();
    let surfaces = crate::devices3d_ui::surfaces(&h.state().state.session().unwrap().doc, space);
    let rails: Vec<_> = surfaces
        .iter()
        .filter(|(_, l)| l.contains("Mounting rail"))
        .collect();
    let (surface, label) = rails[rail];
    h.get_by_role_and_label(Role::ComboBox, "Mounting surface")
        .click();
    h.run_steps(4);
    h.get_all_by_role_and_label(Role::Button, label)
        .nth(rail)
        .unwrap()
        .click();
    h.run_steps(4);
    assert_eq!(h.state().state.place_ui.surface, Some(*surface));
    // The dimensions, for devices whose part has none, and the busbar system follow.
    menu_numbers(h, &[start.0, start.1, gap], 6);
    for tag in tags {
        h.get_by_role_and_label(Role::CheckBox, tag).click();
        h.run_steps(2);
    }
    h.get_by_label("Place").click();
    h.run_steps(8);
    for tag in tags {
        let placed = format!("{tag}  (placed)");
        assert!(
            h.query_by_label(&placed).is_some(),
            "{tag}: {:?}",
            h.state().state.status
        );
    }
}

/// The switching devices on the upper rail and the terminal strips on the lower one, then
/// every connection between them routed from the wiring manager.
fn mount_and_wire(h: &mut Checked) {
    h.state_mut().run(
        "data.mounting_layout_3d_navigator",
        &mut ActionContext::new(),
    );
    h.run_steps(8);
    // A device's origin is its bottom left, the rail's is its lower edge: this centres the
    // 90 mm high devices on the 35 mm rail.
    let switching = ["=M1+CAB-Q1", "=M1+CAB-Q2", "=M1+CAB-K1"];
    place_on_rail(h, 0, &switching, (40.0, -27.5), 10.0);
    let strips = ["=M1+CAB-X1", "=M1+CAB-X2"];
    place_on_rail(h, 1, &strips, (40.0, -27.5), 60.0);
    h.state_mut()
        .run("routing3d.wiring_manager", &mut ActionContext::new());
    h.run_steps(8);
    h.get_by_label("Route").click();
    h.run_steps(8);
    // RTE-006: every connection between two placed devices is routed; those to the motor
    // and the push buttons, which are not in the enclosure, cannot be.
    use seized_core::wiring3d::Status;
    // The rows show the tags as the project structure displays them.
    let placed = |tag: &str| {
        switching
            .iter()
            .chain(&strips)
            .any(|t| t.strip_prefix("=M1+CAB") == Some(tag))
    };
    let rows = h.state().state.wiring_rows();
    let shown: Vec<String> = rows
        .iter()
        .map(|r| {
            format!(
                "{} > {}: {:?} {:?} {}",
                r.source, r.target, r.status, r.length, r.message
            )
        })
        .collect();
    let (inside, outside): (Vec<_>, Vec<_>) = rows
        .iter()
        .partition(|r| placed(&r.source) && placed(&r.target));
    assert_eq!(inside.len(), 12, "{shown:#?}");
    // T14.9: worked out by hand on the mounting panel. The ducts' centre lines run at the
    // heights 800, 520 and 240 and, upright, at 40 from the left, all 30 mm off the panel.
    // A wire leaves 10 mm above (odd designations) or below (even ones) the middle of its
    // device, half its depth off the 7.5 mm rail: Q1 at 147, Q2 at 206.5 and K1 at 261.5
    // from the left, X1 at 142.5 and X2 at 247.5.
    let upper_to_middle = 800.0 - 520.0;
    let upper_to_lower = 800.0 - 240.0;
    // Q1, Q2, X1 and X2 are 90 mm high and K1 80 mm; all stand 85 mm from the centre line
    // below them, as their top points do from the one above, 95 mm at K1.
    let expected = [
        (
            ("-Q1", "-X1"),
            [
                // Top of Q1 to the top of X1, twice, and to its bottom.
                85.0 + 12.5 + 107.0 + upper_to_middle + 102.5 + 12.5 + 85.0,
                85.0 + 12.5 + 107.0 + upper_to_middle + 102.5 + 12.5 + 85.0,
                85.0 + 12.5 + 107.0 + upper_to_lower + 102.5 + 12.5 + 85.0,
            ],
        ),
        // Bottom of Q1 to the top of Q2, 20 mm less deep than the ducts' centre lines.
        (
            ("-Q1", "-Q2"),
            [85.0 + 12.5 + 107.0 + upper_to_middle + 166.5 + 20.0 + 85.0; 3],
        ),
        // Top of K1 to the bottom of Q2.
        (
            ("-K1", "-Q2"),
            [95.0 + 17.5 + 221.5 + upper_to_middle + 166.5 + 20.0 + 85.0; 3],
        ),
        (
            ("-K1", "-X2"),
            [
                // Bottom of K1 along the middle duct to the top of X2, twice; round the
                // upright one to its bottom.
                85.0 + 17.5 + 14.0 + 12.5 + 85.0,
                85.0 + 17.5 + 14.0 + 12.5 + 85.0,
                85.0 + 17.5 + 221.5 + upper_to_middle + 207.5 + 12.5 + 85.0,
            ],
        ),
    ];
    assert!(
        inside.iter().all(|r| r.status == Status::Routed),
        "{shown:#?}"
    );
    for ((source, target), by_hand) in expected {
        let mut lengths: Vec<f64> = inside
            .iter()
            .filter(|r| r.source == source && r.target == target)
            .filter_map(|r| r.length)
            .collect();
        lengths.sort_by(f64::total_cmp);
        assert_eq!(lengths.len(), by_hand.len(), "{shown:#?}");
        // Lengths are whole millimetres.
        for (routed, by_hand) in lengths.iter().zip(by_hand) {
            assert!(
                (routed - by_hand).abs() < 0.501,
                "{source} > {target}: {routed} instead of {by_hand}: {shown:#?}"
            );
        }
    }
    assert!(
        outside.iter().all(|r| r.status == Status::NonRoutable),
        "{shown:#?}"
    );
}

#[test]
fn an_order_from_the_pilot_cabinet_lists_its_rails_ducts_components_and_connections() {
    // T12.11 AC (BLD-029): the pilot laid out and wired in 3D, made an order on the order
    // service.
    use seized_core::prod_order::RailKind;
    let tmp = tempfile::tempdir().unwrap();
    let mut h = build(tmp.path());
    build_layout(&mut h);
    mount_and_wire(&mut h);
    let s = &mut h.state_mut().state;
    let data = s.production_order_data().unwrap();
    assert_eq!(data.project, "Pilot");
    let read = super::property_model::assert_values_fit_their_types(s);
    assert!(read > 1000, "{read} computed values");
    // BLD-042: the layout as boxes, the rail linked to its work list row.
    use seized_core::prod_order::BoxKind;
    let kinds: Vec<BoxKind> = data.layout.iter().map(|b| b.kind).collect();
    for k in [
        BoxKind::Enclosure,
        BoxKind::Rail,
        BoxKind::Duct,
        BoxKind::Device,
    ] {
        assert!(kinds.contains(&k), "{kinds:?}");
    }
    let rail_box = data
        .layout
        .iter()
        .find(|b| b.kind == BoxKind::Rail)
        .unwrap();
    assert!(rail_box.item.is_some(), "linked to its row");
    assert!(
        (rail_box.max[0] - rail_box.min[0] - 590.0).abs() < 1e-6,
        "{rail_box:?}"
    );
    // The upright duct's box ends where the others start, as the ducts do.
    let ducts = || data.layout.iter().filter(|b| b.kind == BoxKind::Duct);
    let upright = ducts()
        .min_by(|a, b| a.min[0].total_cmp(&b.min[0]))
        .unwrap();
    assert_eq!(
        ducts()
            .filter(|b| (b.min[0] - upright.max[0]).abs() < 1e-6)
            .count(),
        3,
        "{:?}",
        data.layout
    );
    let kinds: Vec<(RailKind, f64)> = data.rails.iter().map(|r| (r.kind, r.length)).collect();
    assert!(kinds.contains(&(RailKind::Rail, 590.0)), "{kinds:?}");
    assert!(kinds.contains(&(RailKind::Duct, 630.0)), "{kinds:?}");
    assert!(kinds.contains(&(RailKind::Duct, 600.0)), "{kinds:?}");
    for (tag, part) in [
        ("=M1+CAB-Q1", "SW-3P-25A"),
        ("=M1+CAB-Q2", "MPS-4A"),
        ("=M1+CAB-K1", "CON-9A-230"),
        ("=M1+CAB-M1", "MOT-1K5"),
    ] {
        let c = data
            .components
            .iter()
            .find(|c| c.device_tag == tag)
            .unwrap_or_else(|| panic!("{tag} is a component: {:?}", data.components));
        assert_eq!(c.part, part);
        assert_eq!(c.enclosure, "CAB");
    }
    for (from, to) in [
        ("=M1+CAB-X2:1", "=M1+CAB-M1:U1"),
        ("=M1+CAB-X2:3", "=M1+CAB-M1:W1"),
    ] {
        assert!(
            data.connections
                .iter()
                .any(|w| (w.from == from && w.to == to) || (w.from == to && w.to == from)),
            "{from} to {to} is a connection: {:?}",
            data.connections
        );
    }
    // Through the action, onto the order service.
    let server_dir = tmp.path().join("server");
    let token = seized_server::init(&server_dir, "Acme", "admin@example.com", "Admin")
        .unwrap()
        .secret;
    let server: std::sync::Arc<dyn seized_core::cloud::Transport> =
        std::sync::Arc::new(seized_server::InProcess::new(&server_dir).unwrap());
    s.cloud_transport = Some(server.clone());
    let c = crate::cloud_ui::Connection {
        url: "http://in-process".into(),
        token: token.clone(),
    };
    crate::cloud_ui::save_connection(&s.config.root, &c).unwrap();
    let mut ctx = ActionContext::from([("Name", "Pilot 1"), ("Workplace", "Bench 1")]);
    s.run_action(
        Some(seized_core::action::Channel::Script),
        "production.create_order",
        &mut ctx,
    )
    .unwrap();
    let client = seized_cloud::Client::with(server, &token);
    let listed = client.orders().unwrap();
    assert_eq!(listed[0].name, "Pilot 1");
    assert_eq!(listed[0].workplaces, ["Bench 1"]);
    assert_eq!(client.order(&listed[0].id).unwrap().data, data);
}
