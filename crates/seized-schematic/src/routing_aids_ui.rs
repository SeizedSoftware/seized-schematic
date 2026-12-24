//! Routing aids in the application (T8.17, T14.10, ADR-0133, ADR-0243; spec RTE-007,
//! RTE-014…018, RTE-026): the list in the layout space navigator, the Curve and Format tabs of
//! their properties, the bundle check and the fill capacity. They are placed and reshaped with
//! the mouse (`wiring_commands3d_ui.rs`).

use eframe::egui;
use seized_core::command::Change;
use seized_core::free_route3d as fr;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::routing_aids3d::{self as ra, Cuboid, CurvePoint};
use seized_core::routing3d as r3;
use seized_geom::view3d::Vec3;

use crate::i18n::I18n;
use crate::state::AppState;

/// The properties of a routing aid that has a shape: the Curve tab (RTE-014) or the Format tab
/// (RTE-016, RTE-017).
#[derive(Debug, Clone, PartialEq)]
pub struct AidProperties {
    pub id: ObjectId,
    pub shape: AidShape,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AidShape {
    /// The points, and whether its ends are connection points and stay where they are.
    Curve(Vec<CurvePoint>, bool),
    /// A range or cut-out; a cut-out is as deep as what it leads through.
    Cuboid(Cuboid, bool),
}

/// What the routing aids section of the navigator asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AidAsk {
    /// Selected in the view, with Ctrl added to the selection.
    Select(ObjectId, bool),
    Properties(ObjectId),
    /// RTE-018.
    Filter(ObjectId),
    Delete(ObjectId),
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

impl AppState {
    pub(crate) fn insert_aid(&mut self, label: &str, o: Object) -> Result<ObjectId, String> {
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

    /// Runs what the routing aids section asked for.
    pub fn run_aid(&mut self, ask: AidAsk) -> Result<(), String> {
        match ask {
            AidAsk::Select(id, toggle) => self.select_3d(&[id], toggle),
            AidAsk::Properties(id) => self.layout_space_properties(id),
            AidAsk::Filter(id) => self.open_connection_filter(vec![id])?,
            AidAsk::Delete(id) => self.delete_items_3d(&[id])?,
        }
        Ok(())
    }

    /// Check bundles (RTE-007): the bundles their ties and protections do not fit.
    pub fn check_bundles(&mut self) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let bad: Vec<ra::Bundle> = ra::bundles(doc, space)
            .into_iter()
            .filter(|b| !b.fits())
            .collect();
        self.status = if bad.is_empty() {
            self.i18n
                .tr("Every bundle fits its routing accessories")
                .to_string()
        } else {
            let texts: Vec<String> = bad
                .iter()
                .map(|b| format!("{:.1} mm ({:.1}…{:.1})", b.diameter, b.limits.0, b.limits.1))
                .collect();
            format!(
                "{}: {}",
                self.i18n.tr("Bundle diameter outside the limits"),
                texts.join(", ")
            )
        };
        if !bad.is_empty() {
            self.selection3d = bad.iter().map(|b| b.accessory).collect();
        }
        Ok(())
    }

    /// Update fill capacity (RTE-026): how full the ducts and paths are now, shown.
    pub fn update_fill(&mut self) -> Result<(), String> {
        let space = self.view3d.layout_space.ok_or("Open a layout space")?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let decimal = |key| self.settings.dec(key);
        let fills = seized_core::route_control3d::fill(
            doc,
            space,
            self.routing_tolerance(),
            decimal(seized_core::route_control3d::FILL_LIMIT_SETTING),
            decimal(seized_core::route_control3d::FILL_ALERT_SETTING),
        );
        self.view3d.fill = Some((space, fills));
        Ok(())
    }

    /// Opens the shape of routing aid `id`, if it has one to edit.
    pub(crate) fn open_aid_properties(&mut self, id: ObjectId) -> bool {
        let shape = self.session().and_then(|s| AidShape::of(s.doc.get(id)?));
        let found = shape.is_some();
        self.aid_properties = shape.map(|shape| AidProperties {
            id,
            shape,
            error: None,
        });
        found
    }

    /// Stores the shape of the routing aid dialog.
    pub fn apply_aid_properties(&mut self) -> Result<(), String> {
        let d = self
            .aid_properties
            .clone()
            .ok_or("The dialog is not open")?;
        match d.shape {
            AidShape::Curve(points, _) => self.edit_curve(d.id, |_| Ok(points)),
            AidShape::Cuboid(c, _) => self.commit_routing("Format", c.set(d.id)),
        }
    }

