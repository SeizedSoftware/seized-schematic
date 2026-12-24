//! A 3D mouse (T14.23; spec HLIB-047), through the application: the device's reports are given
//! as its driver's reader would.

use std::sync::mpsc::Sender;

use super::harness_mouse::{connector, look, on, workspace};
use super::view3d_mouse::point;
use super::*;
use crate::mouse3d::{Event, Motion, Mouse3d};
use seized_geom::view3d::{Viewpoint, v3};

fn device(h: &mut Checked) -> Sender<Event> {
    let (send, events) = std::sync::mpsc::channel();
    h.state_mut().state.mouse3d = Mouse3d::from_events(events);
    send
}

fn turned(about_up: f64) -> Event {
    Event::Moved(Motion {
        turn: [0.0, about_up, 0.0],
        ..Default::default()
    })
}

#[test]
fn a_button_runs_the_command_it_is_recorded_for() {
    // HLIB-047 acceptance: the ISO view on a button, triggered in a 3D window.
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    connector(&mut h, ws, 0.0);
    let send = device(&mut h);
    let s = &mut h.state_mut().state;
    s.keys_ui.open = true;
    s.keys_ui.selected = Some("view3d.sw".into());
    h.run_steps(2);
    h.get_by_label("Record shortcut").click();
    h.run_steps(2);
    send.send(Event::Pressed(2)).unwrap();
    h.run_steps(2);
    assert!(h.query_by_label("Add a second key").is_none());
    h.get_by_label("Assign").click();
    h.run_steps(2);
    assert_eq!(h.state().state.keymap.keys("view3d.sw"), ["Button2"]);
    h.state_mut().state.keys_ui.open = false;
    look(&mut h, Viewpoint::Top);
    let iso = Viewpoint::SouthWest.view();
    // Outside the 3D view the command does nothing.
    h.hover_at(egui::pos2(5.0, 5.0));
    h.run_steps(2);
    send.send(Event::Pressed(2)).unwrap();
    h.run_steps(8);
    assert_ne!(h.state().state.view3d.camera.view, iso);
    point(&mut h, v3(0.0, 60.0, 0.0));
    // Another button does nothing either.
    send.send(Event::Pressed(1)).unwrap();
    h.run_steps(8);
    assert_ne!(h.state().state.view3d.camera.view, iso);
    send.send(Event::Pressed(2)).unwrap();
    h.run_steps(8);
    assert_eq!(h.state().state.view3d.camera.view, iso);
}

#[test]
fn the_knob_turns_the_view_about_the_selected_objects() {
    let tmp = tempfile::tempdir().unwrap();
    let (mut h, ws) = workspace(tmp.path());
    let a = connector(&mut h, ws, -80.0);
    connector(&mut h, ws, 80.0);
    look(&mut h, Viewpoint::Front);
    point(&mut h, v3(0.0, 0.0, 60.0));
    let send = device(&mut h);
    let turn = |h: &mut Checked| {
        send.send(turned(0.5)).unwrap();
        h.run_steps(1);
        h.state().state.view3d.turn_centre
    };
    // Nothing selected: about everything.
    assert_eq!(turn(&mut h), None);
    h.state_mut().state.selection3d = vec![a];
    let shapes = h.state_mut().state.harness_shapes().unwrap();
    let (lo, hi) = shapes.bounds(&[a]).unwrap();
    let middle = (lo + hi) * 0.5;
    let was = on(&h, middle);
    let view = h.state().state.view3d.camera.view;
    assert_eq!(turn(&mut h), Some(middle));
    assert!((on(&h, middle) - was).length() < 0.1);
    assert_ne!(h.state().state.view3d.camera.view, view);
    // Pushed to the right and away: the scene goes there and gets smaller.
    let camera = h.state().state.view3d.camera;
    let away = Motion {
        pan: [0.1, 0.0],
        zoom: -0.5,
        ..Default::default()
    };
    // The pointer is on a command meanwhile: the last view follows.
    h.hover_at(egui::pos2(5.0, 5.0));
    h.run_steps(1);
    send.send(Event::Moved(away)).unwrap();
    h.run_steps(1);
    let now = h.state().state.view3d.camera;
    assert!((now.scale / camera.scale - 0.5f64.exp()).abs() < 1e-6);
    assert_ne!(now.target, camera.target);
    assert_eq!(now.view, camera.view);
}

#[test]
fn a_page_follows_the_knob_without_turning() {
    let tmp = tempfile::tempdir().unwrap();
    let mut h = list_with_pages(tmp.path(), 1);
    let send = device(&mut h);
    let (zoom, pan) = (h.state().state.canvas.zoom, h.state().state.canvas.pan);
    let near = Motion {
        pan: [0.0, 0.1],
        zoom: 0.5,
        turn: [1.0; 3],
    };
    send.send(Event::Moved(near)).unwrap();
    h.run_steps(1);
    let now = &h.state().state.canvas;
    assert!((now.zoom / zoom - 0.5f32.exp()).abs() < 1e-3);
    assert_ne!(now.pan, pan);
}
