//! Connection points, routing paths and the routing path network in the application (T8.7,
//! ADR-0121; spec P3D-035, RTE-012, RTE-013, RTE-019, UI-012~).

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, Param};
use seized_core::command::Change;
use seized_core::object::{Document, Object, ObjectId};
use seized_core::placement3d as p3;
use seized_core::point_pattern3d as pp;
use seized_core::routing3d::{self as r3, RoutingDirection};
use seized_geom::model3d::Rigid;
use seized_geom::view3d::{Mesh, Vec3, v3};

use crate::state::AppState;

const POINT_COLOR: [f32; 4] = [0.9, 0.1, 0.1, 1.0];
const PATH_COLOR: [f32; 4] = [0.15, 0.35, 0.95, 1.0];
/// A connection point's cuboid and arrow (mm), a path's thickness.
const POINT_SIZE: f64 = 3.0;
const ARROW_LENGTH: f64 = 15.0;
const PATH_THICKNESS: f64 = 2.0;

/// A bar from `a` to `b` of `thickness`.
pub(crate) fn bar(a: Vec3, b: Vec3, thickness: f64, color: [f32; 4]) -> Option<Mesh> {
    let d = b - a;
    let len = d.length();
    if len <= 1e-9 {
        return None;
    }
    let x = d * (1.0 / len);
    let up = if x.z.abs() < 0.9 {
        v3(0.0, 0.0, 1.0)
    } else {
        v3(0.0, 1.0, 0.0)
    };
    let y = up.cross(x).normalized();
    let f = Rigid::from_frame(a, x, y, x.cross(y));
    let t = thickness / 2.0;
    let mut m = Mesh::cuboid(v3(0.0, -t, -t), v3(len, t, t), color);
    for p in &mut m.positions {
        *p = f.apply(*p);
    }
    Some(m)
}

/// The meshes of connection points `points` of items: red cuboids, and arrows for their
/// directions (RTE-012).
pub fn point_meshes(
    points: &[(ObjectId, r3::Point)],
    designations: bool,
    directions: bool,
) -> Vec<Mesh> {
    let mut out = Vec::new();
    for (_, p) in points {
        if designations {
            let h = POINT_SIZE / 2.0;
            let mut cube = Mesh::cuboid(v3(-h, -h, -h), v3(h, h, h), POINT_COLOR);
            for q in &mut cube.positions {
                *q = *q + p.position;
            }
            out.push(cube);
        }
        if directions {
            let end = p.position + p.direction * ARROW_LENGTH;
            out.extend(bar(p.position, end, 1.0, POINT_COLOR));
            // The two barbs of its head.
            let side = p.direction.cross(if p.direction.z.abs() < 0.9 {
                v3(0.0, 0.0, 1.0)
            } else {
                v3(0.0, 1.0, 0.0)
            });
            for side in [side, side * -1.0] {
                let barb = end + (side.normalized() - p.direction) * (ARROW_LENGTH / 5.0);
                out.extend(bar(end, barb, 1.0, POINT_COLOR));
            }
        }
    }
    out
}

/// The meshes of layout space `space`'s routing path network, blue (RTE-013).
pub fn network_meshes(doc: &Document, space: ObjectId, tolerance: f64) -> Vec<Mesh> {
    let net = r3::network(doc, space, tolerance);
    net.edges
        .iter()
        .filter_map(|e| bar(net.nodes[e.a], net.nodes[e.b], PATH_THICKNESS, PATH_COLOR))
        .collect()
}

fn placement(doc: &Document, id: ObjectId) -> Result<&Object, String> {
    doc.get(id)
        .filter(|o| p3::is_item(o))
        .ok_or_else(|| "Select a 3D placement".to_string())
}

