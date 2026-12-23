//! Fluid device tags in the app (T7.9, ADR-0108; spec FLU-020…022): one circuit
//! number for the selected fluid devices, the offline numbering of their items, and the DT
//! selection that finds the next free circuit or item.

use eframe::egui;
use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::fluid_tag;
use seized_core::object::ObjectId;

use crate::i18n::I18n;
use crate::state::AppState;

/// The DT selection of a fluid device tagged after ISO 1219-2 (FLU-021): the node chosen in
/// its tree of circuits and items.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum DtSelection {
    #[default]
    Nothing,
    /// The number of a circuit.
    Circuit(u64),
    /// An item of a circuit.
    Item(u64, u64),
}

impl DtSelection {
    /// The identifier "Next" gives a device tagged `p`: the next free number of the chosen
    /// component, the other one kept (H3.7 becomes H5.7, or H3.8 for an item of circuit 3).
    fn next(
        self,
        doc: &seized_core::object::Document,
        p: &fluid_tag::Parts,
    ) -> Option<fluid_tag::Parts> {
        match self {
            DtSelection::Nothing => None,
            DtSelection::Circuit(_) => Some(fluid_tag::Parts {
                circuit: fluid_tag::next_circuit(doc, &p.media),
                ..p.clone()
            }),
            DtSelection::Item(circuit, _) => Some(fluid_tag::Parts {
                media: p.media.clone(),
                circuit,
                item: fluid_tag::next_item(doc, &p.media, circuit),
            }),
        }
    }
}

/// The DT selection window for a device whose identifier is `current`: the circuits of its
/// media code and their items. `Some(Some(id))` when an identifier was chosen,
/// `Some(None)` on Cancel.
pub fn dt_selection_window(
    state: &AppState,
    ctx: &egui::Context,
    i: &I18n,
    d: &mut DtSelection,
    current: &str,
) -> Option<Option<String>> {
    let (Some(s), Some(p)) = (state.session(), fluid_tag::Parts::parse(current)) else {
        return Some(None);
    };
    let used = fluid_tag::in_use(&s.doc, &p.media);
    let mut answer = None;
    egui::Window::new(i.tr("Select DT"))
        .id(egui::Id::unique("fluid_dt_selection"))
        .collapsible(false)
        .resizable(false)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.strong(format!("{} {}", i.tr("Media code"), p.media));
            egui::ScrollArea::vertical()
                .max_height(320.0)
                .show(ui, |ui| {
                    let circuits: std::collections::BTreeSet<u64> =
                        used.iter().map(|u| u.circuit).collect();
                    for c in circuits {
                        ui.selectable_value(
                            d,
                            DtSelection::Circuit(c),
                            format!("{} {c}", i.tr("Circuit number")),
                        );
                        ui.indent(("fluid_circuit", c), |ui| {
                            for u in used.iter().filter(|u| u.circuit == c) {
                                ui.selectable_value(
                                    d,
                                    DtSelection::Item(c, u.item),
                                    format!("{} {} ({})", i.tr("Item number"), u.item, u.text()),
                                );
                            }
                        });
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                let next = d.next(&s.doc, &p);
                let button = ui
                    .add_enabled(next.is_some(), egui::Button::new(i.tr("Next")))
                    .on_hover_text(
                        next.as_ref()
                            .map(fluid_tag::Parts::text)
                            .unwrap_or_default(),
                    );
                if button.clicked()
                    && let Some(n) = next
                {
                    answer = Some(Some(n.text()));
                }
                // An item chosen: the device joins the one that has this DT.
                if let DtSelection::Item(circuit, item) = *d
                    && ui.button(i.tr("OK")).clicked()
                {
                    let chosen = fluid_tag::Parts {
                        media: p.media.clone(),
                        circuit,
                        item,
                    };
                    answer = Some(Some(chosen.text()));
                }
                if ui.button(i.tr("Cancel")).clicked() {
                    answer = Some(None);
                }
            });
        });
    answer
}

impl AppState {
    /// Whether function `id` is a fluid device whose DT is tagged after ISO 1219-2.
    pub fn iso_1219_tagged(&self, id: ObjectId) -> bool {
        self.settings.bool(fluid_tag::MEDIA_CODE_SETTING)
            && self.session().and_then(|s| s.doc.get(id)).is_some_and(|o| {
                fluid_tag::is_fluid(o)
                    && fluid_tag::Parts::parse(
                        seized_core::function::Function(o)
                            .block(seized_core::identifier::Block::Device)
                            .trim_start_matches('?'),
                    )
                    .is_some()
            })
    }

