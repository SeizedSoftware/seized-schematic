//! Operational sequence sheets in the editor (T7.40, ADR-0116; spec GED-087…090): Place
//! functional on the device navigator's function, and the GRAFCET commands.

use seized_core::action::{ActionDef, ActionRegistry};
use seized_core::grafcet::{self, Element, Variant};
use seized_core::object::ObjectId;
use seized_core::sequence::{self, Placement};
use seized_geom::Point;

use crate::state::AppState;
use crate::tools::Tool;

/// How far (mm) from the point below an element a click still hangs the new element under
/// it.
const HANG: f64 = 3.0;

impl AppState {
    /// Place functional (GED-089) on the device navigator's first selected function.
    pub fn start_place_functional(&mut self) -> Result<(), String> {
        let function = *self
            .device_nav
            .selected
            .first()
            .ok_or("Select a function in the device navigator")?;
        self.start_tool(Tool::PlaceFunctional { function });
        Ok(())
    }

    /// Places `function` functionally on `page` at `at` with the project's settings.
    pub fn place_functional_at(
        &mut self,
        page: ObjectId,
        at: Point,
        function: ObjectId,
    ) -> Result<ObjectId, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let placement = Placement::of(&self.settings);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (group, changes) = sequence::place_functional(doc, page, function, at, &placement)?;
        self.commit_on_page(page, "Place functional".into(), changes)?;
        Ok(group)
    }

    /// The GRAFCET element whose next element would hang at `p`: for a step or transition
    /// the point below it, for an action the step whose right edge is there.
    fn grafcet_anchor(
        &self,
        page: ObjectId,
        p: Point,
        element: Element,
    ) -> Option<(ObjectId, Point)> {
        let doc = &self.session()?.doc;
        doc.iter()
            .filter(|o| o.parent == Some(page))
            .filter_map(|o| {
                let kind = grafcet::element_of(o)?;
                let at = if element == Element::Action {
                    (kind == Element::Step).then_some(())?;
                    let below = grafcet::next_point(doc, o)?;
                    seized_geom::pt(below.x + grafcet::STEP / 2.0, below.y + grafcet::STEP / 2.0)
                } else {
                    grafcet::next_point(doc, o)?
                };
                let d = ((at.x - p.x).powi(2) + (at.y - p.y).powi(2)).sqrt();
                (d <= HANG).then_some((d, o.id, at))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, id, at)| (id, at))
    }

    /// Places a GRAFCET element at `p` (GED-089): under the element whose bottom is there,
    /// else free; refused when it would break the alternation.
    pub fn place_grafcet_at(
        &mut self,
        page: ObjectId,
        p: Point,
        element: Element,
        variant: Variant,
        with_transition: bool,
    ) -> Result<ObjectId, String> {
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let (after, at) = match self.grafcet_anchor(page, p, element) {
            Some((id, at)) => (Some(id), at),
            None => (None, p),
        };
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes, label) = if with_transition {
            let ((_, transition), c) =
                grafcet::place_step_with_transition(doc, page, variant, at, after)?;
            (transition, c, "Step with transition")
        } else {
            let (id, c) = grafcet::place(doc, page, element, variant, at, after)?;
            (id, c, element.label())
        };
        self.commit_on_page(page, label.into(), changes)?;
        Ok(id)
    }

    /// A pick of the operational sequence commands; `None` when another command runs.
    pub(crate) fn sequence_pick(&mut self, page: ObjectId, p: Point) -> Option<Result<(), String>> {
        match self.tools.active.clone() {
            Tool::PlaceFunctional { function } => {
                self.tools.on_page(page);
                let p = self.constrain(p);
                Some(self.place_functional_at(page, p, function).map(|_| ()))
            }
            Tool::PlaceGrafcet {
                element,
                variant,
                with_transition,
            } => {
                self.tools.on_page(page);
                let p = self.constrain(p);
                Some(
                    self.place_grafcet_at(page, p, element, variant, with_transition)
                        .map(|_| ()),
                )
            }
            _ => None,
        }
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        ActionDef::new(
            "insert.place_functional",
            "Place functional",
            "Place the device navigator's function as property texts in a table row of an operational sequence sheet, with its symbol graphic when the project settings say so",
        )
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, _| s.start_place_functional().map_err(crate::actions::fail),
    );
    r.enabled_when("insert.place_functional", AppState::can_edit);
    for (name, label, help, element, with_transition) in [
        (
            "insert.grafcet_step",
            "GRAFCET step",
            "Place GRAFCET steps; a click below a transition hangs the step under it",
            Element::Step,
            false,
        ),
        (
            "insert.grafcet_step_with_transition",
            "GRAFCET step with transition",
            "Place a GRAFCET step with its transition below it",
            Element::Step,
            true,
        ),
        (
            "insert.grafcet_transition",
            "GRAFCET transition",
            "Place GRAFCET transitions below steps",
            Element::Transition,
            false,
        ),
        (
            "insert.grafcet_action",
            "GRAFCET action",
            "Place GRAFCET actions at the right edge of steps",
            Element::Action,
            false,
        ),
    ] {
        r.register(
            ActionDef::new(name, label, help).channels(crate::actions::NOT_ON_RIBBON),
            move |s: &mut AppState, _| {
                s.start_tool(Tool::PlaceGrafcet {
                    element,
                    variant: Variant::Normal,
                    with_transition,
                });
                Ok(())
            },
        );
        r.enabled_when(name, AppState::can_edit);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_geom::pt;

    #[test]
    fn grafcet_commands_hang_elements_under_each_other() {
        // GED-088 AC through the app: step, transition, step; a step under a step refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::Overview, "", "", "")
            .unwrap();
        let s1 = s
            .place_grafcet_at(
                page,
                pt(50.0, 200.0),
                Element::Step,
                Variant::Initial,
                false,
            )
            .unwrap();
        let below = pt(50.0, 200.0 - grafcet::STEP);
        assert!(
            s.place_grafcet_at(page, below, Element::Step, Variant::Normal, false)
                .is_err()
        );
        let t1 = s
            .place_grafcet_at(page, below, Element::Transition, Variant::Normal, false)
            .unwrap();
        let s2 = s
            .place_grafcet_at(
                page,
                pt(50.5, below.y - grafcet::TRANSITION),
                Element::Step,
                Variant::Normal,
                true,
            )
            .unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(grafcet::follows(doc.get(t1).unwrap()), Some(s1));
        // Step with transition returns the transition, hanging under the new step.
        let step = grafcet::follows(doc.get(s2).unwrap()).unwrap();
        assert_eq!(grafcet::follows(doc.get(step).unwrap()), Some(t1));
    }
}