/// The report of Generate (RTE-019): what each layout space's network was made from, and
/// whether it hangs together.
pub fn report_window(state: &mut AppState, ctx: &egui::Context) {
    let Some(reports) = &state.network_report else {
        return;
    };
    let i = state.i18n.clone();
    let mut open = true;
    egui::Window::new(i.tr("Routing path network"))
        .open(&mut open)
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            let doc = state.session().map(|s| &s.doc);
            egui::Grid::new("network_report")
                .striped(true)
                .show(ui, |ui| {
                    for h in [
                        "Layout space",
                        "Wire ducts",
                        "Routing paths",
                        "Routing aids",
                        "Separate networks",
                    ] {
                        ui.strong(i.tr(h));
                    }
                    ui.end_row();
                    for r in reports {
                        let name = doc.and_then(|d| d.get(r.space));
                        ui.label(
                            name.map(seized_core::layout_space::label)
                                .unwrap_or_default(),
                        );
                        for n in [r.ducts, r.manual_paths, r.aids, r.networks] {
                            ui.label(n.to_string());
                        }
                        ui.end_row();
                    }
                });
            if reports.iter().any(|r| r.networks > 1) {
                ui.label(i.tr("Wires do not get from one separate network to another."));
            }
        });
    if !open {
        state.network_report = None;
    }
}

/// Whether a network of the project is outdated, for its root object, the document's revision
/// and the bits of the tolerance.
pub(crate) type NetworkState = ((ObjectId, u64, u64), bool);

impl AppState {
    /// The project's duct tolerance (RTE-019).
    pub fn routing_tolerance(&self) -> f64 {
        match self.settings.get(r3::TOLERANCE_SETTING) {
            Ok(seized_core::value::Value::Dec(x)) => *x,
            _ => r3::DEFAULT_TOLERANCE,
        }
    }

    fn commit_routing(&mut self, label: &str, changes: Vec<Change>) -> Result<(), String> {
        let label = self.i18n.tr(label).to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit(&label, changes)
            .map_err(|e| e.to_string())
    }

    fn open_space(&self) -> Result<ObjectId, String> {
        self.view3d
            .layout_space
            .ok_or_else(|| "Open a layout space".to_string())
    }

