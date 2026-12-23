//! Tests of fluid devices (T7.10, ADR-0108; spec FLU-024…027, FLU-036): the behaviour lives
//! in `trade`, `xref`, `check` and `macros`, across which these tests run.

use crate::command::{Change, Session};
use crate::function::{self, Function};
use crate::identifier::Block;
use crate::object::{Document, Object, ObjectId};
use crate::page::PageType;
use crate::props::{PropertyRegistry, class};
use crate::value::Value;
use seized_geom::pt;

/// A project with the starter library and pages of `types`.
fn project(types: &[PageType]) -> (Session, Vec<ObjectId>) {
    let root = Object::new(class::PROJECT);
    let root_id = root.id;
    let mut doc = Document::new();
    doc.insert(root.clone());
    let mut changes = vec![Change::Insert(root)];
    let (_, c) =
        crate::project_symbols::add(&doc, root_id, &crate::symbol_starter::library()).unwrap();
    changes.extend(c);
    let mut ids = Vec::new();
    for (k, t) in types.iter().enumerate() {
        let mut page = Object::new(class::PAGE);
        page.parent = Some(root_id);
        page.props
            .insert_raw("page_name", 0, Value::Text((k + 1).to_string()));
        page.props
            .insert_raw("page_type", 0, Value::Text(t.key().into()));
        ids.push(page.id);
        changes.push(Change::Insert(page));
    }
    let mut s = Session::new(Document::new(), PropertyRegistry::standard());
    s.commit_system("setup", changes).unwrap();
    (s, ids)
}

fn coil(s: &mut Session, page: ObjectId, dt: &str, main: bool) -> ObjectId {
    let sym = crate::component::symbol(&s.doc, crate::symbol_starter::NAME, 1).unwrap();
    let (id, mut ch) = crate::component::place(
        &s.doc,
        page,
        crate::symbol_starter::NAME,
        &sym,
        crate::symbol::VariantName::A,
        pt(60.0, 150.0),
        &Default::default(),
    )
    .unwrap();
    ch.extend([
        Change::set(id, Block::Device.key(), Value::Text(dt.into())),
        Change::set(id, function::MAIN_KEY, Value::Bool(main)),
        // The reference list, not a coil's contact image (EDT-007).
        Change::set(
            id,
            crate::contact_image::KEY,
            Value::Text(crate::contact_image::NONE.into()),
        ),
    ]);
    s.commit("coil", ch).unwrap();
    id
}

fn refs(s: &Session, id: ObjectId) -> String {
    crate::xref::text(
        &s.doc,
        s.doc.get(id).unwrap(),
        &Default::default(),
        &crate::xref::Settings::default(),
        &crate::page::PageStructure::default(),
    )
}

#[test]
fn coils_of_fluid_and_electrical_schematics_refer_to_each_other() {
    // FLU-024 acceptance: same-tag coils reference each other; the fluid one made a main
    // function, they do not.
    let (mut s, pages) = project(&[PageType::SchematicMultiLine, PageType::FluidSchematic]);
    let el = coil(&mut s, pages[0], "Y1", true);
    let fl = coil(&mut s, pages[1], "Y1", false);
    assert_eq!(
        Function(s.doc.get(fl).unwrap()).representation(),
        function::Representation::PairCrossReference
    );
    assert!(
        refs(&s, el).contains("/2"),
        "the electrical coil: {}",
        refs(&s, el)
    );
    assert!(
        refs(&s, fl).contains("/1"),
        "the fluid solenoid: {}",
        refs(&s, fl)
    );
    s.commit(
        "main",
        vec![Change::set(fl, function::MAIN_KEY, Value::Bool(true))],
    )
    .unwrap();
    assert!(!refs(&s, fl).contains("/1"), "{}", refs(&s, fl));
}

#[test]
fn boxes_and_plc_functions_take_their_fluid_definitions_on_fluid_pages() {
    // FLU-025, FLU-026: a device box and a PLC box created on a fluid page are the fluid
    // ones; on an electrical page the electrical ones.
    let (s, pages) = project(&[PageType::FluidSchematic, PageType::SchematicMultiLine]);
    let shape = seized_geom::Shape::Rectangle {
        corner: pt(20.0, 20.0),
        width: 40.0,
        height: 40.0,
        angle: 0.0,
    };
    let c = crate::device_tag::Completion::default();
    let def = |page: ObjectId, key: &str| {
        let (id, ch) = crate::boxes::new_device_box(&s.doc, page, key, shape.clone(), &c).unwrap();
        let Some(Change::Insert(o)) = ch
            .iter()
            .find(|ch| matches!(ch, Change::Insert(o) if o.id == id))
        else {
            panic!()
        };
        Function(o).definition_key().to_string()
    };
    let fluid_box = def(pages[0], crate::boxes::DEVICE_BOX_KEY);
    assert!(
        fluid_box.starts_with("fluid_power/special_function/device_box_fluid/"),
        "{fluid_box}"
    );
    assert_eq!(
        def(pages[1], crate::boxes::DEVICE_BOX_KEY),
        crate::boxes::DEVICE_BOX_KEY
    );
    let plc = crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| d.report == crate::function_definitions::ReportRole::PlcBox)
        .unwrap()
        .key
        .clone();
    let fluid_plc = def(pages[0], &plc);
    assert!(
        fluid_plc.starts_with("fluid_power/plc_bus_fluid/plc_box_fluid/"),
        "{fluid_plc}"
    );
}

