//! Routing aids in the application (T8.17, ADR-0133; spec RTE-007, RTE-011, RTE-014…017):
//! curves and their editing, routing ranges, wiring cut-outs, clamps, ties and protections
//! from the layout space navigator with typed values, and the bundle check.

use eframe::egui;
use seized_core::command::Change;
use seized_core::object::ObjectId;
use seized_core::routing_aids3d::{self as ra, Cuboid, CurvePoint};
use seized_geom::model3d::{Quat, Rigid};
use seized_geom::view3d::{Vec3, v3};

use crate::i18n::I18n;
use crate::state::AppState;

/// The navigator's inputs for routing aids.
#[derive(Debug, Clone, PartialEq)]
pub struct AidsUi {
    /// A curve's points, start to end (RTE-014).
    pub points: Vec<(f64, f64, f64)>,
    /// A cuboid aid's bottom-left corner and size (RTE-016, RTE-017, RTE-007).
    pub corner: (f64, f64, f64),
    pub size: (f64, f64, f64),
    /// A cut-out's extra length; negative: the project's default.
    pub extra: f64,
    /// A tie's or protection's bundle diameter limits.
    pub limits: (f64, f64),
    /// Where a tie goes: the routing path or curve nearest this point hosts it.
    pub at: (f64, f64, f64),
    /// Align curve run tangentially (RTE-015): the edge's direction, and Shift.
    pub edge: (f64, f64, f64),
    pub reverse: bool,
    /// Connection filter values, comma-separated (RTE-018).
    pub filter: String,
    /// Routing connection (RTE-022): its ends as `DT:point`.
    pub source: String,
    pub target: String,
    /// Piping run editing (MFG-046): the segment or elbow, from 1, and a bend radius.
    pub segment: usize,
    pub radius: f64,
}

impl Default for AidsUi {
    fn default() -> Self {
        AidsUi {
            points: vec![(0.0, 0.0, 0.0), (100.0, 50.0, 0.0), (200.0, 0.0, 0.0)],
            corner: (0.0, 0.0, 0.0),
            size: (100.0, 100.0, 50.0),
            extra: -1.0,
            limits: (0.0, 20.0),
            at: (0.0, 0.0, 0.0),
            edge: (0.0, 0.0, 1.0),
            reverse: false,
            filter: String::new(),
            source: String::new(),
            target: String::new(),
            segment: 1,
            radius: 0.0,
        }
    }
}

/// What a listed aid is, for the buttons it offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidKind {
    Curve,
    /// A piping run (MFG-046).
    Run,
    /// A manual routing path (RTE-013).
    Path,
    Other,
}

/// A command of the routing aids section.
#[derive(Debug, Clone, PartialEq)]
pub enum AidAsk {
    Curve,
    Range,
    Cutout,
    Clamp,
    Binding(&'static str),
    AddPoint(ObjectId),
    Align(ObjectId, bool),
    DeleteAid(ObjectId),
    Properties(ObjectId),
    CheckBundles,
    /// RTE-018: the filter on an aid, or on the selected items.
    Filter(Option<ObjectId>),
    /// RTE-023: the selected devices' connections enter at the path nearest `at`.
    Entry,
    /// RTE-022.
    InsertConnection,
    /// RTE-026.
    ToggleFill,
    /// MFG-046: on a piping run, segment or elbow `segment`, by `at`.
    MoveSegment(ObjectId),
    InsertBend(ObjectId),
    DeleteBend(ObjectId),
    BendRadius(ObjectId),
}

/// The colour of a fill state (RTE-026).
pub fn fill_color(s: seized_core::route_control3d::FillState) -> [f32; 4] {
    use seized_core::route_control3d::FillState;
    match s {
        FillState::Green => [0.2, 0.7, 0.3, 1.0],
        FillState::Yellow => [0.95, 0.8, 0.1, 1.0],
        FillState::Red => [0.9, 0.15, 0.1, 1.0],
    }
}

fn vec((x, y, z): (f64, f64, f64)) -> Vec3 {
    v3(x, y, z)
}

impl AppState {
    fn cuboid_of(ui: &AidsUi) -> Cuboid {
        Cuboid {
            frame: Rigid {
                translation: vec(ui.corner),
                rotation: Quat::IDENTITY,
            },
            size: vec(ui.size),
        }
    }

