//! Drawing on pipings (ADR-0114; spec PRE-046…052): piping definition points on lines,
//! editing a piping's route, direction arrows, gaps, interruptions and junctions, containers
//! and their connection points, and symbols that turn to fit the line they are moved over.

use std::cell::RefCell;

use eframe::egui;
use seized_core::command::Change;
use seized_core::connection;
use seized_core::connection_symbol::{self as cs, Placement};
use seized_core::object::{Object, ObjectId};
use seized_core::piping::{self, RouteEdit};
use seized_core::piping_drawing as drawing;
use seized_core::symbol::{Symbol, VariantName};
use seized_core::value::Value;
use seized_geom::{Point, Shape};

use crate::state::AppState;
use crate::tools::Tool;

/// What the tools keep between two frames: the project's revision, what was asked, and the
/// answer.
type Kept<Q, A> = RefCell<Option<(u64, Q, A)>>;

/// The answers the cursor needs in every frame, found anew when the project or the question
/// changes.
#[derive(Default)]
pub struct Working {
    candidates: Kept<(ObjectId, ObjectId, bool), Vec<connection::Segment>>,
    sign: Kept<(ObjectId, Option<ObjectId>, bool), Option<RouteEdit>>,
    /// Where the symbol being placed was last fitted into a line, and whether there was one.
    fitted: Kept<(ObjectId, [u64; 2], VariantName), bool>,
}

fn kept<Q: PartialEq, A: Clone>(
    slot: &Kept<Q, A>,
    revision: u64,
    question: Q,
    answer: impl FnOnce() -> A,
) -> A {
    if let Some((r, q, a)) = &*slot.borrow()
        && *r == revision
        && *q == question
    {
        return a.clone();
    }
    let a = answer();
    *slot.borrow_mut() = Some((revision, question, a.clone()));
    a
}

/// The definitions of containers' connection points (PRE-052).
const FLANGE: &str = "process_engineering/container/container_connection_point/container_connection_point/container_connection_point";

impl AppState {
    /// The project-wide potential update, which also walks the pipings (ADR-0114).
    pub(crate) fn update_pipings(&mut self, label: &str) -> Result<(), String> {
        let p = self.project.as_mut().ok_or("no project is open")?;
        let options = p.session.connections.clone();
        let changes = seized_core::potential::update(&p.session.doc, &options);
        p.session
            .commit_system(label, changes)
            .map_err(|e| e.to_string())
    }