    /// The layout spaces Generate works on: those chosen in the navigator, else the open one.
    fn network_spaces(&self) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let is_space = |id: &ObjectId| {
            s.doc
                .get(*id)
                .is_some_and(|o| o.class == seized_core::layout_space::CLASS)
        };
        let chosen = self.layout_space_selection.iter().copied();
        let chosen: Vec<ObjectId> = chosen.filter(is_space).collect();
        if chosen.is_empty() {
            self.view3d
                .layout_space
                .filter(is_space)
                .into_iter()
                .collect()
        } else {
            chosen
        }
    }

    /// Generate routing path network (RTE-019) for the chosen layout spaces, each its own:
    /// one report for them all.
    pub fn generate_network(&mut self) -> Result<(), String> {
        let spaces = self.network_spaces();
        if spaces.is_empty() {
            return Err("Open a layout space".into());
        }
        let tol = self.routing_tolerance();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = spaces
            .iter()
            .map(|space| r3::generate(doc, *space, tol))
            .collect::<Result<Vec<Change>, String>>()?;
        let reports: Vec<r3::Report> = spaces
            .iter()
            .map(|space| r3::report(doc, *space, tol))
            .collect();
        self.commit_routing("Generate routing path network", changes)?;
        self.network_report = Some(reports);
        Ok(())
    }

    /// The main status bar's marker for the routing path network of any layout space
    /// (UI-012), computed once per document revision and tolerance.
    pub(crate) fn network_marker(&self) -> bool {
        let Some(p) = self.project.as_ref() else {
            return false;
        };
        let tolerance = self.routing_tolerance();
        let key = (p.root, p.session.doc.revision(), tolerance.to_bits());
        if let Some((k, outdated)) = self.network_cache.get()
            && k == key
        {
            return outdated;
        }
        let outdated = !r3::outdated_spaces(&p.session.doc, tolerance).is_empty();
        self.network_cache.set(Some((key, outdated)));
        outdated
    }

    /// Delete automatic routing paths (RTE-019) of the open layout space.
    pub fn delete_automatic_paths(&mut self) -> Result<(), String> {
        let space = self.open_space()?;
        self.commit_routing(
            "Delete automatic routing paths",
            vec![r3::delete_automatic(space)],
        )
    }

    /// Routing path (RTE-013) in the open layout space from `a` to `b`.
    pub fn add_routing_path(&mut self, a: Vec3, b: Vec3) -> Result<ObjectId, String> {
        let space = self.open_space()?;
        let o = r3::manual_path(space, a, b)?;
        let id = o.id;
        self.commit_routing("Routing path", vec![Change::Insert(o)])?;
        Ok(id)
    }

    /// Connection point > Define (P3D-035): point `designation` of placement `item` at `at`,
    /// wires leaving it along `direction` (layout space coordinates). An empty designation
    /// takes the next one.
    pub fn define_connection_point(
        &mut self,
        item: ObjectId,
        designation: &str,
        at: Vec3,
        direction: Vec3,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = placement(doc, item)?;
        let c = self.completion();
        let designation = match designation.trim() {
            "" => pp::next_designation(doc, o, &c),
            d => d.to_string(),
        };
        let local = p3::world(doc, o).inverse();
        let (at, direction) = (local.apply(at), local.apply_direction(direction));
        let outside = self.item_bounds(doc, o).is_some_and(|(lo, hi)| {
            [(at.x, lo.x, hi.x), (at.y, lo.y, hi.y), (at.z, lo.z, hi.z)]
                .iter()
                .any(|(v, lo, hi)| *v < lo - 1e-6 || *v > hi + 1e-6)
        });
        let changes = pp::define_point(doc, o, &designation, at, direction, &c);
        self.commit_routing("Define connection point", changes)?;
        self.status = format!(
            "{} {designation}",
            self.i18n.tr("Connection point defined:")
        );
        if outside {
            self.status = format!(
                "{}. {}",
                self.status,
                self.i18n.tr("It lies outside the item")
            );
        }
        Ok(())
    }

    /// Connection point > Change direction (P3D-035): wires leave point `point` of placement
    /// `item`, or all of its points, along `direction` (layout space coordinates).
    pub fn change_point_direction(
        &mut self,
        item: ObjectId,
        point: Option<ObjectId>,
        direction: Vec3,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = placement(doc, item)?;
        let c = self.completion();
        if r3::point_objects(doc, o, &c).is_empty() {
            return Err("The item has no connection points".into());
        }
        let direction = p3::world(doc, o).inverse().apply_direction(direction);
        let changes = pp::set_direction(doc, o, point, direction, &c);
        self.commit_routing("Change direction", changes)
    }

    /// Change routing direction (P3D-035) of placements `items`.
    pub fn change_routing_direction(
        &mut self,
        items: &[ObjectId],
        d: RoutingDirection,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = r3::set_routing_direction(doc, items, d, &self.completion());
        self.commit_routing("Change routing direction", changes)
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    let in_space = |s: &AppState| s.view3d.layout_space.is_some();
    for (id, label, help, run) in [
        (
            "view.connection_points_3d",
            "Connection point designations",
            "Show the connection points of 3D placements as red cuboids with their designations, the placements see-through",
            (|s: &mut AppState| {
                s.view3d.show_points = !s.view3d.show_points;
                Ok(())
            }) as fn(&mut AppState) -> Result<(), String>,
        ),
        (
            "view.connection_directions_3d",
            "Connection point directions",
            "Show the direction wires leave each connection point in as a red arrow",
            |s: &mut AppState| {
                s.view3d.show_directions = !s.view3d.show_directions;
                Ok(())
            },
        ),
        (
            "view.routing_network_3d",
            "Routing path network",
            "Show the routing paths of the open layout space",
            |s: &mut AppState| {
                s.view3d.show_network = !s.view3d.show_network;
                Ok(())
            },
        ),
        (
            "view.drilling_view_3d",
            "Drilling view",
            "Show the drilling patterns' holes and the cut-outs through transparent placements",
            |s: &mut AppState| {
                s.view3d.drilling_view = !s.view3d.drilling_view;
                Ok(())
            },
        ),
        (
            "routing3d.generate",
            "Generate routing path network",
            "Join the wire ducts and routing paths of the chosen layout spaces, else of the open one, into their routing path networks",
            AppState::generate_network,
        ),
        (
            "routing3d.delete_automatic",
            "Delete automatic routing paths",
            "Remove the automatic routing paths of the open layout space",
            AppState::delete_automatic_paths,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, help).channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, _| run(s).map_err(crate::actions::fail),
        );
        r.enabled_when(id, in_space);
    }
    r.enabled_when("routing3d.generate", |s| {
        s.can_edit() && !s.network_spaces().is_empty()
    });
    r.enabled_when("routing3d.delete_automatic", move |s| {
        in_space(s) && s.can_edit()
    });
    for ((id, label), d) in ROUTING_DIRECTIONS.into_iter().zip(RoutingDirection::ALL) {
        r.register(
            ActionDef::new(
                id,
                label,
                "Set where the wires of the selected 3D placements look for the routing path network",
            )
            .channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, _| {
                let items = s.selected_items_3d();
                s.change_routing_direction(&items, d)
                    .map_err(crate::actions::fail)
            },
        );
        r.enabled_when(id, move |s| {
            in_space(s) && s.can_edit() && !s.selection3d.is_empty()
        });
    }
}

