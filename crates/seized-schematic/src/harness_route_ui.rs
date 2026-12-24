//! Routing in harness 3D documents (T10.9, T10.40, ADR-0156; spec HPRJ-052 … HPRJ-058,
//! HPRJ-094): the target toggles, Auto route (All, Selection, Wires, Cables), Manual route
//! through clicked segments, Route and Unroute path segment one clicked segment at a time,
//! semi-automatic routing between two clicked points, Unroute, all disabled without an
//! organizer target; and the electrical classes and routing filter of the selected path.

use eframe::egui;
use seized_core::harness_doc as hd;
use seized_core::harness_protection as pr;
use seized_core::harness_route_class as rc;
use seized_core::harness_routing::{self as hr, Scope, Segment};
use seized_core::object::ObjectId;
use seized_geom::view3d::Vec3;

use crate::state::AppState;

/// What the clicks of a routing command in progress collect.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Manual route (HPRJ-054): the segments clicked so far, routed on Finish.
    Manual(Vec<Segment>),
    /// Route path segment (HPRJ-055): each clicked segment is routed at once, taking the
    /// stretch clicked before on one of the paths, by its number.
    Segment(Option<(ObjectId, usize)>),
    /// Unroute path segment (HPRJ-055): each clicked segment is left at once.
    Unsegment,
    /// Semi-automatic routing (HPRJ-056): the start point, then the end point routes.
    Between(Option<Vec3>),
}

/// A routing command taking clicks in the 3D view: the paths it routes and its step.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteClicks {
    pub paths: Vec<ObjectId>,
    pub step: Step,
}

/// How near the click ray must pass an organizer point to pick it, mm (HPRJ-056).
const POINT_PICK: f64 = 10.0;

impl AppState {
    fn harness_route_commit(
        &mut self,
        what: &str,
        f: impl FnOnce(
            &seized_core::object::Document,
            ObjectId,
        ) -> Result<Vec<seized_core::command::Change>, String>,
    ) -> Result<(), String> {
        let document = self.required_harness_document()?;
        let changes = f(&self.session().ok_or("No project is open")?.doc, document)?;
        self.harness_project_commit(what, changes)
    }

    /// Auto route (HPRJ-053): the paths of `scope`, bundles first so wires find them in
    /// place; the paths that found no way are named.
    pub fn auto_route_harness(&mut self, scope: Scope) -> Result<usize, String> {
        let document = self.required_harness_document()?;
        let t = self.harness_targets;
        if !t.enabled() {
            return Err("Choose what to route into first, for example Into bundles".into());
        }
        let doc = &self.session().ok_or("No project is open")?.doc;
        let mut ids = hr::routable(doc, document, scope, &self.selection3d);
        ids.sort_by_key(|id| {
            doc.get(*id)
                .map(|o| o.text(hd::PATH_KIND_KEY) != "bundle")
                .unwrap_or(true)
        });
        let mut routed = 0;
        let mut failed = Vec::new();
        for id in ids {
            match self.harness_route_commit("Auto route", |doc, d| hr::auto_route(doc, d, id, &t)) {
                Ok(()) => routed += 1,
                Err(e) => failed.push(e),
            }
        }
        if failed.is_empty() || routed > 0 && scope != Scope::Selection {
            Ok(routed)
        } else {
            Err(failed.join("; "))
        }
    }

    /// Unroute (HPRJ-053) the selected paths, honouring the target toggles.
    pub fn unroute_harness(&mut self) -> Result<(), String> {
        let t = self.harness_targets;
        for id in self.selection3d.clone() {
            self.harness_route_commit("Unroute", |doc, d| hr::unroute(doc, d, id, &t))?;
        }
        Ok(())
    }

    /// Finishes Manual route (HPRJ-054).
    pub fn finish_manual_route(&mut self) -> Result<(), String> {
        let Some(RouteClicks {
            paths,
            step: Step::Manual(segments),
        }) = self.harness_route_clicks.take()
        else {
            return Err("Manual route is not running".into());
        };
        if paths.is_empty() {
            return Err("Select the path to route".into());
        }
        let t = self.harness_targets;
        for path in paths {
            self.harness_route_commit("Manual route", |doc, d| {
                match doc.get(path).is_some_and(|o| o.class == pr::CLASS) {
                    // HPRJ-054: a surface protection over the segments clicked.
                    true => pr::lay(doc, path, &segments),
                    false => hr::manual_route(doc, d, path, &segments, &t),
                }
            })?;
        }
        Ok(())
    }