    /// Edits curve `id`'s points with `f` (RTE-015) and reroutes nothing itself: Route takes
    /// the changed network.
    pub(crate) fn edit_curve(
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
    pub(crate) fn edit_run(
        &mut self,
        id: ObjectId,
        f: impl FnOnce(&fr::Run) -> Result<fr::Run, String>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc
            .get(id)
            .filter(|o| o.class == fr::RUN_CLASS)
            .ok_or("Select a piping run")?;
        let changes = f(&fr::Run::of(o))?.set(id);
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
        match fr::connection_of(doc, shape) {
            Some(k) => self.route_3d(Some(&[k])).map(|_| ()),
            None => Ok(()),
        }
    }
}

/// The function point `text` (`DT:point`, e.g. `-K1:A1`) names.
pub(crate) fn end_of(
    doc: &Document,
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

impl AidShape {
    fn of(o: &Object) -> Option<AidShape> {
        match o.class.as_str() {
            ra::CURVE_CLASS => Some(AidShape::Curve(ra::curve_points(o), fr::is_free(o))),
            ra::RANGE_CLASS | ra::CUTOUT_CLASS => {
                Some(AidShape::Cuboid(Cuboid::of(o)?, o.class == ra::RANGE_CLASS))
            }
            _ => None,
        }
    }
}

/// The routing aids section of the layout space navigator: what it asks for. `aids` are those
/// of the open layout space with their labels.
pub fn section(
    ui: &mut egui::Ui,
    i: &I18n,
    edit: bool,
    aids: &[(ObjectId, String)],
    selected: &[ObjectId],
) -> Option<AidAsk> {
    let mut ask = None;
    egui::CollapsingHeader::new(i.tr("Routing aids")).show(ui, |ui| {
        if aids.is_empty() {
            ui.weak(i.tr("None yet: the menu Routing aids above the 3D view places them"));
        }
        for (id, label) in aids {
            let r = ui.selectable_label(selected.contains(id), label);
            if r.clicked() {
                ask = Some(AidAsk::Select(*id, ui.input(|x| x.modifiers.command)));
            }
            if r.double_clicked() {
                ask = Some(AidAsk::Properties(*id));
            }
            crate::widgets::form_context_menu(&r, |ui| {
                for (text, on, a) in [
                    ("Properties", true, AidAsk::Properties(*id)),
                    ("Connection filter", edit, AidAsk::Filter(*id)),
                    ("Delete", edit, AidAsk::Delete(*id)),
                ] {
                    if ui.add_enabled(on, egui::Button::new(i.tr(text))).clicked() {
                        ask = Some(a);
                        ui.close();
                    }
                }
            });
        }
    });
    ask
}

fn xyz(ui: &mut egui::Ui, v: &mut Vec3, edit: bool, names: [String; 3]) {
    for (x, name) in [&mut v.x, &mut v.y, &mut v.z].into_iter().zip(names) {
        ui.add_enabled(edit, egui::DragValue::new(x).max_decimals(2))
            .accessible_name(name);
    }
}

/// The Curve tab: the points and, returned, the control point to delete.
fn curve_tab(
    ui: &mut egui::Ui,
    i: &I18n,
    points: &mut [CurvePoint],
    free: bool,
    edit: bool,
) -> Option<usize> {
    let mut delete = None;
    let last = points.len().saturating_sub(1);
    egui::Grid::new("aid_curve").striped(true).show(ui, |ui| {
        for h in [
            "Point",
            "X",
            "Y",
            "Z",
            "Gradient X",
            "Gradient Y",
            "Gradient Z",
            "Bending factor",
            "",
        ] {
            ui.strong(i.tr(h));
        }
        ui.end_row();
        for (k, p) in points.iter_mut().enumerate() {
            let end = k == 0 || k == last;
            let name = match k {
                0 => i.tr("Start point").to_string(),
                k if k == last => i.tr("End point").to_string(),
                k => format!("{} {k}", i.tr("Control point")),
            };
            ui.label(&name);
            let of = |axis: &str| format!("{name} {axis}");
            let gradient = i.tr("Gradient");
            let gradients = ["X", "Y", "Z"].map(|a| of(&format!("{gradient} {a}")));
            xyz(
                ui,
                &mut p.at,
                edit && !(end && free),
                ["X", "Y", "Z"].map(of),
            );
            xyz(ui, &mut p.gradient, edit, gradients);
            let bending = egui::DragValue::new(&mut p.bending)
                .range(0.0..=100.0)
                .speed(0.01);
            ui.add_enabled(edit, bending)
                .accessible_name(of(i.tr("Bending factor")));
            if !end {
                // One control point has to stay.
                let button = egui::Button::new(i.tr("Delete"));
                if ui.add_enabled(edit && last > 2, button).clicked() {
                    delete = Some(k);
                }
            }
            ui.end_row();
        }
    });
    delete
}

/// The Format tab: the size, held at the bottom left corner.
fn format_tab(ui: &mut egui::Ui, i: &I18n, c: &mut Cuboid, depth: bool, edit: bool) {
    egui::Grid::new("aid_format").show(ui, |ui| {
        let sides = [
            ("Width", &mut c.size.x, true),
            ("Height", &mut c.size.y, true),
            ("Depth", &mut c.size.z, depth),
        ];
        for (label, v, on) in sides {
            let l = ui.label(i.tr(label));
            let value = egui::DragValue::new(v).range(0.1..=1e5).suffix(" mm");
            ui.add_enabled(edit && on, value).labelled_by(l.id);
            ui.end_row();
        }
    });
}

/// The dialog with the shape of a curve, range or cut-out.
pub fn properties_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut d) = state.aid_properties.take() else {
        return;
    };
    let i = state.i18n.clone();
    let edit = state.can_edit();
    let mut answer = None;
    let mut other = None;
    egui::Window::new(i.tr("Properties: Routing aid"))
        .id(egui::Id::unique("routing_aid_properties"))
        .collapsible(false)
        .show(ctx, |ui| {
            match &mut d.shape {
                AidShape::Curve(points, free) => {
                    ui.strong(i.tr("Curve"));
                    if let Some(k) = curve_tab(ui, &i, points, *free, edit) {
                        points.remove(k);
                    }
                }
                AidShape::Cuboid(c, depth) => {
                    ui.strong(i.tr("Format"));
                    format_tab(ui, &i, c, *depth, edit);
                }
            }
            if let Some(e) = &d.error {
                ui.colored_label(ui.visuals().error_fg_color, i.tr(e));
            }
            ui.horizontal(|ui| {
                if ui.button(i.tr("Further properties…")).clicked() {
                    other = Some(false);
                }
                if ui
                    .add_enabled(edit, egui::Button::new(i.tr("Connection filter…")))
                    .clicked()
                {
                    other = Some(true);
                }
            });
            answer = crate::app::ok_cancel(ui, &i, "OK");
        });
    let id = d.id;
    if answer == Some(false) {
        return;
    }
    state.aid_properties = Some(d);
    let done = match (answer, other) {
        (Some(_), _) if edit => state.apply_aid_properties(),
        (Some(_), _) => Ok(()),
        (None, Some(true)) => state.open_connection_filter(vec![id]),
        (None, Some(false)) => {
            state.block_properties(id);
            Ok(())
        }
        (None, None) => return,
    };
    match done {
        Ok(()) => state.aid_properties = None,
        Err(e) => {
            if let Some(d) = &mut state.aid_properties {
                d.error = Some(e);
            }
        }
    }
}

/// The actions of route control beside those of the mouse.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, Effect};
    type Run = fn(&mut AppState) -> Result<(), String>;
    let actions: [(&str, &str, &str, bool, Run); 4] = [
        (
            "routing3d.filter",
            "Connection filter",
            "Choose which connections may use the selected wire ducts, routing paths and aids",
            true,
            |s| s.open_connection_filter(s.selection3d.clone()),
        ),
        (
            "routing3d.check_bundles",
            "Check bundles",
            "Compare the wires through ties and protections with the diameters they take",
            false,
            AppState::check_bundles,
        ),
        (
            "routing3d.fill",
            "Update fill capacity",
            "Work out again how full the wire ducts and routing paths are, and show it",
            false,
            AppState::update_fill,
        ),
        (
            "view.fill_3d",
            "Fill capacity",
            "Show how full the wire ducts and routing paths are",
            false,
            |s| match s.view3d.fill.take() {
                Some(_) => Ok(()),
                None => s.update_fill(),
            },
        ),
    ];
    for (id, label, help, selection, run) in actions {
        let def = ActionDef::new(id, label, help).channels(crate::actions::NOT_ON_RIBBON);
        r.register(
            match id {
                "routing3d.check_bundles" => def.effect(Effect::Read),
                _ => def.ui_only(),
            },
            move |s: &mut AppState, _| run(s).map_err(crate::actions::fail),
        );
        r.enabled_when(id, move |s| {
            s.mouse_space().is_some() && (!selection || (s.can_edit() && !s.selection3d.is_empty()))
        });
    }
}