    /// The selected fluid devices tagged after ISO 1219-2, in graphic order.
    fn selected_fluid_devices(&self) -> Vec<ObjectId> {
        let Some(s) = self.session() else {
            return Vec::new();
        };
        let mut v: Vec<&seized_core::object::Object> = self
            .element_selection
            .ids
            .iter()
            .filter_map(|id| s.doc.get(*id))
            .filter(|o| fluid_tag::is_fluid(o))
            .collect();
        seized_core::xref::graphic_order(&s.doc, &self.page_structure, &mut v);
        v.into_iter().map(|o| o.id).collect()
    }

    /// FLU-022: circuit `circuit` for the selected fluid devices, in one step.
    pub fn set_fluid_circuit(&mut self, circuit: u64) -> Result<usize, String> {
        let ids = self.selected_fluid_devices();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = fluid_tag::set_circuit(doc, &ids, circuit);
        let n = changes.len();
        self.commit_fluid("Set circuit number", changes)?;
        Ok(n)
    }

    /// FLU-020: the item numbers of the selected fluid devices, from `start` by `increment`
    /// in graphic order.
    pub fn number_fluid_items(&mut self, start: u64, increment: u64) -> Result<usize, String> {
        let ids = self.selected_fluid_devices();
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = fluid_tag::number_items(doc, &ids, start, increment.max(1));
        let n = changes.len();
        self.commit_fluid("Number item numbers", changes)?;
        Ok(n)
    }

    fn commit_fluid(
        &mut self,
        label: &str,
        changes: Vec<seized_core::command::Change>,
    ) -> Result<(), String> {
        if changes.is_empty() {
            return Ok(());
        }
        if !self.can_edit() {
            return Err("the project is open read-only".into());
        }
        let label = self.i18n.tr(label).to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session.commit(&label, changes).map_err(|e| e.to_string())
    }
}

fn number(c: &ActionContext, key: &str, default: &str) -> Result<u64, ActionError> {
    c.get(key)
        .unwrap_or(default)
        .trim()
        .parse()
        .map_err(|_| ActionError::InvalidArgument(format!("{key} is a whole number")))
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const CIRCUIT: &[Param] = &[Param::required("Circuit", "The circuit number")];
    r.register(
        seized_core::action::ActionDef::new(
            "SetFluidCircuit",
            "Set circuit number",
            "Give the selected fluid devices tagged after ISO 1219-2 one circuit number",
        )
        .params(CIRCUIT)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let n = s
                .set_fluid_circuit(number(c, "Circuit", "")?)
                .map_err(ActionError::Failed)?;
            c.set("Changed", n.to_string());
            Ok(())
        },
    );
    const ITEMS: &[Param] = &[
        Param::optional("Start", "The first item number", "1"),
        Param::optional("Increment", "The step between item numbers", "1"),
    ];
    r.register(
        seized_core::action::ActionDef::new(
            "NumberFluidItems",
            "Number item numbers",
            "Number the item numbers of the selected fluid devices tagged after ISO 1219-2, in graphic order",
        )
        .params(ITEMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| {
            let n = s
                .number_fluid_items(number(c, "Start", "1")?, number(c, "Increment", "1")?)
                .map_err(ActionError::Failed)?;
            c.set("Changed", n.to_string());
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn next_gives_the_chosen_component_its_next_free_number() {
        // FLU-021 acceptance: with H1.1, H3.7, H4.5 the next free circuit for H3.7 yields
        // H5.7, the next free item H3.8.
        use seized_core::command::Change;
        use seized_core::trade::{self, Trade};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = crate::actions::tests::test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::FluidSchematic, "", "", "")
            .unwrap();
        let key = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.key
                    .starts_with("fluid_power/valve_distributor_and_logic_item/valve/")
            })
            .unwrap()
            .key
            .clone();
        for dt in ["H1.1", "H3.7", "H4.5"] {
            let (id, mut ch) = seized_core::function::create(
                &s.session().unwrap().doc,
                page,
                &key,
                &[(seized_core::identifier::Block::Device, dt.into())],
                &s.completion(),
            )
            .unwrap();
            ch.extend::<Vec<Change>>(trade::set(&[id], Trade::Hydraulics));
            s.project.as_mut().unwrap().session.commit("v", ch).unwrap();
        }
        let doc = &s.session().unwrap().doc;
        let p = fluid_tag::Parts::parse("H3.7").unwrap();
        let next = |d: DtSelection| d.next(doc, &p).map(|p| p.text());
        assert_eq!(next(DtSelection::Circuit(3)).as_deref(), Some("H5.7"));
        assert_eq!(next(DtSelection::Item(3, 7)).as_deref(), Some("H3.8"));
        assert_eq!(next(DtSelection::Nothing), None);
    }
}
