//! Operational sequence sheets in the editor (T7.40, ADR-0116, ADR-0257, ADR-0258; spec
//! GED-087…090): placing the device navigator's function functionally, the GRAFCET
//! commands and the signs for the process.

use std::path::{Path, PathBuf};

use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::component::SymbolRef;
use seized_core::format::Choice;
use seized_core::function::Representation;
use seized_core::grafcet::{self, Element, Variant};
use seized_core::object::ObjectId;
use seized_core::sequence::{self, Placement, Sign};
use seized_core::symbol;
use seized_geom::{Point, Shape, pt};

use crate::macro_ui::InsertKind;
use crate::state::AppState;
use crate::tools::Tool;

/// How far (mm) from the point below an element a click still hangs the new element under
/// it.
const HANG: f64 = 3.0;

/// What a click of the GRAFCET commands places (GED-088, GED-089).
#[derive(Debug, Clone, PartialEq)]
pub enum GrafcetPlace {
    Element(Element, Variant),
    StepWithTransition(Variant),
    /// So many branches below the element clicked; one more where it branches already.
    Divergence(usize),
    /// The ends of the branches clicked so far.
    Convergence(Vec<ObjectId>),
}

impl GrafcetPlace {
    pub fn label(&self) -> &'static str {
        match self {
            GrafcetPlace::Element(Element::Action, Variant::Connected) => "Action with connection",
            GrafcetPlace::Element(e, _) => e.label(),
            GrafcetPlace::StepWithTransition(_) => "Step with transition",
            GrafcetPlace::Divergence(_) => "GRAFCET divergence",
            GrafcetPlace::Convergence(_) => "GRAFCET convergence",
        }
    }

    pub fn prompt(&self) -> &'static str {
        match self {
            GrafcetPlace::Element(Element::Step, _) | GrafcetPlace::StepWithTransition(_) => {
                "Click below an element to hang the new one under it; Tab: next variant"
            }
            GrafcetPlace::Element(Element::Transition, _) => {
                "Click below a step to hang the transition under it"
            }
            GrafcetPlace::Element(Element::Action, _) => {
                "Click the right edge of a step or of its last action"
            }
            GrafcetPlace::Divergence(_) => {
                "Click the step or transition that branches; Tab: number of branches"
            }
            GrafcetPlace::Convergence(from) if from.is_empty() => {
                "Click the last element of each branch"
            }
            GrafcetPlace::Convergence(_) => {
                "Click the next branch, the element they lead to, or a place for a new one"
            }
        }
    }

    /// The command at its start again.
    pub fn fresh(&self) -> GrafcetPlace {
        match self {
            GrafcetPlace::Convergence(_) => GrafcetPlace::Convergence(Vec::new()),
            other => other.clone(),
        }
    }

    /// Tab: the next step variant or number of branches; what to say about it.
    fn next(&mut self) -> Option<String> {
        match self {
            GrafcetPlace::Element(Element::Step, v) | GrafcetPlace::StepWithTransition(v) => {
                *v = v.next();
                Some(v.label().to_string())
            }
            GrafcetPlace::Divergence(n) => {
                *n = if *n == *grafcet::BRANCHES.end() {
                    *grafcet::BRANCHES.start()
                } else {
                    *n + 1
                };
                Some(n.to_string())
            }
            _ => None,
        }
    }

    fn outline(&self) -> Vec<Shape> {
        match self {
            GrafcetPlace::Element(e, v) => grafcet::outline(*e, *v),
            GrafcetPlace::StepWithTransition(v) => {
                let below = seized_geom::Transform::translate(pt(0.0, -grafcet::STEP));
                let mut shapes = grafcet::outline(Element::Step, *v);
                shapes.extend(
                    grafcet::outline(Element::Transition, Variant::Normal)
                        .iter()
                        .map(|s| s.transform(&below)),
                );
                shapes
            }
            GrafcetPlace::Divergence(_) | GrafcetPlace::Convergence(_) => Vec::new(),
        }
    }
}

/// The graphic a function is placed functionally with (GED-089), and where it is from.
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionalGraphic {
    source: GraphicSource,
    drawing: symbol::Variant,
}

#[derive(Debug, Clone, PartialEq)]
enum GraphicSource {
    Symbol(SymbolRef),
    Macro {
        file: PathBuf,
        letter: char,
        representation: Option<i64>,
    },
}

