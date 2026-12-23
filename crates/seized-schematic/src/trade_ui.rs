//! The Select trade dialog (T7.8, ADR-0107; spec PART-037, FLU-016): a part of several
//! fluid trades placed on a device asks which trade applies; the answer goes to the
//! fluid functions of the device.

use eframe::egui;
use seized_core::format::Choice;
use seized_core::object::ObjectId;
use seized_core::trade::{self, Trade};

use crate::state::AppState;

/// The question: the device's functions and the trades offered.
#[derive(Debug, Clone, PartialEq)]
pub struct SelectTrade {
    pub functions: Vec<ObjectId>,
    pub choices: Vec<Trade>,
    pub chosen: Option<Trade>,
}

impl AppState {
    /// After part `number` (`variant`) went to the device of `main`: the Select trade
    /// question when the part has several fluid trades (PART-037).
    pub fn ask_trade_for_part(&mut self, main: ObjectId, number: &str, variant: &str) {
        let Some(s) = self.session() else { return };
        let doc = &s.doc;
        let part = seized_core::part_reference::stored(doc, number, variant).or_else(|| {
            self.parts
                .as_ref()
                .and_then(|db| seized_core::parts::find(&db.session.doc, number, variant))
        });
        let Some(choices) = part.and_then(trade::choices) else {
            return;
        };
        let mut functions = seized_core::function::device_of(doc, main, &self.completion());
        // A question still open for the same trades takes the next device in.
        if let Some(q) = self.select_trade.take().filter(|q| q.choices == choices) {
            functions.extend(q.functions);
        }
        self.select_trade = Some(SelectTrade {
            functions,
            choices,
            chosen: None,
        });
    }

    /// OK of Select trade: the choice, mandatory, written to the device's functions.
    pub fn apply_selected_trade(&mut self) -> Result<(), String> {
        let q = self.select_trade.clone().ok_or("No trade is asked for")?;
        let t = q.chosen.ok_or("Choose a trade")?;
        let media_code = self
            .settings
            .bool(seized_core::fluid_tag::MEDIA_CODE_SETTING);
        let doc = &self.session().ok_or("no project is open")?.doc;
        let changes = trade::set_device(doc, &q.functions, t, media_code);
        let label = self.i18n.tr("Select trade").to_string();
        let p = self.project.as_mut().ok_or("no project is open")?;
        p.session
            .commit(&label, changes)
            .map_err(|e| e.to_string())?;
        self.select_trade = None;
        Ok(())
    }
}

/// The Select trade window (PART-037): modal in effect, as a choice is mandatory.
pub fn window(state: &mut AppState, ctx: &egui::Context) {
    let Some(mut q) = state.select_trade.clone() else {
        return;
    };
    let i = state.i18n.clone();
    let mut ok = false;
    egui::Window::new(i.tr("Select trade"))
        .collapsible(false)
        .resizable(false)
        .show(ctx, |ui| {
            for t in &q.choices {
                ui.radio_value(&mut q.chosen, Some(*t), i.tr(t.name()));
            }
            ok = ui
                .add_enabled(q.chosen.is_some(), egui::Button::new(i.tr("OK")))
                .clicked();
        });
    state.select_trade = Some(q);
    if ok && let Err(e) = state.apply_selected_trade() {
        state.status = e;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::command::Change;
    use seized_core::value::Value;

    #[test]
    fn a_part_of_two_fluid_trades_asks_and_sets_the_device_trade() {
        // PART-037 acceptance: hydraulics and pneumatics offered with fluid power
        // (undefined); the choice goes to the device's functions.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::FluidSchematic, "", "", "")
            .unwrap();
        // A fluid function: a cylinder.
        let key = seized_core::function_definitions::library()
            .definitions
            .iter()
            .find(|d| {
                d.key
                    .starts_with("fluid_power/actuators_heater_heat_exchanger/cylinder")
            })
            .unwrap()
            .key
            .clone();
        let doc = &s.session().unwrap().doc;
        let (cyl, ch) = seized_core::function::create(
            doc,
            page,
            &key,
            &[(seized_core::identifier::Block::Device, "1A1".into())],
            &s.completion(),
        )
        .unwrap();
        s.project.as_mut().unwrap().session.commit("f", ch).unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(
            trade::of(doc.get(cyl).unwrap()),
            Trade::FluidPowerUndefined,
            "a fluid function on a page without a trade"
        );
        // A part of two fluid trades in the parts database.
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        let db = s.parts.as_mut().unwrap();
        let (part, c) =
            seized_core::parts::new_part(&db.session.doc, db.root, "CYL.1", "").unwrap();
        db.session.commit("p", vec![c]).unwrap();
        db.session
            .commit(
                "t",
                [Trade::Hydraulics, Trade::Pneumatics]
                    .iter()
                    .map(|t| Change::set(part, t.part_key().unwrap(), Value::Bool(true)))
                    .collect(),
            )
            .unwrap();
        s.add_part_to_device(cyl, "CYL.1", "", false).unwrap();
        let q = s.select_trade.clone().unwrap();
        assert_eq!(
            q.choices,
            [
                Trade::Hydraulics,
                Trade::Pneumatics,
                Trade::FluidPowerUndefined
            ]
        );
        assert!(s.apply_selected_trade().is_err(), "a choice is mandatory");
        s.select_trade.as_mut().unwrap().chosen = Some(Trade::Pneumatics);
        s.apply_selected_trade().unwrap();
        let doc = &s.session().unwrap().doc;
        assert_eq!(trade::of(doc.get(cyl).unwrap()), Trade::Pneumatics);
        assert!(s.select_trade.is_none());
    }
}