    /// Takes the 3D view's click during a routing command: Manual route collects the
    /// segment under it, Route and Unroute path segment route or leave it at once, and
    /// semi-automatic routing takes the organizer point under it as start or end.
    pub fn take_harness_route_click(&mut self) -> bool {
        let Some(document) = self.open_harness_document_id() else {
            return false;
        };
        let Some(r) = self.harness_route_clicks.clone() else {
            return false;
        };
        let Some(c) = self.view3d.clicked.take() else {
            return false;
        };
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return true;
        };
        let t = self.harness_targets;
        // A selected bundle is no target of its own.
        let segment = hr::pick_segment(doc, document, c.origin, c.dir)
            .filter(|s| !r.paths.contains(&s.organizer));
        let stretch = |id: &ObjectId| Some((*id, hr::pick_stretch(doc, *id, c.origin, c.dir)?));
        let own = r.paths.iter().find_map(stretch);
        let result = match (&r.step, segment) {
            (Step::Manual(_), Some(s)) => {
                if let Some(RouteClicks {
                    step: Step::Manual(list),
                    ..
                }) = &mut self.harness_route_clicks
                {
                    list.push(s);
                }
                Ok(())
            }
            // A click on the path itself, where no target is nearer, says which stretch.
            (Step::Segment(_), s) if own.is_some() && s.is_none() => {
                self.harness_route_clicks = Some(RouteClicks {
                    step: Step::Segment(own),
                    ..r.clone()
                });
                Ok(())
            }
            (Step::Segment(from), Some(s)) => {
                let from = *from;
                self.harness_route_clicks = Some(RouteClicks {
                    step: Step::Segment(None),
                    ..r.clone()
                });
                r.paths.iter().try_for_each(|id| {
                    let k = from.filter(|(path, _)| path == id).map(|(_, k)| k);
                    self.harness_route_commit("Route path segment", |doc, d| {
                        hr::route_segment(doc, d, *id, k, s, &t)
                    })
                })
            }
            (Step::Unsegment, Some(s)) => r.paths.iter().try_for_each(|id| {
                self.harness_route_commit("Unroute path segment", |doc, d| {
                    hr::unroute_segment(doc, d, *id, s)
                })
            }),
            (Step::Between(start), _) => {
                let points = organizer_points(doc, document);
                match seized_core::harness_measure::nearest(&points, c.origin, c.dir, POINT_PICK) {
                    None => Err("Click on a point of a bundle".to_string()),
                    Some(p) => match start {
                        None => {
                            self.harness_route_clicks = Some(RouteClicks {
                                step: Step::Between(Some(p)),
                                ..r.clone()
                            });
                            Ok(())
                        }
                        // Repeatable: the next click starts again.
                        Some(a) => {
                            let a = *a;
                            self.harness_route_clicks = Some(RouteClicks {
                                step: Step::Between(None),
                                ..r.clone()
                            });
                            r.paths.iter().try_for_each(|id| {
                                self.harness_route_commit("Semi-automatic route", |doc, d| {
                                    hr::route_between(doc, d, *id, a, p, &t)
                                })
                            })
                        }
                    },
                }
            }
            (_, None) => Err("Click on a segment of a bundle".to_string()),
        };
        if let Err(e) = result
            && let Some(p) = &mut self.harness_panel
        {
            p.message = Some(e);
        }
        true
    }

    /// Sets the electrical classes added to path `id` (HPRJ-058), from `text` split at
    /// commas and line breaks.
    pub fn set_harness_classes(&mut self, id: ObjectId, text: &str) -> Result<(), String> {
        self.harness_project_commit(
            "Electrical classes",
            vec![rc::set_classes(id, &class_list(text))],
        )
    }

    /// Sets organizer `id`'s electrical classes routing filter (HPRJ-058).
    pub fn set_harness_class_filter(
        &mut self,
        id: ObjectId,
        mode: rc::Mode,
        text: &str,
    ) -> Result<(), String> {
        self.harness_project_commit(
            "Electrical classes routing filter",
            rc::set_filter(id, mode, &class_list(text)),
        )
    }
}

