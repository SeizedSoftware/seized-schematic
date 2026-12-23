//! Pipings on P&I pages through the program (PRE-042, PRE-046…052, PRE-058; ADR-0114).

use crate::actions::tests::{Checked, test_state};
use crate::state::AppState;
use crate::tools::Tool;
use seized_core::command::Change;
use seized_core::connection;
use seized_core::object::ObjectId;
use seized_core::piping;
use seized_core::segments::Basic;
use seized_core::symbol::VariantName;
use seized_core::value::Value;
use seized_geom::{Point, Shape, pt};

#[test]
fn a_piping_planning_object_placed_on_a_line_and_its_route_edited() {
    // PRE-046 and PRE-047 through the tools: the point takes the object's class and
    // substance; a line clicked during route editing leaves the highlight.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    s.create_project(tmp.path(), "P").unwrap();
    let page = s
        .create_page(
            "1",
            seized_core::PageType::ProcessInstrumentation,
            "",
            "",
            "",
        )
        .unwrap();
    for y in [190.0, 150.0, 110.0] {
        s.place_symbol(
            page,
            Point::new(40.0, y),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
    }
    s.update_connections(true).unwrap();
    let doc = &s.session().unwrap().doc;
    // The middle coil passes the piping on.
    let middle = doc
        .of_class(seized_core::function::CLASS)
        .find(|f| {
            seized_core::component::insertion_point(f).is_some_and(|p| (p.y - 150.0).abs() < 1.0)
        })
        .unwrap()
        .id;
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit(
            "pass",
            vec![seized_core::command::Change::set(
                middle,
                seized_core::function::Flag::NetConnecting.key(),
                seized_core::value::Value::Bool(true),
            )],
        )
        .unwrap();
    let area = s
        .create_segment(&crate::segment_nav_ui::NewSegment {
            parent: None,
            definition: Basic::StructureSegment.builtin_name(),
            designation: "A1".into(),
        })
        .unwrap();
    let po = s
        .create_segment(&crate::segment_nav_ui::NewSegment {
            parent: Some(area),
            definition: Basic::PipingPlanningObject.builtin_name(),
            designation: "P1".into(),
        })
        .unwrap();
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit(
            "data",
            vec![
                seized_core::command::Change::set(
                    po,
                    piping::PIPE_CLASS_KEY,
                    seized_core::value::Value::Text("PN16".into()),
                ),
                seized_core::command::Change::set(
                    po,
                    piping::SUBSTANCE_KEY,
                    seized_core::value::Value::Text("Water".into()),
                ),
            ],
        )
        .unwrap();
    let doc = &s.session().unwrap().doc;
    let mut lines: Vec<Point> = connection::page_lines(doc, page)
        .into_iter()
        .map(|(a, b)| Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
        .collect();
    lines.sort_by(|a, b| b.y.total_cmp(&a.y));
    s.start_tool(Tool::PlacePipingPoint { object: Some(po) });
    s.place_piping_point(page, lines[0], 2.0, Some(po)).unwrap();
    let pdp = s.selected_piping_point().unwrap();
    let doc = &s.session().unwrap().doc;
    let o = doc.get(pdp).unwrap();
    assert_eq!(o.text(piping::PIPE_CLASS_KEY), "PN16");
    assert_eq!(o.text(piping::SUBSTANCE_KEY), "Water");
    // Route editing: both lines highlighted, then the lower one taken out.
    s.start_piping_route(pdp).unwrap();
    let (shown, _) = s.tracking_preview(page, seized_core::color::Background::White);
    let before = shown.len();
    assert!(before >= 2, "{before}");
    // Edit piping route brings its page to the front; the tool then takes the clicks.
    s.edit_piping_route(page, lines[1], 2.0, pdp).unwrap();
    let (shown, _) = s.tracking_preview(page, seized_core::color::Background::White);
    assert!(
        shown.len() < before,
        "the removed line is no longer highlighted"
    );
}

#[test]
fn a_pump_placed_on_a_pid_line_faces_the_flow_and_a_piping_is_deleted() {
    // PRE-049 through placement: a pump's symbol on a left-to-right line takes the
    // variant with its inlet left. PRE-058: deleting a piping in the navigator.
    let tmp = tempfile::tempdir().unwrap();
    let mut s = test_state(tmp.path());
    s.create_project(tmp.path(), "P").unwrap();
    let page = s
        .create_page(
            "1",
            seized_core::PageType::ProcessInstrumentation,
            "",
            "",
            "",
        )
        .unwrap();
    let lib = seized_core::function_definitions::library();
    let pump_key = lib
        .definitions
        .iter()
        .find(|d| {
            d.key.starts_with("process_engineering/")
                && d.key.split('/').nth(2) == Some("pump")
                && !d.general
                && d.key.contains("2_connection_points")
        })
        .unwrap()
        .key
        .clone();
    let y = 100.0;
    let source = s
        .place_symbol(page, Point::new(40.0, y), "IEC_Symbol", 1, VariantName::D)
        .unwrap();
    s.place_symbol(page, Point::new(80.0, y), "IEC_Symbol", 1, VariantName::B)
        .unwrap();
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit_system(
            "pump",
            vec![Change::set(
                source,
                seized_core::function::DEFINITION_KEY,
                Value::Text(pump_key.clone()),
            )],
        )
        .unwrap();
    s.update_connections(true).unwrap();
    let doc = &s.session().unwrap().doc;
    let mut pump = (*seized_core::component::symbol(doc, "IEC_Symbol", 1).unwrap()).clone();
    pump.function = Some(pump_key);
    let v = s.variants_on_line(page, Point::new(60.0, y), &pump, None)[0];
    let points = &pump.variants[&v].points;
    assert!(points[1].at.x < points[0].at.x, "inlet left in {v:?}");
    // A coil fits the line both ways: over it, the upright one turns, and Tab turns it on.
    let start = VariantName::A;
    s.start_placing("IEC_Symbol".into(), 1, start, Vec::new())
        .unwrap();
    let held = |s: &AppState| match &s.tools.active {
        Tool::PlaceSymbol { variant, .. } => *variant,
        t => panic!("{t:?}"),
    };
    s.align_to_line(page, Point::new(60.0, 150.0), false);
    assert_eq!((held(&s), s.fits_a_line()), (start, false));
    s.align_to_line(page, Point::new(60.0, y), false);
    let first = held(&s);
    assert!(first != start && s.fits_a_line());
    s.align_to_line(page, Point::new(60.0, y), true);
    assert_ne!(held(&s), first);
    // PRE-052: Backspace offers the symbols of its function category.
    let d = s.other_symbols_dialog().unwrap();
    let offered = crate::symbol_select_ui::offered(&s, &d);
    assert!(offered.contains(&("IEC_Symbol".into(), 1)));
    let all = crate::symbol_select_ui::offered(&s, &Default::default());
    assert!(offered.len() < all.len());
    // A piping, then deleted from the navigator.
    s.place_piping_point(page, Point::new(60.0, y), 2.0, None)
        .unwrap();
    let pdp = s.selected_piping_point().unwrap();
    s.project
        .as_mut()
        .unwrap()
        .session
        .commit(
            "name",
            vec![Change::set(pdp, piping::NAME_KEY, Value::Text("L1".into()))],
        )
        .unwrap();
    s.delete_piping_points(&[pdp]).unwrap();
    assert!(s.session().unwrap().doc.get(pdp).is_none());
}

/// A P&I page of four components: a line at 100 from left to right and one at 60 below it.
fn two_lines(dir: &std::path::Path) -> (Checked, ObjectId) {
    let mut s = test_state(dir);
    s.create_project(dir, "P").unwrap();
    let kind = seized_core::PageType::ProcessInstrumentation;
    let page = s.create_page("1", kind, "", "", "").unwrap();
    s.open_page(page);
    for y in [100.0, 60.0] {
        for (x, v) in [(40.0, VariantName::D), (120.0, VariantName::B)] {
            s.place_symbol(page, pt(x, y), "IEC_Symbol", 1, v).unwrap();
        }
    }
    s.update_connections(true).unwrap();
    (s, page)
}

fn points(s: &AppState) -> Vec<ObjectId> {
    let doc = &s.session().unwrap().doc;
    doc.of_class(piping::CLASS).map(|o| o.id).collect()
}

#[test]
fn a_drag_across_lines_defines_both_pipings_and_their_properties_follow() {
    // PRE-046: holding the mouse button while crossing lines places a point on each; the
    // properties of one take a diameter with its unit; Place continues its piping.
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, page) = two_lines(tmp.path());
    s.start_tool(Tool::PlacePipingPoint { object: None });
    assert!(s.drags_piping_points());
    s.place_piping_points_across(page, pt(80.0, 110.0), pt(80.0, 50.0))
        .unwrap();
    let placed = points(&s);
    assert_eq!(placed.len(), 2);
    assert!(s.dialog.is_none());
    s.start_tool(Tool::PlacePipingPoint { object: None });
    let first = placed[0];
    s.open_piping_point(first);
    let Some(crate::state::Dialog::PipingPoint(mut d)) = s.dialog.take() else {
        panic!("the properties");
    };
    assert_eq!(d.unit, seized_core::connection_data::CrossSectionUnit::Mm);
    d.name = "L1".into();
    d.substance = "Water".into();
    d.substance_state = "hot".into();
    d.diameter = "50".into();
    s.apply_piping_point(&d).unwrap();
    let doc = &s.session().unwrap().doc;
    assert_eq!(piping::states_of(doc, "Water"), ["hot"]);
    let named: Vec<_> = connection::connections(doc)
        .filter(|c| c.0.text(piping::NAME_KEY) == "L1")
        .collect();
    assert_eq!(named.len(), 1);
    let size = seized_core::connection_data::CROSS_SECTION_KEY;
    assert_eq!(named[0].0.text(size), "50");
    let line = connection::page_courses(doc, page)
        .into_iter()
        .find(|(c, _)| c.text(piping::NAME_KEY).is_empty())
        .unwrap()
        .1[0];
    let at = Point::new(line.0.x + 10.0_f64.copysign(line.1.x - line.0.x), line.0.y);
    s.place_piping_point(page, at, 2.0, Some(first)).unwrap();
    let doc = &s.session().unwrap().doc;
    let l1 = |id: &&ObjectId| doc.get(**id).unwrap().text(piping::NAME_KEY) == "L1";
    assert_eq!(points(&s).iter().filter(l1).count(), 2);
}

#[test]
fn arrows_gaps_interruptions_and_junctions_are_drawn_on_lines() {
    // PRE-042, PRE-050, PRE-051 through their commands and clicks.
    use seized_core::connection_symbol as cs;
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, page) = two_lines(tmp.path());
    let actions = crate::actions::build_registry();
    let run = |s: &mut AppState, id: &str| {
        actions
            .execute(s, id, &mut seized_core::action::ActionContext::new())
            .unwrap();
    };
    let kinds = |s: &AppState, kind: cs::Kind| {
        let doc = &s.session().unwrap().doc;
        doc.children(page)
            .filter(|o| cs::kind_of(doc, o) == Some(kind))
            .map(|o| o.id)
            .collect::<Vec<_>>()
    };
    let click = |s: &mut AppState, x: f64, y: f64| s.connection_symbol_pick(page, pt(x, y), 1.0);
    run(&mut s, "insert.direction_arrow");
    assert!(click(&mut s, 80.0, 80.0).unwrap().is_err(), "beside a line");
    click(&mut s, 80.0, 100.0).unwrap().unwrap();
    assert_eq!(kinds(&s, cs::Kind::DirectionArrow).len(), 1);
    let connections = |s: &AppState| connection::connections(&s.session().unwrap().doc).count();
    let before = connections(&s);
    run(&mut s, "insert.piping_interruption");
    click(&mut s, 60.0, 60.0).unwrap().unwrap();
    assert!(kinds(&s, cs::Kind::Interruption).is_empty());
    click(&mut s, 70.0, 60.0).unwrap().unwrap();
    assert_eq!(kinds(&s, cs::Kind::Interruption).len(), 1);
    assert_eq!(s.tools.active, Tool::InterruptPiping { first: None });
    s.update_connections(true).unwrap();
    assert_eq!(connections(&s), before, "the connection stays");
    run(&mut s, "insert.junction_gap");
    assert!(click(&mut s, 80.0, 100.0).unwrap().is_err(), "no crossing");
    run(&mut s, "insert.piping_junction");
    click(&mut s, 90.0, 60.0).unwrap().unwrap();
    let junction = kinds(&s, cs::Kind::PipingJunction)[0];
    let mut d = s.junction_dialog(junction).unwrap();
    d.separate = true;
    d.choice.variant = VariantName::B;
    s.apply_junction_dialog(&d).unwrap();
    let doc = &s.session().unwrap().doc;
    let o = doc.get(junction).unwrap();
    assert_eq!(o.get(piping::SEPARATE_KEY), Some(&Value::Bool(true)));
    assert!(s.junction_dialog(junction).unwrap().separate);
}

