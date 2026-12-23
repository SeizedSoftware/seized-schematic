//! Fluid device tags in the app (T7.9, ADR-0108; spec FLU-020, FLU-022): one circuit
//! number for the selected fluid devices, and the offline numbering of their items.

use seized_core::action::{ActionContext, ActionError, ActionRegistry, Param};
use seized_core::fluid_tag;
use seized_core::object::ObjectId;

use crate::state::AppState;

impl AppState {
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
