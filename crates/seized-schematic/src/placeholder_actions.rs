//! What scripts and plugins read and set of placeholder objects, of the placeholder values
//! planned at segments, and of segment templates (T14.22; spec NEWS-028).

use std::collections::BTreeMap;

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param, RESULT};
use seized_core::object::{Object, ObjectId};
use seized_core::placeholder::{self, Data};
use seized_core::planning as pl;
use seized_core::planning_macro::{self as pm, Planned, Values};
use seized_core::segment_template::{self as st, Kind};
use seized_core::segments as sg;
use seized_core::value::Value;

use crate::segment_tabs_ui::MacroData;
use crate::state::AppState;

fn failed(e: impl Into<String>) -> ActionError {
    ActionError::Failed(e.into())
}

fn given<'a>(c: &'a ActionContext, key: &str) -> &'a str {
    c.get(key).unwrap_or_default().trim()
}

impl AppState {
    /// The placeholder object or segment (pre-planning, PCT loop, loop function) parameter
    /// `ObjectId` names: by its identifier, a segment also by its full designation.
    fn placeholder_holder(&self, c: &ActionContext) -> Result<Object, ActionError> {
        let doc = &self
            .session()
            .ok_or_else(|| failed("no project is open"))?
            .doc;
        let name = given(c, "ObjectId");
        let by_id = ObjectId::parse(name).and_then(|id| doc.get(id));
        let found = by_id.or_else(|| {
            doc.of_class(sg::CLASS)
                .find(|o| sg::full_designation(doc, o) == name)
        });
        found
            .filter(|o| placeholder::is(o) || o.class == sg::CLASS)
            .cloned()
            .ok_or_else(|| {
                ActionError::InvalidArgument(format!("{name} is no placeholder object or segment"))
            })
    }

    /// The value of a variable: of the value set a placeholder object has selected, or
    /// planned at a segment.
    fn get_placeholder_value(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let o = self.placeholder_holder(c)?;
        let variable = given(c, "Variable");
        let (set, value) = if placeholder::is(&o) {
            let set = o.text(placeholder::LAST_SET_KEY).to_string();
            let data = Data::of(&o);
            if !data.variables.iter().any(|v| v.name == variable) {
                return Err(failed(format!("There is no variable {variable}")));
            }
            let values = data
                .set(&set)
                .ok_or_else(|| failed("No value set is selected"))?;
            let value = values.values.get(variable).cloned().unwrap_or_default();
            (set, value)
        } else {
            let planned = pm::planned(&o);
            let of = planned
                .get(given(c, "Placeholder"))
                .ok_or_else(|| failed("Nothing is planned for the placeholder object"))?;
            let value = match of.values.get(variable) {
                Some(Planned::Text(t)) => t.clone(),
                Some(Planned::Property { format }) => format.clone(),
                None => return Err(failed(format!("There is no variable {variable}"))),
            };
            (of.set.clone(), value)
        };
        c.set("ValueSet", set);
        c.set(RESULT, value);
        Ok(())
    }

    /// Plans a value set, or one variable's value, at a segment.
    fn set_placeholder_value(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let o = self.placeholder_holder(c)?;
        let set = given(c, "ValueSet");
        if placeholder::is(&o) {
            return self
                .assign_value_set(&[o.id], set, None, &[])
                .map(|_| ())
                .map_err(failed);
        }
        let name = o.text(pl::MACRO_KEY);
        let offered = MacroData::read(self.macro_path(name), name, o.text(pl::VARIANT_KEY))
            .into_offered()
            .map_err(failed)?;
        let placeholder = given(c, "Placeholder");
        let p = offered
            .iter()
            .find(|p| p.name == placeholder)
            .ok_or_else(|| failed(format!("The macro has no placeholder object {placeholder}")))?;
        let mut planned: BTreeMap<String, Values> = pm::planned(&o);
        if set.is_empty() {
            let variable = given(c, "Variable");
            if !p.variables.iter().any(|v| v == variable) {
                return Err(failed(format!("There is no variable {variable}")));
            }
            let value = Planned::Text(c.get("Value").unwrap_or_default().to_string());
            let of = planned.entry(p.name.clone()).or_default();
            of.set.clear();
            of.values.insert(variable.to_string(), value);
        } else {
            let s = p
                .sets
                .iter()
                .find(|s| s.name == set)
                .ok_or_else(|| failed(format!("There is no value set {set}")))?;
            planned.insert(p.name.clone(), Values::of_set(p, s));
        }
        let text = Value::Text(pm::planned_text(&planned));
        let change = seized_core::command::Change::set(o.id, pm::VALUES_KEY, text);
        self.segment_system_step("Placeholder values", vec![change])
            .map_err(failed)
    }