    fn insert_aid(
        &mut self,
        label: &str,
        o: seized_core::object::Object,
    ) -> Result<ObjectId, String> {
        let id = o.id;
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, vec![Change::Insert(o)])
            .map_err(|e| e.to_string())?;
        Ok(id)
    }

    /// Runs a command of the routing aids section on the open layout space.
    pub fn run_aid(&mut self, ask: AidAsk) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let ui = self.aids_ui.clone();
        match ask {
            AidAsk::Curve => {
                let pts: Vec<CurvePoint> =
                    ui.points.iter().map(|p| CurvePoint::at(vec(*p))).collect();
                self.insert_aid("Curve", ra::curve(space, &pts)?)
                    .map(|_| ())
            }
            AidAsk::Range => self
                .insert_aid("Routing range", ra::range(space, &Self::cuboid_of(&ui))?)
                .map(|_| ()),
            AidAsk::Cutout => {
                let extra = (ui.extra >= 0.0).then_some(ui.extra);
                self.insert_aid(
                    "Wiring cut-out",
                    ra::cutout(space, &Self::cuboid_of(&ui), extra)?,
                )
                .map(|_| ())
            }
            AidAsk::Clamp => self
                .insert_aid("Clamp", ra::clamp(space, &Self::cuboid_of(&ui))?)
                .map(|_| ()),
            AidAsk::Binding(kind) => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let tolerance = self.settings.dec(seized_core::routing3d::TOLERANCE_SETTING);
                let at = vec(ui.at);
                // The routing path or curve nearest the point hosts it.
                let host = seized_core::routing3d::all_paths(doc, space, tolerance)
                    .into_iter()
                    .min_by(|a, b| {
                        let d =
                            |p: &seized_core::routing3d::Path| ((p.a + p.b) * 0.5 - at).length();
                        d(a).total_cmp(&d(b))
                    })
                    .map(|p| p.source)
                    .ok_or("The layout space has no routing path or curve")?;
                let label = if kind == "tie" { "Tie" } else { "Protection" };
                self.insert_aid(label, ra::binding(space, kind, &[host], ui.limits)?)
                    .map(|_| ())
            }
            AidAsk::AddPoint(curve) => {
                self.edit_curve(curve, |pts| Ok(ra::add_point(pts, vec(ui.at))))
            }
            AidAsk::Align(curve, at_end) => self.edit_curve(curve, |pts| {
                Ok(ra::align_end(pts, at_end, vec(ui.edge), ui.reverse))
            }),
            AidAsk::MoveSegment(run) => {
                self.edit_run(run, |r| r.move_segment(ui.segment, vec(ui.at)))
            }
            AidAsk::InsertBend(run) => self.edit_run(run, |r| {
                r.insert_bend(ui.segment.saturating_sub(1), vec(ui.at))
            }),
            AidAsk::DeleteBend(run) => {
                self.edit_run(run, |r| r.delete_bend(ui.segment.saturating_sub(1)))
            }
            AidAsk::BendRadius(run) => self.edit_run(run, |r| {
                let e = ui.segment.saturating_sub(1);
                if e >= r.elbows() || ui.radius < 0.0 {
                    return Err("Give an elbow and a radius not below 0".into());
                }
                let mut out = r.clone();
                out.radii[e] = ui.radius;
                Ok(out)
            }),
            AidAsk::Properties(id) => {
                self.layout_space_properties(id);
                Ok(())
            }
            AidAsk::DeleteAid(id) => {
                let label = self.i18n.tr("Delete").to_string();
                self.project
                    .as_mut()
                    .ok_or("no project is open")?
                    .session
                    .commit(&label, vec![Change::Remove(id)])
                    .map_err(|e| e.to_string())
            }
            AidAsk::Filter(target) => {
                let ids = match target {
                    Some(id) => vec![id],
                    None => self.selection3d.clone(),
                };
                if ids.is_empty() {
                    return Err("Select ducts or items, or pick a routing aid".into());
                }
                let value = seized_core::value::Value::Text(ui.filter.trim().to_string());
                let changes = ids
                    .into_iter()
                    .map(|id| Change::set(id, seized_core::route3d::FILTER_KEY, value.clone()))
                    .collect();
                let label = self.i18n.tr("Connection filter").to_string();
                self.project
                    .as_mut()
                    .ok_or("no project is open")?
                    .session
                    .commit(&label, changes)
                    .map_err(|e| e.to_string())
            }
            AidAsk::Entry => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let tolerance = self.settings.dec(seized_core::routing3d::TOLERANCE_SETTING);
                let at = vec(ui.at);
                let entry = seized_core::routing3d::all_paths(doc, space, tolerance)
                    .into_iter()
                    .min_by(|a, b| {
                        let d =
                            |p: &seized_core::routing3d::Path| ((p.a + p.b) * 0.5 - at).length();
                        d(a).total_cmp(&d(b))
                    })
                    .map(|p| p.source)
                    .ok_or("The layout space has no duct or routing path")?;
                let key = seized_core::identifier::Block::Device.key();
                let tags: Vec<&str> = self
                    .selection3d
                    .iter()
                    .filter_map(|id| doc.get(*id))
                    .map(|o| o.text(key))
                    .filter(|t| !t.is_empty())
                    .collect();
                if tags.is_empty() {
                    return Err("Select the devices whose connections enter there".into());
                }
                let changes: Vec<Change> = seized_core::connection::connections(doc)
                    .filter(|k| {
                        k.source()
                            .and_then(|e| doc.get(e.function))
                            .is_some_and(|f| tags.contains(&f.text(key)))
                    })
                    .map(|k| seized_core::route_control3d::set_entry(k.0.id, Some(entry)))
                    .collect();
                let label = self
                    .i18n
                    .tr("Entry point into routing path network")
                    .to_string();
                self.project
                    .as_mut()
                    .ok_or("no project is open")?
                    .session
                    .commit(&label, changes)
                    .map_err(|e| e.to_string())
            }
            AidAsk::InsertConnection => {
                let (a, b) = {
                    let doc = &self.session().ok_or("no project is open")?.doc;
                    let c = self.completion();
                    (end_of(doc, &c, &ui.source)?, end_of(doc, &c, &ui.target)?)
                };
                let s = self.session().ok_or("no project is open")?;
                let o =
                    seized_core::route_control3d::insert_connection(&s.doc, a, b, &s.connections)?;
                let id = o.id;
                self.insert_aid("Routing connection", o)?;
                self.route_connections_3d(&[id]).map(|_| ())
            }
            AidAsk::ToggleFill => {
                self.view3d.show_fill = !self.view3d.show_fill;
                Ok(())
            }
            AidAsk::CheckBundles => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let bad: Vec<String> = ra::bundles(doc, space)
                    .into_iter()
                    .filter(|b| !b.fits())
                    .map(|b| format!("{:.1} mm ({:.1}…{:.1})", b.diameter, b.limits.0, b.limits.1))
                    .collect();
                self.status = if bad.is_empty() {
                    self.i18n
                        .tr("Every bundle fits its routing accessories")
                        .to_string()
                } else {
                    format!(
                        "{}: {}",
                        self.i18n.tr("Bundle diameter outside the limits"),
                        bad.join(", ")
                    )
                };
                Ok(())
            }
        }
    }

    /// Edits curve `id`'s points with `f` (RTE-015) and reroutes nothing itself: Route takes
    /// the changed network.
    fn edit_curve(
        &mut self,
        id: ObjectId,
        f: impl FnOnce(&[CurvePoint]) -> Result<Vec<CurvePoint>, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc
            .get(id)
            .filter(|o| o.class == ra::CURVE_CLASS)
            .ok_or("Select a curve")?;
        let pts = f(&ra::curve_points(o))?;
        let change = ra::set_curve(id, &pts)?;
        let label = self.i18n.tr("Change curve run").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, vec![change])
            .map_err(|e| e.to_string())?;
        self.reroute_free(id)
    }

    /// Edits piping run `id` with `f` (MFG-046) and routes its connection again.
    fn edit_run(
        &mut self,
        id: ObjectId,
        f: impl FnOnce(
            &seized_core::free_route3d::Run,
        ) -> Result<seized_core::free_route3d::Run, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc
            .get(id)
            .filter(|o| o.class == seized_core::free_route3d::RUN_CLASS)
            .ok_or("Select a piping run")?;
        let changes = f(&seized_core::free_route3d::Run::of(o))?.set(id);
        let label = self.i18n.tr("Change bending positions").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.reroute_free(id)
    }

    /// ADR-0136: a free curve's or piping run's connection routed again along it, so its
    /// length follows the edit.
    fn reroute_free(&mut self, shape: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        match seized_core::free_route3d::connection_of(doc, shape) {
            Some(k) => self.route_connections_3d(&[k]).map(|_| ()),
            None => Ok(()),
        }
    }
}

