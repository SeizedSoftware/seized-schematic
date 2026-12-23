//! Bundle connection points in the editor (T7.6, ADR-0107; spec FLU-007, CON-015): placing
//! them one per click, turned by Ctrl and mouse movement, from the insert center's special
//! symbols or their command; their designation is edited in the properties.

use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::bundle;
use seized_core::object::ObjectId;
use seized_core::symbol::{Direction, VariantName};
use seized_geom::Point;

use crate::state::AppState;
use crate::tools::Tool;

impl AppState {
    /// Starts placing bundle connection point `number` (FLU-007), one per click.
    pub fn start_bundle_point(&mut self, number: u32, variant: VariantName) {
        self.start_tool(Tool::PlaceBundlePoint {
            number,
            variant,
            ctrl_travel: 0.0,
        });
    }

    /// Places bundle connection point `number` on `page` at `at` turned to `variant`, with
    /// `designation` (FLU-007).
    pub fn place_bundle_point(
        &mut self,
        page: ObjectId,
        at: Point,
        number: u32,
        variant: VariantName,
        designation: &str,
    ) -> Result<ObjectId, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let (id, changes) = bundle::place(
            doc,
            page,
            at,
            &bundle::Placement {
                number,
                variant,
                designation: designation.into(),
            },
        )?;
        let label = self.i18n.tr("Bundle connection point").to_string();
        self.commit_on_page(page, label, changes)?;
        Ok(id)
    }

    /// The connection points of the bundle connection point being placed, relative to the
    /// cursor: for the autoconnect preview and quick snap.
    pub fn bundle_point_points(&self) -> Option<Vec<(Point, Direction)>> {
        let Tool::PlaceBundlePoint {
            number, variant, ..
        } = &self.tools.active
        else {
            return None;
        };
        let lib = seized_core::connection_symbol::library();
        let v = lib.symbols.get(number)?.variants.get(variant)?;
        Some(v.points.iter().map(|p| (p.at, p.direction)).collect())
    }

    /// Ctrl and mouse movement while placing turn the point, and after the fourth turn
    /// mirror it (FLU-007: every orientation without extra menus).
    pub fn turn_bundle_point(&mut self, ctrl_move: f32) {
        const STEP: f32 = 40.0;
        if let Tool::PlaceBundlePoint {
            variant,
            ctrl_travel,
            ..
        } = &mut self.tools.active
        {
            *ctrl_travel += ctrl_move;
            if *ctrl_travel >= STEP {
                *ctrl_travel = 0.0;
                *variant = next(*variant);
            }
        }
    }

    /// InsertBundleConnectionPoint: `Symbol` 11…15, `X`, `Y`, `Variant` A–D and
    /// `Designation` on the selected page.
    fn insert_bundle_point_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let invalid = |m: &str| ActionError::InvalidArgument(m.into());
        let page = self
            .selected_page
            .ok_or_else(|| ActionError::Failed("Select a page first".into()))?;
        let number: u32 = c
            .get("Symbol")
            .unwrap_or_default()
            .trim()
            .parse()
            .map_err(|_| invalid("Symbol is 11 to 15"))?;
        let coord = |k: &str| -> Result<f64, ActionError> {
            c.get(k)
                .unwrap_or("0")
                .trim()
                .parse()
                .map_err(|_| invalid(&format!("{k} is a number")))
        };
        let at = Point::new(coord("X")?, coord("Y")?);
        let variant = match c.get("Variant").unwrap_or("A") {
            "B" => VariantName::B,
            "C" => VariantName::C,
            "D" => VariantName::D,
            "E" => VariantName::E,
            "F" => VariantName::F,
            "G" => VariantName::G,
            "H" => VariantName::H,
            _ => VariantName::A,
        };
        let designation = c.get("Designation").unwrap_or_default().to_string();
        let id = self
            .place_bundle_point(page, at, number, variant, &designation)
            .map_err(ActionError::Failed)?;
        c.set("Id", id.to_string());
        Ok(())
    }
}

/// The variant after `v` while placing: A→B→C→D turned, then E→F→G→H mirrored, then A.
fn next(v: VariantName) -> VariantName {
    use VariantName::*;
    match v {
        A => B,
        B => C,
        C => D,
        D => E,
        E => F,
        F => G,
        G => H,
        _ => A,
    }
}