/// A fluid valve on `page` at `at` with DT `dt`.
fn valve(s: &mut Session, page: ObjectId, at: seized_geom::Point, dt: &str) -> ObjectId {
    let key = crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| {
            d.key
                .starts_with("fluid_power/valve_distributor_and_logic_item/valve/")
        })
        .unwrap()
        .key
        .clone();
    let (id, mut ch) = function::create(
        &s.doc,
        page,
        &key,
        &[(Block::Device, dt.into())],
        &Default::default(),
    )
    .unwrap();
    if let Some(Change::Insert(o)) = ch.first_mut() {
        o.props.insert_raw(
            crate::graphics::GEOMETRY_KEY,
            0,
            Value::Shape(seized_geom::Shape::Point { at }),
        );
    }
    s.commit("valve", ch).unwrap();
    id
}

#[test]
fn a_solenoid_placed_on_a_fluid_page_is_no_main_function() {
    // FLU-024: its electrical coil heads the device, whichever is placed first.
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let sym = crate::component::symbol(&s.doc, crate::symbol_starter::NAME, 1).unwrap();
    let (id, ch) = crate::component::place(
        &s.doc,
        pages[0],
        crate::symbol_starter::NAME,
        &sym,
        crate::symbol::VariantName::A,
        pt(60.0, 150.0),
        &Default::default(),
    )
    .unwrap();
    s.commit("coil", ch).unwrap();
    let o = s.doc.get(id).unwrap();
    assert!(!Function(o).is_main());
    assert_eq!(
        crate::trade::of(o),
        crate::trade::Trade::ElectricalEngineering
    );
    // FLU-025: with a valve it still makes a device group, which it then heads its part of.
    let v = valve(&mut s, pages[0], pt(120.0, 150.0), "V1");
    crate::groups::check_device_group(&s.doc, &[v, id]).unwrap();
    let (g, ch) = crate::groups::device_group(&s.doc, pages[0], &[v, id]);
    s.commit("group", ch).unwrap();
    assert_eq!(crate::groups::device_group_mains(&s.doc, g), Some((v, id)));
}

#[test]
fn a_function_overview_refers_to_every_function_of_the_fluid_schematic() {
    // FLU-015: one overview function, a valve of two functions on the schematic.
    let (mut s, pages) = project(&[PageType::FluidSchematic, PageType::FluidFunctionOverview]);
    let a = valve(&mut s, pages[0], pt(60.0, 150.0), "V1");
    let b = valve(&mut s, pages[0], pt(120.0, 150.0), "V1");
    let over = valve(&mut s, pages[1], pt(60.0, 150.0), "V1");
    s.commit(
        "overview",
        vec![Change::set(
            over,
            function::REPRESENTATION_KEY,
            Value::Int(function::Representation::FluidFunctionOverview.code()),
        )],
    )
    .unwrap();
    let mut x = crate::xref::Settings::default();
    let targets = |s: &Session, x: &crate::xref::Settings, id: ObjectId| -> Vec<ObjectId> {
        crate::xref::targets(
            &s.doc,
            s.doc.get(id).unwrap(),
            &Default::default(),
            x,
            &crate::page::PageStructure::default(),
        )
        .iter()
        .map(|o| o.id)
        .collect()
    };
    assert_eq!(targets(&s, &x, over), [a, b]);
    x.matrix.schematic_to_overview = false;
    assert!(!targets(&s, &x, b).contains(&over));
    x.matrix.schematic_to_overview = true;
    assert!(targets(&s, &x, b).contains(&over));
    // It counts last in global editing (EDT-060).
    let reps = crate::global::representations(&s.doc, s.doc.get(a).unwrap(), &Default::default());
    assert_eq!(reps.last().map(|o| o.id), Some(over));
}

#[test]
fn fluid_devices_nest_and_adopt_as_the_project_says() {
    // PRJ-033: a fluid device in a fluid device box takes its DT; across trades, or with the
    // adoption of fluid devices disabled, only as the settings say.
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let shape = seized_geom::Shape::Rectangle {
        corner: pt(20.0, 100.0),
        width: 200.0,
        height: 100.0,
        angle: 0.0,
    };
    let c = crate::device_tag::Completion::default();
    let (b, ch) =
        crate::boxes::new_device_box(&s.doc, pages[0], crate::boxes::DEVICE_BOX_KEY, shape, &c)
            .unwrap();
    s.commit("box", ch).unwrap();
    s.commit(
        "dt",
        vec![Change::set(
            b,
            Block::Device.key(),
            Value::Text("A1".into()),
        )],
    )
    .unwrap();
    let v = valve(&mut s, pages[0], pt(60.0, 150.0), "V1");
    let y = coil(&mut s, pages[0], "Y1", false);
    let prefix = |s: &Session, id: ObjectId, f: &dyn Fn(&mut crate::boxes::Inheritance)| {
        let mut c = c.clone();
        f(&mut c.inheritance);
        crate::boxes::context(&s.doc, s.doc.get(id).unwrap(), &c).prefix
    };
    assert_eq!(prefix(&s, v, &|_| ()), "A1");
    assert_eq!(prefix(&s, v, &|i| i.fluid = false), "");
    assert_eq!(prefix(&s, v, &|i| i.fluid_adopts = false), "");
    // The solenoid is electrical: only trade-spanning nesting takes it in.
    assert_eq!(prefix(&s, y, &|_| ()), "");
    assert_eq!(prefix(&s, y, &|i| i.across_trades = true), "A1");
}

