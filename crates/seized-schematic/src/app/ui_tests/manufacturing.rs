//! Manufacturing (T14.13), through the running application's frame loop.

use super::*;
use crate::tools3d_ui::Command;
use seized_core::command::Change;
use seized_core::copper as cu;
use seized_core::copper_rail::{Rail, Style};
use seized_core::drilling::DrillType;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::outline::PointKind;
use seized_core::outline_page as op;
use seized_geom::{
    pt,
    view3d::{Vec3, v3},
};

#[test]
fn an_outline_is_drawn_with_the_mouse_and_given_its_points() {
    // MD-054…056 (ADR-0250): the dialog, a rectangle by two clicks, a pair of definition
    // points, their dialog and the check, on the page the editor opens.
    let tmp = tempfile::tempdir().unwrap();
    let mut h = harness(tmp.path());
    let s = &mut h.state_mut().state;
    s.create_project(tmp.path(), "P").unwrap();
    s.macros_dir = tmp.path().join("macros");
    h.run_steps(8);
    h.state_mut()
        .run("master.new_outline", &mut ActionContext::new());
    h.run_steps(8);
    h.get_by_role_and_label(Role::TextInput, "Name").focus();
    h.run_steps(8);
    h.input_mut()
        .events
        .push(egui::Event::Text("Profile".into()));
    h.run_steps(8);
    h.get_by_role_and_label(Role::Button, "OK").click();
    h.run_steps(8);
    let (page, header) = h
        .state()
        .state
        .current_outline()
        .expect("the editor's page");
    let off = header.offset;
    let at = |x: f64, y: f64| {
        let p = off + pt(x, y);
        (p.x as f32, p.y as f32)
    };
    let click = |h: &mut Checked, x: f64, y: f64| {
        let (x, y) = at(x, y);
        click_page_with(h, x, y, egui::Modifiers::NONE);
        h.run_steps(8);
    };
    h.state_mut()
        .run("draw.rectangle", &mut ActionContext::new());
    h.run_steps(8);
    click(&mut h, 0.0, 0.0);
    click(&mut h, 100.0, 48.0);
    h.state_mut()
        .run("insert.outline_mounting_surface", &mut ActionContext::new());
    h.run_steps(8);
    // Clockwise along the top.
    click(&mut h, 12.0, 48.0);
    click(&mut h, 88.0, 48.0);
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    let s = &h.state().state;
    let o = op::outline_of(&s.session().unwrap().doc, page).unwrap();
    assert_eq!(o.elements.len(), 1);
    assert_eq!(o.points.len(), 2);
    assert!(
        o.points
            .iter()
            .all(|p| p.kind == PointKind::MountingSurface)
    );
    assert!(seized_core::outline::check(&o).is_empty());
    // A double-click on a point opens its dialog.
    let (x, y) = at(12.0, 48.0);
    double_click_page_at(&mut h, x, y);
    h.run_steps(8);
    h.get_by_role_and_label(Role::SpinButton, "Subcounter");
    h.key_press(egui::Key::Escape);
    h.run_steps(8);
    // Closing reads the project's settings again, the macros folder with them.
    let macros = h.state().state.macros_dir.clone();
    h.state_mut()
        .run("master.close_outline_editor", &mut ActionContext::new());
    h.run_steps(8);
    let files = seized_store::outline_file::list(&macros);
    assert_eq!(files.len(), 1);
    assert!(files[0].ends_with("Profile.sscho2"));
}

#[test]
fn a_double_click_on_a_cut_out_opens_it_and_beside_it_the_panel() {
    // P3D-019: the cut-out under the mouse while the drilling view draws it.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, surface) = view3d_mouse::with_panel(tmp.path());
    let s = &mut h.state_mut().state;
    let c = &mut s.cutout_ui.cutout;
    c.kind = DrillType::Rectangle;
    c.dimensions = [80.0, 40.0, 0.0];
    let id = s.place_cutouts(surface, (200.0, 200.0), false).unwrap()[0];
    let mut opens = |drilling_view: bool, x: f64| {
        h.state_mut().state.view3d.drilling_view = drilling_view;
        h.run_steps(4);
        let on = {
            let doc = view3d_mouse::doc(&h);
            let surface = doc.get(surface).unwrap();
            seized_core::logic3d::world(doc, surface).apply(v3(x, 200.0, 0.0))
        };
        let at = view3d_mouse::point(&mut h, on);
        double_click_at(&mut h, at);
        h.run_steps(4);
        match h.state_mut().state.dialog.take() {
            Some(crate::state::Dialog::Area(d)) => Some(d.id),
            _ => None,
        }
    };
    assert_eq!(opens(true, 235.0), Some(id));
    assert_eq!(opens(true, 245.0), None, "beside it");
    assert_eq!(opens(false, 235.0), None, "not drawn");
}