/// What routing aid or path `o` is called; none for other objects.
pub fn label(i: &I18n, doc: &Document, o: &Object) -> Option<String> {
    let text = match o.class.as_str() {
        ra::CURVE_CLASS if fr::is_free(o) => i.tr("Free curve"),
        ra::CURVE_CLASS => i.tr("Curve"),
        fr::RUN_CLASS => {
            let run = fr::Run::of(o);
            let tight = fr::connection_of(doc, o.id)
                .and_then(|k| fr::min_radius(doc, doc.get(k)?))
                .map_or(0, |min| run.tight(min, 0.0).len());
            let text = i
                .tr("Piping run, elbows: {n}")
                .replace("{n}", &run.elbows().to_string());
            return Some(match tight {
                0 => text,
                n => format!(
                    "{text}, {}",
                    i.tr("too tight: {n}").replace("{n}", &n.to_string())
                ),
            });
        }
        r3::PATH_CLASS => {
            let length = r3::automatic_length(o);
            return Some(format!("{}, {length:.0} mm", i.tr("Routing path")));
        }
        ra::RANGE_CLASS => i.tr("Routing range"),
        ra::CUTOUT_CLASS => i.tr("Wiring cut-out"),
        ra::ACCESSORY_CLASS => i.tr(match o.text(ra::ACCESSORY_KIND_KEY) {
            "clamp" => "Clamp",
            "tie" => "Tie",
            _ => "Protection",
        }),
        _ => return None,
    };
    Some(text.to_string())
}