#[test]
fn a_part_choice_sets_the_trade_of_the_fluid_functions_and_their_media_code() {
    // PART-037: the choice applies to the device; FLU-016: its solenoid stays electrical.
    use crate::trade::{self, Trade};
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let v = valve(&mut s, pages[0], pt(120.0, 150.0), "H1.4");
    let y = coil(&mut s, pages[0], "H1.4", false);
    assert_eq!(trade::of(s.doc.get(v).unwrap()), Trade::FluidPowerUndefined);
    let ch = trade::set_device(&s.doc, &[v, y], Trade::Pneumatics, true);
    s.commit("trade", ch).unwrap();
    let get = |s: &Session, id| s.doc.get(id).unwrap().clone();
    assert_eq!(trade::of(&get(&s, v)), Trade::Pneumatics);
    assert_eq!(trade::of(&get(&s, y)), Trade::ElectricalEngineering);
    assert_eq!(get(&s, v).text(Block::Device.key()), "P0.1");
    assert_eq!(get(&s, y).text(Block::Device.key()), "P0.1");
    // FLU-016: the next fluid function takes the trade chosen last, also without a page
    // trade; one given an electrical definition loses it.
    let next = valve(&mut s, pages[0], pt(160.0, 150.0), "P0.2");
    assert_eq!(trade::of(&get(&s, next)), Trade::Pneumatics);
    let ch = trade::on_new_definition(
        &s.doc,
        &get(&s, next),
        Function(&get(&s, y)).definition_key(),
    );
    assert!(matches!(&ch[..], [Change::SetProp { value: None, .. }]));
}

#[test]
fn a_drain_port_on_a_control_port_is_a_mismatch() {
    // FLU-027 acceptance: a drain port connected to a control port is a check mismatch.
    use crate::point_logic::Port;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let key = crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| {
            d.key
                .starts_with("fluid_power/valve_distributor_and_logic_item/valve/")
        })
        .unwrap()
        .key
        .clone();
    let c = crate::device_tag::Completion::default();
    let mut ends = Vec::new();
    for (dt, port) in [("V1", Port::Drain), ("V2", Port::Control)] {
        let (id, ch) =
            function::create(&s.doc, pages[0], &key, &[(Block::Device, dt.into())], &c).unwrap();
        s.commit("f", ch).unwrap();
        let f = Function(s.doc.get(id).unwrap());
        let mut logic = f.logic();
        logic[0].port = port;
        let ch = function::logic_changes(f, &logic);
        s.commit("l", ch).unwrap();
        ends.push(crate::connection::End {
            function: id,
            point: 1,
        });
    }
    let k = crate::unplaced::new_object(
        &s.doc,
        Some(ends[0]),
        Some(ends[1]),
        None,
        &Default::default(),
    )
    .unwrap();
    s.commit("k", vec![Change::Insert(k)]).unwrap();
    let settings = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
    let ctx = crate::check::CheckContext {
        doc: &s.doc,
        completion: &c,
        settings: &settings,
        pages: None,
        objects: None,
    };
    let found = crate::check::rule(crate::check::numbers::PORT_MISMATCH)
        .unwrap()
        .check(&ctx);
    assert_eq!(found.len(), 1, "{found:?}");
}

#[test]
fn a_two_section_macro_places_by_page_type() {
    // FLU-036 acceptance: the fluid section on a fluid page, the electrical one elsewhere.
    use crate::function::Representation as R;
    let mut a = crate::macros::Variant::new('A');
    a.representation = Some(R::MultiLine.code());
    let mut b = crate::macros::Variant::new('B');
    b.representation = Some(R::FluidPower.code());
    let v = [a, b];
    assert_eq!(
        crate::macros::variant_for_page(&v, PageType::FluidSchematic),
        Some('B')
    );
    assert_eq!(
        crate::macros::variant_for_page(&v, PageType::SchematicMultiLine),
        Some('A')
    );
    assert_eq!(
        crate::macros::variant_for_page(&v[..1], PageType::FluidSchematic),
        None,
        "one section: the user chooses"
    );
}

/// A coil at `x`, `y` (no DT).
fn coil_at(s: &mut Session, page: ObjectId, x: f64, y: f64) -> ObjectId {
    let sym = crate::component::symbol(&s.doc, crate::symbol_starter::NAME, 1).unwrap();
    let (id, ch) = crate::component::place(
        &s.doc,
        page,
        crate::symbol_starter::NAME,
        &sym,
        crate::symbol::VariantName::A,
        pt(x, y),
        &Default::default(),
    )
    .unwrap();
    s.commit("coil", ch).unwrap();
    id
}