    /// What a new piping definition point starts with: the data of planning object `object`,
    /// or of the placed point `object` it continues (PRE-058 Place).
    fn piping_data(&self, object: Option<ObjectId>) -> Result<Vec<(&'static str, Value)>, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let Some(id) = object else {
            return Ok(Vec::new());
        };
        let o = doc.get(id).ok_or("the segment no longer exists")?;
        if !piping::is(o) {
            return Ok(piping::planning_data(o));
        }
        Ok(piping::DATA_KEYS
            .into_iter()
            .chain(piping::PLANNED_KEYS)
            .chain([piping::PLANNING_OBJECT_KEY])
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .filter_map(|k| Some((k, o.get(k)?.clone())))
            .collect())
    }

    /// A click with the piping definition point tool (PRE-046): a point on the line, with
    /// planning object `object`'s data when given, else with its properties opened.
    pub fn place_piping_point(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        object: Option<ObjectId>,
    ) -> Result<(), String> {
        let data = self.piping_data(object)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) = piping::place_on_line(doc, page, at, tol, &data)?
            .ok_or("Click a line of the piping")?;
        let label = self.i18n.tr("Piping definition point").to_string();
        self.commit_on_page(page, label.clone(), changes)?;
        self.update_pipings(&label)?;
        self.element_selection.page = Some(page);
        self.element_selection.ids = [id].into_iter().collect();
        if object.is_none() {
            self.open_piping_point(id);
        }
        Ok(())
    }

    /// Whether a press-drag places piping definition points across lines.
    pub(crate) fn drags_piping_points(&self) -> bool {
        matches!(self.tools.active, Tool::PlacePipingPoint { .. })
    }

    /// A drag of the piping definition point tool across lines (PRE-046): one point on each,
    /// one step.
    pub(crate) fn place_piping_points_across(
        &mut self,
        page: ObjectId,
        from: Point,
        to: Point,
    ) -> Result<(), String> {
        let Tool::PlacePipingPoint { object } = self.tools.active else {
            return Ok(());
        };
        let data = self.piping_data(object)?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (ids, changes) = piping::place_across(doc, page, from, to, &data)?;
        if ids.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Piping definition point").to_string();
        self.commit_on_page(page, label.clone(), changes)?;
        self.update_pipings(&label)?;
        self.element_selection.page = Some(page);
        self.element_selection.ids = ids.into_iter().collect();
        Ok(())
    }

    /// The piping definition point the selection stands for: the one selected on the page,
    /// else the one selected in the pipings navigator, else the first of the piping planning
    /// object selected in the pre-planning navigator (PRE-047).
    pub(crate) fn selected_piping_point(&self) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        let point = |id: &ObjectId| doc.get(*id).is_some_and(piping::is);
        let on_page = self.element_selection.ids.iter().copied().find(point);
        on_page
            .or_else(|| self.pipings_nav.selected.iter().copied().find(point))
            .or_else(|| {
                let points = piping::points_of(doc, self.selected_segment()?);
                Some(piping::graphically_first(doc, &points)?.id)
            })
    }

    /// Edit piping route (PRE-047): the piping of definition point `pdp` highlighted, on its
    /// page; clicks on lines take them out or back in.
    pub fn start_piping_route(&mut self, pdp: ObjectId) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let page = doc
            .get(pdp)
            .filter(|o| piping::is(o))
            .ok_or("Select a piping definition point")?
            .parent;
        if let Some(page) = page {
            self.open_page(page);
        }
        self.highlight_piping(pdp);
        self.start_tool(Tool::EditPipingRoute { pdp });
        Ok(())
    }

    fn highlight_piping(&mut self, pdp: ObjectId) {
        self.highlight = Some(crate::potential_ui::Highlight {
            tracked: crate::potential_ui::Tracked::Signal,
            marked: crate::potential_ui::Marked::By(piping::PDP_KEY),
            name: pdp.to_string(),
        });
    }

    /// The connection of `page` whose line lies within `tol` of `at`.
    fn connection_under(&self, page: ObjectId, at: Point, tol: f64) -> Option<ObjectId> {
        let doc = &self.session()?.doc;
        connection::page_courses(doc, page)
            .into_iter()
            .filter_map(|(c, lines)| {
                let far = lines
                    .iter()
                    .map(|(a, b)| cs::nearest_on_segment(*a, *b, at).distance(at))
                    .min_by(f64::total_cmp)?;
                (far <= tol).then_some((c.id, far))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(id, _)| id)
    }

    /// A click while editing the route of `pdp`'s piping: the connection under it goes out
    /// of the piping or into it, with Shift held also past the component between them. With
    /// piping-oriented logic off, a section flowing against the piping gets a connection
    /// definition point with its source and target exchanged.
    pub fn edit_piping_route(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        pdp: ObjectId,
    ) -> Result<(), String> {
        let c = self
            .connection_under(page, at, tol)
            .ok_or("Click a line, after updating the connections")?;
        let extend = self.shift_held;
        let s = self.session().ok_or("no project is open")?;
        let options = s.connections.clone();
        let (_, changes) = piping::route_edit(&s.doc, pdp, c, extend, &options).ok_or(
            "This line cannot go into the piping: they do not meet. Hold Shift to go past a component",
        )?;
        let label = self.i18n.tr("Edit piping route").to_string();
        self.commit_on_page(page, label.clone(), changes)?;
        self.update_pipings(&label)?;
        if !options.piping_logic {
            let doc = &self.session().ok_or("no project is open")?.doc;
            let turned = piping::exchange_contradicting(doc, pdp, &options)?;
            if !turned.is_empty() {
                self.commit_on_page(page, label.clone(), turned)?;
                self.update_pipings(&label)?;
            }
        }
        self.highlight_piping(pdp);
        Ok(())
    }

    /// What route editing shows besides the piping's lines (PRE-047): the lines a click may
    /// add, in the colour of external symbols, and arrows showing which way the piping flows.
    pub(crate) fn route_preview(
        &self,
        page: ObjectId,
        bg: seized_core::color::Background,
    ) -> Vec<(Vec<Shape>, egui::Color32)> {
        let (Tool::EditPipingRoute { pdp }, Some(s)) = (&self.tools.active, self.session()) else {
            return Vec::new();
        };
        let extend = self.shift_held;
        let candidates = kept(
            &self.piping_working.candidates,
            s.doc.revision(),
            (page, *pdp, extend),
            || piping::route_candidates(&s.doc, page, *pdp, extend, &s.connections),
        );
        let external = u8::try_from(self.settings.int("user.display.external_color")).unwrap_or(3);
        let arrows = piping::route_lines(&s.doc, page, *pdp)
            .into_iter()
            .flat_map(|(a, b)| flow_mark(a, b))
            .collect();
        vec![
            (
                candidates
                    .into_iter()
                    .map(|(a, b)| Shape::Line { a, b })
                    .collect(),
                crate::color_ui::color32(external, bg),
            ),
            (arrows, self.tracking_preview(page, bg).1),
        ]
    }

    /// The sign beside the cursor while a route is edited (PRE-047): a plus over a line the
    /// click adds, a minus over one it takes out, a crossed circle over one it cannot change.
    pub(crate) fn route_sign(&self, page: ObjectId, at: Point, tol: f64) -> Option<Vec<Shape>> {
        let Tool::EditPipingRoute { pdp } = self.tools.active else {
            return None;
        };
        let s = self.session()?;
        let Some(c) = self.connection_under(page, at, tol) else {
            return Some(Vec::new());
        };
        let extend = self.shift_held;
        let edit = kept(
            &self.piping_working.sign,
            s.doc.revision(),
            (pdp, Some(c), extend),
            || piping::route_edit(&s.doc, pdp, c, extend, &s.connections).map(|(e, _)| e),
        );
        // As large as the capture radius, whatever the zoom.
        let (x, y, r) = (at.x + 3.0 * tol, at.y + 3.0 * tol, tol);
        let line = |x1: f64, y1: f64, x2: f64, y2: f64| Shape::Line {
            a: Point::new(x + x1 * r, y + y1 * r),
            b: Point::new(x + x2 * r, y + y2 * r),
        };
        Some(match edit {
            Some(RouteEdit::Add) => vec![line(-1.0, 0.0, 1.0, 0.0), line(0.0, -1.0, 0.0, 1.0)],
            Some(RouteEdit::Remove) => vec![line(-1.0, 0.0, 1.0, 0.0)],
            None => vec![
                Shape::Circle {
                    center: Point::new(x, y),
                    radius: r,
                },
                line(-0.7, 0.7, 0.7, -0.7),
            ],
        })
    }

    /// A click placing a direction arrow or a gap on a line (PRE-042, PRE-051).
    pub(crate) fn place_piping_mark(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
        choice: Placement,
    ) -> Result<(), String> {
        let gap = choice.number == cs::GAP;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (_, changes) =
            drawing::place_on_line(doc, page, choice.number, choice.variant, at, tol)?.ok_or(
                if gap {
                    "Click where two lines cross"
                } else {
                    "Click a line of the piping"
                },
            )?;
        let label = if gap {
            "Insert gap"
        } else {
            "Insert direction arrow"
        };
        let label = self.i18n.tr(label).to_string();
        self.commit_on_page(page, label, changes)
    }

    /// A click of the piping interruption (PRE-051): the first point, then the second.
    pub(crate) fn interrupt_piping(
        &mut self,
        page: ObjectId,
        at: Point,
        tol: f64,
    ) -> Result<(), String> {
        let Tool::InterruptPiping { first } = self.tools.active else {
            return Ok(());
        };
        let Some(from) = first else {
            if self.connection_under(page, at, tol).is_none() {
                return Err("Click a line of the piping".into());
            }
            self.tools.active = Tool::InterruptPiping { first: Some(at) };
            return Ok(());
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (_, changes) = drawing::interrupt(doc, page, from, at, tol)?;
        let label = self.i18n.tr("Interrupt piping").to_string();
        self.commit_on_page(page, label, changes)?;
        self.tools.active = Tool::InterruptPiping { first: None };
        Ok(())
    }

    /// The variants of `symbol` that fit the line under `at` on a P&I page (PRE-049); none
    /// elsewhere. `existing` is the unplaced function placed.
    pub(crate) fn variants_on_line(
        &self,
        page: ObjectId,
        at: Point,
        symbol: &Symbol,
        existing: Option<ObjectId>,
    ) -> Vec<VariantName> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let pid = s.doc.get(page).is_some_and(|p| {
            seized_core::page::PageRef(p).page_type()
                == seized_core::PageType::ProcessInstrumentation
        });
        let Some(definition) = symbol.function.clone().filter(|_| pid) else {
            return Vec::new();
        };
        let f = existing
            .and_then(|id| s.doc.get(id).cloned())
            .unwrap_or_else(|| {
                let mut f = Object::new(seized_core::function::CLASS);
                f.props.insert_raw(
                    seized_core::function::DEFINITION_KEY,
                    0,
                    Value::Text(definition),
                );
                f
            });
        piping::matching_variants(&s.doc, page, at, 1.0, symbol, &f, &s.connections)
    }

    /// PRE-049: turns the symbol being placed so that it fits the line under the cursor;
    /// with `next`, to the next variant that does.
    pub(crate) fn align_to_line(&mut self, page: ObjectId, at: Point, next: bool) {
        let Tool::PlaceSymbol {
            library,
            number,
            variant,
            existing,
            ..
        } = &self.tools.active
        else {
            return;
        };
        let Some(s) = self.session() else { return };
        let revision = s.doc.revision();
        let question = (page, [at.x.to_bits(), at.y.to_bits()], *variant);
        if !next
            && let Some((r, q, _)) = &*self.piping_working.fitted.borrow()
            && *r == revision
            && *q == question
        {
            return;
        }
        let Some(symbol) = seized_core::component::symbol(&s.doc, library, *number) else {
            return;
        };
        let current = *variant;
        let fitting = self.variants_on_line(page, at, &symbol, existing.first().copied());
        let now = fitting.iter().position(|v| *v == current);
        let new = match (now, next) {
            (Some(k), true) => fitting[(k + 1) % fitting.len()],
            (Some(_), false) => current,
            (None, _) => fitting.first().copied().unwrap_or(current),
        };
        if let Tool::PlaceSymbol { variant, .. } = &mut self.tools.active {
            *variant = new;
        }
        *self.piping_working.fitted.borrow_mut() =
            Some((revision, (question.0, question.1, new), !fitting.is_empty()));
    }

    /// Whether the symbol being placed lies over a line it was fitted into.
    pub(crate) fn fits_a_line(&self) -> bool {
        matches!(self.tools.active, Tool::PlaceSymbol { .. })
            && self
                .piping_working
                .fitted
                .borrow()
                .as_ref()
                .is_some_and(|(_, _, fits)| *fits)
    }

    /// Starts placing a container or a container connection point (PRE-052).
    pub(crate) fn start_container(&mut self, definition: &str) -> Result<(), String> {
        let (library, number) = self.symbol_for_definition(definition).ok_or(
            "No symbol library of the project has one: add a process engineering library first",
        )?;
        let doc = &self.session().ok_or("no project is open")?.doc;
        let variant = seized_core::component::symbol(doc, &library, number)
            .and_then(|s| s.variants.keys().next().copied())
            .unwrap_or(VariantName::A);
        self.start_placing(library, number, variant, Vec::new())
    }

    /// Backspace while a symbol is placed (PRE-052): the symbol selection with the symbols
    /// of its function category.
    pub(crate) fn other_symbols_dialog(&self) -> Option<crate::symbol_select_ui::SymbolDialog> {
        let Tool::PlaceSymbol {
            library,
            number,
            existing,
            ..
        } = &self.tools.active
        else {
            return None;
        };
        let symbol = seized_core::component::symbol(&self.session()?.doc, library, *number)?;
        let definition = symbol.function.as_deref()?;
        Some(crate::symbol_select_ui::SymbolDialog {
            selected: Some((library.clone(), *number)),
            existing: existing.clone(),
            category: Some(seized_core::function::category_key(definition).to_string()),
            ..Default::default()
        })
    }

    /// The changes giving the drawn container box its place on the page (PRE-052).
    pub(crate) fn insert_container(&mut self, page: ObjectId, shape: Shape) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) =
            seized_core::boxes::new_container(doc, page, shape, &self.completion())?;
        let label = self.i18n.tr("Insert container box").to_string();
        self.commit_on_page(page, label, changes)?;
        self.open_component(id);
        Ok(())
    }
}

