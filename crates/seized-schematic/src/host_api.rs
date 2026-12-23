//! The framework layer of the extension API (ADR-0093, ADR-0096; API-001): what scripts
//! and plugins ask the program for. They execute actions (and through them reach the
//! data model and the services), read and write settings, read the selection and write
//! system messages. One implementation serves both.

use seized_core::action::{ActionContext, Channel};
use seized_core::value::Value;
use seized_store::system_log::Severity;

use crate::state::AppState;

/// What an extension asks the program for.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    Execute(String, ActionContext),
    GetSetting(String, usize),
    SetSetting(String, usize, Value),
    Selection,
    /// The schemes of a scheme group and the one in use (API-027).
    Schemes(String),
    Message(Severity, String),
    /// What a configurator method's script asks for (ADR-0181); only a method run serves it.
    Method(crate::config_script_ui::MethodRequest),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Context(Result<ActionContext, String>),
    Setting(Result<Value, String>),
    Done(Result<(), String>),
    Selection(crate::automation::SelectionSet),
    /// The names, and the one in use.
    Schemes(Result<(Vec<String>, Option<String>), String>),
    Method(Result<seized_core::config_component::Datum, String>),
}

/// The setting an extension names (AUTO-013): any case, project settings refused (they
/// are set by SetProjectSetting).
fn extension_setting(name: &str) -> Result<String, String> {
    let path = name.to_ascii_lowercase();
    if path.starts_with("project.") {
        return Err(format!(
            "'{name}' is a project setting: extensions set those with SetProjectSetting"
        ));
    }
    Ok(path)
}

impl AppState {
    /// Answers `request` of an extension; its messages go to the system messages under
    /// `module`.
    pub(crate) fn serve_request(&mut self, module: u32, request: Request) -> Reply {
        match request {
            Request::Execute(id, mut c) => Reply::Context(
                self.run_action(Some(Channel::Script), &id, &mut c)
                    .map(|()| c)
                    .map_err(|e| e.to_string()),
            ),
            Request::GetSetting(name, index) => {
                Reply::Setting(extension_setting(&name).and_then(|path| {
                    self.settings
                        .get_at(&path, index)
                        .cloned()
                        .map_err(|e| e.to_string())
                }))
            }
            Request::SetSetting(name, index, value) => Reply::Done(
                extension_setting(&name).and_then(|path| self.set_setting_at(&path, index, value)),
            ),
            Request::Selection => Reply::Selection(self.selection_set()),
            Request::Schemes(group) => Reply::Schemes(
                self.scheme_group(&group)
                    .map(|g| (g.set.names().map(str::to_string).collect(), g.active))
                    .ok_or_else(|| {
                        let known: Vec<String> = self
                            .scheme_groups()
                            .iter()
                            .map(|g| g.set.group.clone())
                            .collect();
                        format!(
                            "There is no scheme group '{group}'; the groups are {}",
                            known.join(", ")
                        )
                    }),
            ),
            Request::Message(severity, text) => {
                self.log_message(module, 1, severity, &text, None);
                Reply::Done(Ok(()))
            }
            Request::Method(m) => Reply::Method(self.serve_method(m)),
        }
    }
}