impl AppState {
    /// Overwrite bundle connection points (FLU-009): the cable of the selected cable
    /// definition line writes its connections' colours, else their designations, into the
    /// bundle connection points they pass. Returns how many points changed.
    pub fn overwrite_bundle_points(&mut self) -> Result<usize, String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let c = self.completion();
        let line = self
            .element_selection
            .ids
            .iter()
            .copied()
            .find(|id| doc.get(*id).is_some_and(seized_core::cable::is_cable))
            .ok_or("Select a cable definition line first")?;
        let cable = seized_core::cable::cable_of(doc, line, &c).ok_or("The cable has no DT")?;
        let mut changes = bundle::overwrite_from(doc, &cable.connections, false);
        if changes.is_empty() {
            changes = bundle::overwrite_from(doc, &cable.connections, true);
        }
        if changes.is_empty() {
            return Err(
                "The cable's connections pass no bundle, or have no colours or numbers".into(),
            );
        }
        let n = changes.len();
        let page = doc
            .get(line)
            .and_then(|o| o.parent)
            .ok_or("The cable definition line lies on no page")?;
        let label = self
            .i18n
            .tr("Overwrite bundle connection points")
            .to_string();
        self.commit_on_page(page, label, changes)?;
        Ok(n)
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    r.register(
        seized_core::action::ActionDef::new(
            "edit.overwrite_bundle_points",
            "Overwrite bundle connection points",
            "Replace the designations of the bundle connection points the selected cable passes by its connections' colours or numbers",
        ),
        |s: &mut AppState, _| {
            s.overwrite_bundle_points()
                .map(|_| ())
                .map_err(ActionError::Failed)
        },
    );
    r.enabled_when("edit.overwrite_bundle_points", |s| {
        s.can_edit() && !s.element_selection.ids.is_empty()
    });
    const PARAMS: &[Param] = &[
        Param::required(
            "Symbol",
            "11 straight, 12 angle, 13 T-node, 14 double junction, 15 distributor T-node",
        ),
        Param::optional("X", "Insertion point, mm", "0"),
        Param::optional("Y", "Insertion point, mm", "0"),
        Param::optional(
            "Variant",
            "A to D: turned by 90° each; E to H: the same mirrored",
            "A",
        )
        .one_of(&["A", "B", "C", "D", "E", "F", "G", "H"]),
        Param::optional(
            "Designation",
            "The connections inside the bundle, separated by , or /",
            "",
        ),
    ];
    r.register(
        seized_core::action::ActionDef::new(
            "InsertBundleConnectionPoint",
            "Bundle connection point",
            "Insert a bundle connection point on the selected page",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.insert_bundle_point_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::page::PageType;

    #[test]
    fn bundle_points_are_placed_and_drawn_thick() {
        // FLU-007: two angles facing each other make a thick bundle line; picked in the
        // insert center, a bundle symbol starts its own command.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        for (x, v) in [("40", "A"), ("120", "C")] {
            let mut c = ActionContext::from([
                ("Symbol", "12"),
                ("X", x),
                ("Y", "100"),
                ("Variant", v),
                ("Designation", "1"),
            ]);
            s.run_action(Some(Channel::Script), "InsertBundleConnectionPoint", &mut c)
                .unwrap();
        }
        let doc = &s.session().unwrap().doc;
        assert_eq!(bundle::on_page(doc, page).count(), 2);
        assert_eq!(bundle::thick_lines(doc, page).len(), 1);
        assert!(bundle::unpaired(doc, &std::collections::BTreeSet::from([page])).is_empty());
        s.start_placing(
            seized_core::connection_symbol::LIBRARY.into(),
            bundle::T_NODE,
            VariantName::A,
            Vec::new(),
        )
        .unwrap();
        assert!(matches!(
            s.tools.active,
            Tool::PlaceBundlePoint {
                number: bundle::T_NODE,
                ..
            }
        ));
        assert_eq!(s.bundle_point_points().unwrap().len(), 3);
        let mut c = ActionContext::from([("Symbol", "7")]);
        assert!(
            s.run_action(Some(Channel::Script), "InsertBundleConnectionPoint", &mut c)
                .is_err()
        );
    }
}