/// The actions changing the routing direction (P3D-035), by [`RoutingDirection::ALL`].
pub const ROUTING_DIRECTIONS: [(&str, &str); 5] = [
    (
        "routing3d.direction_automatic",
        "Routing direction: automatic",
    ),
    ("routing3d.direction_up", "Routing direction: up"),
    ("routing3d.direction_down", "Routing direction: down"),
    ("routing3d.direction_left", "Routing direction: left"),
    ("routing3d.direction_right", "Routing direction: right"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;

    #[test]
    fn points_and_paths_show_and_the_marker_follows_generation() {
        // RTE-012 AC: a red cuboid and an arrow at each point; RTE-013, RTE-019, UI-012~.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let space = s.new_layout_space().unwrap();
        let panel = s.place_free_panel(space, (600.0, 800.0, 3.0)).unwrap();
        s.define_connection_point(panel, "1", v3(10.0, 10.0, 3.0), v3(0.0, 0.0, 1.0))
            .unwrap();
        s.define_connection_point(panel, "", v3(20.0, 10.0, 3.0), v3(0.0, 0.0, 1.0))
            .unwrap();
        s.change_routing_direction(&[panel], RoutingDirection::Down)
            .unwrap();
        s.sync_view3d();
        let plain = s.view3d.scene.meshes.len();
        s.view3d.show_points = true;
        s.sync_view3d();
        let red = s.view3d.scene.meshes[plain..]
            .iter()
            .filter(|m| m.color == POINT_COLOR)
            .count();
        assert_eq!(red, 2, "two cuboids");
        let designations: Vec<&str> = s
            .view3d
            .points
            .iter()
            .map(|(_, p)| p.designation.as_str())
            .collect();
        assert_eq!(designations, ["1", "2"]);
        assert!(!s.network_marker(), "nothing to route on yet");
        let a = s
            .add_routing_path(v3(0.0, 0.0, 50.0), v3(200.0, 0.0, 50.0))
            .unwrap();
        s.sync_view3d();
        assert!(s.network_marker());
        s.generate_network().unwrap();
        s.view3d.show_network = true;
        s.sync_view3d();
        assert!(!s.network_marker());
        let blue = s
            .view3d
            .scene
            .meshes
            .iter()
            .filter(|m| m.color == PATH_COLOR)
            .count();
        assert_eq!(blue, 2, "the path split at its middle snap point");
        let doc = &s.session().unwrap().doc;
        assert!(doc.get(a).is_some());
    }
}

/// Routed connections without a wire colour or part (RTE-001).
const DEFAULT_WIRE_COLOR: [f32; 4] = [0.35, 0.35, 0.35, 1.0];
const LINE_THICKNESS: f64 = 0.8;
/// Paths and ducts reached by network tracking (RTE-020).
const TRACKED_COLOR: [f32; 4] = [1.0, 0.55, 0.0, 1.0];

/// The meshes of `space`'s routed connections (RTE-001): along their routes, in their wire
/// colour and at their wire part's diameter, else as thin lines.
pub fn route_meshes(doc: &Document, space: ObjectId) -> Vec<Mesh> {
    let space_text = space.to_string();
    let mut out = Vec::new();
    for r in doc
        .of_class(seized_core::routing::CLASS)
        .filter(|r| r.text(seized_core::route3d::SPACE_KEY) == space_text)
    {
        let Some(k) = r
            .text(seized_core::routing::ROUTED_KEY)
            .parse()
            .ok()
            .and_then(|id| doc.get(ObjectId(id)))
        else {
            continue;
        };
        let color = seized_core::route3d::wire_color(doc, k).unwrap_or(DEFAULT_WIRE_COLOR);
        let d = seized_core::route3d::wire_diameter(doc, k).unwrap_or(LINE_THICKNESS);
        for w in seized_core::route3d::route_points(r).windows(2) {
            out.extend(bar(w[0], w[1], d, color));
        }
    }
    // MFG-046: elbows bent tighter than their part allows, bright blue.
    for run in doc
        .children(space)
        .filter(|o| o.class == seized_core::free_route3d::RUN_CLASS)
    {
        let min = seized_core::free_route3d::connection_of(doc, run.id)
            .and_then(|k| doc.get(k))
            .and_then(|k| seized_core::free_route3d::min_radius(doc, k));
        let Some(min) = min else { continue };
        let r = seized_core::free_route3d::Run::of(run);
        for e in r.tight(min, 0.0) {
            let p = r.points[e + 1];
            let half = seized_geom::view3d::v3(TIGHT_SIZE / 2.0, 0.0, 0.0);
            out.extend(bar(p - half, p + half, TIGHT_SIZE, TIGHT_COLOR));
        }
    }
    out
}

/// Elbows below their part's minimum bending radius (MFG-046).
pub const TIGHT_COLOR: [f32; 4] = [0.2, 0.85, 1.0, 1.0];
const TIGHT_SIZE: f64 = 8.0;

/// The meshes of the network tracked from `from` (RTE-020).
pub fn tracking_meshes(
    doc: &Document,
    space: ObjectId,
    from: ObjectId,
    tolerance: f64,
) -> Vec<Mesh> {
    let reached = seized_core::route3d::tracked(doc, space, from, tolerance);
    let net = r3::network(doc, space, tolerance);
    net.edges
        .iter()
        .filter(|e| reached.contains(&e.source))
        .filter_map(|e| {
            bar(
                net.nodes[e.a],
                net.nodes[e.b],
                PATH_THICKNESS * 2.0,
                TRACKED_COLOR,
            )
        })
        .collect()
}

impl AppState {
    /// `route` (NEWS-029): the named connections, or every routable one, through ducts or
    /// freely (ADR-0136), which never uses a duct.
    fn route_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        let mut ids = Vec::new();
        for t in c
            .get("CONNECTIONS")
            .unwrap_or_default()
            .split(';')
            .map(str::trim)
            .filter(|t| !t.is_empty())
        {
            let id =
                ObjectId::parse(t).ok_or_else(|| fail(format!("{t} is not a connection id")))?;
            ids.push(id);
        }
        let summary = if c
            .get("MODE")
            .is_some_and(|m| m.eq_ignore_ascii_case("FREE"))
        {
            if ids.is_empty() {
                let doc = &self
                    .session()
                    .ok_or_else(|| fail("no project is open".into()))?
                    .doc;
                ids = seized_core::connection::connections(doc)
                    .filter(seized_core::route3d::routable)
                    .map(|k| k.0.id)
                    .collect();
            }
            self.free_route_connections_3d(&ids)
        } else {
            self.route_3d((!ids.is_empty()).then_some(&ids[..]))
        }
        .map_err(fail)?;
        self.status = format!("{} {}", summary.routed, self.i18n.tr("connections routed"));
        Ok(())
    }

    /// Route (RTE-002): every routable connection whose ends are placed in a layout space, or
    /// only connections `only`.
    pub fn route_3d(
        &mut self,
        only: Option<&[ObjectId]>,
    ) -> Result<seized_core::route3d::Summary, String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let o = seized_core::route3d::Options::from_settings(&self.settings);
        let c = self.completion();
        let (changes, summary) = seized_core::route3d::route(&p.session.doc, p.root, only, &o, &c);
        // Routing writes computed lengths and tracks: system changes, one undo step.
        let label = self.i18n.tr("Route").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())?;
        self.update_hose_lengths()?;
        self.status = format!(
            "{} {}, {} {}",
            summary.routed,
            self.i18n.tr("routed"),
            summary.unrouted,
            self.i18n.tr("without a track")
        );
        Ok(summary)
    }

    /// Delete route (RTE-020): every 3D routing connection.
    pub fn delete_routes_3d(&mut self) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let ids: Vec<ObjectId> = doc
            .of_class(seized_core::routing::CLASS)
            .filter(|r| !r.text(seized_core::route3d::SPACE_KEY).is_empty())
            .filter_map(|r| {
                r.text(seized_core::routing::ROUTED_KEY)
                    .parse()
                    .ok()
                    .map(ObjectId)
            })
            .collect();
        let changes = seized_core::route3d::delete_routes(doc, &ids);
        let label = self.i18n.tr("Delete route").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, changes)
            .map_err(|e| e.to_string())
    }
}

