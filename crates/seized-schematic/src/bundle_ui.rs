//! Bundle connection points in the editor (T7.6, ADR-0107; spec FLU-007, CON-015): placing
//! them one per click, turned by Ctrl and mouse movement, from the ribbon's gallery,
//! the insert center's special symbols or their command; and their properties dialog.

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::bundle::{self, Overwrite};
use seized_core::command::Change;
use seized_core::format::Choice;
use seized_core::object::{Object, ObjectId};
use seized_core::symbol::{Direction, VariantName};
use seized_core::value::Value;
use seized_geom::Point;

use crate::i18n::I18n;
use crate::state::{AppState, Dialog};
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
    /// definition line writes its connections' colours or numbers into the bundle connection
    /// points they pass; without `with`, the numbers when no connection has a colour. Returns
    /// how many points changed.
    pub fn overwrite_bundle_points(&mut self, with: Option<Overwrite>) -> Result<usize, String> {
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
        let ways = match with {
            Some(w) => vec![w],
            None => Overwrite::ALL.to_vec(),
        };
        let changes = ways
            .into_iter()
            .map(|w| bundle::overwrite_from(doc, &cable.connections, w))
            .find(|c| !c.is_empty())
            .ok_or("The cable's connections pass no bundle, or have no colours or numbers")?;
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

/// The properties dialog's tabs (FLU-007, CON-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Point,
    Display,
    SymbolData,
}

/// The properties of one or several bundle connection points as edited (CON-015).
#[derive(Debug, Clone, PartialEq)]
pub struct PointDialog {
    /// The points: the first one's values show, a field changed goes to all.
    pub ids: Vec<ObjectId>,
    pub tab: Tab,
    pub designation: String,
    pub description: String,
    pub variant: VariantName,
    pub display: Option<crate::arrangement_ui::Display>,
    /// Designation, description and variant as opened, to tell which were changed.
    initial: (String, String, VariantName),
    pub error: Option<String>,
}

impl AppState {
    /// Opens the properties of bundle connection points `ids` (CON-015).
    pub fn open_bundle_points(&mut self, ids: &[ObjectId]) {
        let Some(doc) = self.session().map(|s| &s.doc) else {
            return;
        };
        let points: Vec<&Object> = ids
            .iter()
            .filter_map(|id| doc.get(*id))
            .filter(|o| bundle::is(o))
            .collect();
        let Some(first) = points.first() else { return };
        let designation = first.text(bundle::DESIGNATION_KEY).to_string();
        let description = first.text(bundle::DESCRIPTION_KEY).to_string();
        let variant =
            seized_core::component::SymbolRef::of(first).map_or(VariantName::A, |r| r.variant);
        let d = PointDialog {
            ids: points.iter().map(|o| o.id).collect(),
            tab: Tab::Point,
            initial: (designation.clone(), description.clone(), variant),
            designation,
            description,
            variant,
            display: seized_core::component::arrangements(doc, first).map(|a| {
                let named = seized_core::project_arrangements::for_symbol(doc, &a.symbol);
                crate::arrangement_ui::Display::new(a, named)
            }),
            error: None,
        };
        self.dialog = Some(Dialog::BundlePoint(Box::new(d)));
    }

    /// OK in the properties: the changed fields to every point, the display to the first,
    /// in one step.
    fn apply_bundle_points(&mut self, d: &PointDialog) -> Result<(), String> {
        let doc = &self.session().ok_or("no project is open")?.doc;
        let text = |t: &str| (!t.trim().is_empty()).then(|| Value::Text(t.trim().to_string()));
        let mut set: Vec<(&str, Option<Value>)> = Vec::new();
        if d.designation != d.initial.0 {
            set.push((bundle::DESIGNATION_KEY, text(&d.designation)));
        }
        if d.description != d.initial.1 {
            set.push((bundle::DESCRIPTION_KEY, text(&d.description)));
        }
        if d.variant != d.initial.2 {
            set.push((
                seized_core::component::VARIANT_KEY,
                Some(Value::Text(d.variant.label().into())),
            ));
        }
        let first = d
            .ids
            .first()
            .and_then(|id| doc.get(*id))
            .ok_or("The bundle connection point is gone")?;
        let page = first
            .parent
            .ok_or("The bundle connection point is not placed")?;
        let mut changes: Vec<Change> = d
            .ids
            .iter()
            .flat_map(|id| {
                set.iter().map(|(k, v)| Change::SetProp {
                    id: *id,
                    key: (*k).into(),
                    slot: 0,
                    value: v.clone(),
                })
            })
            .collect();
        if let Some(display) = &d.display {
            changes.extend(display.changes(first));
        }
        if changes.is_empty() {
            return Ok(());
        }
        let label = self.i18n.tr("Bundle connection point").to_string();
        self.commit_on_page(page, label, changes)
    }
}