/// The function point `text` (`DT:point`, e.g. `-K1:A1`) names.
pub(crate) fn end_of(
    doc: &seized_core::object::Document,
    c: &seized_core::device_tag::Completion,
    text: &str,
) -> Result<seized_core::connection::End, String> {
    let (dt, point) = text
        .trim()
        .rsplit_once(':')
        .ok_or_else(|| format!("{text}: write the device tag and the point as DT:point"))?;
    doc.of_class(seized_core::function::CLASS)
        .filter(|f| {
            seized_core::device_tag::full(&seized_core::device_tag::blocks_of(f), &c.syntax)
                == dt.trim()
        })
        .find_map(|f| {
            let n = seized_core::function::Function(f).point_count();
            (1..=n.max(1))
                .find(|k| {
                    f.props
                        .get(seized_core::symbol::POINT_DESIGNATION, *k as u16)
                        .and_then(seized_core::value::Value::as_text)
                        == Some(point.trim())
                })
                .map(|k| seized_core::connection::End {
                    function: f.id,
                    point: k,
                })
        })
        .ok_or_else(|| format!("{text}: no such device connection point"))
}

fn triple(ui: &mut egui::Ui, v: &mut (f64, f64, f64)) {
    ui.add(egui::DragValue::new(&mut v.0));
    ui.add(egui::DragValue::new(&mut v.1));
    ui.add(egui::DragValue::new(&mut v.2));
}