#[test]
fn a_flange_follows_the_container_it_is_moved_into() {
    // PRE-052: a container drawn as a box of any size; a connection point moved into it, or
    // left behind by it, changes its container.
    use seized_core::graphics::GEOMETRY_KEY;
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, page) = two_lines(tmp.path());
    let rect = Shape::rect(pt(200.0, 50.0), pt(260.0, 150.0));
    s.insert_box(page, crate::tools::BoxKind::Container, rect)
        .unwrap();
    s.dialog = None;
    let doc = &s.session().unwrap().doc;
    let container = doc
        .of_class(seized_core::function::CLASS)
        .find(|o| piping::is_container(o))
        .unwrap()
        .id;
    let coil = doc
        .of_class(seized_core::function::CLASS)
        .find(|o| !piping::is_container(o))
        .unwrap()
        .id;
    let flange = "process_engineering/container/container_connection_point/container_connection_point/container_connection_point";
    let key = seized_core::function::DEFINITION_KEY;
    let session = &mut s.project.as_mut().unwrap().session;
    let change = Change::set(coil, key, Value::Text(flange.into()));
    session.commit_system("flange", vec![change]).unwrap();
    let to = |s: &mut AppState, x: f64| {
        let v = Value::Shape(Shape::Point { at: pt(x, 100.0) });
        s.commit_on_page(
            page,
            "move".into(),
            vec![Change::set(coil, GEOMETRY_KEY, v)],
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        doc.get(coil)
            .unwrap()
            .text(piping::CONTAINER_KEY)
            .to_string()
    };
    assert_eq!(to(&mut s, 230.0), container.to_string());
    assert_eq!(to(&mut s, 40.0), "");
}

