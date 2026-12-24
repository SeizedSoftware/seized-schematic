//! The part navigator's window (spec HPRT-011, HPRJ-028): the placement history, the bookmarks,
//! the component navigator's finder and how the part chosen is placed (HPRJ-037, HPRJ-062).

use eframe::egui;
use seized_core::harness_library::{self as hl, ItemType};
use seized_core::harness_navigator::At;
use seized_core::parts;

use crate::harness_finder_ui::Offer;
use crate::harness_library_ui::Ask;
use crate::harness_place_ui::{PartNavigator, Source, length};
use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::text_field;

/// What the navigator does with the mounting points of the selected part.
#[derive(Clone, Copy)]
enum Mount {
    Next,
    Place,
}

/// What the placing row asked for.
#[derive(Default)]
struct Asked {
    place: Option<At>,
    mount: Option<Mount>,
}

/// The row that says how the part in hand is placed (HPRJ-062, HPRJ-037).
fn placing(
    state: &AppState,
    ui: &mut egui::Ui,
    i: &I18n,
    nav: &mut PartNavigator,
    asked: &mut Asked,
    asks: &mut Vec<Ask>,
) {
    let document = state.open_harness_document_id();
    ui.add_enabled_ui(nav.chosen.is_some() && document.is_some(), |ui| {
        ui.horizontal(|ui| {
            let l = ui.label(i.tr("Offset"));
            ui.add(text_field(&mut nav.offset, 50.0)).labelled_by(l.id);
            ui.toggle_value(&mut nav.armed, i.tr("Place by click"));
            // HPRJ-062: how far R turns the part in hand.
            let l = ui.label(i.tr("Angle"));
            ui.add(egui::DragValue::new(&mut nav.angle).suffix("°"))
                .labelled_by(l.id)
                .on_hover_text(
                    i.tr("R turns the part in hand by this angle, G holds it by its next point"),
                );
            // HPRJ-028, HPRJ-030: the chosen library part bookmarked.
            if nav.from == Source::Library
                && ui.button(i.tr("Add bookmark")).clicked()
                && let Some((n, v)) = nav.chosen.clone()
            {
                asks.push(Box::new(move |s: &mut AppState| {
                    s.add_harness_bookmark(Source::Library, &n, &v)
                }));
            }
        });
        ui.horizontal(|ui| {
            for (k, axis) in ["X", "Y", "Z"].iter().enumerate() {
                let l = ui.label(*axis);
                ui.add(text_field(&mut nav.typed[k], 50.0))
                    .labelled_by(l.id);
            }
            if ui.button(i.tr("Place")).clicked() {
                let v: Vec<f64> = nav.typed.iter().map(|t| length(t).unwrap_or(0.0)).collect();
                asked.place = Some(At::Free([v[0], v[1], v[2]]));
            }
        });
    });
    // HLIB-054: onto the selected part's mounting points; the arrows cycle, Enter places.
    ui.horizontal(|ui| {
        if ui
            .button(i.tr("Place on mounting points"))
            .on_hover_text(i.tr("Arrow keys: next mounting point, Enter: place"))
            .clicked()
        {
            asked.mount = Some(Mount::Next);
        }
        ui.checkbox(&mut nav.single_slot, i.tr("Single slot placement"));
    });
    if let Some((target, Some(k))) = nav.mount {
        let name = state
            .session()
            .and_then(|x| {
                let o = x.doc.get(target)?;
                seized_core::harness_part_logic::placed_mounting_points(&x.doc, o)
                    .get(k)
                    .map(|m| m.0.clone())
            })
            .unwrap_or_default();
        ui.horizontal(|ui| {
            ui.label(format!("{} {name}", i.tr("Mounting point")));
            if ui.button(i.tr("Place")).clicked() {
                asked.mount = Some(Mount::Place);
            }
        });
    }
    if document.is_none() {
        ui.label(i.tr("Open a workspace or workdesk to place parts"));
    }
    if let Some(m) = &nav.message {
        ui.colored_label(ui.visuals().warn_fg_color, m);
    }
}

