//! The project and data actions of NEWS-027: functions of a device from a numbering
//! pattern, revision data and unused user-defined properties removed, and the form a report
//! updates with.

use seized_core::action::{ActionContext, ActionDef, ActionError, ActionRegistry, Param, RESULT};
use seized_core::command::Change;
use seized_core::report;
use seized_core::user_properties as up;
use seized_core::value::Value;

use crate::action_params::{failed, flag, given, invalid, number};
use crate::property_panel::GridDoc;
use crate::state::AppState;

const YES_NO: &[&str] = &["0", "1"];
const PROJECT: &str = "PROJECT";
const PARTS_DATABASE: &str = "PARTSDATABASE";

impl AppState {
    /// GenerateFunctions: the functions PATTERN gives, unplaced, for device DEVICENAME.
    fn generate_functions_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        let needed = |name: &str| {
            given(c, name)
                .map(str::to_string)
                .ok_or_else(|| invalid(format!("{name} is needed")))
        };
        let d = crate::device_nav::GenerateDialog {
            full_dt: needed("DEVICENAME")?,
            definition: needed("DEFINITION")?,
            pattern: needed("PATTERN")?,
            points: number(c, "CONNECTIONPOINTS")?.unwrap_or(1),
            several: true,
            ..Default::default()
        };
        if seized_core::function_definitions::library()
            .get(&d.definition)
            .is_none()
        {
            return Err(invalid(format!(
                "There is no function definition {}",
                d.definition
            )));
        }
        let made = self.create_functions(&d).map_err(failed)?;
        c.set(RESULT, made.len().to_string());
        Ok(())
    }

    /// RemoveRevisionData: what completing pages and comparing properties left on them
    /// (PDAT-050).
    fn remove_revision_data_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        let d = crate::revision_ui::DeleteMarkersDialog {
            markers: flag(c, "MARKERS", true)?,
            data: flag(c, "DATA", true)?,
            project: !flag(c, "USESELECTION", false)?,
            error: None,
        };
        self.delete_revision_markers(&d).map_err(failed)
    }

    /// RemoveUnusedUserProperties: the definitions no object has a value of, marked "do not
    /// use anymore" or not.
    fn remove_user_properties_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        let target = if given(c, "SOURCE") == Some(PARTS_DATABASE) {
            self.parts_database().map_err(failed)?;
            GridDoc::Parts
        } else {
            self.require_project()?;
            GridDoc::Project
        };
        let changes: Vec<Change> = self
            .grid_session(target)
            .map(|s| {
                up::all(&s.doc)
                    .into_iter()
                    .filter(|p| up::usage(&s.doc, &p.name) == 0)
                    .map(|p| Change::Remove(p.id))
                    .collect()
            })
            .unwrap_or_default();
        c.set(RESULT, changes.len().to_string());
        self.user_property_step(target, "Remove unused properties", changes)
            .map_err(failed)
    }

    /// SetReportForm: whether the project's reports of type REPORTTYPE update with their own
    /// form, and which it is.
    fn set_report_form_action(&mut self, c: &mut ActionContext) -> Result<(), ActionError> {
        self.require_project()?;
        if !self.can_edit() {
            return Err(failed("the project is open read-only".into()));
        }
        let ty = given(c, "REPORTTYPE").ok_or_else(|| invalid("REPORTTYPE is needed"))?;
        let own = flag(c, "USEFORM", true)?;
        let form = given(c, "FORM");
        if let Some(name) = form {
            let found = self.report_form(name).map_err(failed)?;
            if found.form_type != ty {
                return Err(invalid(format!("{name} is a form of {}", found.form_type)));
            }
        }
        let p = self
            .project
            .as_mut()
            .ok_or_else(|| failed("no project is open".into()))?;
        let blocks: Vec<_> = p
            .session
            .doc
            .of_class(report::BLOCK_CLASS)
            .filter(|b| b.text(report::TYPE_KEY) == ty)
            .map(|b| b.id)
            .collect();
        let mut changes = Vec::new();
        for id in &blocks {
            changes.push(Change::set(*id, report::USE_FORM_KEY, Value::Bool(own)));
            if let Some(name) = form {
                changes.push(Change::set(
                    *id,
                    report::FORM_KEY,
                    Value::Text(name.to_string()),
                ));
            }
        }
        if !changes.is_empty() {
            let label = self.i18n.tr("Set report form").to_string();
            p.session
                .commit(&label, changes)
                .map_err(|e| failed(e.to_string()))?;
        }
        c.set(RESULT, blocks.len().to_string());
        Ok(())
    }
}