#[test]
fn a_conduit_across_three_hoses_places_three_points_and_is_a_device() {
    // FLU-032 acceptance: a conduit definition line drawn across three hose connections
    // gives three definition points, and the conduit is listed among the devices, not the
    // cables of cable-specific uses.
    use crate::cable;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let page = pages[0];
    for x in [20.0, 60.0, 100.0] {
        coil_at(&mut s, page, x, 200.0);
        coil_at(&mut s, page, x, 160.0);
    }
    let lines = crate::connection::page_lines(&s.doc, page);
    assert_eq!(lines.len(), 3, "{lines:?}");
    let y = (lines[0].0.y + lines[0].1.y) / 2.0;
    let c = crate::device_tag::Completion::default();
    let (w, ch) = cable::new_line(&s.doc, page, pt(0.0, y), pt(140.0, y), false, &c).unwrap();
    s.commit("conduit", ch).unwrap();
    let conduit = s.doc.get(w).unwrap();
    assert!(cable::is_conduit(conduit));
    assert_eq!(
        Function(conduit).definition_key(),
        cable::ConduitKind::Conduit.definition_key()
    );
    assert!(
        crate::function_definitions::library()
            .get(Function(conduit).definition_key())
            .is_some(),
        "the conduit definition exists"
    );
    let points: Vec<&Object> = s.doc.of_class(crate::definition_point::CLASS).collect();
    assert_eq!(points.len(), 3);
    for p in &points {
        assert_eq!(
            p.get(cable::ASSOCIATION_KEY).and_then(Value::as_int),
            Some(cable::ASSOCIATION_CONDUIT)
        );
        assert!(p.text(crate::connection::DEFINITION_KEY).ends_with("/hose"));
    }
    // It is drawn as a hull 1 mm to either side of its line.
    let hull = cable::conduit_outline(conduit).unwrap().bounds();
    assert!((hull.max.y - y - 1.0).abs() < 1e-6 && (y - hull.min.y - 1.0).abs() < 1e-6);
    // FLU-032: the connection navigator's filter finds its connections, and the plan of
    // conduits and lines lists them; the plan of the lines alone does not.
    let conduits = crate::fluid_schemes::filters("filter.connections")
        .into_iter()
        .find(|(name, ..)| *name == "Conduit")
        .unwrap()
        .2;
    let (settings, fmt) = report_context(&s);
    let found = crate::connection::connections(&s.doc)
        .filter(|k| conduits.matches(&crate::filter::named_object(k.0), &fmt))
        .count();
    assert_eq!(found, 3);
    let ctx = crate::derived::Context::new(&s.doc, &settings, fmt.clone());
    let plan = crate::report_connections::CONDUIT_LINE_PLAN;
    for (scheme, rows) in crate::fluid_schemes::reports(plan).iter().zip([3, 0]) {
        let all = crate::report::records(
            &ctx,
            plan,
            &crate::report::RecordSettings::default(),
            &crate::form::Form::new("f", plan),
        );
        assert_eq!(all.len(), 3);
        let shown = crate::report::apply_settings(all, &scheme.1, &fmt);
        assert_eq!(shown.len(), rows, "{}", scheme.0);
    }
    // Its connections carry its DT and are grouped with it.
    let all = cable::cables(&s.doc, &c);
    assert_eq!(all.len(), 1);
    assert_eq!(all[0].connections.len(), 3);
    // A device, whose structure category is that of cables.
    assert!(
        function::devices(&s.doc, &c)
            .iter()
            .any(|d| d.functions.contains(&w))
    );
}

#[test]
fn a_conduit_length_without_unit_takes_the_project_unit() {
    // FLU-033 acceptance: a length entered without a unit takes the project's default.
    use crate::cable;
    use crate::connection_data::LengthUnit;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let c = crate::device_tag::Completion::default();
    let (w, ch) =
        cable::new_line(&s.doc, pages[0], pt(0.0, 100.0), pt(50.0, 100.0), false, &c).unwrap();
    s.commit("conduit", ch).unwrap();
    s.commit(
        "length",
        vec![Change::set(w, cable::LENGTH_KEY, Value::Dec(12.0))],
    )
    .unwrap();
    let o = s.doc.get(w).unwrap();
    assert!(cable::is_conduit(o));
    assert_eq!(cable::length_unit_of(o, LengthUnit::Ft), LengthUnit::Ft);
}

/// A column of two coils at `x` with DTs `a` and `b`, of trade `t`: one connection.
fn fluid_pair(
    s: &mut Session,
    page: ObjectId,
    x: f64,
    tags: [&str; 2],
    t: Option<crate::trade::Trade>,
) -> [ObjectId; 2] {
    let ids = [coil_at(s, page, x, 200.0), coil_at(s, page, x, 160.0)];
    let mut ch: Vec<Change> = ids
        .iter()
        .zip(tags)
        .map(|(id, dt)| Change::set(*id, Block::Device.key(), Value::Text(dt.into())))
        .collect();
    if let Some(t) = t {
        ch.extend(crate::trade::set(&ids, t));
    }
    s.commit("pair", ch).unwrap();
    ids
}

