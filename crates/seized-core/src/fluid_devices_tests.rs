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
        assert!(p.text(crate::connection::DEFINITION_KEY).ends_with("/tube"));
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
    use crate::filter::{Criterion, Filter, Operator, Row};
    use crate::form::Form;
    use crate::report::{RecordSettings, ReportSettings};
    use crate::report_connections::CONNECTION_LIST;
    use crate::trade::Trade;
    let (mut s, pages) = project(&[PageType::FluidSchematic]);
    s.connections.fluid_definitions = vec![
        (Trade::Hydraulics, crate::fluid_line::definition_key("pipe")),
        (Trade::Pneumatics, crate::fluid_line::definition_key("tube")),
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
    let key = crate::connection::DEFINITION_KEY;
    let scheme = ReportSettings {
        filter: Some(Filter {
            rows: vec![
                Row::Criterion(Criterion::new(key, Operator::Equal, "*/pipe")),
                Row::Or,
                Row::Criterion(Criterion::new(key, Operator::Equal, "*/tube")),
            ],
        }),
        sorting: vec![crate::trade::KEY.into()],
        ..Default::default()
    };
    let trades: Vec<Trade> = crate::report::apply_settings(all, &scheme, &fmt)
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
        r.hose_type = scheme.hose_types(140.0, 10.0)[0].hose_type.clone();
        r.length = hose::parse_length("800", &scheme);
        r.manufacturer = "MFR1".into();
        r.date = Some((2016, 8));
        r.left = "N".into();
        r.right = "N90".into();
        r.torsion = Some(90.0);
    }
    let (ch, missed) = hose::write_back(&s.doc, &rows, &scheme, &c).unwrap();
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
