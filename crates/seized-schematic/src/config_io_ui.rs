//! The IO generator in the application (T11.37, ADR-0185; spec ECC-016 to ECC-018): its four
//! actions on a configurator project, one commit each, and the parameter names the
//! preferences give.

use seized_core::action::{ActionDef, ActionError, Channels, Param};
use seized_core::config_io::{self as io, Action};
use seized_core::config_model as cm;
use seized_core::object::ObjectId;

use crate::state::AppState;

impl AppState {
    /// The parameter names the IO generator reads (ADR-0185).
    pub fn io_names(&self) -> io::Names {
        let s = |k: &str| {
            self.settings
                .text(&format!("user.configurator.io_{k}"))
                .trim()
                .to_string()
        };
        io::Names {
            direction: s("direction_parameter"),
            bus_type: s("bus_type_parameter"),
            range: s("range_parameter"),
            location: s("location_parameter"),
            start_byte: u32::try_from(self.settings.int("user.configurator.io_start_byte"))
                .unwrap_or(0),
        }
    }

    /// Runs IO generator action `action` on configurator project `project` (ECC-018): one
    /// commit; how many values it set or removed.
    pub fn run_io_generator(&mut self, project: ObjectId, action: Action) -> Result<usize, String> {
        self.log_config_action(&format!("IO generator: {action:?}"));
        let doc = self.config_doc().ok_or("Choose a model file")?;
        let root = cm::mechatronic_root_of(doc, project).ok_or("Choose a configurator project")?;
        let cs = io::run(doc, root, &self.io_names(), action)?;
        let n = cs.len();
        if n > 0 {
            self.config_commit(&format!("IO generator: {action:?}"), cs)?;
        }
        Ok(n)
    }
}

/// The IO generator commands (ECC-018), each on a project by name.
pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    const PROJECT: &[Param] = &[Param::required(
        "Project",
        "The configurator project, by name",
    )];
    let off_ribbon = Channels::new(true, true, false);
    for (id, label, help, action) in [
        (
            "config.io_update",
            "Update IO",
            "Assign the missing addresses and connections, keeping the others (ECC-018)",
            Action::Update,
        ),
        (
            "config.io_overwrite",
            "Overwrite IO",
            "Assign every address and connection anew, over formulas too (ECC-018)",
            Action::Overwrite,
        ),
        (
            "config.io_reset",
            "Reset IO",
            "Remove the addresses and connections not given by formulas (ECC-018)",
            Action::Reset,
        ),
        (
            "config.io_regenerate",
            "Regenerate IO",
            "Reset, then update the addresses and connections (ECC-018)",
            Action::Regenerate,
        ),
    ] {
        r.register(
            ActionDef::new(id, label, help)
                .params(PROJECT)
                .channels(off_ribbon),
            move |s: &mut AppState, ctx| {
                let name = ctx.get("Project").unwrap_or_default().trim().to_string();
                let doc = s
                    .config_doc()
                    .ok_or_else(|| ActionError::Failed("Open the configurator first".into()))?;
                let p = cm::assemblies(doc, cm::AssemblyKind::Project)
                    .into_iter()
                    .find(|p| cm::name(p) == name)
                    .map(|p| p.id)
                    .ok_or_else(|| ActionError::Failed(format!("There is no project {name}")))?;
                s.run_io_generator(p, action)
                    .map(drop)
                    .map_err(ActionError::Failed)
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use crate::config_workbench_ui::CONNECTION_SETTING;
    use seized_core::config_component::{self as cc, Datum};
    use seized_core::config_model::AssemblyKind;
    use seized_core::value::Value;

    #[test]
    fn the_io_commands_assign_and_reset() {
        // ECC-018 through the commands: update assigns, reset clears.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        s.settings
            .set(CONNECTION_SETTING, Value::Text(String::new()))
            .unwrap();
        s.open_configurator().unwrap();
        s.switch_model(&tmp.path().join("m.sscm"), false).unwrap();
        let l = s
            .new_config_assembly(AssemblyKind::Library, "L", &["Base".into(), "Plc".into()])
            .unwrap();
        let di = s.new_config_class(l, "DI", io::POINT_TYPE).unwrap();
        let t = s.new_config_class(l, "Terminal", io::CARD).unwrap();
        let doc = s.config_doc().unwrap().clone();
        let mut cs = vec![
            cc::add_parameter(&doc, di, "Direction", "String", "", "I")
                .unwrap()
                .1,
        ];
        cs.push(cc::add_parameter(&doc, t, "In0", "L.DI", "", "").unwrap().1);
        cs.extend(cc::set_levels(t, &[], true));
        s.config_commit("setup", cs).unwrap();
        let p = s
            .new_config_assembly(AssemblyKind::Project, "P", &["L".into()])
            .unwrap();
        let root = cm::mechatronic_root_of(s.config_doc().unwrap(), p).unwrap();
        let term = s.drop_config_class(root, "L.Terminal").unwrap();
        s.run_config_command("config.io_update", &[Datum::Str("P".into())])
            .unwrap();
        assert_eq!(
            cc::value(s.config_doc().unwrap(), term, "In0"),
            Ok(Datum::Str("I0.0".into()))
        );
        s.run_config_command("config.io_reset", &[Datum::Str("P".into())])
            .unwrap();
        assert_eq!(
            cc::value(s.config_doc().unwrap(), term, "In0"),
            Ok(Datum::Null)
        );
    }
}