/// An L of copper, 300 and 200 mm long, ready to be placed.
fn copper_in_hand(h: &mut Checked) {
    use crate::copper_commands3d_ui::{Copper, Ready};
    let path = [(0.0, 0.0), (300.0, 0.0), (300.0, 200.0)];
    let s = &mut h.state_mut().state;
    s.tools3d.copper.ready = Some(Ready {
        rail: Rail::in_plane(&path, Style::Edgewise, 40.0, (30.0, 5.0), 2000.0),
        part: "CU".into(),
        prefabricated: false,
    });
    s.start_tool3d(Command::Copper(Copper::Place)).unwrap();
    h.run_steps(4);
}

fn copper_of(h: &Checked, id: ObjectId) -> Rail {
    cu::rail(view3d_mouse::doc(h).get(id).unwrap()).unwrap()
}

/// Point `p` of rail `id` in the scene.
fn on_copper(h: &Checked, id: ObjectId, p: Vec3) -> Vec3 {
    let doc = view3d_mouse::doc(h);
    seized_core::placement3d::world(doc, doc.get(id).unwrap()).apply(p)
}

fn copper_command(h: &mut Checked, c: crate::copper_commands3d_ui::Copper) {
    let s = &mut h.state_mut().state;
    s.start_tool3d(Command::Copper(c)).unwrap();
    h.run_steps(4);
}

/// Types `text` for the running step.
fn type_value(h: &mut Checked, text: &str) {
    for c in text.chars() {
        h.input_mut().events.push(egui::Event::Text(c.into()));
        h.run_steps(2);
    }
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
}

#[test]
fn busbars_are_placed_in_bundles_and_picked_as_a_bundle_or_alone() {
    // MFG-024, MFG-025: placed with the mouse, N for a new bundle; a click takes the bundle,
    // Shift and a click one busbar.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, surface) = view3d_mouse::with_panel(tmp.path());
    copper_in_hand(&mut h);
    view3d_mouse::click_on(&mut h, surface, (50.0, 50.0));
    let first = h.state().state.selection3d[0];
    view3d_mouse::click_on(&mut h, surface, (50.0, 300.0));
    let second = h.state().state.selection3d[0];
    // GED-050: the bundle the next one joins is outlined in the user's colour.
    let s = &mut h.state_mut().state;
    s.set_setting(
        seized_core::view3d_settings::ACTIVE_BUNDLE_COLOR_SETTING,
        seized_core::value::Value::Text("#0a0b0c".into()),
    )
    .unwrap();
    let outlined = |h: &mut Checked| {
        let at = view3d_mouse::on(h, surface, (400.0, 60.0));
        view3d_mouse::point(h, at);
        let own = egui::Color32::from_rgb(10, 11, 12);
        let marks = &h.state().state.view3d.overlay;
        marks
            .iter()
            .any(|m| matches!(m, crate::viewport3d::Mark3d::Line { color, .. } if *color == own))
    };
    assert!(outlined(&mut h));
    h.key_press(egui::Key::N);
    h.run_steps(4);
    assert!(!outlined(&mut h), "a new bundle has no busbars yet");
    view3d_mouse::click_on(&mut h, surface, (400.0, 50.0));
    let third = h.state().state.selection3d[0];
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    assert!(h.state().state.tools3d.running.is_none());
    let bundle = |h: &Checked, id| cu::bundle_of(view3d_mouse::doc(h).get(id).unwrap()).unwrap();
    assert_eq!(bundle(&h, first), bundle(&h, second));
    assert_ne!(bundle(&h, first), bundle(&h, third));
    let at = on_copper(&h, first, v3(100.0, 0.0, 5.0));
    view3d_mouse::click(&mut h, at);
    let mut selected = h.state().state.selection3d.clone();
    selected.sort();
    let mut both = vec![first, second];
    both.sort();
    assert_eq!(selected, both);
    view3d_mouse::click_with(&mut h, at, egui::Modifiers::SHIFT);
    assert_eq!(h.state().state.selection3d, vec![first]);
    // The bundle goes when its last busbar does.
    h.state_mut().state.selection3d = vec![third];
    let gone = bundle(&h, third);
    h.state_mut().state.delete_selected_3d().unwrap();
    assert!(view3d_mouse::doc(&h).get(gone).is_none());
}

