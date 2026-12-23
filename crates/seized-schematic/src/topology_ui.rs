//! Topology in the editor (T7.16, ADR-0110; spec CAB-040, CAB-041, CAB-042, CAB-053,
//! GED-051): placing routing points and drawing routing paths on topology pages, with the
//! property dialog after each insertion when the user setting says so.

use seized_core::action::ActionRegistry;
use seized_core::object::ObjectId;
use seized_core::page::{PageRef, PageType};
use seized_core::topology as tp;
use seized_geom::Point;

use crate::state::AppState;
use crate::tools::Tool;

impl AppState {
    /// Whether the selected page is a topology page.
    pub fn on_topology_page(&self) -> bool {
        self.selected_page
            .and_then(|p| self.session()?.doc.get(p))
            .is_some_and(|o| PageRef(o).page_type() == PageType::Topology)
    }

    /// After inserting a topology object (GED-051): its properties, when the user wants them.
    fn after_topology_insert(&mut self, id: ObjectId) {
        if self.settings.bool(tp::DIALOG_SETTING) {
            self.open_component(id);
        }
    }

    /// A click of the routing point or routing path tool on `page` (CAB-053).
    pub(crate) fn topology_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
    ) -> Result<(), String> {
        let c = self.completion();
        match self.tools.active.clone() {
            Tool::RoutingPoint { structure } => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let (id, changes) = tp::new_routing_point(doc, page, p, structure, &[], &c)?;
                let label = self.i18n.tr("Insert routing point").to_string();
                self.commit_on_page(page, label, changes)?;
                self.tools.on_page(page);
                self.after_topology_insert(id);
                Ok(())
            }
            Tool::PartialPath { up } => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let at = end_position(doc, page, p, tol).unwrap_or(p);
                let (id, changes) = seized_core::routing::next_partial_path(doc, page, at, up, &c)?;
                let label = self.i18n.tr("Insert partial routing path").to_string();
                self.commit_on_page(page, label, changes)?;
                self.tools.on_page(page);
                self.after_topology_insert(id);
                Ok(())
            }
            Tool::TopologyFunction { queue } => {
                let Some(source) = queue.first().copied() else {
                    self.tools.cancel();
                    return Ok(());
                };
                let doc = &self.session().ok_or("no project is open")?.doc;
                let own = doc.get(source).is_some_and(|o| {
                    tp::nav_kind(o).is_some() && !seized_core::function::Function(o).is_placed(doc)
                });
                let (id, changes) = if own {
                    (source, tp::place(doc, source, page, p)?)
                } else {
                    tp::new_topology_function(doc, page, source, p, &c)?
                };
                let label = self.i18n.tr("Insert topology function").to_string();
                // The symbol reference is Seized Schematic's to write.
                self.commit_on_page_with(page, label, Vec::new(), changes)?;
                self.tools.on_page(page);
                if let Tool::TopologyFunction { queue } = &mut self.tools.active {
                    queue.remove(0);
                    if queue.is_empty() {
                        self.tools.cancel();
                    }
                }
                self.after_topology_insert(id);
                Ok(())
            }
            Tool::RoutingPath { points, .. } => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                // The ends snap to the end object under the click.
                let end = end_position(doc, page, p, tol);
                let at = end.unwrap_or(p);
                self.tools.on_page(page);
                if let Tool::RoutingPath { points, .. } = &mut self.tools.active {
                    points.push(at);
                }
                // An end object after the start ends the path.
                if !points.is_empty() && end.is_some() {
                    return self.complete_routing_path(page);
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    /// Completes the routing path being drawn on `page` (CAB-041, CAB-053): refused unless
    /// both ends lie on end objects, the points kept to finish it otherwise.
    pub fn complete_routing_path(&mut self, page: ObjectId) -> Result<(), String> {
        let Tool::RoutingPath { points, existing } = self.tools.active.clone() else {
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let (id, changes) = match existing {
            Some(id) => (id, tp::place_path(doc, id, page, &points, &c)?),
            None => tp::new_path(doc, page, &points, &[], &c)?,
        };
        let label = self.i18n.tr("Insert routing path").to_string();
        self.commit_on_page(page, label, changes)?;
        if existing.is_some() {
            self.tools.cancel();
        } else if let Tool::RoutingPath { points, .. } = &mut self.tools.active {
            points.clear();
        }
        self.after_topology_insert(id);
        Ok(())
    }
}

/// Where the end object within `tol` of `p` is, for a click to snap to.
fn end_position(
    doc: &seized_core::object::Document,
    page: ObjectId,
    p: Point,
    tol: f64,
) -> Option<Point> {
    let end = tp::end_at(doc, page, p, tol)?;
    match seized_core::graphics::shape_of(doc.get(end)?)? {
        seized_geom::Shape::Point { at } => Some(*at),
        _ => None,
    }
}

/// Whether page `page` is a topology page.
pub fn is_topology_page(state: &AppState, page: ObjectId) -> bool {
    state
        .session()
        .and_then(|s| s.doc.get(page))
        .is_some_and(|o| PageRef(o).page_type() == PageType::Topology)
}

impl AppState {
    /// Functions dropped on topology page `page` (CAB-044): their topology functions, placed
    /// one per click.
    pub fn drop_on_topology(&mut self, page: ObjectId, ids: Vec<ObjectId>) {
        if ids.is_empty() {
            return;
        }
        self.open_page(page);
        self.start_tool(Tool::TopologyFunction { queue: ids });
    }

    /// A device of part `number` inserted on the topology page in focus (CAB-044): through
    /// the variant of its macro drawn for the topology, when it has one, else generated
    /// with its topology function on the cursor.
    pub fn insert_topology_device(&mut self, number: &str, variant: &str) -> Result<(), String> {
        let code = seized_core::function::Representation::Topology.code();
        if let Some((file, _)) = self.part_macro(number, variant)
            && file.is_file()
            && let Some(v) = seized_store::macro_file::variants(&file)?
                .into_iter()
                .find(|v| v.representation == Some(code))
        {
            return self.insert_part_macro(&file, Some(v.letter), number, variant);
        }
        let functions = self.generate_device(number, variant, &[], true)?;
        let main = *functions.first().ok_or("The device has no functions")?;
        self.start_tool(Tool::TopologyFunction { queue: vec![main] });
        Ok(())
    }

    /// The unplaced topology function of multi-line function `main` (CAB-058).
    pub fn new_unplaced_target(&mut self, main: ObjectId) -> Result<(), String> {
        let p = self.project.as_ref().ok_or("no project is open")?;
        let (_, changes) =
            tp::new_unplaced_topology_function(&p.session.doc, p.root, main, &self.completion())?;
        self.topology_step("Insert topology function", changes)
    }

    /// Backspace in the routing path command before its first point (CAB-047): the partial
    /// routing path upwards, then downwards, then the path again.
    pub fn next_path_kind(&mut self) -> bool {
        let next = match &self.tools.active {
            Tool::RoutingPath {
                points,
                existing: None,
            } if points.is_empty() => Tool::PartialPath { up: true },
            Tool::PartialPath { up: true } => Tool::PartialPath { up: false },
            Tool::PartialPath { up: false } => Tool::RoutingPath {
                points: Vec::new(),
                existing: None,
            },
            _ => return false,
        };
        self.start_tool(next);
        true
    }

    /// Place > topology (CAB-058, CAB-063): the unplaced ones of `ids` on the topology page
    /// in focus, points and functions one per click, a single path by drawing it.
    pub fn place_topology(&mut self, ids: &[ObjectId]) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let unplaced: Vec<ObjectId> = ids
            .iter()
            .copied()
            .filter(|id| {
                doc.get(*id)
                    .is_some_and(|o| !seized_core::function::Function(o).is_placed(doc))
            })
            .collect();
        let (paths, points): (Vec<ObjectId>, Vec<ObjectId>) = unplaced
            .into_iter()
            .partition(|id| doc.get(*id).is_some_and(tp::is_path));
        if points.is_empty() && paths.is_empty() {
            return Err("Select unplaced topology objects".into());
        }
        if !self.on_topology_page() {
            return Err("Open the topology page to place them on".into());
        }
        // Generated paths follow the functions they join.
        self.start_tool(match (points.is_empty(), paths.first()) {
            (true, Some(path)) => Tool::RoutingPath {
                points: Vec::new(),
                existing: Some(*path),
            },
            _ => Tool::TopologyFunction { queue: points },
        });
        Ok(())
    }

    /// Place > automatic (CAB-055, CAB-063): what was generated for structure routing point
    /// `point`, beside it.
    pub fn place_topology_automatically(&mut self, point: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let page = doc.get(point).and_then(|o| o.parent);
        let changes =
            seized_core::topology_structures::place_automatically(doc, point, &self.completion())?;
        if changes.is_empty() {
            return Err("There is nothing to place".into());
        }
        let label = self.i18n.tr("Place topology functions").to_string();
        // The symbol references are Seized Schematic's to write.
        self.commit_on_page_with(
            page.ok_or("Place the structure routing point first")?,
            label,
            Vec::new(),
            changes,
        )
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    // CAB-044: the device navigator's selected functions as topology functions.
    r.register(
        ActionDef::new(
            "insert.topology_function",
            "Topology function",
            "Place the functions selected in the device navigator as topology functions, one per click",
        ),
        |s: &mut AppState, _| {
            let ids = s.device_nav.selected.clone();
            if ids.is_empty() {
                return Err(seized_core::action::ActionError::Failed(
                    "Select functions in the device navigator".into(),
                ));
            }
            s.start_tool(Tool::TopologyFunction { queue: ids });
            Ok(())
        },
    );
    r.enabled_when("insert.topology_function", |s| {
        s.can_edit() && s.on_topology_page() && !s.device_nav.selected.is_empty()
    });
    for (id, label, description, tool) in [
        (
            "insert.routing_point",
            "Routing point",
            "Place routing points on a topology page, one per click",
            Tool::RoutingPoint { structure: false },
        ),
        (
            "insert.structure_routing_point",
            "Structure routing point",
            "Place structure routing points, which stand for an identification structure, on a topology page",
            Tool::RoutingPoint { structure: true },
        ),
        (
            "insert.routing_path",
            "Routing path",
            "Draw a routing path from a routing point or topology function to another; Space completes it",
            Tool::RoutingPath {
                points: Vec::new(),
                existing: None,
            },
        ),
        (
            "insert.partial_routing_path_up",
            "Partial routing path upwards",
            "Continue the network on another level: place the path up on a routing point",
            Tool::PartialPath { up: true },
        ),
        (
            "insert.partial_routing_path_down",
            "Partial routing path downwards",
            "Continue the network on another level: place the path down on a routing point",
            Tool::PartialPath { up: false },
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description),
            move |s: &mut AppState, _| {
                s.start_tool(tool.clone());
                Ok(())
            },
        );
        r.enabled_when(id, |s| s.can_edit() && s.on_topology_page());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::{ActionContext, Channel};
    use seized_core::function::{Function, Representation};
    use seized_core::value::Value;

    #[test]
    fn routing_points_and_paths_are_placed_on_topology_pages() {
        // CAB-040: a symbol on a topology page is a topology function and draws no
        // autoconnect line; CAB-053: a path drawn from a routing point to it snaps to both;
        // CAB-041: one ending on empty area is refused; GED-051: the dialog follows.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s.create_page("1", PageType::Topology, "", "", "").unwrap();
        s.open_page(page);
        assert!(s.on_topology_page());
        // Two coils facing each other would autoconnect on a schematic page.
        let k1 = s
            .place_symbol(
                page,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        s.place_symbol(
            page,
            Point::new(100.0, 180.0),
            "IEC_Symbol",
            1,
            seized_core::symbol::VariantName::A,
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            Function(doc.get(k1).unwrap()).representation(),
            Representation::Topology
        );
        assert!(
            s.page_content(page).unwrap().connections.is_empty(),
            "no autoconnect lines"
        );
        s.run_action(
            Some(Channel::Ribbon),
            "insert.routing_point",
            &mut ActionContext::new(),
        )
        .unwrap();
        s.pick_with(page, Point::new(20.0, 200.0), 1.0, false)
            .unwrap();
        assert!(s.dialog.is_some(), "GED-051: the dialog opens");
        s.dialog = None;
        s.set_setting(tp::DIALOG_SETTING, Value::Bool(false))
            .unwrap();
        // Ending on empty area, the path is refused and goes on.
        s.run_action(
            Some(Channel::Ribbon),
            "insert.routing_path",
            &mut ActionContext::new(),
        )
        .unwrap();
        s.pick_with(page, Point::new(20.5, 200.0), 1.0, false)
            .unwrap();
        s.pick_with(page, Point::new(60.0, 230.0), 1.0, false)
            .unwrap();
        assert!(s.complete_tool().is_err(), "an end on empty area");
        // Ending on the coil, the path is drawn; its ends snapped.
        s.pick_with(page, Point::new(100.4, 200.3), 1.0, false)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let path = doc
            .children(page)
            .find(|o| tp::is_path(o))
            .expect("the path");
        let (a, b) = tp::ends(path).unwrap();
        assert!(tp::is_routing_point(doc.get(a).unwrap()));
        assert_eq!(b, k1);
        let Some(seized_geom::Shape::Polyline { points, .. }) =
            seized_core::graphics::shape_of(path)
        else {
            panic!("a polyline")
        };
        assert_eq!(points.first(), Some(&Point::new(20.0, 200.0)));
        assert_eq!(points.last(), Some(&Point::new(100.0, 200.0)));
        assert_eq!(points.len(), 3);
    }

    #[test]
    fn path_types_reach_routed_objects() {
        // CAB-048 acceptance through the dialog: paths typed "duct" and "platform", a
        // connection routed over them shows "duct;platform"; CAB-059: a typed routing
        // length is the path's length.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s.create_page("1", PageType::Topology, "", "", "").unwrap();
        s.open_page(page);
        s.set_setting(tp::DIALOG_SETTING, Value::Bool(false))
            .unwrap();
        s.run_action(
            Some(Channel::Ribbon),
            "insert.routing_point",
            &mut ActionContext::new(),
        )
        .unwrap();
        for x in [0.0, 100.0, 200.0] {
            s.pick_with(page, Point::new(x, 100.0), 1.0, false).unwrap();
        }
        let mut paths = Vec::new();
        for (x, kind) in [(0.0, "duct"), (100.0, "platform")] {
            s.run_action(
                Some(Channel::Ribbon),
                "insert.routing_path",
                &mut ActionContext::new(),
            )
            .unwrap();
            s.pick_with(page, Point::new(x, 100.0), 1.0, false).unwrap();
            s.pick_with(page, Point::new(x + 100.0, 100.0), 1.0, false)
                .unwrap();
            let doc = &s.session().unwrap().doc;
            let id = doc
                .children(page)
                .filter(|o| tp::is_path(o))
                .map(|o| o.id)
                .find(|id| !paths.contains(id))
                .unwrap();
            paths.push(id);
            s.open_component(id);
            let Some(crate::state::Dialog::Component(mut d)) = s.dialog.take() else {
                panic!("the dialog")
            };
            d.topology.path_type = kind.into();
            d.topology.routing_length = if kind == "duct" {
                "3000".into()
            } else {
                String::new()
            };
            s.apply_component(&d).unwrap();
        }
        let doc = &s.session().unwrap().doc;
        assert_eq!(tp::length(doc.get(paths[0]).unwrap()), Some(3000.0));
        assert_eq!(tp::length(doc.get(paths[1]).unwrap()), Some(100.0));
        let mut wire = seized_core::object::Object::new(seized_core::connection::CLASS);
        wire.parent = Some(page);
        let w = wire.id;
        s.commit_on_page(
            page,
            "route".into(),
            vec![
                seized_core::command::Change::Insert(wire),
                tp::set_track(w, &paths),
            ],
        )
        .unwrap();
        let doc = &s.session().unwrap().doc;
        let ctx = s.derived().unwrap();
        assert_eq!(
            seized_core::derived::value(&ctx, doc.get(w).unwrap(), tp::PATH_TYPES_KEY, 0),
            Some(Value::Text("duct;platform".into()))
        );
    }

    #[test]
    fn a_dropped_contactor_becomes_a_topology_function() {
        // CAB-044 acceptance: a multi-line contactor dragged from the device navigator onto
        // a topology page becomes a topology function of its device, its multi-line one
        // staying; a second is refused. CAB-060: Update gives a local pattern, stored on OK.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        s.set_setting(tp::DIALOG_SETTING, Value::Bool(false))
            .unwrap();
        let ml = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        let k = s
            .place_symbol(
                ml,
                Point::new(100.0, 200.0),
                "IEC_Symbol",
                1,
                seized_core::symbol::VariantName::A,
            )
            .unwrap();
        let topo = s.create_page("2", PageType::Topology, "", "", "").unwrap();
        s.drop_functions(topo, vec![k]);
        assert!(matches!(&s.tools.active, Tool::TopologyFunction { queue } if queue == &vec![k]));
        s.pick_with(topo, Point::new(40.0, 40.0), 1.0, false)
            .unwrap();
        assert_eq!(s.tools.active, Tool::Idle);
        let doc = &s.session().unwrap().doc;
        let t = doc
            .children(topo)
            .find(|o| tp::is_topology_function(o))
            .unwrap();
        let tid = t.id;
        assert_eq!(Function(t).representation(), Representation::Topology);
        let c = s.completion();
        assert_eq!(
            Function(t).device_key(&c),
            Function(doc.get(k).unwrap()).device_key(&c)
        );
        assert_eq!(
            Function(doc.get(k).unwrap()).representation(),
            Representation::MultiLine
        );
        s.drop_functions(topo, vec![k]);
        assert!(
            s.pick_with(topo, Point::new(80.0, 40.0), 1.0, false)
                .is_err(),
            "one per device"
        );
        s.tools.cancel();
        // The pattern tab: generated from the coil's designations, then made local.
        s.open_component(tid);
        let Some(crate::state::Dialog::Component(mut d)) = s.dialog.take() else {
            panic!("the dialog")
        };
        let p = d
            .topology
            .pattern
            .as_ref()
            .expect("a topology function has the pattern tab");
        assert!(!p.local);
        s.update_pattern(tid, d.topology.pattern.as_mut().unwrap());
        let p = d.topology.pattern.as_mut().unwrap();
        assert!(p.local && !p.rows.is_empty());
        p.rows[0].0.x = 12.0;
        let first = p.rows[0].0.designation.clone();
        s.apply_component(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        let o = doc.get(tid).unwrap();
        assert!(tp::local_pattern(o).is_some());
        let rows = tp::pattern(doc, o, &s.completion());
        let wanted = tp::Wanted {
            designation: first,
            ..Default::default()
        };
        assert_eq!(wanted.find(&rows).map(|p| p.x), Some(12.0));
    }
}