/// The properties dialog (CON-015); true when it closes.
pub fn dialog_ui(state: &mut AppState, ui: &mut egui::Ui, i: &I18n, d: &mut PointDialog) -> bool {
    if d.ids.len() > 1 {
        ui.label(format!(
            "{} {} ({})",
            d.ids.len(),
            i.tr("bundle connection points"),
            i.tr("the fields changed go to all")
        ));
    }
    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Point, "Bundle connection point"),
            (Tab::Display, "Display"),
            (Tab::SymbolData, "Symbol data"),
        ] {
            ui.selectable_value(&mut d.tab, tab, i.tr(name));
        }
    });
    ui.separator();
    crate::multi_user_ui::fields(ui, i, |ui| match d.tab {
        Tab::Point => {
            egui::Grid::new("bundle_point")
                .num_columns(2)
                .show(ui, |ui| {
                    let l = ui.label(i.tr("Designation"));
                    ui.text_edit_singleline(&mut d.designation)
                        .labelled_by(l.id)
                        .on_hover_text(i.tr("Several connections are separated by , or /"));
                    ui.end_row();
                    let l = ui.label(i.tr("Description"));
                    ui.text_edit_singleline(&mut d.description)
                        .labelled_by(l.id);
                    ui.end_row();
                });
            ui.weak(i.tr(
                "Each designation occurs twice in a bundle: where the connection enters and where it leaves",
            ));
        }
        Tab::Display => {
            let lang = state.lang.clone();
            if let Some(disp) = d.display.as_mut()
                && let Some(crate::arrangement_ui::Request::Save(name, default)) =
                    crate::arrangement_ui::tab_ui(
                        ui,
                        i,
                        &lang,
                        &state.translation_languages(),
                        disp,
                        1,
                    )
                && let Err(e) = state.save_named_arrangement(disp, &name, default)
            {
                d.error = Some(e);
            }
        }
        Tab::SymbolData => {
            ui.label(i.tr("Variant"));
            for (k, v) in VariantName::ALL.into_iter().take(8).enumerate() {
                let turned = format!("{}: {}°", v.label(), k % 4 * 90);
                let text = if k < 4 {
                    turned
                } else {
                    format!("{turned}, {}", i.tr("mirrored"))
                };
                ui.radio_value(&mut d.variant, v, text);
            }
        }
    });
    if let Some(e) = &d.error {
        ui.colored_label(ui.visuals().error_fg_color, e);
    }
    match crate::app::ok_cancel(ui, i, "OK") {
        Some(true) => match state.apply_bundle_points(d) {
            Ok(()) => true,
            Err(e) => {
                d.error = Some(e);
                false
            }
        },
        Some(false) => true,
        None => false,
    }
}

/// The bundle connection point symbols of the Insert tab's gallery (FLU-007): the symbol's
/// number and the entry's text.
pub const GALLERY: [(&str, &str); 5] = [
    ("11", "Straight"),
    ("12", "Angle"),
    ("13", "T-node"),
    ("14", "Double junction"),
    ("15", "Distributor T-node"),
];

/// The placing command of the gallery.
pub const GALLERY_ACTION: &str = "insert.bundle_connection_point";

pub fn register(r: &mut ActionRegistry<AppState>) {
    const WITH: &[Param] = &[Param::optional(
        "With",
        "What replaces the designations; empty: the colours, or the numbers when no connection has a colour",
        "",
    )
    .one_of(&["", "Colours", "Numbers"])];
    r.register(
        seized_core::action::ActionDef::new(
            "edit.overwrite_bundle_points",
            "Overwrite bundle connection points",
            "Replace the designations of the bundle connection points the selected cable passes by its connections' colours or numbers",
        )
        .params(WITH),
        |s: &mut AppState, c| {
            let with = c.get("With").unwrap_or_default();
            let with = Overwrite::ALL.iter().copied().find(|w| w.name() == with);
            s.overwrite_bundle_points(with)
                .map(|_| ())
                .map_err(ActionError::Failed)
        },
    );
    r.enabled_when("edit.overwrite_bundle_points", |s| {
        s.can_edit() && !s.element_selection.ids.is_empty()
    });
    const SYMBOL: &[Param] = &[Param::optional(
        "Symbol",
        "11 straight, 12 angle, 13 T-node, 14 double junction, 15 distributor T-node",
        "12",
    )
    .one_of(&["11", "12", "13", "14", "15"])];
    r.register(
        seized_core::action::ActionDef::new(
            GALLERY_ACTION,
            "Bundle connection point…",
            "Place bundle connection points, which gather connections into a thick bundle line and split it again; Ctrl and moving the mouse turns them",
        )
        .params(SYMBOL),
        |s: &mut AppState, c| {
            let number = c
                .get("Symbol")
                .and_then(|n| n.parse().ok())
                .unwrap_or(bundle::ANGLE);
            s.start_bundle_point(number, VariantName::A);
            Ok(())
        },
    );
    r.enabled_when(GALLERY_ACTION, |s| {
        s.can_edit() && !s.open_pages().is_empty()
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
        // CON-015: the designation typed for both goes to both, each keeping its turn; a field
        // left alone changes nothing.
        let ids: Vec<ObjectId> = bundle::on_page(&s.session().unwrap().doc, page)
            .map(|o| o.id)
            .collect();
        s.edit_properties(ids.clone()).unwrap();
        let Some(Dialog::BundlePoint(mut d)) = s.dialog.take() else {
            panic!("the bundle connection points' own dialog")
        };
        assert_eq!((d.ids.len(), d.designation.as_str()), (2, "1"));
        d.designation = "1/2".into();
        s.apply_bundle_points(&d).unwrap();
        let doc = &s.session().unwrap().doc;
        for (id, turned) in ids.iter().zip(["A", "C"]) {
            let o = doc.get(*id).unwrap();
            assert_eq!(bundle::designations(o), ["1", "2"]);
            assert_eq!(o.text(seized_core::component::VARIANT_KEY), turned);
        }
        assert!(bundle::unpaired(doc, &std::collections::BTreeSet::from([page])).is_empty());
        let mut c = ActionContext::from([("Symbol", "7")]);
        assert!(
            s.run_action(Some(Channel::Script), "InsertBundleConnectionPoint", &mut c)
                .is_err()
        );
    }
}