#[test]
fn a_page_shows_flow_gaps_and_segment_colours() {
    // PRE-042, PRE-051, PRE-055 on the drawn page: arrows by the setting, an interrupted
    // line without its middle, the colour of the piping's segment, and with its layer off
    // the components gone but not the line.
    use seized_core::segment_graphics as sg;
    let tmp = tempfile::tempdir().unwrap();
    let (mut s, page) = two_lines(tmp.path());
    let area = s
        .create_segment(&crate::segment_nav_ui::NewSegment {
            parent: None,
            definition: Basic::StructureSegment.builtin_name(),
            designation: "A1".into(),
        })
        .unwrap();
    let seg = s
        .create_segment(&crate::segment_nav_ui::NewSegment {
            parent: Some(area),
            definition: Basic::PipingPlanningObject.builtin_name(),
            designation: "P1".into(),
        })
        .unwrap();
    s.segment_system_step(
        "colour",
        vec![Change::set(seg, sg::COLOR_KEY, Value::Int(3))],
    )
    .unwrap();
    s.start_tool(Tool::PlacePipingPoint { object: Some(seg) });
    s.place_piping_point(page, pt(80.0, 100.0), 2.0, Some(seg))
        .unwrap();
    let line_items = |s: &AppState| {
        let content = s.page_content(page).unwrap();
        let mut out = Vec::new();
        for it in &content.connections {
            if let Shape::Line { a, b } = it.shape {
                out.push((a, b, it.format.color));
            }
        }
        out
    };
    let length = |s: &AppState, y: f64| {
        line_items(s)
            .iter()
            .filter(|(a, b, _)| (a.y - y).abs() < 0.1 && (b.y - y).abs() < 0.1)
            .map(|(a, b, _)| a.distance(*b))
            .sum::<f64>()
    };
    let colour = |s: &AppState, y: f64| {
        let lines = line_items(s);
        lines
            .iter()
            .find(|(a, ..)| (a.y - y).abs() < 0.1)
            .unwrap()
            .2
    };
    assert_eq!(colour(&s, 100.0), 3);
    assert_ne!(colour(&s, 60.0), 3);
    let whole = length(&s, 100.0);
    s.start_tool(Tool::InterruptPiping { first: None });
    for x in [70.0, 80.0] {
        s.connection_symbol_pick(page, pt(x, 100.0), 1.0)
            .unwrap()
            .unwrap();
    }
    assert!((whole - length(&s, 100.0) - 10.0).abs() < 1e-6);
    let filled = |s: &AppState| {
        let content = s.page_content(page).unwrap();
        content
            .connections
            .iter()
            .filter(|it| matches!(it.shape, Shape::Polyline { closed: true, .. }))
            .count()
    };
    assert_eq!(filled(&s), 0);
    s.set_setting(
        seized_core::piping_drawing::ARROWS_SETTING,
        Value::Bool(true),
    )
    .unwrap();
    assert_eq!(filled(&s), 1, "at the end of the one line with a flow");

    // Without the piping-oriented logic the arrows go and their settings are locked.
    s.set_setting(piping::LOGIC_SETTING, Value::Bool(false))
        .unwrap();
    assert_eq!(filled(&s), 0);
    let arrows = seized_core::piping_drawing::ARROWS_SETTING;
    assert_eq!(s.settings.forced(arrows), Some(Value::Bool(false)));

    // PRE-055: a layer that is switched off takes the components, not the line.
    use seized_core::layers;
    let mut layer = seized_core::object::Object::new(layers::CLASS);
    layer.parent = Some(s.project.as_ref().unwrap().root);
    layer
        .props
        .insert_raw(layers::ID_KEY, 0, Value::Int(layers::DIMENSIONS));
    layer
        .props
        .insert_raw(layers::VISIBLE_KEY, 0, Value::Bool(false));
    let symbols = |s: &AppState, y: f64| {
        let content = s.page_content(page).unwrap();
        let doc = &s.session().unwrap().doc;
        content
            .items
            .iter()
            .filter(|it| {
                doc.get(it.id).is_some_and(|o| {
                    seized_core::component::insertion_point(o)
                        .is_some_and(|p| (p.y - y).abs() < 0.1 && (p.x - 80.0).abs() > 1.0)
                })
            })
            .count()
    };
    assert!(symbols(&s, 100.0) > 0);
    s.segment_system_step(
        "layer",
        vec![
            Change::Insert(layer),
            Change::set(seg, sg::LAYER_COLOR_KEY, Value::Int(layers::DIMENSIONS)),
        ],
    )
    .unwrap();
    assert_eq!(symbols(&s, 100.0), 0);
    assert!(symbols(&s, 60.0) > 0);
    assert!(length(&s, 100.0) > 1.0);
}