/// The routing aids section of the layout space navigator: what it asks for. `curves` are
/// the open layout space's curves with their labels.
pub fn section(
    ui: &mut egui::Ui,
    a: &mut AidsUi,
    i: &I18n,
    edit: bool,
    aids: &[(ObjectId, String, AidKind)],
) -> Option<AidAsk> {
    let mut ask = None;
    egui::CollapsingHeader::new(i.tr("Routing aids")).show(ui, |ui| {
        ui.label(i.tr("Curve points"));
        let mut remove = None;
        for (k, p) in a.points.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                triple(ui, p);
                if ui.small_button(i.tr("Delete")).clicked() {
                    remove = Some(k);
                }
            });
        }
        if let Some(k) = remove
            && a.points.len() > 3
        {
            a.points.remove(k);
        }
        ui.horizontal(|ui| {
            if ui.button(i.tr("Add point")).clicked() {
                let last = *a.points.last().unwrap_or(&(0.0, 0.0, 0.0));
                a.points.push((last.0 + 100.0, last.1, last.2));
            }
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Curve")))
                .clicked()
            {
                ask = Some(AidAsk::Curve);
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(i.tr("Corner"));
            triple(ui, &mut a.corner);
        });
        ui.horizontal(|ui| {
            ui.label(i.tr("W × H × D"));
            triple(ui, &mut a.size);
        });
        ui.horizontal(|ui| {
            ui.label(i.tr("Extra length"));
            ui.add(egui::DragValue::new(&mut a.extra).range(-1.0..=1000.0))
                .on_hover_text(i.tr("Negative: the project's default"));
        });
        ui.horizontal(|ui| {
            for (label, x) in [
                ("Routing range", AidAsk::Range),
                ("Wiring cut-out", AidAsk::Cutout),
                ("Clamp", AidAsk::Clamp),
            ] {
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr(label)))
                    .clicked()
                {
                    ask = Some(x);
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(i.tr("At"));
            triple(ui, &mut a.at);
        });
        ui.horizontal(|ui| {
            ui.label(i.tr("Bundle diameter"));
            ui.add(egui::DragValue::new(&mut a.limits.0).range(0.0..=500.0));
            ui.add(egui::DragValue::new(&mut a.limits.1).range(0.0..=500.0));
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Tie")))
                .clicked()
            {
                ask = Some(AidAsk::Binding("tie"));
            }
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Protection")))
                .clicked()
            {
                ask = Some(AidAsk::Binding("protection"));
            }
            if ui.button(i.tr("Check bundles")).clicked() {
                ask = Some(AidAsk::CheckBundles);
            }
        });
        ui.separator();
        // RTE-018, RTE-023, RTE-022, RTE-026.
        ui.horizontal(|ui| {
            ui.label(i.tr("Connection filter"));
            ui.add(egui::TextEdit::singleline(&mut a.filter).desired_width(120.0));
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Filter the selection")))
                .clicked()
            {
                ask = Some(AidAsk::Filter(None));
            }
        });
        ui.horizontal(|ui| {
            if ui
                .add_enabled(
                    edit,
                    egui::Button::new(i.tr("Entry point into routing path network")),
                )
                .on_hover_text(
                    i.tr(
                        "The selected devices' connections enter at the path nearest the point At",
                    ),
                )
                .clicked()
            {
                ask = Some(AidAsk::Entry);
            }
            if ui.button(i.tr("Fill capacity")).clicked() {
                ask = Some(AidAsk::ToggleFill);
            }
        });
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut a.source)
                    .hint_text("-K1:A1")
                    .desired_width(80.0),
            );
            ui.add(
                egui::TextEdit::singleline(&mut a.target)
                    .hint_text("-K2:A1")
                    .desired_width(80.0),
            );
            if ui
                .add_enabled(edit, egui::Button::new(i.tr("Routing connection")))
                .clicked()
            {
                ask = Some(AidAsk::InsertConnection);
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(i.tr("Edge"));
            triple(ui, &mut a.edge);
            ui.checkbox(&mut a.reverse, i.tr("Reversed"));
        });
        // MFG-046: the segment or elbow (from 1) and the radius piping run edits use; the
        // point At is the offset.
        ui.horizontal(|ui| {
            ui.label(i.tr("Segment or elbow"));
            ui.add(egui::DragValue::new(&mut a.segment).range(1..=1000));
            ui.label(i.tr("Bend radius"));
            ui.add(egui::DragValue::new(&mut a.radius).range(0.0..=10_000.0));
        });
        for (id, label, kind) in aids {
            ui.horizontal(|ui| {
                ui.label(label);
                if *kind == AidKind::Run {
                    for (text, x) in [
                        ("Change bending positions", AidAsk::MoveSegment(*id)),
                        ("New bending position", AidAsk::InsertBend(*id)),
                        ("Delete bending position", AidAsk::DeleteBend(*id)),
                        ("Bend radius", AidAsk::BendRadius(*id)),
                    ] {
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr(text)))
                            .clicked()
                        {
                            ask = Some(x);
                        }
                    }
                }
                if *kind == AidKind::Path && ui.button(i.tr("Properties")).clicked() {
                    ask = Some(AidAsk::Properties(*id));
                }
                if *kind == AidKind::Curve {
                    if ui
                        .add_enabled(edit, egui::Button::new(i.tr("New control point")))
                        .clicked()
                    {
                        ask = Some(AidAsk::AddPoint(*id));
                    }
                    for (text, end) in [("Align start", false), ("Align end", true)] {
                        if ui
                            .add_enabled(edit, egui::Button::new(i.tr(text)))
                            .clicked()
                        {
                            ask = Some(AidAsk::Align(*id, end));
                        }
                    }
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Filter")))
                    .clicked()
                {
                    ask = Some(AidAsk::Filter(Some(*id)));
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Delete")))
                    .clicked()
                {
                    ask = Some(AidAsk::DeleteAid(*id));
                }
            });
        }
    });
    ask
}