/// The part navigator window (HPRJ-028, HPRT-011).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut nav) = state.harness_navigator.take() else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    let mut picked = None;
    let mut again = false;
    let mut asks: Vec<Ask> = Vec::new();
    let mut asked = Asked::default();
    let document = state.open_harness_document_id();
    if nav.mount.is_some() && !ctx.egui_wants_keyboard_input() {
        ctx.input(|inp| {
            if inp.key_pressed(egui::Key::Enter) {
                asked.mount = Some(Mount::Place);
            } else if inp.key_pressed(egui::Key::Escape) {
                nav.mount = None;
            }
        });
    }
    // While the view waits for a click or a key, the list must not cover it.
    let waits = nav.armed || nav.mount.is_some() || state.harness_clicks_wait();
    if waits {
        egui::Window::new(i.tr("Part navigator"))
            .id(egui::Id::unique("harness_part_placing"))
            .open(&mut open)
            .resizable(false)
            .show(ctx, |ui| {
                if let Some((number, _)) = &nav.chosen {
                    ui.strong(number);
                }
                placing(state, ui, &i, &mut nav, &mut asked, &mut asks);
            });
    } else {
        egui::Window::new(i.tr("Part navigator"))
            .id(egui::Id::unique("harness_part_navigator"))
            .open(&mut open)
            .default_size([860.0, 620.0])
            .show(ctx, |ui| {
                // HPRJ-029, HPRJ-030: placing again without the library.
                again = crate::harness_bookmarks_ui::sections(state, ui, &mut nav, &mut asks);
                let id = ui.scope_id();
                egui::Panel::bottom(id.with("placing")).show(ui, |ui| {
                    placing(state, ui, &i, &mut nav, &mut asked, &mut asks);
                });
                egui::CentralPanel::default().show(ui, |ui| {
                    let PartNavigator {
                        finder,
                        chosen,
                        from,
                        ..
                    } = &mut nav;
                    let held = chosen.clone().filter(|_| *from == Source::Library);
                    let offer = Offer {
                        takes: &|_, o| {
                            hl::item_type(o).is_some_and(|t| {
                                !matches!(t, ItemType::DrawingHeader | ItemType::DrawingBorder)
                            })
                        },
                        selected: &|o| {
                            let p = parts::Part(o);
                            held.as_ref()
                                .is_some_and(|(n, v)| n == p.number() && v == p.variant())
                        },
                    };
                    picked =
                        crate::harness_finder_ui::show(state, ui, &i, finder, &offer, &mut asks);
                });
            });
    }
    let key = picked.and_then(|p| {
        let part = parts::Part(state.library_doc().ok()?.get(p.id)?);
        Some((part.number().to_string(), part.variant().to_string()))
    });
    if let Some(key) = key {
        nav.choose(key, Source::Library);
    }
    if let (Some(at), Some(d), Some((n, v))) = (asked.place, document, nav.chosen.clone()) {
        let hold = nav.hold;
        nav.message = state
            .place_held_harness_part(d, nav.from, &n, &v, at, &hold)
            .err();
    }
    for a in asks {
        if let Err(e) = a(state) {
            nav.message = Some(e);
        }
    }
    // HPRJ-087: placing is another command; the measurement goes.
    if nav.armed
        && let Some(p) = &mut state.harness_panel
    {
        p.measure.stop();
    }
    if !open {
        return;
    }
    state.harness_navigator = Some(nav);
    if (again || picked.is_some_and(|p| p.double)) && document.is_some() {
        let r = state.confirm_harness_part();
        if let Some(n) = &mut state.harness_navigator {
            n.message = r.err();
        }
    }
    if let Some(m) = asked.mount {
        let r = match m {
            Mount::Place => state.place_harness_on_mount().map(drop),
            Mount::Next => state.cycle_harness_mount(false),
        };
        if let Some(n) = &mut state.harness_navigator {
            n.message = r.err();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;
    use seized_core::harness_part_logic as lg;
    use seized_core::harness_project as hpj;
    use seized_core::object::ObjectId;

    type Shown = egui_kittest::Harness<'static, crate::actions::tests::Checked>;

    /// A workspace, a library with C-1 (two pins) and C-2 (three), and the navigator open.
    fn navigator(dir: &std::path::Path) -> (Shown, ObjectId) {
        let mut s = crate::actions::tests::test_state(dir);
        let lib = s.create_harness_library(dir, "Lib", "").unwrap();
        s.create_harness_project(
            &dir.join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        for n in ["C-1", "C-2"] {
            crate::harness_place_ui::tests::library_connector(&mut s, n);
        }
        let l = s.harness_library.as_mut().unwrap();
        let two = parts::find(&l.db.session.doc, "C-2", "").unwrap().id;
        let more = seized_core::harness_pins::add_table_pins(&l.db.session.doc, two, 1).unwrap();
        l.db.session.commit("pin", more).unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        s.open_harness_navigator().unwrap();
        let mut h = egui_kittest::Harness::builder()
            .with_size([1500.0, 1000.0])
            .build_ui_state(
                |ui: &mut egui::Ui, s: &mut crate::actions::tests::Checked| window(s, ui.ctx()),
                s,
            );
        h.run_steps(4);
        (h, ws)
    }

    fn press(h: &mut Shown, label: &str) {
        h.get_by_label(label).click();
        h.run_steps(6);
    }

    fn listed(h: &Shown, number: &str) -> bool {
        h.query_all_by_label(number).next().is_some()
    }

    #[test]
    fn pins_and_a_condition_are_joined_and_stop_shows_every_part_again() {
        // HPRT-011 and HPRJ-028 AC.
        let tmp = tempfile::tempdir().unwrap();
        let (mut h, _) = navigator(tmp.path());
        assert!(listed(&h, "C-1") && listed(&h, "C-2"));
        press(&mut h, "Query");
        h.get_by_label("No. of pins").focus();
        h.run_steps(2);
        h.get_by_label("No. of pins").type_text("3");
        h.run_steps(2);
        press(&mut h, "Start query");
        assert!(!listed(&h, "C-1") && listed(&h, "C-2"));
        press(&mut h, "Add condition");
        h.get_by_label("Value").focus();
        h.run_steps(2);
        h.get_by_label("Value").type_text("C-1");
        h.run_steps(2);
        press(&mut h, "Start query");
        assert!(!listed(&h, "C-1") && !listed(&h, "C-2"), "both rows hold");
        press(&mut h, "Stop active query");
        assert!(listed(&h, "C-1") && listed(&h, "C-2"));
    }

    #[test]
    fn a_part_confirmed_goes_onto_the_part_selected() {
        // HWS-001: attached to the object selected when the command started.
        let tmp = tempfile::tempdir().unwrap();
        let (mut h, ws) = navigator(tmp.path());
        let s = h.state_mut();
        let at = At::Free([50.0, 0.0, 0.0]);
        let a = s
            .place_harness_part(ws, Source::Library, "C-1", "", at)
            .unwrap();
        s.harness_project_commit(
            "mount",
            vec![seized_core::command::Change::set(
                a,
                seized_core::harness_navigator::MOUNTING_POINTS_KEY,
                seized_core::value::Value::Text("0 0 10".into()),
            )],
        )
        .unwrap();
        s.selection3d = vec![a];
        h.run_steps(2);
        let p = h.get_by_label("C-2").rect().center();
        for pressed in [true, false, true, false] {
            h.input_mut().events.push(egui::Event::PointerMoved(p));
            h.input_mut().events.push(egui::Event::PointerButton {
                pos: p,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        h.step();
        h.run_steps(3);
        let s = h.state();
        let b = s.selection3d[0];
        assert_ne!(a, b, "{:?}", s.harness_navigator.as_ref().unwrap().message);
        let doc = s.project_doc().unwrap();
        let on = seized_core::harness_doc::position(doc.get(b).unwrap());
        assert_eq!(on, [50.0, 0.0, 10.0]);
        assert_eq!(lg::occupied(doc, ws, a).len(), 1);
        // With nothing selected the next click places it.
        h.state_mut().selection3d.clear();
        h.state_mut().confirm_harness_part().unwrap();
        assert!(h.state().harness_navigator.as_ref().unwrap().armed);
    }
}