pub fn register_routing(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "routing3d.route",
            "Route",
            "Route every connection whose ends are placed in a layout space through its routing path network",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.route_3d(None).map(|_| ()).map_err(crate::actions::fail),
    );
    r.enabled_when("routing3d.route", AppState::can_edit);
    const ROUTE: &[Param] = &[
        Param::optional(
            "MODE",
            "DUCT (default) routes through the routing path network; FREE routes without ducts",
            "DUCT",
        )
        .one_of(&["DUCT", "FREE"]),
        Param::optional(
            "CONNECTIONS",
            "Connection ids separated by semicolons; every routable connection when empty",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "route",
            "Route connections",
            "Route 3D connections through cable ducts or freely",
        )
        .params(ROUTE)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.route_action(c),
    );
    r.enabled_when("route", AppState::can_edit);
    r.register(
        ActionDef::new(
            "routing3d.delete_routes",
            "Delete route",
            "Remove the routes of every connection routed in a layout space",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.delete_routes_3d().map_err(crate::actions::fail),
    );
    r.enabled_when("routing3d.delete_routes", AppState::can_edit);
}

#[cfg(test)]
pub(crate) mod routing_tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::identifier::Block;
    use seized_core::object::Object;
    use seized_core::value::Value;

    /// A project with a duct between two placed devices and a black wire joining them.
    pub(crate) fn wired(
        tmp: &std::path::Path,
    ) -> (crate::actions::tests::Checked, ObjectId, ObjectId) {
        let mut s = test_state(tmp);
        s.create_project(tmp, "P").unwrap();
        let space = s.new_layout_space().unwrap();
        s.place_free_panel(space, (1000.0, 1000.0, 3.0)).unwrap();
        let doc = &s.session().unwrap().doc;
        let surface = crate::devices3d_ui::surfaces(doc, space)[0].0;
        let duct = s
            .place_length_item(
                surface,
                seized_core::mechanics3d::LengthKind::WireDuct,
                (40.0, 60.0),
                ((0.0, 500.0), (800.0, 500.0)),
            )
            .unwrap();
        let root = s.project.as_ref().unwrap().root;
        let mut fs = Vec::new();
        for dt in ["K1", "K2"] {
            let mut f = Object::new(seized_core::function::CLASS);
            f.parent = Some(root);
            f.props
                .insert_raw(Block::Device.key(), 0, Value::Text(dt.into()));
            f.props.insert_raw(
                seized_core::symbol::POINT_DESIGNATION,
                1,
                Value::Text("A1".into()),
            );
            fs.push(f.id);
            s.project
                .as_mut()
                .unwrap()
                .session
                .commit_system("f", vec![Change::Insert(f)])
                .unwrap();
        }
        s.place_devices_3d(
            surface,
            &fs[..1],
            (100.0, 600.0),
            &Default::default(),
            (40.0, 80.0, 60.0),
        )
        .unwrap();
        s.place_devices_3d(
            surface,
            &fs[1..],
            (600.0, 600.0),
            &Default::default(),
            (40.0, 80.0, 60.0),
        )
        .unwrap();
        let mut k = Object::new(seized_core::connection::CLASS);
        k.parent = Some(root);
        for (key, v) in [
            (
                seized_core::connection::SOURCE_FUNCTION_KEY,
                Value::Text(fs[0].to_string()),
            ),
            (seized_core::connection::SOURCE_POINT_KEY, Value::Int(1)),
            (
                seized_core::connection::TARGET_FUNCTION_KEY,
                Value::Text(fs[1].to_string()),
            ),
            (seized_core::connection::TARGET_POINT_KEY, Value::Int(1)),
            (
                seized_core::connection_data::COLOR_KEY,
                Value::Text("BK".into()),
            ),
        ] {
            k.props.insert_raw(key, 0, v);
        }
        s.project
            .as_mut()
            .unwrap()
            .session
            .commit_system("k", vec![Change::Insert(k)])
            .unwrap();
        let k_id = s
            .session()
            .unwrap()
            .doc
            .of_class(seized_core::connection::CLASS)
            .next()
            .unwrap()
            .id;
        (s, duct, k_id)
    }

    #[test]
    fn a_routed_wire_is_drawn_black_and_tracking_highlights_the_duct() {
        // RTE-001 AC through the application; RTE-020 tracking.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, duct, _) = wired(tmp.path());
        let summary = s.route_3d(None).unwrap();
        assert_eq!(summary.routed, 1);
        s.sync_view3d();
        let black = [0.05, 0.05, 0.05, 1.0];
        assert!(s.view3d.scene.meshes.iter().any(|m| m.color == black));
        s.view3d.tracking = Some(duct);
        s.sync_view3d();
        assert!(
            s.view3d
                .scene
                .meshes
                .iter()
                .any(|m| m.color == TRACKED_COLOR)
        );
        s.delete_routes_3d().unwrap();
        s.sync_view3d();
        assert!(!s.view3d.scene.meshes.iter().any(|m| m.color == black));
    }

    #[test]
    fn the_route_action_routes_through_ducts_or_freely() {
        // NEWS-029 AC: route with FREE uses no duct in the track; DUCT does.
        use seized_core::action::Channel;
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, duct, k) = wired(tmp.path());
        let track = |s: &crate::actions::tests::Checked| {
            let doc = &s.session().unwrap().doc;
            seized_core::topology::track(
                seized_core::routing::routing_connection_of(doc, k).unwrap(),
            )
        };
        let mut c = seized_core::action::ActionContext::from([
            ("MODE", "DUCT"),
            ("CONNECTIONS", k.to_string().as_str()),
        ]);
        s.run_action(Some(Channel::CommandLine), "route", &mut c)
            .unwrap();
        assert!(track(&s).contains(&duct));
        let mut c = seized_core::action::ActionContext::from([("MODE", "FREE")]);
        s.run_action(Some(Channel::CommandLine), "route", &mut c)
            .unwrap();
        assert!(!track(&s).contains(&duct), "{:?}", track(&s));
        let mut c = seized_core::action::ActionContext::from([("CONNECTIONS", "x")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "route", &mut c)
                .is_err()
        );
    }
}