impl AppState {
    /// The device navigator's first selected function.
    fn function_to_place(&self) -> Result<ObjectId, String> {
        self.device_nav
            .selected
            .first()
            .copied()
            .ok_or_else(|| "Select a function in the device navigator".into())
    }

    /// Place functional (GED-089) on the device navigator's first selected function. When
    /// the project places symbol graphics and the function has no symbol yet, the symbol
    /// selection asks for one first.
    pub fn start_place_functional(&mut self) -> Result<(), String> {
        let function = self.function_to_place()?;
        if !Placement::of(&self.settings).symbol_graphic {
            self.start_tool(Tool::PlaceFunctional {
                function,
                graphic: None,
            });
            return Ok(());
        }
        let symbol = self
            .session()
            .and_then(|s| SymbolRef::of(s.doc.get(function)?));
        match symbol {
            Some(symbol) => self.start_place_functional_symbol(function, symbol),
            None => {
                self.dialog = Some(crate::state::Dialog::SymbolSelect(
                    crate::symbol_select_ui::SymbolDialog {
                        functional_for: Some(function),
                        ..Default::default()
                    },
                ));
                Ok(())
            }
        }
    }

    /// Place functional with the graphic of `symbol`.
    pub(crate) fn start_place_functional_symbol(
        &mut self,
        function: ObjectId,
        symbol: SymbolRef,
    ) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let drawing = sequence::symbol_graphic(doc, &symbol)?;
        self.start_tool(Tool::PlaceFunctional {
            function,
            graphic: Some(FunctionalGraphic {
                source: GraphicSource::Symbol(symbol),
                drawing,
            }),
        });
        Ok(())
    }

    /// Place functional with macro graphic (GED-089): the macro of the function's part,
    /// else a macro file asked for.
    pub fn start_place_functional_macro(&mut self) -> Result<(), String> {
        let function = self.function_to_place()?;
        let (file, letter) = match self.device_part_macro(&[function]) {
            Some(m) => m,
            None => match self
                .picker
                .open_file(&self.macros_dir, crate::picker::FileKind::Macro)
            {
                Some(file) => (file, None),
                None => return Ok(()),
            },
        };
        let graphic = self.functional_macro(&file, letter)?;
        self.start_tool(Tool::PlaceFunctional {
            function,
            graphic: Some(graphic),
        });
        Ok(())
    }

    /// Variant `letter` (else the first) of macro `file` as a functional graphic.
    fn functional_macro(
        &mut self,
        file: &Path,
        letter: Option<char>,
    ) -> Result<FunctionalGraphic, String> {
        let variants = seized_store::macro_file::variants(file)?;
        let v = letter
            .and_then(|l| variants.iter().find(|v| v.letter == l))
            .or(variants.first())
            .ok_or("The macro has no variants")?;
        let drawing = self.macro_drawing(file, v.letter)?;
        Ok(FunctionalGraphic {
            source: GraphicSource::Macro {
                file: file.to_path_buf(),
                letter: v.letter,
                representation: v.representation,
            },
            drawing,
        })
    }

    /// Variant `letter` of macro `file` as plain graphics about its handle.
    pub(crate) fn macro_drawing(
        &mut self,
        file: &Path,
        letter: char,
    ) -> Result<symbol::Variant, String> {
        let insertion = self.load_insertion(file, letter)?;
        debug_assert!(matches!(insertion.kind, InsertKind::Macro { .. }));
        let doc = &self.session().ok_or("no project is open")?.doc;
        seized_core::macro_graphic::of(doc, &insertion.objects)
            .ok_or_else(|| "The macro has no 2D graphic".into())
    }

    /// Tab, and with Shift the representation type, while an operational sequence command
    /// runs (GED-089). Whether one took the key.
    pub(crate) fn sequence_tab(&mut self, shift: bool) -> Option<Result<(), String>> {
        let said = match &mut self.tools.active {
            Tool::PlaceGrafcet(place) if !shift => place.next()?,
            Tool::PlaceSign { sign, variant } if !shift => {
                *variant = (*variant + 1) % sign.variants();
                return Some(Ok(()));
            }
            Tool::PlaceFunctional {
                graphic: Some(g), ..
            } => {
                let source = g.source.clone();
                return Some(self.next_functional_graphic(source, shift));
            }
            _ => return None,
        };
        self.status = self.i18n.tr(&said).to_string();
        Some(Ok(()))
    }

    /// The graphic after `source`: its symbol's or macro's next variant, or with `shift` the
    /// macro's next representation type.
    fn next_functional_graphic(
        &mut self,
        source: GraphicSource,
        shift: bool,
    ) -> Result<(), String> {
        let (next, said) = match source {
            GraphicSource::Symbol(mut r) => {
                let doc = &self.session().ok_or("no project is open")?.doc;
                let s = seized_core::component::symbol(doc, &r.library, r.number)
                    .ok_or("The symbol is gone")?;
                r.variant = seized_core::component::next_variant(&s, r.variant);
                let said = r.variant.label().to_string();
                let drawing = sequence::symbol_graphic(doc, &r)?;
                let source = GraphicSource::Symbol(r);
                (FunctionalGraphic { source, drawing }, said)
            }
            GraphicSource::Macro {
                file,
                letter,
                representation,
            } => {
                let variants = seized_store::macro_file::variants(&file)?;
                let at = variants
                    .iter()
                    .position(|v| v.letter == letter)
                    .unwrap_or(0);
                // The variants after this one, round to it again.
                let Some(v) = variants
                    .iter()
                    .cycle()
                    .skip(at + 1)
                    .take(variants.len())
                    .find(|v| (v.representation == representation) != shift)
                else {
                    return Ok(());
                };
                let kind = v
                    .representation
                    .and_then(Representation::from_code)
                    .map(|r| self.i18n.tr(r.label()).to_string())
                    .unwrap_or_default();
                let said = format!("{} {kind}", v.letter);
                (self.functional_macro(&file, Some(v.letter))?, said)
            }
        };
        if let Tool::PlaceFunctional { graphic, .. } = &mut self.tools.active {
            *graphic = Some(next);
        }
        self.status = said;
        Ok(())
    }

    /// What hangs on the cursor while an operational sequence command runs, about the point
    /// it is placed at.
    pub(crate) fn sequence_outline(&self) -> Vec<Shape> {
        match &self.tools.active {
            Tool::PlaceFunctional {
                graphic: Some(g), ..
            } => {
                let p = Placement::of(&self.settings);
                sequence::fitted(&g.drawing, p.position, p.target).shapes
            }
            Tool::PlaceGrafcet(place) => place.outline(),
            Tool::PlaceSign { sign, variant } => sign.shapes(*variant),
            _ => Vec::new(),
        }
    }

    /// Places `function` functionally on `page` at `at` with the project's settings and
    /// `graphic`.
    pub fn place_functional_at(
        &mut self,
        page: ObjectId,
        at: Point,
        function: ObjectId,
        graphic: Option<&FunctionalGraphic>,
    ) -> Result<ObjectId, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let placement = Placement::of(&self.settings);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (group, changes) = sequence::place_functional(
            doc,
            page,
            function,
            at,
            &placement,
            graphic.map(|g| &g.drawing),
        )?;
        self.commit_on_page(page, "Place functional".into(), changes)?;
        Ok(group)
    }

    /// The GRAFCET element whose next element would hang at `p`: for a step or transition
    /// the point below it; for an action the step, or the last action of a step, whose right
    /// edge is there. The element followed and where the new one goes.
    fn grafcet_anchor(
        &self,
        page: ObjectId,
        p: Point,
        element: Element,
    ) -> Option<(ObjectId, Point)> {
        let doc = &self.session()?.doc;
        doc.children(page)
            .filter_map(|o| {
                let (id, at) = if element == Element::Action {
                    let step = grafcet::step_of(o).unwrap_or(o.id);
                    (step, grafcet::action_point(doc, o)?)
                } else {
                    (o.id, grafcet::next_point(doc, o)?)
                };
                let d = (at - p).length();
                (d <= HANG).then_some((d, id, at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id, at)| (id, at))
    }

    /// The GRAFCET element drawn at `p`.
    fn grafcet_at(&self, page: ObjectId, p: Point, tol: f64) -> Option<ObjectId> {
        let hit = self.page_content(page)?.hit(p, tol)?.id;
        let doc = &self.session()?.doc;
        let group = seized_core::groups::group_of(doc.get(hit)?)?;
        grafcet::element_of(doc.get(group)?).map(|_| group)
    }

    /// The text of a GRAFCET element at `p`: Shift+click edits it without breaking up its
    /// group (GED-089).
    pub(crate) fn grafcet_text_at(&self, page: ObjectId, p: Point, tol: f64) -> Option<ObjectId> {
        self.grafcet_at(page, p, tol)?;
        self.page_content(page)?
            .hit(p, tol)
            .filter(|it| it.text.is_some())
            .map(|it| it.id)
    }

    /// Places a GRAFCET element at `p` (GED-089): at the element whose connection is there,
    /// else free; refused when it would break the alternation.
    pub fn place_grafcet_at(
        &mut self,
        page: ObjectId,
        p: Point,
        place: &GrafcetPlace,
        tol: f64,
    ) -> Result<ObjectId, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let anchor = |s: &Self, e| match s.grafcet_anchor(page, p, e) {
            Some((id, at)) => (Some(id), at),
            None => (None, p),
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) = match place {
            GrafcetPlace::Element(e, v) => {
                let (after, at) = anchor(self, *e);
                grafcet::place(doc, page, *e, *v, at, after)?
            }
            GrafcetPlace::StepWithTransition(v) => {
                let (after, at) = anchor(self, Element::Step);
                let ((_, transition), c) =
                    grafcet::place_step_with_transition(doc, page, *v, at, after)?;
                (transition, c)
            }
            GrafcetPlace::Divergence(n) => {
                let after = self
                    .grafcet_at(page, p, tol)
                    .or_else(|| anchor(self, Element::Transition).0)
                    .ok_or("Click a GRAFCET step or transition")?;
                let (ids, c) = grafcet::diverge(doc, page, after, *n)?;
                (ids[0], c)
            }
            GrafcetPlace::Convergence(from) => {
                grafcet::converge(doc, page, from, self.grafcet_at(page, p, tol), p)?
            }
        };
        self.commit_on_page(page, place.label().into(), changes)?;
        Ok(id)
    }

    /// A click of GRAFCET convergence: another branch while it has the kind of those
    /// chosen, else what they lead to.
    fn convergence_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
        mut from: Vec<ObjectId>,
    ) -> Result<(), String> {
        let kind = |s: &Self, id: ObjectId| {
            s.session()
                .and_then(|s| grafcet::element_of(s.doc.get(id)?))
        };
        let clicked = self.grafcet_at(page, p, tol);
        let branch = clicked.filter(|id| {
            from.first()
                .is_none_or(|first| kind(self, *id) == kind(self, *first))
        });
        match branch {
            Some(id) if kind(self, id) == Some(Element::Action) => {
                return Err("Click a GRAFCET step or transition".into());
            }
            Some(id) => {
                match from.iter().position(|f| *f == id) {
                    Some(k) => drop(from.remove(k)),
                    None => from.push(id),
                }
                // The branches chosen so far show as the selection.
                let members = self.session().map_or(Vec::new(), |s| {
                    from.iter()
                        .flat_map(|g| seized_core::groups::members(&s.doc, *g))
                        .collect()
                });
                self.element_selection.on_page(page);
                self.element_selection.ids = members.into_iter().collect();
            }
            None if from.is_empty() => return Err("Click a GRAFCET step or transition".into()),
            None => {
                let at = if clicked.is_some() {
                    p
                } else {
                    self.constrain(p)
                };
                self.place_grafcet_at(page, at, &GrafcetPlace::Convergence(from), tol)?;
                from = Vec::new();
                self.element_selection.clear();
            }
        }
        self.tools.active = Tool::PlaceGrafcet(GrafcetPlace::Convergence(from));
        Ok(())
    }

    /// A pick of the operational sequence commands; `None` when another command runs.
    pub(crate) fn sequence_pick(
        &mut self,
        page: ObjectId,
        p: Point,
        tol: f64,
    ) -> Option<Result<(), String>> {
        if !matches!(
            self.tools.active,
            Tool::PlaceFunctional { .. } | Tool::PlaceGrafcet(_) | Tool::PlaceSign { .. }
        ) {
            return None;
        }
        self.tools.on_page(page);
        Some(match self.tools.active.clone() {
            Tool::PlaceFunctional { function, graphic } => {
                let p = self.constrain(p);
                self.place_functional_at(page, p, function, graphic.as_ref())
                    .map(|_| ())
            }
            Tool::PlaceGrafcet(GrafcetPlace::Convergence(from)) => {
                self.convergence_pick(page, p, tol, from)
            }
            Tool::PlaceGrafcet(place) => {
                let p = self.constrain(p);
                self.place_grafcet_at(page, p, &place, tol).map(|_| ())
            }
            Tool::PlaceSign { sign, variant } => {
                let p = self.constrain(p);
                self.commit_on_page(page, sign.name().into(), sign.place(page, p, variant))
                    .map(|_| ())
            }
            _ => return None,
        })
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    let mut command =
        |name: &'static str,
         label: &'static str,
         help: &'static str,
         run: Box<dyn Fn(&mut AppState) -> Result<(), String>>| {
            r.register(
                ActionDef::new(name, label, help).channels(crate::actions::NOT_ON_RIBBON),
                move |s: &mut AppState, _| run(s).map_err(crate::actions::fail),
            );
            r.enabled_when(name, AppState::can_edit);
        };
    command(
        "insert.place_functional",
        "Place functional",
        "Place the device navigator's function as property texts in a table row of an operational sequence sheet, with its symbol graphic when the project settings say so",
        Box::new(AppState::start_place_functional),
    );
    command(
        "insert.place_functional_macro",
        "Place functional with macro graphic…",
        "Place the device navigator's function as property texts with the graphic of its part's macro, or of a macro file; Tab: next variant, Shift+Tab: next representation type",
        Box::new(AppState::start_place_functional_macro),
    );
    for (name, label, help, place) in [
        (
            "insert.grafcet_step",
            "GRAFCET step",
            "Place GRAFCET steps; a click below a transition hangs the step under it",
            GrafcetPlace::Element(Element::Step, Variant::Normal),
        ),
        (
            "insert.grafcet_step_with_transition",
            "GRAFCET step with transition",
            "Place a GRAFCET step with its transition below it",
            GrafcetPlace::StepWithTransition(Variant::Normal),
        ),
        (
            "insert.grafcet_transition",
            "GRAFCET transition",
            "Place GRAFCET transitions below steps",
            GrafcetPlace::Element(Element::Transition, Variant::Normal),
        ),
        (
            "insert.grafcet_action",
            "GRAFCET action",
            "Place GRAFCET actions against the right edge of steps or of the action before them",
            GrafcetPlace::Element(Element::Action, Variant::Normal),
        ),
        (
            "insert.grafcet_connected_action",
            "GRAFCET action with connection",
            "Place GRAFCET actions with the line connecting them to their step",
            GrafcetPlace::Element(Element::Action, Variant::Connected),
        ),
        (
            "insert.grafcet_divergence",
            "GRAFCET divergence",
            "Branch a sequence: a step into transitions of which one is taken, a transition into steps that all become active",
            GrafcetPlace::Divergence(*grafcet::BRANCHES.start()),
        ),
        (
            "insert.grafcet_convergence",
            "GRAFCET convergence",
            "Lead branches together into one step or transition, or one branch back to an earlier one",
            GrafcetPlace::Convergence(Vec::new()),
        ),
    ] {
        command(
            name,
            label,
            help,
            Box::new(move |s| {
                s.start_tool(Tool::PlaceGrafcet(place.clone()));
                Ok(())
            }),
        );
    }
    for (name, help, sign) in [
        (
            "insert.sequence_arrow",
            "Place an arrow in a functional diagram; Tab turns it and gives it a shaft",
            Sign::Arrow,
        ),
        (
            "insert.sequence_signal",
            "Place a signal point where a signal of a functional diagram starts; Tab: open or filled",
            Sign::Signal,
        ),
        (
            "insert.sequence_and",
            "Place the sign for signals that are needed together; Tab: box or bar",
            Sign::And,
        ),
        (
            "insert.sequence_or",
            "Place the sign for signals of which one is enough; Tab: box or dot",
            Sign::Or,
        ),
    ] {
        command(
            name,
            sign.name(),
            help,
            Box::new(move |s| {
                s.start_tool(Tool::PlaceSign { sign, variant: 0 });
                Ok(())
            }),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::{Checked, test_state};

    const TOL: f64 = 1.0;

    fn with_page(tmp: &Path) -> (Checked, ObjectId) {
        let mut s = test_state(tmp);
        s.create_project(tmp, "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::Overview, "", "", "")
            .unwrap();
        (s, page)
    }

    fn follows(s: &AppState, id: ObjectId) -> Vec<ObjectId> {
        grafcet::predecessors(s.session().unwrap().doc.get(id).unwrap())
    }

    #[test]
    fn grafcet_commands_hang_elements_under_each_other() {
        // GED-088 AC through the app: step, transition, step; a step under a step refused.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, page) = with_page(tmp.path());
        let step = GrafcetPlace::Element(Element::Step, Variant::Initial);
        let transition = GrafcetPlace::Element(Element::Transition, Variant::Normal);
        let s1 = s
            .place_grafcet_at(page, pt(50.0, 200.0), &step, TOL)
            .unwrap();
        let below = pt(50.0, 200.0 - grafcet::STEP);
        assert!(s.place_grafcet_at(page, below, &step, TOL).is_err());
        let t1 = s.place_grafcet_at(page, below, &transition, TOL).unwrap();
        let t2 = s
            .place_grafcet_at(
                page,
                pt(50.5, below.y - grafcet::TRANSITION),
                &GrafcetPlace::StepWithTransition(Variant::Normal),
                TOL,
            )
            .unwrap();
        assert_eq!(follows(&s, t1), [s1]);
        // Step with transition returns the transition, hanging under the new step.
        let step = follows(&s, t2)[0];
        assert_eq!(follows(&s, step), [t1]);
        // Actions line up right of the step, the second against the first.
        let action = GrafcetPlace::Element(Element::Action, Variant::Connected);
        let a1 = s
            .place_grafcet_at(page, pt(55.0, 195.0), &action, TOL)
            .unwrap();
        let doc = &s.session().unwrap().doc;
        let edge = grafcet::action_point(doc, doc.get(a1).unwrap()).unwrap();
        let next = GrafcetPlace::Element(Element::Action, Variant::Normal);
        let a2 = s.place_grafcet_at(page, edge, &next, TOL).unwrap();
        let doc = &s.session().unwrap().doc;
        for a in [a1, a2] {
            assert_eq!(grafcet::step_of(doc.get(a).unwrap()), Some(s1));
        }
    }

    #[test]
    fn a_divergence_is_drawn_with_clicks_and_led_together() {
        // GED-088: a step branches into two transitions, both lead to one step.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, page) = with_page(tmp.path());
        let step = GrafcetPlace::Element(Element::Step, Variant::Normal);
        let s1 = s
            .place_grafcet_at(page, pt(100.0, 200.0), &step, TOL)
            .unwrap();
        s.start_tool(Tool::PlaceGrafcet(GrafcetPlace::Divergence(2)));
        s.pick_with(page, pt(100.0, 200.0), TOL, false).unwrap();
        let branches = grafcet::successors(&s.session().unwrap().doc, page, s1);
        assert_eq!(branches.len(), 2);
        s.start_tool(Tool::PlaceGrafcet(GrafcetPlace::Convergence(Vec::new())));
        let ends: Vec<Point> = {
            let doc = &s.session().unwrap().doc;
            branches
                .iter()
                .map(|b| grafcet::next_point(doc, doc.get(*b).unwrap()).unwrap())
                .collect()
        };
        for e in &ends {
            s.pick_with(page, *e, TOL, false).unwrap();
        }
        assert!(
            matches!(&s.tools.active, Tool::PlaceGrafcet(GrafcetPlace::Convergence(v)) if v.len() == 2)
        );
        s.pick_with(page, pt(100.0, 150.0), TOL, false).unwrap();
        let doc = &s.session().unwrap().doc;
        let next = grafcet::successors(doc, page, branches[0]);
        assert_eq!(next.len(), 1);
        let mut from = follows(&s, next[0]);
        from.sort();
        let mut expected = branches.clone();
        expected.sort();
        assert_eq!(from, expected);
        // GED-089: Shift+click on the placeholder reaches the text inside the group.
        assert!(s.grafcet_text_at(page, pt(100.0, 195.0), TOL).is_some());
        // Tab steps through the numbers of branches.
        s.start_tool(Tool::PlaceGrafcet(GrafcetPlace::Divergence(2)));
        for _ in 0..3 {
            s.sequence_tab(false).unwrap().unwrap();
        }
        assert_eq!(
            s.tools.active,
            Tool::PlaceGrafcet(GrafcetPlace::Divergence(5))
        );
        s.sequence_tab(false).unwrap().unwrap();
        assert_eq!(
            s.tools.active,
            Tool::PlaceGrafcet(GrafcetPlace::Divergence(2))
        );
    }
}