fn report_context(s: &Session) -> (crate::settings::Settings, crate::value::DisplayFormat) {
    let settings = crate::settings::Settings::new(crate::settings::SettingsRegistry::standard());
    let fmt = crate::value::DisplayFormat::from_settings(&settings, crate::value::Lang::new("en"));
    let _ = s;
    (settings, fmt)
}

#[test]
fn a_hydraulics_filtered_scheme_outputs_only_hydraulic_components() {
    // FLU-038 acceptance: filtered on the trade by name, only hydraulic devices remain.
    use crate::filter::{Criterion, Filter, Operator, Row};
    use crate::form::Form;
    use crate::report::{self, RecordSettings, ReportSettings};
    use crate::trade::Trade;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    fluid_pair(
        &mut s,
        pages[0],
        20.0,
        ["1H1", "1H2"],
        Some(Trade::Hydraulics),
    );
    fluid_pair(
        &mut s,
        pages[0],
        80.0,
        ["1P1", "1P2"],
        Some(Trade::Pneumatics),
    );
    fluid_pair(&mut s, pages[0], 140.0, ["K1", "K2"], None);
    let (settings, fmt) = report_context(&s);
    let ctx = crate::derived::Context::new(&s.doc, &settings, fmt.clone());
    let t = report::DEVICE_TAG_LIST;
    let all = report::records(&ctx, t, &RecordSettings::default(), &Form::new("f", t));
    assert_eq!(all.len(), 6);
    let hydraulics = ReportSettings {
        filter: Some(Filter {
            rows: vec![Row::Criterion(Criterion::new(
                crate::trade::KEY,
                Operator::Equal,
                "Hydraulics",
            ))],
        }),
        ..Default::default()
    };
    let names: Vec<String> = report::apply_settings(all, &hydraulics, &fmt)
        .into_iter()
        .map(|i| i.record.name)
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(names.iter().all(|n| n.contains("1H")), "{names:?}");
}

#[test]
fn pipes_and_tubes_are_listed_grouped_by_trade() {
    // FLU-039 acceptance: a connection list filtered on pipe or tube and sorted by trade
    // lists every pipe and tube connection, grouped by trade.
    use crate::form::Form;
    use crate::report::RecordSettings;
    use crate::report_connections::CONNECTION_LIST;
    use crate::trade::Trade;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    s.connections.trade_defaults = vec![
        (Trade::Hydraulics, crate::fluid_line::line_default("pipe")),
        (Trade::Pneumatics, crate::fluid_line::line_default("tube")),
    ];
    fluid_pair(
        &mut s,
        pages[0],
        20.0,
        ["1P1", "1P2"],
        Some(Trade::Pneumatics),
    );
    fluid_pair(
        &mut s,
        pages[0],
        80.0,
        ["1H1", "1H2"],
        Some(Trade::Hydraulics),
    );
    fluid_pair(&mut s, pages[0], 140.0, ["K1", "K2"], None);
    let (settings, fmt) = report_context(&s);
    let ctx = crate::derived::Context::new(&s.doc, &settings, fmt.clone());
    let all = crate::report::records(
        &ctx,
        CONNECTION_LIST,
        &RecordSettings::default(),
        &Form::new("f", CONNECTION_LIST),
    );
    assert_eq!(all.len(), 3);
    let schemes = crate::fluid_schemes::reports(CONNECTION_LIST);
    let (_, scheme) = schemes.iter().find(|(n, _)| *n == "Pipes + tubes").unwrap();
    let trades: Vec<Trade> = crate::report::apply_settings(all, scheme, &fmt)
        .into_iter()
        .map(|i| crate::fluid_line::trade_of(i.record.objects["connection"][0]))
        .collect();
    assert_eq!(trades, [Trade::Hydraulics, Trade::Pneumatics]);
}

#[test]
fn connection_dimensions_compare_case_but_not_blanks() {
    // FLU-040 acceptance: source function "G3/4", connection "g3/4" is a mismatch;
    // "G 3/4" is not.
    use crate::fluid_check as fc;
    use crate::trade::Trade;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let ids = fluid_pair(
        &mut s,
        pages[0],
        20.0,
        ["1V1", "1V2"],
        Some(Trade::Hydraulics),
    );
    let k = crate::connection::connections(&s.doc).next().unwrap().0.id;
    // The connection's dimensions come from a definition point on it.
    let line = crate::connection::page_lines(&s.doc, pages[0])[0];
    let y = (line.0.y + line.1.y) / 2.0;
    let (points, ch) =
        crate::definition_point::place_across(&s.doc, pages[0], pt(0.0, y), pt(60.0, y), None)
            .unwrap();
    s.commit("point", ch).unwrap();
    let mut ch: Vec<Change> = ids
        .iter()
        .map(|id| Change::set(*id, fc::ALL_KEY, Value::Text("G3/4".into())))
        .collect();
    ch.push(Change::set(
        points[0],
        fc::SOURCE_KEY,
        Value::Text("g3/4".into()),
    ));
    ch.push(Change::set(
        points[0],
        fc::TARGET_KEY,
        Value::Text("G 3/4".into()),
    ));
    s.commit("dimensions", ch).unwrap();
    let conn = s.doc.get(k).unwrap();
    assert_eq!(conn.text(fc::SOURCE_KEY), "g3/4", "the point gives it");
    let m = fc::end_mismatches(&s.doc, std::iter::once(conn));
    assert_eq!(m.len(), 1, "{m:?}");
    assert_eq!((m[0].line.as_str(), m[0].device.as_str()), ("g3/4", "G3/4"));
    // A direct connection between different dimensions.
    let ch = vec![
        Change::set(ids[1], fc::ALL_KEY, Value::Text("G1/2".into())),
        Change::set(
            k,
            crate::connection::DEFINITION_KEY,
            Value::Text(fc::DIRECT_CONNECTION.into()),
        ),
    ];
    let mut doc = s.doc.clone();
    for c in &ch {
        crate::compress::apply_to(&mut doc, c);
    }
    let d = fc::direct_mismatches(&doc, doc.get(k).into_iter());
    assert_eq!(d.len(), 1, "{d:?}");
    assert!(
        crate::function_definitions::library()
            .get("general/general_special_functions/connection/connection_definition/tube")
            .is_some()
    );
}