#[test]
fn a_busbar_is_lengthened_turned_and_bent_with_the_mouse() {
    // MFG-026: grips at ends and bends, places picked or typed.
    use crate::copper_commands3d_ui::Copper;
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, surface) = view3d_mouse::with_panel(tmp.path());
    copper_in_hand(&mut h);
    view3d_mouse::click_on(&mut h, surface, (50.0, 150.0));
    let id = h.state().state.selection3d[0];
    h.key_press(egui::Key::Escape);
    h.run_steps(4);
    let middle = copper_of(&h, id).legs()[0].from;
    let end = copper_of(&h, id).legs()[1].to();
    copper_command(&mut h, Copper::Length);
    let at = on_copper(&h, id, end);
    view3d_mouse::click(&mut h, at);
    type_value(&mut h, "50");
    let legs = copper_of(&h, id).legs();
    assert!((legs[1].length - 250.0).abs() < 1e-6, "{legs:?}");
    // Its bend straightened to 60 degrees.
    copper_command(&mut h, Copper::Angle);
    let corner = copper_of(&h, id).legs()[1].from;
    let at = on_copper(&h, id, corner);
    view3d_mouse::click(&mut h, at);
    type_value(&mut h, "60");
    let bend = copper_of(&h, id).bends()[0];
    assert!((bend.angle.abs() - 60.0).abs() < 1e-6, "{bend:?}");
    // The first leg is bent away from its wide side, its start staying.
    copper_command(&mut h, Copper::NewPosition);
    let at = on_copper(&h, id, middle);
    view3d_mouse::click(&mut h, at);
    let rail = copper_of(&h, id);
    let leg = rail.legs()[0];
    let top = leg.from + leg.dir * 100.0 + leg.front * (rail.thickness / 2.0);
    let at = on_copper(&h, id, top);
    view3d_mouse::click(&mut h, at);
    let bends = copper_of(&h, id).bends();
    assert_eq!(bends.len(), 2, "{}", h.state().state.status);
    assert_eq!(bends[0].style, Style::Flat);
    assert_eq!(bends[1].style, Style::Edgewise);
}

/// `bytes` with the ids of objects, new in every run, numbered in the order they come,
/// and without the version of the program and the moment of writing.
fn comparable(bytes: &[u8]) -> Vec<u8> {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return bytes.to_vec();
    };
    // Git keeps text files with the line ends of the system.
    let text = text.replace("\r\n", "\n");
    let text = text.replace(env!("CARGO_PKG_VERSION"), "VERSION");
    let mut lines = text.split_inclusive('\n');
    let mut text = String::new();
    while let Some(line) = lines.next() {
        // A time in the header of a DXF: its name, its group code, its value.
        if line.starts_with("$TD") {
            lines.nth(1);
        } else if !line.contains("<LastWritingDateTime>") {
            text.push_str(line);
        }
    }
    let is_id = |t: &str| {
        let dashes = [8, 13, 18, 23];
        t.char_indices().all(|(k, c)| {
            if dashes.contains(&k) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        })
    };
    let mut ids: Vec<&str> = Vec::new();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while at < text.len() {
        match text.get(at..at + 36).filter(|t| is_id(t)) {
            Some(id) => {
                let known = ids.iter().position(|i| *i == id);
                let n = known.unwrap_or_else(|| {
                    ids.push(id);
                    ids.len() - 1
                });
                out.push_str(&format!("id-{}", n + 1));
                at += 36;
            }
            None => {
                let c = text[at..].chars().next().unwrap();
                out.push(c);
                at += c.len_utf8();
            }
        }
    }
    out.into_bytes()
}