    fn named_template(&self, c: &ActionContext) -> Result<ObjectId, ActionError> {
        let doc = &self
            .session()
            .ok_or_else(|| failed("no project is open"))?
            .doc;
        let name = given(c, "Name");
        st::find_kind(doc, Kind::Segment, name)
            .map(|t| t.id)
            .ok_or_else(|| failed(format!("Segment template {name} does not exist")))
    }

    fn get_subordinate_templates(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let id = self.named_template(c)?;
        let doc = &self.session().expect("a template was found").doc;
        c.set(RESULT, st::common_children(doc, &[id]).join(";"));
        Ok(())
    }

    fn set_subordinate_templates(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let id = self.named_template(c)?;
        let names: Vec<String> = given(c, "Templates")
            .split(';')
            .map(|n| n.trim().to_string())
            .filter(|n| !n.is_empty())
            .collect();
        let doc = &self.session().expect("a template was found").doc;
        let changes = st::set_common_children(doc, &[id], &names).map_err(failed)?;
        self.segment_system_step("Segment template", changes)
            .map_err(failed)
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const OBJECT: Param = Param::required(
        "ObjectId",
        "The placeholder object's or segment's identifier, or the segment's full designation",
    );
    const PLACEHOLDER: Param = Param::optional(
        "Placeholder",
        "For a segment: the placeholder object of its macro, by name",
        "",
    );
    const GET: &[Param] = &[
        OBJECT,
        PLACEHOLDER,
        Param::required("Variable", "The variable by name"),
    ];
    const SET: &[Param] = &[
        OBJECT,
        PLACEHOLDER,
        Param::optional("ValueSet", "The value set to select", ""),
        Param::optional(
            "Variable",
            "For a segment without a value set: the variable to set",
            "",
        ),
        Param::optional("Value", "The variable's value", ""),
    ];
    const TEMPLATE: Param = Param::required("Name", "The segment template by name");
    const GET_TEMPLATES: &[Param] = &[TEMPLATE];
    const SET_TEMPLATES: &[Param] = &[
        TEMPLATE,
        Param::optional(
            "Templates",
            "The names of its subordinate templates in their order, separated by semicolons",
            "",
        ),
    ];
    r.register(
        ActionDef::new(
            "GetPlaceholderValue",
            "Get placeholder value",
            "The value of a variable in the value set a placeholder object or a segment has selected; the set's name comes back in ValueSet",
        )
        .params(GET)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.get_placeholder_value(c),
    );
    r.register(
        ActionDef::new(
            "SetPlaceholderValue",
            "Set placeholder value",
            "Select a value set of a placeholder object, or plan placeholder values at a segment",
        )
        .params(SET)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.set_placeholder_value(c),
    );
    r.register(
        ActionDef::new(
            "GetSubordinateTemplates",
            "Get subordinate segment templates",
            "The names of the segment templates below a segment template, separated by semicolons",
        )
        .params(GET_TEMPLATES)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.get_subordinate_templates(c),
    );
    r.register(
        ActionDef::new(
            "SetSubordinateTemplates",
            "Set subordinate segment templates",
            "Give a segment template the segment templates below it",
        )
        .params(SET_TEMPLATES)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.set_subordinate_templates(c),
    );
    for id in ["SetPlaceholderValue", "SetSubordinateTemplates"] {
        r.enabled_when(id, AppState::can_edit);
    }
}