/// Classes typed as a list: split at commas and line breaks.
fn class_list(text: &str) -> Vec<String> {
    text.split([',', '\n'])
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(str::to_string)
        .collect()
}

/// The points of the document's bundles and cables, where semi-automatic routing starts
/// and ends (HPRJ-056).
fn organizer_points(doc: &seized_core::object::Document, document: ObjectId) -> Vec<Vec3> {
    hr::organizers(doc, document)
        .flat_map(|o| match seized_core::harness_leading::kind(o) {
            Some(_) => {
                let ways = seized_core::harness_leading::ways(doc, o);
                ways.iter()
                    .flat_map(|w| [w[0], w[w.len() - 1]])
                    .collect::<Vec<_>>()
            }
            None => {
                let points = seized_core::harness_paths::points(doc, o);
                points.into_iter().map(|p| p.at).collect()
            }
        })
        .collect()
}

/// The routing window beside an open 3D document (HPRJ-053).
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    if state.open_harness_document_id().is_none() {
        state.harness_route_clicks = None;
        return;
    }
    let title = state.i18n.tr("Routing").to_string();
    egui::Window::new(title)
        .id(egui::Id::unique("harness_routing"))
        .default_open(false)
        .show(ctx, |ui| routing_bar(ui, state));
}

/// The routing bar (HPRJ-053).
fn routing_bar(ui: &mut egui::Ui, state: &mut AppState) {
    let i = state.i18n.clone();
    let mut msg: Option<String> = None;
    ui.horizontal_wrapped(|ui| {
        let t = &mut state.harness_targets;
        ui.checkbox(&mut t.into_bundles, i.tr("Into bundles"));
        ui.checkbox(&mut t.into_cables, i.tr("Into cables"));
        ui.checkbox(&mut t.into_trays, i.tr("Into cable trays"));
        ui.checkbox(&mut t.into_ducts, i.tr("Into cable ducts"));
        ui.checkbox(&mut t.into_leading, i.tr("Into leading parts"));
        ui.checkbox(&mut t.into_clips, i.tr("Into clips"));
        ui.checkbox(&mut t.control_points, i.tr("Control points"));
    });
    let on = state.harness_targets.enabled();
    ui.horizontal_wrapped(|ui| {
        for (scope, label) in [
            (Scope::All, "Auto route all"),
            (Scope::Selection, "Auto route selection"),
            (Scope::Wires, "Auto route wires"),
            (Scope::Cables, "Auto route cables"),
        ] {
            if ui.add_enabled(on, egui::Button::new(i.tr(label))).clicked() {
                msg = state.auto_route_harness(scope).err();
            }
        }
    });
    let paths: Vec<ObjectId> = state
        .selection3d
        .iter()
        .copied()
        .filter(|id| {
            state
                .session()
                .and_then(|s| s.doc.get(*id))
                .is_some_and(|o| [hd::PATH_CLASS, pr::CLASS].contains(&o.class.as_str()))
        })
        .collect();
    let path = paths.first().copied();
    ui.horizontal_wrapped(|ui| {
        match &state.harness_route_clicks {
            None => {
                for (step, label, hint) in [
                    (
                        Step::Manual(Vec::new()),
                        "Manual route",
                        "Click the segments the path runs through, then Finish",
                    ),
                    (
                        Step::Segment(None),
                        "Route path segment",
                        "Click a segment the path is pulled through; before it, if you like, the stretch of the path that goes there",
                    ),
                    (
                        Step::Unsegment,
                        "Unroute path segment",
                        "Click a segment the path leaves; again for more",
                    ),
                    (
                        Step::Between(None),
                        "Semi-automatic route",
                        "Click the start and the end point on the bundles",
                    ),
                ] {
                    if ui
                        .add_enabled(on && path.is_some(), egui::Button::new(i.tr(label)))
                        .on_hover_text(i.tr(hint))
                        .clicked()
                    {
                        state.harness_clicks_anew();
                        state.harness_route_clicks = Some(RouteClicks {
                            paths: paths.clone(),
                            step,
                        });
                    }
                }
            }
            Some(r) => {
                match &r.step {
                    Step::Manual(list) => {
                        ui.label(format!("{}: {}", i.tr("Segments"), list.len()));
                        if ui.button(i.tr("Finish")).clicked() {
                            msg = state.finish_manual_route().err();
                        }
                    }
                    Step::Between(start) => {
                        ui.label(i.tr(if start.is_none() {
                            "Click the start point"
                        } else {
                            "Click the end point"
                        }));
                    }
                    Step::Segment(_) | Step::Unsegment => {
                        ui.label(i.tr("Click a segment"));
                    }
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    state.harness_route_clicks = None;
                }
            }
        }
        if ui
            .add_enabled(on && path.is_some(), egui::Button::new(i.tr("Unroute")))
            .clicked()
        {
            msg = state.unroute_harness().err();
        }
    });
    // HPRJ-058: the selected path's electrical classes and, on an organizer, its filter.
    if let Some(id) = path {
        classes_section(ui, state, id, &mut msg);
    }
    if let Some(m) = msg
        && let Some(p) = &mut state.harness_panel
    {
        p.message = Some(m);
    }
}

