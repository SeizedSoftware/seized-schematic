//! Custom property editors (T6.39; spec API-032, AUTO-054): an add-in's action registered
//! for a property opens from a button beside its value in the property grids, and what it
//! answers becomes the property's value.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Channel, Param};
use seized_core::object::ObjectId;
use seized_core::props::PropertyDef;

use crate::state::AppState;

/// One registered editor: the property (its key, and a slot or every slot), the action that
/// edits it, and whether the value is also typed in the grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomEditor {
    pub key: String,
    /// `None`: every slot of the property.
    pub slot: Option<u16>,
    pub action: String,
    pub in_cell: bool,
}

impl CustomEditor {
    fn covers(&self, key: &str, slot: u16) -> bool {
        self.key == key && self.slot.is_none_or(|s| s == slot)
    }
}

impl AppState {
    /// The editor registered for property `key`, slot `slot`, if any.
    pub fn property_editor(&self, key: &str, slot: u16) -> Option<&CustomEditor> {
        self.property_editors.iter().find(|e| e.covers(key, slot))
    }

    /// Runs the editor of `def`/`slot` for `objects` showing `shown` (API-032): its action
    /// gets PropertyId, PropertyIndex, PropertyName, ObjectId and Value, and answers with
    /// DialogResult (1 = OK), Modified and Value. Returns the new value when it was OK and
    /// modified.
    pub fn run_property_editor(
        &mut self,
        objects: &[ObjectId],
        def: &PropertyDef,
        slot: u16,
        shown: &str,
    ) -> Result<Option<String>, String> {
        let editor = self
            .property_editor(&def.key, slot)
            .cloned()
            .ok_or("No editor is registered for the property")?;
        let mut c = ActionContext::from([
            ("PropertyId", def.key.as_str()),
            ("PropertyName", def.name.as_str()),
            ("Value", shown),
        ]);
        c.set("PropertyIndex", slot.to_string());
        c.set(
            "ObjectId",
            objects
                .iter()
                .map(ObjectId::to_string)
                .collect::<Vec<_>>()
                .join(";"),
        );
        // Run as the property grid's button runs it: an interactive call.
        self.run_action(Some(Channel::Ribbon), &editor.action, &mut c)
            .map_err(|e| format!("{e:?}"))?;
        let ok = c.get("DialogResult") == Some("1");
        let modified = c.get("Modified") == Some("1");
        Ok((ok && modified).then(|| c.get("Value").unwrap_or_default().to_string()))
    }

    /// RegisterPropertyEditor (API-032, AUTO-054): Register 1 maps a property to an action,
    /// 0 removes the mapping with the same keys.
    fn register_property_editor(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let invalid = |m: &str| ActionError::InvalidArgument(m.into());
        // A user-defined property by its identifying name, else a property by its key.
        let key = c
            .get("PropertyName")
            .filter(|n| !n.is_empty())
            .or(c.get("PropertyId").filter(|k| !k.is_empty()))
            .ok_or_else(|| invalid("PropertyId or PropertyName is needed"))?
            .to_string();
        let slot = match c.get("PropertyIndex").filter(|i| !i.is_empty()) {
            None => None,
            Some(i) => Some(
                i.parse::<u16>()
                    .map_err(|_| invalid("PropertyIndex is a number"))?,
            ),
        };
        let register = c.get("Register").unwrap_or("1") != "0";
        let action = c.get("ActionName").unwrap_or_default().to_string();
        let same = |e: &CustomEditor| e.key == key && e.slot == slot;
        if !register {
            let before = self.property_editors.len();
            self.property_editors.retain(|e| !same(e));
            if self.property_editors.len() == before {
                return Err(ActionError::Failed(format!(
                    "No editor is registered for {key}"
                )));
            }
            return Ok(());
        }
        if action.is_empty() {
            return Err(invalid("ActionName is needed"));
        }
        if self.actions.get(&action).is_none() {
            return Err(ActionError::Failed(format!("There is no action {action}")));
        }
        self.property_editors.retain(|e| !same(e));
        self.property_editors.push(CustomEditor {
            key,
            slot,
            action,
            in_cell: c.get("AllowInCellEditing").unwrap_or("0") == "1",
        });
        Ok(())
    }
}