/// An open arrow head in the middle of the line from `a` to `b`, pointing to `b`; none on a
/// line too short for it.
fn flow_mark(a: Point, b: Point) -> Vec<Shape> {
    const SIZE: f64 = 1.2;
    let length = a.distance(b);
    if length < 2.0 * SIZE {
        return Vec::new();
    }
    let (x, y) = ((b.x - a.x) / length, (b.y - a.y) / length);
    let tip = Point::new(
        (a.x + b.x) / 2.0 + x * SIZE / 2.0,
        (a.y + b.y) / 2.0 + y * SIZE / 2.0,
    );
    [1.0, -1.0]
        .map(|side| Shape::Line {
            a: tip,
            b: Point::new(
                tip.x - x * SIZE - side * y * SIZE,
                tip.y - y * SIZE + side * x * SIZE,
            ),
        })
        .into()
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    let on_page = |s: &AppState| s.can_edit() && !s.open_pages().is_empty();
    r.register(
        ActionDef::new(
            "insert.piping_definition_point",
            "Piping definition point",
            "Give a piping its name, pipe class, substance, state and diameter: click a line, or drag across lines for one point on each",
        ),
        |s: &mut AppState, _| {
            s.start_tool(Tool::PlacePipingPoint { object: None });
            Ok(())
        },
    );
    r.enabled_when("insert.piping_definition_point", on_page);
    r.register(
        ActionDef::new(
            "insert.piping_interruption",
            "Interrupt piping",
            "Hide a piping between two points of its line; the connection stays",
        ),
        |s: &mut AppState, _| {
            s.start_tool(Tool::InterruptPiping { first: None });
            Ok(())
        },
    );
    r.enabled_when("insert.piping_interruption", on_page);
    for (id, label, description, definition) in [
        (
            "insert.container",
            "Container",
            "Insert containers; Backspace chooses another container symbol",
            seized_core::boxes::CONTAINER_BOX_KEY,
        ),
        (
            "insert.container_connection_point",
            "Container connection point",
            "Insert the connection points of containers: inside a container they belong to it",
            FLANGE,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, description),
            move |s: &mut AppState, _| s.start_container(definition).map_err(crate::actions::fail),
        );
        r.enabled_when(id, on_page);
    }
    r.register(
        ActionDef::new(
            "edit.piping_route",
            "Edit piping route",
            "Highlight the piping of the selected piping definition point; clicks on lines take them out of it or back in",
        ),
        |s: &mut AppState, _| {
            let pdp = s
                .selected_piping_point()
                .ok_or_else(|| crate::actions::fail("Select a piping definition point".into()))?;
            s.start_piping_route(pdp).map_err(crate::actions::fail)
        },
    );
    r.enabled_when("edit.piping_route", |s| {
        s.can_edit() && s.selected_piping_point().is_some()
    });
}

/// The changes a finished insertion of a piping junction adds: its branch kept apart.
pub(crate) fn separate(id: ObjectId, apart: bool) -> Change {
    Change::SetProp {
        id,
        key: piping::SEPARATE_KEY.into(),
        slot: 0,
        value: apart.then_some(Value::Bool(true)),
    }
}