#[test]
fn fluid_functions_check_their_trade_and_point_kind() {
    // FLU-040: the "Fluid power" class: a fluid definition of an electrical trade, and
    // functions of one device of two trades.
    use crate::fluid_check as fc;
    use crate::trade::Trade;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let key = crate::function_definitions::library()
        .definitions
        .iter()
        .find(|d| {
            d.key
                .starts_with("fluid_power/actuators_heater_heat_exchanger/cylinder/")
        })
        .unwrap()
        .key
        .clone();
    let c = crate::device_tag::Completion::default();
    let mut ids = Vec::new();
    for _ in 0..2 {
        let (id, ch) =
            function::create(&s.doc, pages[0], &key, &[(Block::Device, "1A1".into())], &c).unwrap();
        s.commit("f", ch).unwrap();
        ids.push(id);
    }
    s.commit("t", crate::trade::set(&ids[..1], Trade::Hydraulics))
        .unwrap();
    s.commit(
        "t",
        crate::trade::set(&ids[1..], Trade::ElectricalEngineering),
    )
    .unwrap();
    let fs = || s.doc.of_class(function::CLASS);
    assert_eq!(
        fc::non_fluid_trades(fs()),
        [(ids[1], Trade::ElectricalEngineering)]
    );
    assert!(
        fc::non_fluid_points(fs()).is_empty(),
        "fluid definitions have fluid points"
    );
    s.commit("t", crate::trade::set(&ids[1..], Trade::Pneumatics))
        .unwrap();
    let mixed = fc::mixed_devices(&s.doc, &c);
    assert_eq!(mixed.len(), 1, "{mixed:?}");
}

#[test]
fn configured_hose_lines_show_their_data_in_properties_and_parts_list() {
    // FLU-041 acceptance: three hose lines placed, configured and written back show the
    // data in their properties and the parts list (FLU-043: four part rows).
    use crate::hose;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let c = crate::device_tag::Completion::default();
    let key = crate::cable::ConduitKind::HoseLine.definition_key();
    let mut ids = Vec::new();
    for dt in ["H1", "H2", "H3"] {
        let (id, ch) =
            function::create(&s.doc, pages[0], &key, &[(Block::Device, dt.into())], &c).unwrap();
        s.commit("hose", ch).unwrap();
        ids.push(id);
    }
    let scheme = hose::Scheme::din_20066();
    let mut rows = hose::read(&s.doc, &ids, &c);
    assert_eq!(rows.len(), 3);
    for r in &mut rows {
        r.pressure = Some(140.0);
        r.diameter = Some(10.0);
        r.hose_type = "2SN".into();
        r.length = hose::parse_length("800", &scheme);
        r.manufacturer = "MFR1".into();
        r.date = Some((2016, 8));
        r.left = "N".into();
        r.right = "N90".into();
        r.torsion = Some(90.0);
    }
    let (ch, missed) = hose::write_back(&s.doc, None, &rows, &scheme, &c).unwrap();
    assert!(missed.is_empty());
    s.commit("configure", ch).unwrap();
    for id in &ids {
        let o = s.doc.get(*id).unwrap();
        assert_eq!(o.text(hose::IDENTIFICATION_KEY), "MFR1 / 140 bar / 1608");
        assert_eq!(o.text(crate::cable::TYPE_KEY), "2SN");
        assert_eq!(o.get(hose::LENGTH_KEY).and_then(Value::as_dec), Some(800.0));
        let parts: Vec<String> = crate::part_reference::rows(&s.doc, *id)
            .into_iter()
            .map(|r| r.number)
            .collect();
        assert_eq!(parts, ["N", "N90", "2SN", "2SN/10NN90/800/90"]);
    }
    // Read again, the rows are what was written.
    let again = hose::read(&s.doc, &ids, &c);
    assert_eq!(again[0].manufacturer, "MFR1");
    assert_eq!(again[0].date, Some((2016, 8)));
    let listed: Vec<String> = crate::bom::entries(&s.doc, &c, &crate::bom::Include::default())
        .into_iter()
        .map(|e| e.number)
        .collect();
    assert!(
        listed.contains(&"2SN/10NN90/800/90".to_string()),
        "{listed:?}"
    );
}