/// The aids and routing paths of layout space `space` with their labels.
pub fn listed(i: &I18n, doc: &Document, space: ObjectId) -> Vec<(ObjectId, String)> {
    let aids = doc.children(space);
    aids.filter_map(|o| Some((o.id, label(i, doc, o)?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_geom::view3d::v3;

    #[test]
    fn the_connection_filter_of_a_duct_is_chosen_from_the_values_of_the_project() {
        // RTE-018 through the application.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, duct, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        s.settings
            .set_override(
                seized_core::routing::FILTER_VALUES_SETTING,
                seized_core::value::Value::Text("Red;Blue".into()),
            )
            .unwrap();
        s.selection3d = vec![duct];
        s.run_action(None, "routing3d.filter", &mut Default::default())
            .unwrap();
        s.topology_nav.filter.as_mut().unwrap().edit.values[0].1 = true;
        s.apply_connection_filter().unwrap();
        let filter = |s: &AppState| {
            let doc = &s.session().unwrap().doc;
            doc.get(duct)
                .unwrap()
                .text(seized_core::route3d::FILTER_KEY)
                .to_string()
        };
        assert_eq!(filter(&s), "Red");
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
        let i = s.i18n.clone();
        let of = |doc: &Document, class: &str| {
            let mut found = doc.children(space).filter(|o| o.class == class);
            found.next().map(|o| o.id)
        };
        let curve = of(doc, ra::CURVE_CLASS).unwrap();
        assert_eq!(listed(&i, doc, space), [(curve, "Free curve".to_string())]);
        let before = length(&s);
        s.edit_curve(curve, |p| Ok(ra::add_point(p, v3(350.0, 950.0, 0.0))))
            .unwrap();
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
        let run = of(doc, fr::RUN_CLASS).unwrap();
        assert!(of(doc, ra::CURVE_CLASS).is_none(), "replaced");
        let elbows = |s: &crate::actions::tests::Checked| {
            fr::Run::of(s.session().unwrap().doc.get(run).unwrap()).elbows()
        };
        let (n, before) = (elbows(&s), length(&s));
        s.edit_run(run, |r| r.insert_bend(1, v3(0.0, 0.0, 40.0)))
            .unwrap();
        assert_eq!(elbows(&s), n + 4);
        assert!(length(&s) > before, "rerouted along the bent run");
        s.edit_run(run, |r| r.delete_bend(0)).unwrap();
        assert_eq!(elbows(&s), n + 3);
        s.sync_view3d();
    }
}
