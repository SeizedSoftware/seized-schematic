//! Pipings in the application (T7.35, ADR-0114; spec PRE-046…048): placing piping
//! definition points, for a piping planning object or without, and editing a piping's route.

use seized_core::action::ActionRegistry;
use seized_core::connection;
use seized_core::object::ObjectId;
use seized_core::piping;
use seized_geom::Point;

use crate::state::AppState;
use crate::tools::Tool;

impl AppState {
    /// The project-wide potential update, which also walks the pipings (ADR-0114).
    fn update_pipings(&mut self, label: &str) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("no project is open")?;
        let options = p.session.connections.clone();
        let changes = seized_core::potential::update(&p.session.doc, &options);
        p.session
            .commit_system(label, changes)
            .map_err(|e| e.to_string())
    }

    /// A click with the piping definition point tool (PRE-046): a point on the line, with
    /// planning object `object`'s pipe class and substance when given.
    pub fn place_piping_point(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        object: Option<ObjectId>,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let data = match object {
            Some(seg) => piping::planning_data(doc.get(seg).ok_or("the segment no longer exists")?),
            None => Vec::new(),
        };
        let (id, changes) = piping::place_on_line(doc, page, at, tol, &data)?
            .ok_or("Click a line of the piping")?;
        let label = self.i18n.tr("Piping definition point").to_string();
        self.commit_on_page(page, label.clone(), changes)?;
        self.update_pipings(&label)?;
        self.element_selection.ids = [id].into_iter().collect();
        Ok(())
    }

    /// Edit piping route (PRE-047): the piping of definition point `pdp` highlighted; clicks
    /// on lines take them out or back in.
    pub fn start_piping_route(&mut self, pdp: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        doc.get(pdp)
            .filter(|o| piping::is(o))
            .ok_or("Select a piping definition point")?;
        self.highlight = Some(crate::potential_ui::Highlight {
            tracked: crate::potential_ui::Tracked::Signal,
            marked: crate::potential_ui::Marked::By(piping::PDP_KEY),
            name: pdp.to_string(),
        });
        self.start_tool(Tool::EditPipingRoute { pdp });
        Ok(())
    }

    /// A click while editing the route of `pdp`'s piping: the connection under it toggled.
    pub fn toggle_piping_line(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        pdp: ObjectId,
    ) -> Result<(), String> {
        let s = self.session().ok_or("no project is open")?;
        let pages = [page].into_iter().collect();
        let hit = connection::derive(&s.doc, &pages, &s.connections)
            .into_iter()
            .find(|w| {
                w.lines.iter().any(|(a, b)| {
                    seized_core::connection_symbol::nearest_on_segment(*a, *b, at).distance(at)
                        <= tol
                })
            })
            .ok_or("Click a line")?;
        let key = (hit.source.min(hit.target), hit.source.max(hit.target));
        let c = connection::connections(&s.doc)
            .find(|c| c.key() == Some(key))
            .ok_or("Update the connections first")?
            .0
            .id;
        let change = piping::toggle(&s.doc, c)?;
        let label = self.i18n.tr("Edit piping route").to_string();
        self.commit_on_page(page, label.clone(), vec![change])?;
        self.update_pipings(&label)?;
        // The highlight follows the piping as it is now.
        self.highlight = Some(crate::potential_ui::Highlight {
            tracked: crate::potential_ui::Tracked::Signal,
            marked: crate::potential_ui::Marked::By(piping::PDP_KEY),
            name: pdp.to_string(),
        });
        Ok(())
    }

    /// The variant of `symbol` facing the flow under `at` on a P&I page (PRE-049), for the
    /// kinds of function that align; none elsewhere or without a known flow.
    pub(crate) fn flow_variant(
        &self,
        page: ObjectId,
        at: Point,
        symbol: &seized_core::symbol::Symbol,
    ) -> Option<seized_core::symbol::VariantName> {
        let s = self.session()?;
        let pid = s.doc.get(page).is_some_and(|p| {
            seized_core::page::PageRef(p).page_type()
                == seized_core::PageType::ProcessInstrumentation
        });
        let mut probe = seized_core::object::Object::new(seized_core::function::CLASS);
        probe.props.insert_raw(
            seized_core::function::DEFINITION_KEY,
            0,
            seized_core::value::Value::Text(symbol.function.clone()?),
        );
        if !pid || !piping::aligns_to_flow(&probe) {
            return None;
        }
        let flow = piping::flow_under(&s.doc, page, at, 2.0, &s.connections)?;
        piping::aligned_variant(symbol, flow)
    }

    /// The piping definition point selected on the page.
    fn selected_piping_point(&self) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        self.element_selection
            .ids
            .iter()
            .copied()
            .find(|id| doc.get(*id).is_some_and(piping::is))
    }
}