impl AppState {
    /// StartInteraction (API-057, AUTO-051): starts the interactive action an interaction
    /// names, as the ribbon would. Its parameters are the call's others, or follow the name
    /// after slashes (`insert.macro/filename:C:\\m.sschwm`).
    fn start_interaction(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let spec = c
            .get("Name")
            .filter(|n| !n.trim().is_empty())
            .ok_or_else(|| ActionError::InvalidArgument("Name is needed".into()))?;
        let mut parts = spec.split('/');
        let id = parts.next().unwrap_or_default().trim().to_string();
        if self.actions.get(&id).is_none() {
            return Err(ActionError::Failed(format!("There is no interaction {id}")));
        }
        let mut inner = c.clone();
        inner.remove("Name");
        for p in parts.filter(|p| !p.is_empty()) {
            let (k, v) = p.split_once(':').unwrap_or((p, ""));
            inner.set(k.trim(), v.trim());
        }
        self.run_action(Some(Channel::Ribbon), &id, &mut inner)
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const INTERACTION: &[Param] = &[Param::required(
        "Name",
        "The interaction's action id: insert.macro, FormatText, …; /PARAM:value may follow. Its parameters are also taken from the call",
    )];
    r.register(
        ActionDef::new(
            "StartInteraction",
            "Start interaction",
            "Start an interactive command by its name with preset values",
        )
        .params(INTERACTION)
        .channels(seized_core::action::Channels {
            command_line: false,
            script: true,
            ribbon: true,
        }),
        |s: &mut AppState, c| s.start_interaction(c),
    );
    const PARAMS: &[Param] = &[
        Param::optional("PropertyId", "The property's key", ""),
        Param::optional("PropertyIndex", "Its index; empty: every index", ""),
        Param::optional(
            "PropertyName",
            "A user-defined property's identifying name, instead of PropertyId",
            "",
        ),
        Param::optional("ActionName", "The action that edits it (registering)", ""),
        Param::optional(
            "AllowInCellEditing",
            "1: the value is also typed in the grid",
            "0",
        )
        .one_of(&["0", "1"]),
        Param::optional("Register", "1 registers, 0 removes", "1").one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "RegisterPropertyEditor",
            "Register property editor",
            "Let an action edit a property from a button in the property grids",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.register_property_editor(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::props::{PropertyRegistry, class};

    #[test]
    fn a_registered_editor_answers_with_the_new_value() {
        // API-032 acceptance: an editor registered for a property opens; OK stores its value;
        // Cancel or unmodified stores nothing; unregistering needs the same keys.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        // An add-in's dialog: answers OK with an upper-cased value, or cancels on "cancel".
        let reg = std::rc::Rc::get_mut(&mut s.actions).expect("no action is running");
        reg.register(
            ActionDef::new("Acme.EditText", "Acme editor", "A test editor"),
            |_: &mut AppState, c: &mut ActionContext| {
                let v = c.get("Value").unwrap_or_default().to_string();
                if v == "cancel" {
                    c.set("DialogResult", "0");
                } else {
                    c.set("DialogResult", "1");
                    c.set("Modified", "1");
                    c.set("Value", v.to_uppercase());
                }
                Ok(())
            },
        );
        let mut c = ActionContext::from([
            ("PropertyId", "page_name"),
            ("ActionName", "Acme.EditText"),
            ("AllowInCellEditing", "1"),
        ]);
        s.run_action(Some(Channel::CommandLine), "RegisterPropertyEditor", &mut c)
            .unwrap();
        let editor = s.property_editor("page_name", 3).unwrap();
        assert!(editor.in_cell && editor.slot.is_none());
        let def = PropertyRegistry::shared()
            .get(class::PAGE, "page_name")
            .unwrap()
            .clone();
        let page = ObjectId::new();
        assert_eq!(
            s.run_property_editor(&[page], &def, 0, "abc").unwrap(),
            Some("ABC".into())
        );
        assert_eq!(
            s.run_property_editor(&[page], &def, 0, "cancel").unwrap(),
            None
        );
        // An unknown action is refused; unregistering needs the same keys.
        let mut c = ActionContext::from([("PropertyId", "page_name"), ("ActionName", "Nope")]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "RegisterPropertyEditor", &mut c)
                .is_err()
        );
        let mut c = ActionContext::from([
            ("PropertyId", "page_name"),
            ("PropertyIndex", "1"),
            ("Register", "0"),
        ]);
        assert!(
            s.run_action(Some(Channel::CommandLine), "RegisterPropertyEditor", &mut c)
                .is_err(),
            "another index is another registration"
        );
        let mut c = ActionContext::from([("PropertyId", "page_name"), ("Register", "0")]);
        s.run_action(Some(Channel::CommandLine), "RegisterPropertyEditor", &mut c)
            .unwrap();
        assert!(s.property_editor("page_name", 0).is_none());
    }

    #[test]
    fn an_interaction_starts_by_name_with_its_parameters() {
        // API-057: StartInteraction starts the named interactive command with the parameters
        // after its slashes; an unknown name is refused; never from the command line.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        s.open_page(page);
        let mut c =
            ActionContext::from([("Name", "InsertSymbol/SymbolLibName:IEC_Symbol/SymbolId:1")]);
        s.run_action(Some(Channel::Script), "StartInteraction", &mut c)
            .unwrap();
        assert!(matches!(
            s.tools.active,
            crate::tools::Tool::PlaceSymbol { number: 1, .. }
        ));
        let mut c = ActionContext::from([("Name", "NoSuchInteraction")]);
        assert!(
            s.run_action(Some(Channel::Script), "StartInteraction", &mut c)
                .is_err()
        );
        assert!(
            s.run_action(Some(Channel::CommandLine), "StartInteraction", &mut c)
                .is_err()
        );
    }
}