/// A parts database holding `parts`: number, group key and the connection dimension of its
/// template, if any.
fn fluid_parts_database(parts: &[(&str, Option<&str>)]) -> Document {
    use crate::parts;
    let mut db = Session::new(Document::new(), PropertyRegistry::standard());
    let root = Object::new(parts::DATABASE_CLASS);
    let root_id = root.id;
    db.commit("db", vec![Change::Insert(root)]).unwrap();
    for (number, dimension) in parts {
        let (id, ch) = parts::new_part(&db.doc, root_id, number, "").unwrap();
        db.commit("part", vec![ch]).unwrap();
        if let Some(d) = dimension {
            let key = crate::cable::ConduitKind::HoseLine.definition_key();
            let (t, ch) = crate::function_template::add(&db.doc, id, &key).unwrap();
            db.commit("template", vec![ch]).unwrap();
            db.commit(
                "dimension",
                vec![Change::set(
                    t,
                    crate::function_template::CONNECTION_DIMENSION_KEY,
                    Value::Text(d.to_string()),
                )],
            )
            .unwrap();
        }
    }
    db.doc.clone()
}

#[test]
fn a_configured_hose_line_makes_a_project_part_and_gives_its_connections_dimensions() {
    // FLU-048: the type code becomes a part of the project, made from the template.
    // FLU-040: the fittings' dimensions reach the hose line, its part and its connections.
    use crate::hose;
    use crate::trade::Trade;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let c = crate::device_tag::Completion::default();
    fluid_pair(
        &mut s,
        pages[0],
        20.0,
        ["1P1", "1P2"],
        Some(Trade::Hydraulics),
    );
    let key = crate::cable::ConduitKind::HoseLine.definition_key();
    let (line, ch) =
        function::create(&s.doc, pages[0], &key, &[(Block::Device, "H1".into())], &c).unwrap();
    s.commit("hose", ch).unwrap();
    let k = crate::connection::connections(&s.doc).next().unwrap().0.id;
    let ch = crate::unplaced::set_data(
        &s.doc,
        k,
        &[(Block::Device.key(), Some(Value::Text("H1".into())))],
        &s.connections,
    )
    .unwrap();
    s.commit("in the hose", ch).unwrap();

    let mut scheme = hose::Scheme::din_20066();
    for f in &mut scheme.fittings {
        match (f.construction_type.as_str(), f.series.as_str()) {
            ("N", "L") => f.part = "FIT-N-L".into(),
            ("N90", "L") => f.part = "FIT-N90-L".into(),
            _ => {}
        }
    }
    let central = fluid_parts_database(&[
        ("FIT-N-L", Some("M16x1.5")),
        ("FIT-N90-L", Some("G 3/8")),
        ("Fluid-Hose-1", None),
    ]);
    let mut rows = hose::read(&s.doc, &[line], &c);
    let r = &mut rows[0];
    r.pressure = Some(140.0);
    r.pressure_unit = hose::PressureUnit::MPa;
    r.diameter = Some(10.0);
    r.hose_type = "2SN".into();
    r.length = Some(800.0);
    r.manufacturer = "Parker".into();
    (r.left, r.left_series) = ("N".into(), "L".into());
    (r.right, r.right_series) = ("N90".into(), "L".into());
    r.torsion = Some(90.0);
    r.free.insert("Protection".into(), "SG".into());
    let (ch, _) = hose::write_back(&s.doc, Some(&central), &rows, &scheme, &c).unwrap();
    s.commit("configure", ch).unwrap();

    let code = "2SN/10NN90/800/90";
    let part = crate::part_reference::stored(&s.doc, code, "").expect("the project part");
    assert_eq!(part.text(crate::parts::MANUFACTURER_KEY), "Parker");
    assert_eq!(part.text("part.connection_dimension_target"), "G 3/8");
    let named: Vec<String> = crate::part_reference::rows(&s.doc, line)
        .into_iter()
        .map(|r| r.number)
        .collect();
    assert_eq!(named, ["FIT-N-L", "FIT-N90-L", "2SN", code]);
    let k = s.doc.get(k).unwrap();
    assert_eq!(k.text(crate::fluid_check::SOURCE_KEY), "M16x1.5");
    assert_eq!(k.text(crate::fluid_check::TARGET_KEY), "G 3/8");
    // What the part rows and the identification cannot say reads back too.
    let again = hose::read(&s.doc, &[line], &c);
    assert_eq!(again[0], rows[0]);
    // Another fitting: the connection follows.
    rows[0].right = "N".into();
    let (ch, _) = hose::write_back(&s.doc, Some(&central), &rows, &scheme, &c).unwrap();
    s.commit("configure", ch).unwrap();
    let k = crate::connection::connections(&s.doc).next().unwrap().0;
    assert_eq!(k.text(crate::fluid_check::TARGET_KEY), "M16x1.5");
}