impl AppState {
    /// Delete in the pipings navigator (PRE-058): piping `name`'s definition points go; the
    /// update takes its data off the connections.
    pub fn delete_piping(&mut self, name: &str) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = piping::delete_piping(doc, name);
        if changes.is_empty() {
            return Err(format!("No piping is named {name}"));
        }
        let label = self.i18n.tr("Delete piping").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.update_pipings(&label)
    }

    /// Opens the page of piping definition point `id` with it selected (Go to (graphic)).
    pub fn go_to_piping_point(&mut self, id: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let o = doc.get(id).ok_or("the point no longer exists")?;
        let page = o.parent.ok_or("the point is not placed")?;
        let at = seized_core::component::insertion_point(o);
        self.open_page(page);
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        if let Some(at) = at {
            self.jump_to(page, at, false)?;
        }
        Ok(())
    }
}

/// What a click in the pipings navigator asks for.
enum Ask {
    GoTo(ObjectId),
    Route(ObjectId),
    Delete(String),
}

/// The pipings navigator (PRE-058): substance, piping name, state and their definition
/// points.
pub fn show(state: &mut AppState, ui: &mut eframe::egui::Ui) {
    use eframe::egui;
    let i = state.i18n.clone();
    let Some(s) = state.session() else {
        ui.label(i.tr("No project is open."));
        return;
    };
    let doc = &s.doc;
    let edit = state.can_edit();
    let tree = piping::tree(doc);
    let fmt = |v: &str| {
        if v.is_empty() {
            i.tr("(none)").to_string()
        } else {
            v.to_string()
        }
    };
    let mut ask: Option<Ask> = None;
    // The tree is sorted by substance first: each substance once, in order.
    let mut substances: Vec<&str> = tree.keys().map(|k| k.0.as_str()).collect();
    substances.dedup();
    egui::ScrollArea::vertical().show(ui, |ui| {
        if tree.is_empty() {
            ui.label(i.tr("No piping definition points"));
        }
        for substance in &substances {
            let rows: Vec<_> = tree.iter().filter(|(k, _)| k.0 == *substance).collect();
            egui::CollapsingHeader::new(fmt(substance))
                .id_salt(("substance", *substance))
                .default_open(true)
                .show(ui, |ui| {
                    for ((_, name, state_), points) in rows {
                        let head = if state_.is_empty() {
                            fmt(name)
                        } else {
                            format!("{} ({state_})", fmt(name))
                        };
                        let r = egui::CollapsingHeader::new(head)
                            .id_salt(("piping", *substance, name.as_str(), state_.as_str()))
                            .default_open(true)
                            .show(ui, |ui| {
                                for id in points.iter() {
                                    let page = doc
                                        .get(*id)
                                        .and_then(|o| o.parent)
                                        .and_then(|p| doc.get(p))
                                        .map(|p| seized_core::page::PageRef(p).name().to_string())
                                        .unwrap_or_default();
                                    let r = ui.selectable_label(false, format!("/{page}"));
                                    if r.double_clicked() {
                                        ask = Some(Ask::GoTo(*id));
                                    }
                                    r.context_menu(|ui| {
                                        if ui.button(i.tr("Go to (graphic)")).clicked() {
                                            ask = Some(Ask::GoTo(*id));
                                            ui.close();
                                        }
                                        if ui
                                            .add_enabled(
                                                edit,
                                                egui::Button::new(i.tr("Edit piping route")),
                                            )
                                            .clicked()
                                        {
                                            ask = Some(Ask::Route(*id));
                                            ui.close();
                                        }
                                    });
                                }
                            });
                        r.header_response.context_menu(|ui| {
                            if ui
                                .add_enabled(
                                    edit && !name.is_empty(),
                                    egui::Button::new(i.tr("Delete")),
                                )
                                .clicked()
                            {
                                ask = Some(Ask::Delete(name.clone()));
                                ui.close();
                            }
                        });
                    }
                });
        }
    });
    let r = match ask {
        Some(Ask::GoTo(id)) => state.go_to_piping_point(id),
        Some(Ask::Route(id)) => state
            .go_to_piping_point(id)
            .and_then(|()| state.start_piping_route(id)),
        Some(Ask::Delete(name)) => state.delete_piping(&name),
        None => Ok(()),
    };
    if let Err(e) = r {
        state.status = e;
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    r.register(
        ActionDef::new(
            "insert.piping_definition_point",
            "Piping definition point",
            "Place a piping definition point on a line: the piping's name, pipe class, substance and state",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            s.start_tool(Tool::PlacePipingPoint { object: None });
            Ok(())
        },
    );
    r.enabled_when("insert.piping_definition_point", AppState::can_edit);
    r.register(
        ActionDef::new(
            "edit.piping_route",
            "Edit piping route",
            "Highlight the piping of the selected piping definition point; clicks on lines take them out of it or back in",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| {
            let pdp = s
                .selected_piping_point()
                .ok_or_else(|| crate::actions::fail("Select a piping definition point".into()))?;
            s.start_piping_route(pdp).map_err(crate::actions::fail)
        },
    );
    r.register(
        ActionDef::new(
            "data.pipings_navigator",
            "Pipings",
            "Open the pipings navigator: substances, pipings, states and their definition points",
        ),
        |s: &mut AppState, _| {
            crate::dock::toggle_panel(&mut s.dock, &mut s.flyouts, crate::dock::Tab::Pipings);
            Ok(())
        },
    );
    r.enabled_when("data.pipings_navigator", AppState::has_project);
    r.enabled_when("edit.piping_route", |s| {
        s.can_edit() && s.selected_piping_point().is_some()
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::segments::Basic;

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
                seized_core::component::insertion_point(f)
                    .is_some_and(|p| (p.y - 150.0).abs() < 1.0)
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
            .create_segment(&crate::preplanning_ui::NewSegment {
                parent: None,
                definition: Basic::StructureSegment.builtin_name(),
                designation: "A1".into(),
            })
            .unwrap();
        let po = s
            .create_segment(&crate::preplanning_ui::NewSegment {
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
        s.toggle_piping_line(page, lines[1], 2.0, pdp).unwrap();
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
        use seized_core::command::Change;
        use seized_core::symbol::VariantName;
        use seized_core::value::Value;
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
        let v = s
            .flow_variant(page, Point::new(60.0, y), &pump)
            .expect("aligned");
        let points = &pump.variants[&v].points;
        assert!(points[1].at.x < points[0].at.x, "inlet left in {v:?}");
        // A coil does not align.
        let coil = seized_core::component::symbol(doc, "IEC_Symbol", 1).unwrap();
        assert!(s.flow_variant(page, Point::new(60.0, y), &coil).is_none());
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
        s.delete_piping("L1").unwrap();
        assert!(s.session().unwrap().doc.get(pdp).is_none());
        assert!(s.delete_piping("L1").is_err());
    }
}