/// The electrical classes of path `id` and, for a bundle or cable, its routing filter
/// (HPRJ-058), edited as comma-separated lists.
fn classes_section(
    ui: &mut egui::Ui,
    state: &mut AppState,
    id: ObjectId,
    msg: &mut Option<String>,
) {
    let i = state.i18n.clone();
    let Some(doc) = state.session().map(|s| &s.doc) else {
        return;
    };
    let Some(o) = doc.get(id) else { return };
    let document = state.open_harness_document_id();
    let own = o
        .text(rc::CLASSES_KEY)
        .lines()
        .collect::<Vec<_>>()
        .join(", ");
    let all = rc::classes(doc, o).join(", ");
    let organizer = hr::is_organizer(o.text(hd::PATH_KIND_KEY));
    let (mode, listed) = rc::filter(o);
    // HDOC-069: the project's default classes, then those in use.
    let mut known = seized_core::harness_project_prefs::electrical_classes(&state.settings);
    for c in document.map(|d| rc::known(doc, d)).unwrap_or_default() {
        if !known.iter().any(|k| k.eq_ignore_ascii_case(&c)) {
            known.push(c);
        }
    }
    let offer = |ui: &mut egui::Ui, text: &mut String, salt: &str| {
        ui.push_id(salt, |ui| {
            ui.add_enabled_ui(!known.is_empty(), |ui| {
                ui.menu_button("⏷", |ui| {
                    for c in &known {
                        let mut has = text.split(',').any(|t| t.trim().eq_ignore_ascii_case(c));
                        if ui.checkbox(&mut has, c).changed() {
                            let mut all: Vec<&str> = text
                                .split(',')
                                .map(str::trim)
                                .filter(|t| !t.is_empty() && !t.eq_ignore_ascii_case(c))
                                .collect();
                            if has {
                                all.push(c);
                            }
                            *text = all.join(", ");
                        }
                    }
                })
                .response
                .accessible_name(i.tr("Choose electrical classes"));
            });
        });
    };
    let salt = egui::Id::unique(("harness_classes", id));
    let mut own_text = ui
        .data_mut(|d| d.get_temp::<String>(salt.with("own")))
        .unwrap_or(own);
    let mut filter_text = ui
        .data_mut(|d| d.get_temp::<String>(salt.with("filter")))
        .unwrap_or_else(|| listed.join(", "));
    let mut new_mode = mode;
    egui::CollapsingHeader::new(i.tr("Electrical classes"))
        .id_salt(salt)
        .show(ui, |ui| {
            ui.label(format!("{}: {all}", i.tr("Classes")));
            ui.horizontal(|ui| {
                ui.label(i.tr("Added to this path"));
                ui.text_edit_singleline(&mut own_text);
                offer(ui, &mut own_text, "own");
                if ui.button(i.tr("Set")).clicked() {
                    let t = own_text.clone();
                    *msg = state.set_harness_classes(id, &t).err();
                }
            });
            if organizer {
                ui.horizontal(|ui| {
                    for m in rc::Mode::ALL {
                        ui.radio_value(&mut new_mode, m, i.tr(m.label()));
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(i.tr("Routing filter"));
                    ui.text_edit_singleline(&mut filter_text);
                    offer(ui, &mut filter_text, "filter");
                    if ui.button(i.tr("Set")).clicked() || new_mode != mode {
                        let t = filter_text.clone();
                        *msg = state.set_harness_class_filter(id, new_mode, &t).err();
                    }
                });
            }
        });
    ui.data_mut(|d| {
        d.insert_temp(salt.with("own"), own_text);
        d.insert_temp(salt.with("filter"), filter_text);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::harness_paths::PathKind;
    use seized_core::harness_project as hpj;

    #[test]
    fn routing_from_the_app() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let lib = s.create_harness_library(tmp.path(), "Lib", "").unwrap();
        s.create_harness_project(
            &tmp.path().join("work"),
            "Car",
            &["A".to_string()],
            Some(&lib.display().to_string()),
            hpj::Flavour::Harness,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let v = hpj::variants(doc)[0].id;
        let ws = hpj::documents(doc, v, hpj::DocKind::Workspace)[0].id;
        s.open_harness_document(ws).unwrap();
        // Two bundles end to end and a third beside them.
        let bundle = |s: &mut AppState, pts: &[[f64; 3]]| {
            s.start_harness_path(PathKind::Bundle).unwrap();
            for p in pts {
                s.harness_path_point(*p).unwrap();
            }
            s.finish_harness_path(None).unwrap()
        };
        let outer = bundle(&mut s, &[[0.0; 3], [100.0, 0.0, 0.0]]);
        let inner = bundle(&mut s, &[[0.0, 1.0, 0.0], [100.0, 1.0, 0.0]]);
        // T10.9 AC: the commands are disabled with every option off.
        s.harness_targets = hr::Targets::default();
        assert!(s.auto_route_harness(Scope::All).is_err());
        s.harness_targets.into_bundles = true;
        s.selection3d = vec![inner];
        assert_eq!(s.auto_route_harness(Scope::Selection).unwrap(), 1);
        let doc = &s.session().unwrap().doc;
        assert_eq!(hr::content(doc, ws, outer), vec![inner]);
        s.unroute_harness().unwrap();
        let doc = &s.session().unwrap().doc;
        assert!(hr::content(doc, ws, outer).is_empty());
        // Manual route by clicking the outer bundle from above.
        s.harness_route_clicks = Some(RouteClicks {
            paths: vec![inner],
            step: Step::Manual(Vec::new()),
        });
        s.view3d.clicked = Some(crate::viewport3d::Click {
            origin: seized_geom::view3d::v3(50.0, 0.0, 100.0),
            dir: seized_geom::view3d::v3(0.0, 0.0, -1.0),
            ctrl: false,
            alt: false,
            shift: false,
            screen: egui::Pos2::ZERO,
        });
        assert!(s.take_harness_route_click());
        assert_eq!(
            s.harness_route_clicks.as_ref().unwrap().step,
            Step::Manual(vec![Segment {
                organizer: outer,
                index: 0
            }])
        );
        s.finish_manual_route().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(hr::content(doc, ws, outer), vec![inner]);
        // HPRJ-055: Unroute path segment, then Route path segment, by clicks.
        let click = |s: &mut AppState| {
            s.view3d.clicked = Some(crate::viewport3d::Click {
                origin: seized_geom::view3d::v3(50.0, 0.0, 100.0),
                dir: seized_geom::view3d::v3(0.0, 0.0, -1.0),
                ctrl: false,
                alt: false,
                shift: false,
                screen: egui::Pos2::ZERO,
            });
        };
        for (step, inside) in [(Step::Unsegment, false), (Step::Segment(None), true)] {
            s.harness_route_clicks = Some(RouteClicks {
                paths: vec![inner],
                step,
            });
            click(&mut s);
            assert!(s.take_harness_route_click());
            let doc = &s.session().unwrap().doc;
            assert_eq!(hr::content(doc, ws, outer).contains(&inner), inside);
        }
        // HPRJ-058: classes typed as a list, and the outer bundle's filter.
        s.set_harness_classes(inner, "HV, Signal").unwrap();
        s.set_harness_class_filter(outer, rc::Mode::Deny, "hv")
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            rc::classes(doc, doc.get(inner).unwrap()),
            vec!["HV", "Signal"]
        );
        assert_eq!(
            rc::filter(doc.get(outer).unwrap()),
            (rc::Mode::Deny, vec!["hv".to_string()])
        );
    }
}