#[test]
fn a_pipes_part_gives_the_dimensions_of_both_ends() {
    // FLU-040: the outside diameter of the connection's part, unless a point says otherwise.
    use crate::trade::Trade;
    use crate::units::{Quantity, UnitGroup};
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    s.connections.trade_defaults =
        vec![(Trade::Hydraulics, crate::fluid_line::line_default("pipe"))];
    fluid_pair(
        &mut s,
        pages[0],
        20.0,
        ["1P1", "1P2"],
        Some(Trade::Hydraulics),
    );
    let mut central = fluid_parts_database(&[("PIPE-30x5", None)]);
    let part = crate::parts::find(&central, "PIPE-30x5", "").unwrap().id;
    let diameter = Value::Quantity(Quantity::in_base(UnitGroup::Length, 30.0));
    crate::compress::apply_to(
        &mut central,
        &Change::set(part, crate::fluid_parts::OUTSIDE_DIAMETER_KEY, diameter),
    );
    let ch = crate::part_reference::store_parts(
        &s.doc,
        &central,
        &[("PIPE-30x5".into(), String::new())],
    )
    .unwrap();
    s.commit("store", ch).unwrap();
    let k = crate::connection::connections(&s.doc).next().unwrap().0.id;
    let set = |s: &mut Session, key: &'static str, v: &str| {
        let ch = crate::unplaced::set_data(
            &s.doc,
            k,
            &[(key, Some(Value::Text(v.into())))],
            &s.connections,
        )
        .unwrap();
        s.commit("set", ch).unwrap();
    };
    set(&mut s, crate::connection_data::PART_NUMBER_KEY, "PIPE-30x5");
    let ends = |s: &Session| {
        let k = s.doc.get(k).unwrap();
        [
            k.text(crate::fluid_check::SOURCE_KEY).to_string(),
            k.text(crate::fluid_check::TARGET_KEY).to_string(),
        ]
    };
    assert_eq!(ends(&s), ["30 mm", "30 mm"]);
    set(&mut s, crate::fluid_check::TARGET_KEY, "G 1");
    assert_eq!(ends(&s), ["30 mm", "G 1"]);
}

#[test]
fn a_type_part_gives_a_conduit_its_technical_data() {
    // FLU-033: the part chosen for the type replaces what the conduit had; a single line has
    // no number of tubes.
    use crate::cable;
    use crate::units::{Quantity, UnitGroup};
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let c = crate::device_tag::Completion::default();
    let (w, ch) =
        cable::new_line(&s.doc, pages[0], pt(0.0, 100.0), pt(50.0, 100.0), false, &c).unwrap();
    s.commit("conduit", ch).unwrap();
    let set = |k: &'static str, v: &str| Change::set(w, k, Value::Text(v.into()));
    s.commit(
        "old",
        vec![
            set(cable::TYPE_KEY, "Old"),
            set(cable::CONNECTIONS_KEY, "3"),
            set(crate::fluid_check::SOURCE_KEY, "G 1"),
        ],
    )
    .unwrap();
    let mut central = fluid_parts_database(&[("HOSE-12", None)]);
    let part = crate::parts::find(&central, "HOSE-12", "").unwrap().id;
    let diameter = Value::Quantity(Quantity::in_base(UnitGroup::Length, 12.0));
    for ch in [
        Change::set(part, "part.type_number", Value::Text("2SN-12".into())),
        Change::set(part, "part.connection_cross_section_diameter", diameter),
        Change::set(
            part,
            crate::fluid_parts::PART_ENDS[0].0,
            Value::Text("M22x1.5".into()),
        ),
    ] {
        crate::compress::apply_to(&mut central, &ch);
    }
    let part = crate::parts::find(&central, "HOSE-12", "").unwrap();
    let ch = crate::fluid_parts::conduit_data(&central, s.doc.get(w).unwrap(), part);
    s.commit("type", ch).unwrap();
    let o = s.doc.get(w).unwrap();
    assert_eq!(o.text(cable::TYPE_KEY), "2SN-12");
    assert!(o.get(cable::CONNECTIONS_KEY).is_none());
    assert_eq!(o.text(cable::CROSS_SECTION_KEY), "12");
    assert_eq!(o.text(crate::fluid_check::SOURCE_KEY), "M22x1.5");
}

#[test]
fn the_subtrades_offered_are_those_of_the_trade() {
    // FLU-016: from the project's functions and parts.
    use crate::trade::{self, Trade};
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    let [a, b] = fluid_pair(&mut s, pages[0], 20.0, ["1C1", "1C2"], Some(Trade::Cooling));
    use crate::value::{Lang, MlText};
    let en = Lang::new("en");
    let set = |id, v: &str| {
        let text = MlText::single(en.clone(), v.to_string());
        Change::set(id, trade::SUBTRADE_KEY, Value::MlText(text))
    };
    s.commit("sub", vec![set(a, "Water cooling"), set(b, "Oil cooling")])
        .unwrap();
    assert_eq!(
        trade::subtrades(&s.doc, Trade::Cooling, &en),
        ["Oil cooling", "Water cooling"]
    );
    // FLU-040: two of one device are reported.
    let same = Change::set(b, Block::Device.key(), Value::Text("1C1".into()));
    s.commit("one device", vec![same]).unwrap();
    let c = crate::device_tag::Completion::default();
    assert_eq!(crate::fluid_check::mixed_devices(&s.doc, &c).len(), 1);
    assert!(trade::subtrades(&s.doc, Trade::Hydraulics, &en).is_empty());
}