pub fn register(r: &mut ActionRegistry<AppState>) {
    const NAME: Param = Param::optional("PROJECTNAME", "The project, as edit finds it", "");
    const FUNCTIONS: &[Param] = &[
        NAME,
        Param::required("DEVICENAME", "The new or existing device tag, in full"),
        Param::required("DEFINITION", "The function definition's key"),
        Param::required(
            "PATTERN",
            "The numbering pattern of the designations, as in New functions: 1a,1b,2a-8b",
        ),
        Param::optional(
            "CONNECTIONPOINTS",
            "The connection points of a definition with a variable number",
            "1",
        ),
    ];
    r.register(
        ActionDef::new(
            "GenerateFunctions",
            "Generate functions",
            "Generate unplaced functions of a device by a numbering pattern; result is how many",
        )
        .params(FUNCTIONS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.generate_functions_action(c),
    );
    const REVISION: &[Param] = &[
        NAME,
        Param::optional("MARKERS", "1 deletes the revision markers", "1").one_of(YES_NO),
        Param::optional(
            "DATA",
            "1 deletes the pages' revision data and draft marks",
            "1",
        )
        .one_of(YES_NO),
        Param::optional(
            "USESELECTION",
            "1 only on the selected pages, 0 in the whole project",
            "0",
        )
        .one_of(YES_NO),
    ];
    r.register(
        ActionDef::new(
            "RemoveRevisionData",
            "Remove revision data",
            "Delete the revision markers and data that property comparison and completing pages left",
        )
        .params(REVISION)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.remove_revision_data_action(c),
    );
    const USER_PROPERTIES: &[Param] = &[
        NAME,
        Param::optional("SOURCE", "Whose definitions", PROJECT).one_of(&[PROJECT, PARTS_DATABASE]),
    ];
    r.register(
        ActionDef::new(
            "RemoveUnusedUserProperties",
            "Remove unused user-defined properties",
            "Delete the user-defined properties no object uses from the project or the parts database; result is how many",
        )
        .params(USER_PROPERTIES)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.remove_user_properties_action(c),
    );
    const REPORT_FORM: &[Param] = &[
        NAME,
        Param::required("REPORTTYPE", "The report type's key, such as parts_list"),
        Param::optional(
            "USEFORM",
            "1 the reports update with their own form, 0 with the output settings'",
            "1",
        )
        .one_of(YES_NO),
        Param::optional("FORM", "Their own form; as it is without", ""),
    ];
    r.register(
        ActionDef::new(
            "SetReportForm",
            "Set report form",
            "Set whether the project's reports of a type update with a form of their own; result is how many reports",
        )
        .params(REPORT_FORM)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.set_report_form_action(c),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::Channel;
    use seized_core::object::Object;

    const PIN: &str = "electrical_engineering/terminals_and_plugs/pin/pin_2_connection_points/male_and_female_pin";

    fn run(s: &mut AppState, id: &str, pairs: &[(&str, &str)]) -> Result<String, ActionError> {
        let mut c: ActionContext = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        s.run_action(Some(Channel::CommandLine), id, &mut c)?;
        Ok(c.get(RESULT).unwrap_or_default().to_string())
    }

    #[test]
    fn functions_come_unplaced_by_a_numbering_pattern() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let call = [
            ("DEVICENAME", "-X1"),
            ("DEFINITION", PIN),
            ("PATTERN", "1a,1b,2a-8b"),
        ];
        assert_eq!(run(&mut s, "GenerateFunctions", &call).unwrap(), "16");
        let doc = &s.session().unwrap().doc;
        assert_eq!(doc.of_class(seized_core::function::CLASS).count(), 16);
        let wrong = [call[0], ("DEFINITION", "none"), call[2]];
        assert!(run(&mut s, "GenerateFunctions", &wrong).is_err());
    }

    #[test]
    fn unused_property_definitions_and_revision_data_go() {
        use seized_core::revision as rv;
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let page = s
            .create_page("1", seized_core::PageType::SchematicMultiLine, "", "", "")
            .unwrap();
        for name in ["Plant.Used", "Plant.Free"] {
            let p = up::UserProperty {
                assignments: vec![seized_core::props::class::PAGE.into()],
                ..up::UserProperty::for_parts(name)
            };
            s.save_user_property(GridDoc::Project, &p, true).unwrap();
        }
        let values = vec![
            Change::set(page, "Plant.Used", Value::Text("x".into())),
            Change::set(page, rv::DRAFT_KEY, Value::Bool(true)),
        ];
        s.commit_on_page(page, "values".into(), values).unwrap();
        assert_eq!(run(&mut s, "RemoveUnusedUserProperties", &[]).unwrap(), "1");
        let left = up::all(&s.session().unwrap().doc);
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].name, "Plant.Used");
        run(&mut s, "RemoveRevisionData", &[]).unwrap();
        let o = s.session().unwrap().doc.get(page).unwrap();
        assert_ne!(o.get(rv::DRAFT_KEY), Some(&Value::Bool(true)));
    }

    #[test]
    fn reports_of_a_type_update_with_the_form_given() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.create_project(tmp.path(), "P").unwrap();
        let mut block = Object::new(report::BLOCK_CLASS);
        block.parent = Some(s.project.as_ref().unwrap().root);
        let ty = Value::Text(report::PARTS_LIST.into());
        block.props.insert_raw(report::TYPE_KEY, 0, ty);
        let id = block.id;
        let session = &mut s.project.as_mut().unwrap().session;
        session
            .commit("block", vec![Change::Insert(block)])
            .unwrap();
        let form = seized_core::form_starter::of_type(report::PARTS_LIST)
            .unwrap()
            .name
            .clone();
        let call = [("REPORTTYPE", report::PARTS_LIST), ("FORM", &form)];
        assert_eq!(run(&mut s, "SetReportForm", &call).unwrap(), "1");
        let own = |s: &AppState| {
            let b = s.session().unwrap().doc.get(id).unwrap();
            assert_eq!(b.text(report::FORM_KEY), form);
            b.get(report::USE_FORM_KEY) == Some(&Value::Bool(true))
        };
        assert!(own(&s));
        let off = [("REPORTTYPE", report::PARTS_LIST), ("USEFORM", "0")];
        run(&mut s, "SetReportForm", &off).unwrap();
        assert!(!own(&s));
        let wrong = [("REPORTTYPE", "cable_plan"), ("FORM", &form)];
        assert!(run(&mut s, "SetReportForm", &wrong).is_err());
    }
}