/// The aids of layout space `space`, labelled for the section: curves and piping runs
/// editable, free ones named by their connection.
pub fn listed(
    doc: &seized_core::object::Document,
    space: ObjectId,
) -> Vec<(ObjectId, String, AidKind)> {
    use seized_core::free_route3d as fr;
    use seized_core::routing3d as r3;
    let label = |o: &seized_core::object::Object| match o.class.as_str() {
        ra::CURVE_CLASS if fr::is_free(o) => "Free curve".to_string(),
        ra::CURVE_CLASS => "Curve".to_string(),
        fr::RUN_CLASS => {
            let run = fr::Run::of(o);
            let tight = fr::connection_of(doc, o.id)
                .and_then(|k| doc.get(k))
                .and_then(|k| fr::min_radius(doc, k))
                .map_or(0, |min| run.tight(min, 0.0).len());
            if tight > 0 {
                format!("Piping run, {} elbows, {tight} too tight", run.elbows())
            } else {
                format!("Piping run, {} elbows", run.elbows())
            }
        }
        r3::PATH_CLASS => format!("Routing path, {:.0} mm", r3::automatic_length(o)),
        ra::RANGE_CLASS => "Routing range".to_string(),
        ra::CUTOUT_CLASS => "Wiring cut-out".to_string(),
        _ => match o.text(ra::ACCESSORY_KIND_KEY) {
            "clamp" => "Clamp".into(),
            "tie" => "Tie".into(),
            _ => "Protection".into(),
        },
    };
    doc.children(space)
        .filter(|o| {
            matches!(
                o.class.as_str(),
                ra::CURVE_CLASS
                    | ra::RANGE_CLASS
                    | ra::CUTOUT_CLASS
                    | ra::ACCESSORY_CLASS
                    | fr::RUN_CLASS
                    | r3::PATH_CLASS
            )
        })
        .map(|o| {
            let kind = match o.class.as_str() {
                ra::CURVE_CLASS => AidKind::Curve,
                fr::RUN_CLASS => AidKind::Run,
                r3::PATH_CLASS => AidKind::Path,
                _ => AidKind::Other,
            };
            (o.id, label(o), kind)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aids_are_placed_edited_and_checked_from_the_navigator() {
        // RTE-014…017, RTE-007 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.run_aid(AidAsk::Curve).unwrap();
        s.run_aid(AidAsk::Range).unwrap();
        s.run_aid(AidAsk::Cutout).unwrap();
        s.run_aid(AidAsk::Clamp).unwrap();
        s.aids_ui.at = (100.0, 50.0, 0.0);
        s.run_aid(AidAsk::Binding("tie")).unwrap();
        let doc = &s.session().unwrap().doc;
        let aids = listed(doc, space);
        assert_eq!(aids.len(), 5);
        let curve = aids
            .iter()
            .find(|(_, _, k)| *k == AidKind::Curve)
            .unwrap()
            .0;
        s.aids_ui.at = (150.0, 20.0, 0.0);
        s.run_aid(AidAsk::AddPoint(curve)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(ra::curve_points(doc.get(curve).unwrap()).len(), 4);
        s.run_aid(AidAsk::Align(curve, true)).unwrap();
        let doc = &s.session().unwrap().doc;
        let dir = ra::end_direction(&ra::curve_points(doc.get(curve).unwrap()), true);
        assert!((dir - v3(0.0, 0.0, 1.0)).length() < 1e-6);
        s.run_aid(AidAsk::CheckBundles).unwrap();
        assert!(s.status.contains("fits"), "{}", s.status);
        s.run_aid(AidAsk::DeleteAid(curve)).unwrap();
        assert_eq!(listed(&s.session().unwrap().doc, space).len(), 4);
    }

    #[test]
    fn route_control_from_the_navigator() {
        // RTE-018, RTE-022, RTE-023, RTE-026 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, duct, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        // RTE-022: a routing connection typed as DT:point pairs, routed at once.
        s.aids_ui.source = "-K1:A1".into();
        s.aids_ui.target = "-K2:A1".into();
        s.run_aid(AidAsk::InsertConnection).unwrap();
        let doc = &s.session().unwrap().doc;
        let inserted = doc
            .of_class(seized_core::connection::CLASS)
            .find(|k| k.get(seized_core::route_control3d::INSERTED_KEY).is_some())
            .unwrap()
            .id;
        assert!(seized_core::routing::routing_connection_of(doc, inserted).is_some());
        s.aids_ui.source = "-K9:A1".into();
        assert!(s.run_aid(AidAsk::InsertConnection).is_err());
        // RTE-018: the selected duct filtered.
        s.selection3d = vec![duct];
        s.aids_ui.filter = "Red".into();
        s.run_aid(AidAsk::Filter(None)).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            doc.get(duct)
                .unwrap()
                .text(seized_core::route3d::FILTER_KEY),
            "Red"
        );
        // RTE-023: the selected device's connections enter at the duct.
        let device = seized_core::placement3d::items_in(doc, s.view3d.layout_space.unwrap())
            .into_iter()
            .find(|o| o.text(seized_core::identifier::Block::Device.key()) == "K1")
            .map(|o| o.id);
        if let Some(d) = device {
            s.selection3d = vec![d];
            s.run_aid(AidAsk::Entry).unwrap();
        }
        // RTE-026: the fill view draws.
        s.run_aid(AidAsk::ToggleFill).unwrap();
        assert!(s.view3d.show_fill);
        s.sync_view3d();
    }

    #[test]
    fn free_routes_and_piping_runs_from_the_navigator() {
        // RTE-021, MFG-046 through the application: free routing from the wiring manager,
        // a curve edit and a piping run edit each routing the connection again.
        use seized_core::command::Change;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, k) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        let set = |s: &mut crate::actions::tests::Checked, key: &str, v: Value| {
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit_system("set", vec![Change::set(k, key, v)])
                .unwrap();
        };
        set(
            &mut s,
            seized_core::connection::ADMINISTRATION_KEY,
            Value::Int(2),
        );
        let def = "general/general_special_functions/connection/connection_definition/";
        set(
            &mut s,
            seized_core::connection::DEFINITION_KEY,
            Value::Text(format!("{def}conductor_wire")),
        );
        let length = |s: &crate::actions::tests::Checked| {
            let doc = &s.session().unwrap().doc;
            seized_core::routing::routing_connection_of(doc, k)
                .unwrap()
                .get(seized_core::routing::LENGTH_KEY)
                .and_then(Value::as_dec)
                .unwrap()
        };
        assert_eq!(s.free_route_connections_3d(&[k]).unwrap().routed, 1);
        let space = s.view3d.layout_space.unwrap();
        let doc = &s.session().unwrap().doc;
        let (curve, label, _) = listed(doc, space)
            .into_iter()
            .find(|(_, _, kind)| *kind == AidKind::Curve)
            .unwrap();
        assert_eq!(label, "Free curve");
        let before = length(&s);
        s.aids_ui.at = (350.0, 950.0, 0.0);
        s.run_aid(AidAsk::AddPoint(curve)).unwrap();
        assert!(
            length(&s) > before + 100.0,
            "rerouted along the edited curve"
        );
        // A pipe: a piping run, a bend inserted on its second segment.
        set(
            &mut s,
            seized_core::connection::DEFINITION_KEY,
            Value::Text(format!("{def}pipe")),
        );
        s.free_route_connections_3d(&[k]).unwrap();
        let doc = &s.session().unwrap().doc;
        let (run, _, _) = listed(doc, space)
            .into_iter()
            .find(|(_, _, kind)| *kind == AidKind::Run)
            .unwrap();
        assert!(
            listed(doc, space).iter().all(|(_, l, _)| l != "Free curve"),
            "replaced"
        );
        let elbows = |s: &crate::actions::tests::Checked| {
            seized_core::free_route3d::Run::of(s.session().unwrap().doc.get(run).unwrap()).elbows()
        };
        let (n, before) = (elbows(&s), length(&s));
        s.aids_ui.segment = 2;
        s.aids_ui.at = (0.0, 0.0, 40.0);
        s.run_aid(AidAsk::InsertBend(run)).unwrap();
        assert_eq!(elbows(&s), n + 4);
        assert!(length(&s) > before, "rerouted along the bent run");
        s.aids_ui.segment = 1;
        s.aids_ui.radius = 15.0;
        s.run_aid(AidAsk::BendRadius(run)).unwrap();
        s.run_aid(AidAsk::DeleteBend(run)).unwrap();
        assert_eq!(elbows(&s), n + 3);
        s.sync_view3d();
    }
}