/// Cut-outs of every kind on the panel, a bent busbar with a hole and a pipe.
fn something_to_make(s: &mut AppState) {
    use seized_core::bending as bd;
    use seized_core::drilling::{self as dr, Cutout, Subtype};
    use seized_core::free_route3d as fr;
    let space = s.view3d.layout_space.unwrap();
    let doc = &s.session().unwrap().doc;
    let surfaces = crate::devices3d_ui::surfaces(doc, space);
    let panel = surfaces.iter().find(|(_, label)| label.contains("MP1"));
    let panel = panel.unwrap().0;
    let hole = |kind, at, dimensions| Cutout {
        kind,
        subtype: Subtype::Square,
        at,
        angle: 0.0,
        dimensions,
        outline: String::new(),
        always: false,
    };
    let kinds = DrillType::ALL.iter().copied();
    let mut changes: Vec<Change> = kinds
        .filter(|kind| *kind != DrillType::Outline)
        .zip(0..)
        .map(|(kind, n)| {
            let at = (100.0 + 60.0 * f64::from(n), 100.0);
            let c = hole(kind, at, [30.0, 20.0, 5.0]);
            Change::Insert(dr::insert(doc, doc.get(panel).unwrap(), &c).unwrap())
        })
        .collect();
    let mut pipe = seized_core::object::Object::new(fr::RUN_CLASS);
    pipe.parent = Some(space);
    let run = fr::Run::new(vec![
        v3(0.0, 0.0, 500.0),
        v3(200.0, 0.0, 500.0),
        v3(200.0, 0.0, 900.0),
    ]);
    let set = run.set(pipe.id);
    changes.push(Change::Insert(pipe));
    changes.extend(set);
    s.commit_3d("to make", changes).unwrap();
    let mut table = bd::Table::new(5.0);
    table.add_radius(10.0).unwrap();
    table.add_angle(90.0).unwrap();
    table.set(90.0, 10.0, -1.5).unwrap();
    let tables = bd::Tables {
        tables: vec![table],
    };
    s.save_bending_tables(&tables).unwrap();
    // Below the lowest wire duct, where nothing stands.
    let path = [(0.0, 0.0), (200.0, 0.0), (200.0, 120.0)];
    let rail = Rail::in_plane(&path, Style::Flat, 10.0, (30.0, 5.0), 0.0);
    let id = s
        .place_built("rail", |doc, store| {
            let surface = doc.get(panel).unwrap();
            let how = cu::Placing::default();
            let (id, mut c) = cu::place(doc, surface, (100.0, 40.0), &rail, how, store)?;
            c.extend(bd::store_length(id, &rail, &tables));
            Ok((id, c))
        })
        .unwrap();
    let doc = &s.session().unwrap().doc;
    let leg = cu::leg_surfaces(doc, id)[0].0;
    let c = hole(DrillType::Drill, (50.0, 15.0), [11.0, 0.0, 0.0]);
    let c = Change::Insert(dr::insert(doc, leg, &c).unwrap());
    s.commit_3d("hole", vec![c]).unwrap();
}

#[test]
fn the_manufacturing_files_of_the_pilot_cabinet_are_as_they_were() {
    // T14.13: what each machine gets of the pilot cabinet. After a change on purpose, look at
    // the differences and bless them: SEIZED_BLESS=1 cargo test -p seized-schematic
    // the_manufacturing_files.
    use seized_core::bending_export::{CopperNcScheme, StampTool};
    use seized_core::machining::{ExportKind, Scheme};
    let tmp = tempfile::tempdir().unwrap();
    let mut h = pilot_cabinet::build(tmp.path());
    pilot_cabinet::build_layout(&mut h);
    pilot_cabinet::mount_and_wire(&mut h);
    let s = &mut h.state_mut().state;
    something_to_make(s);
    let golden =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/golden/manufacturing");
    let bless = std::env::var_os("SEIZED_BLESS").is_some();
    if bless && golden.exists() {
        std::fs::remove_dir_all(&golden).unwrap();
    }
    let mut written = Vec::new();
    for kind in ExportKind::ALL {
        let dir = tmp.path().join(kind.key());
        let edited = (kind == ExportKind::CopperNc).then(|| {
            Scheme::CopperNc(CopperNcScheme {
                tools: vec![StampTool {
                    kind: DrillType::Drill.code(),
                    dimensions: [0.0; 3],
                }],
                ..CopperNcScheme::default()
            })
        });
        s.export_nc_data(&crate::machining_ui::NcExport {
            kind,
            scheme: String::new(),
            edited,
            directory: Some(dir.clone()),
            whole_project: true,
            selection: Vec::new(),
            material: None,
            target_file: None,
            copper_material: None,
        })
        .unwrap();
        let mut files: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        files.sort();
        assert!(!files.is_empty(), "{kind:?}");
        // A drilling template is drawn, and compared as text by its own tests.
        if kind == ExportKind::DrillingTemplate {
            continue;
        }
        for f in files {
            let name = format!(
                "{}/{}",
                kind.key(),
                f.file_name().unwrap().to_string_lossy()
            );
            written.push((name, comparable(&std::fs::read(&f).unwrap())));
        }
    }
    let (_, aml) = s.enclosure_machining_aml(true).unwrap();
    written.push(("enclosures.aml".into(), comparable(aml.as_bytes())));
    for (name, bytes) in &written {
        let file = golden.join(name);
        if bless {
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(&file, bytes).unwrap();
        }
        let before = std::fs::read(&file).unwrap_or_default();
        assert!(
            before == *bytes,
            "{name} differs from tests/golden/manufacturing:\n{}",
            String::from_utf8_lossy(bytes)
        );
    }
}
