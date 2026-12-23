//! The columns a user shows in a table, and named schemes of them (UI-041): the Edit plug
//! dialog's (TRM-044) and the connection point table's (P3D-035, PART-028).

use std::collections::BTreeMap;

use seized_core::scheme::{DEFAULT_SCHEME, SchemeOrigin, SchemeSet};
use seized_core::value::Value;

use crate::i18n::I18n;
use crate::state::AppState;
use crate::widgets::{SchemeCmd, SchemeTarget, run_scheme_cmd};

/// Where a scheme keeps its columns, separated by commas as in the columns setting.
const COLUMNS_KEY: &str = "columns";

/// A table whose columns the user chooses.
pub struct ColumnTable {
    pub group: &'static str,
    /// The user setting with the columns shown.
    pub columns_setting: &'static str,
    /// The user setting naming the scheme last chosen.
    pub scheme_setting: &'static str,
    /// The columns of the shipped Default scheme.
    pub default: &'static str,
    pub schemes: fn(&mut AppState) -> &mut SchemeSet,
}

impl ColumnTable {
    pub fn default_schemes(&self) -> SchemeSet {
        SchemeSet::new(
            self.group,
            BTreeMap::from([(COLUMNS_KEY.to_string(), Value::Text(self.default.into()))]),
        )
    }

    /// The scheme of `set` last chosen; Default when it is gone.
    pub fn chosen(&self, state: &AppState, set: &SchemeSet) -> String {
        let name = state.settings.text(self.scheme_setting);
        if set.get(&name).is_some() {
            name.to_string()
        } else {
            DEFAULT_SCHEME.to_string()
        }
    }

    /// The keys of the columns the user shows, in order.
    pub fn columns(&self, state: &AppState) -> Vec<String> {
        state
            .settings
            .text(self.columns_setting)
            .split(',')
            .map(|k| k.trim().to_string())
            .filter(|k| !k.is_empty())
            .collect()
    }

    pub fn show(&self, state: &mut AppState, columns: &[String]) -> Result<(), String> {
        state.set_setting(self.columns_setting, Value::Text(columns.join(",")))
    }

    /// A scheme toolbar command: New and Save store the columns shown; choosing a scheme
    /// shows its columns.
    pub fn run(
        &self,
        state: &mut AppState,
        cmd: SchemeCmd,
        name: &mut String,
        i: &I18n,
    ) -> Result<(), String> {
        let current = BTreeMap::from([(
            COLUMNS_KEY.to_string(),
            Value::Text(state.settings.text(self.columns_setting).to_string()),
        )]);
        let config_root = state.config.root.clone();
        let mut set = (self.schemes)(state).clone();
        let selected = self.chosen(state, &set);
        let out = run_scheme_cmd(
            cmd,
            SchemeTarget {
                set: &mut set,
                selected: &selected,
                origin: SchemeOrigin::User,
                config_root: &config_root,
            },
            name,
            || current,
            i,
        )?;
        if out.changed {
            state.save_user_schemes(&set)?;
            *(self.schemes)(state) = set.clone();
        }
        if let Some(n) = out.selected {
            let columns = set
                .get(&n)
                .ok_or_else(|| format!("no scheme named {n}"))?
                .values
                .get(COLUMNS_KEY)
                .and_then(Value::as_text)
                .unwrap_or("")
                .to_string();
            state.set_setting(self.scheme_setting, Value::Text(n))?;
            state.set_setting(self.columns_setting, Value::Text(columns))?;
        }
        if let Some(m) = out.status {
            state.status = m;
        }
        Ok(())
    }
}
