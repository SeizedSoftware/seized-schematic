//! Automated processing (ADR-0094; spec AUTO-001…006): schemes of steps, each step one
//! entry of the catalogue of automatable actions with the parameters its settings dialog
//! set, and the script generated from a scheme.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::scheme::{Scheme, SchemeOrigin, SchemeSet};
use crate::value::Value;

/// The scheme group of automated processing schemes.
pub const GROUP: &str = "automation.schemes";

/// The entry bringing a project of an older version to this one (NEWS-022). A run over the
/// projects of project management does it before it opens the project.
pub const IMPORT_ENTRY: &str = "project.import";

/// The shipped scheme that only does this (NEWS-022).
pub const IMPORT_SCHEME: &str = "Project import";

/// The scheme value holding the steps, as JSON text.
pub const STEPS_KEY: &str = "steps";

/// The user setting remembering the scheme last run.
pub const LAST_SCHEME_SETTING: &str = "user.automation.scheme";

/// The company setting naming the scripts directory schemes write their scripts to.
pub const SCRIPTS_DIR_SETTING: &str = "company.scripts_dir";

/// An action's parameters in the order they are passed.
pub type Params = Vec<(String, String)>;

/// One row of a scheme: catalogue entry `entry`, run with `params`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Step {
    pub entry: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub params: BTreeMap<String, String>,
}

/// The parameter that tells an action the project from the selected pages: `key` is
/// `project` when the whole project is processed, `pages` otherwise.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scope {
    pub key: &'static str,
    pub project: &'static str,
    pub pages: &'static str,
}

/// One automatable action of the "Available actions" list (AUTO-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Stored in schemes: never renamed.
    pub key: &'static str,
    pub label: &'static str,
    /// The registry action run.
    pub action: &'static str,
    /// Parameters the entry sets itself.
    pub fixed: &'static [(&'static str, &'static str)],
    pub scope: Option<Scope>,
    /// Parameters its settings dialog offers; none means no dialog.
    pub offered: &'static [&'static str],
}

const fn scope(key: &'static str, project: &'static str, pages: &'static str) -> Option<Scope> {
    Some(Scope {
        key,
        project,
        pages,
    })
}

/// The catalogue in the order the dialog lists it (AUTO-002).
pub const CATALOGUE: &[Entry] = &[
    Entry {
        key: "parts.update_project",
        label: "Update parts in project",
        action: "synchronize",
        fixed: &[("TYPE", "UPDATEPROJECTPARTS")],
        scope: None,
        offered: &[],
    },
    Entry {
        key: "parts.complete_project",
        label: "Complete parts in project",
        action: "synchronize",
        fixed: &[("TYPE", "COMPLETEPROJECTPARTS")],
        scope: None,
        offered: &[],
    },
    Entry {
        key: "parts.complete_system",
        label: "Complete parts in system",
        action: "synchronize",
        fixed: &[("TYPE", "PARTSTOSYSTEM")],
        scope: None,
        offered: &[],
    },
    Entry {
        key: "parts.delete_stored_properties",
        label: "Delete stored part properties",
        action: "partslist",
        fixed: &[("TYPE", "DELETESTOREDPROPERTIES")],
        scope: None,
        offered: &["CONFIGSCHEME"],
    },
    Entry {
        key: "reports.update",
        label: "Update reports",
        action: "reports",
        fixed: &[],
        scope: scope("TYPE", "UPDATEPROJECT", "PAGES"),
        offered: &[],
    },
    Entry {
        key: "reports.generate",
        label: "Update / generate reports",
        action: "reports",
        fixed: &[],
        scope: scope("TYPE", "PROJECT", "PAGES"),
        offered: &[],
    },
    Entry {
        key: "views.update",
        label: "Update model views",
        action: "UpdateModelViews",
        fixed: &[],
        scope: scope("COMPLETEPROJECT", "1", "0"),
        offered: &[],
    },
    Entry {
        key: "output.dxf",
        label: "DXF / DWG",
        action: "export",
        fixed: &[],
        scope: scope("TYPE", "DXFPROJECT", "DXFPAGE"),
        offered: &["EXPORTSCHEME", "DESTINATIONPATH", "TARGET"],
    },
    Entry {
        key: "output.pdf",
        label: "Export PDF",
        action: "export",
        fixed: &[],
        scope: scope("TYPE", "PDFPROJECTSCHEME", "PDFPAGESSCHEME"),
        offered: &["EXPORTSCHEME", "EXPORTFILE", "LANGUAGE", "BLACKWHITE"],
    },
    Entry {
        key: "output.print",
        label: "Print",
        action: "print",
        fixed: &[],
        scope: scope("TYPE", "PROJECT", "PAGES"),
        offered: &[
            "PRINTERNAME",
            "NUMBER",
            "PRINTCOLLATE",
            "PRINTREVERSE",
            "DESTINATIONFILE",
            "PRINTCHANGEDPAGES",
        ],
    },
    Entry {
        key: "output.backup",
        label: "Back up data",
        action: "backup",
        fixed: &[("TYPE", "PROJECT")],
        scope: None,
        offered: &[
            "BACKUPMETHOD",
            "ARCHIVENAME",
            "DESTINATIONPATH",
            "AUTOCOPYREFDATA",
            "COMMENT",
        ],
    },
    Entry {
        key: "output.labeling",
        label: "Export manufacturing data / Labeling",
        action: "label",
        fixed: &[],
        scope: scope("USESELECTION", "0", "1"),
        offered: &[
            "CONFIGSCHEME",
            "LANGUAGE",
            "DESTINATIONFILE",
            "RECREPEAT",
            "TASKREPEAT",
        ],
    },
    Entry {
        key: "manufacturing.komax",
        label: "Wire processing (Komax Zeta)",
        action: "exportProductionWiring",
        fixed: &[("MACHINETYPE", "komax_zeta")],
        scope: None,
        offered: &[
            "MACHINENAME",
            "TARGETDIRECTORY",
            "FILENAME",
            "MULTIPLECONNECTIONS",
        ],
    },
    Entry {
        key: "manufacturing.copper_nc",
        label: "NC - Copper",
        action: "ExportNCData",
        fixed: &[("MACHINETYPE", "copper_nc")],
        scope: scope("USESELECTION", "0", "1"),
        offered: &["MACHINENAME", "TARGETDIRECTORY"],
    },
    Entry {
        key: "manufacturing.nc_dxf",
        label: "NC DXF",
        action: "ExportNCData",
        fixed: &[("MACHINETYPE", "nc_dxf")],
        scope: scope("USESELECTION", "0", "1"),
        offered: &["MACHINENAME", "TARGETDIRECTORY"],
    },
    Entry {
        key: "manufacturing.perforex_bc",
        label: "Perforex BC",
        action: "ExportNCData",
        fixed: &[("MACHINETYPE", "perforex_bc")],
        scope: scope("USESELECTION", "0", "1"),
        offered: &["MACHINENAME", "MATERIALNAME", "TARGETDIRECTORY"],
    },
    Entry {
        key: "manufacturing.perforex_lc",
        label: "Perforex LC",
        action: "ExportNCData",
        fixed: &[("MACHINETYPE", "perforex_lc")],
        scope: scope("USESELECTION", "0", "1"),
        offered: &["MACHINENAME", "MATERIALNAME", "TARGETDIRECTORY"],
    },
    Entry {
        key: "manufacturing.ripanel",
        label: "RiPanel processing center (AutomationML)",
        action: "ExportEnclosureMachiningAml",
        fixed: &[],
        scope: scope("WHOLEPROJECT", "1", "0"),
        offered: &["FILENAME"],
    },
    Entry {
        key: IMPORT_ENTRY,
        label: "Import project",
        action: "UpgradeProjects",
        fixed: &[],
        scope: None,
        offered: &["UpdateConnections", "UpgradeWriteProtectedProjects"],
    },
    Entry {
        key: "project.compress",
        label: "Compress project",
        action: "compress",
        fixed: &[],
        scope: None,
        offered: &["CONFIGSCHEME"],
    },
    Entry {
        key: "project.optimize",
        label: "Optimize project database",
        action: "projectmanagement",
        fixed: &[("TYPE", "REORGANIZE")],
        scope: None,
        offered: &["EXTENDEDMODE"],
    },
    Entry {
        key: "project.check",
        label: "Perform project checks",
        action: "check",
        fixed: &[],
        scope: scope("TYPE", "PROJECT", "PAGES"),
        offered: &["VERIFICATIONSCHEME"],
    },
    Entry {
        key: "topology.functions",
        label: "Generate topology functions",
        action: "Topology",
        fixed: &[("TYPE", "CreateFunctions")],
        scope: None,
        offered: &[],
    },
    Entry {
        key: "connections.update",
        label: "Update connections",
        action: "generate",
        fixed: &[("TYPE", "CONNECTIONS")],
        scope: None,
        offered: &["REBUILDALLCONNECTIONS"],
    },
    Entry {
        key: "topology.route",
        label: "Route (topology)",
        action: "Topology",
        fixed: &[("TYPE", "RouteConnections")],
        scope: None,
        offered: &[],
    },
    Entry {
        key: "translation.translate",
        label: "Translate",
        action: "translate",
        fixed: &[],
        scope: scope("TYPE", "TRANSLATEPROJECT", "TRANSLATEPAGES"),
        offered: &["LANGUAGE"],
    },
    Entry {
        key: "translation.remove",
        label: "Remove translations",
        action: "translate",
        fixed: &[("TYPE", "REMOVELANGUAGE")],
        scope: None,
        offered: &["LANGUAGE"],
    },
];

/// The catalogue entry stored as `key`.
pub fn entry(key: &str) -> Option<&'static Entry> {
    CATALOGUE.iter().find(|e| e.key == key)
}

impl Step {
    pub fn new(entry: &Entry) -> Step {
        Step {
            entry: entry.key.to_string(),
            ..Step::default()
        }
    }

    /// The parameters the action runs with: the entry's own, its scope (`entire`: the whole
    /// project), and the non-empty ones the settings dialog set among those it offers.
    pub fn context(&self, entire: bool) -> Result<(&'static str, Params), String> {
        let e = entry(&self.entry)
            .ok_or_else(|| format!("'{}' is not an automatable action", self.entry))?;
        let mut v: Params = e
            .fixed
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        if let Some(s) = e.scope {
            let value = if entire { s.project } else { s.pages };
            v.push((s.key.to_string(), value.to_string()));
        }
        v.extend(
            self.params
                .iter()
                .filter(|(k, val)| e.offered.contains(&k.as_str()) && !val.is_empty())
                .map(|(k, val)| (k.clone(), val.clone())),
        );
        Ok((e.action, v))
    }
}

/// The steps of a scheme's values.
pub fn steps(values: &BTreeMap<String, Value>) -> Result<Vec<Step>, String> {
    match values.get(STEPS_KEY) {
        None => Ok(Vec::new()),
        Some(Value::Text(t)) if t.trim().is_empty() => Ok(Vec::new()),
        Some(Value::Text(t)) => serde_json::from_str(t).map_err(|e| e.to_string()),
        Some(other) => Err(format!("the steps are not text: {other:?}")),
    }
}

/// A scheme's values holding `steps`.
pub fn values(steps: &[Step]) -> BTreeMap<String, Value> {
    let json = serde_json::to_string(steps).expect("steps serialize");
    BTreeMap::from([(STEPS_KEY.to_string(), Value::Text(json))])
}

/// The shipped set: `Default` has no steps, [`IMPORT_SCHEME`] imports older projects.
pub fn default_schemes() -> SchemeSet {
    let mut set = SchemeSet::new(GROUP, values(&[]));
    let import = Step {
        entry: IMPORT_ENTRY.into(),
        ..Step::default()
    };
    set.merge([Scheme {
        name: IMPORT_SCHEME.into(),
        description: String::new(),
        origin: SchemeOrigin::Shipped,
        values: values(&[import]),
    }]);
    set
}

/// The file name of scheme `name`'s script: characters file systems refuse replaced.
pub fn script_file_name(name: &str) -> String {
    let safe: String = name
        .chars()
        .map(|c| {
            if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') {
                '_'
            } else {
                c
            }
        })
        .collect();
    format!("{safe}.rhai")
}

/// A Rhai string literal of `s`.
fn quote(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn map(params: &[(String, String)]) -> String {
    let fields: Vec<String> = params
        .iter()
        .map(|(k, v)| format!("{}: {}", quote(k), quote(v)))
        .collect();
    format!("#{{{}}}", fields.join(", "))
}

/// The script of scheme `name` (AUTO-001, ADR-0093): its start function takes `entire`,
/// "1" for the whole project, and executes the steps in order. Comments carry the rows
/// and descriptions; a line comment cannot be closed by a description.
pub fn script(name: &str, steps: &[Step]) -> Result<String, String> {
    let one_line = |s: &str| s.replace(['\r', '\n'], " ");
    let mut out = format!(
        "// Automated processing scheme {}, generated by Seized Schematic.\n\
         // Saving the scheme overwrites this file: copy it to change it.\n\n\
         /// @start\n\
         fn run(entire) {{\n    let all = entire != \"0\";\n",
        one_line(name)
    );
    for (row, step) in steps.iter().enumerate() {
        let e = entry(&step.entry)
            .ok_or_else(|| format!("'{}' is not an automatable action", step.entry))?;
        out.push_str(&format!("    // {}. {}", row + 1, e.label));
        if !step.description.trim().is_empty() {
            out.push_str(&format!(": {}", one_line(step.description.trim())));
        }
        out.push('\n');
        let (action, whole) = step.context(true)?;
        let call = if e.scope.is_some() {
            let (_, pages) = step.context(false)?;
            format!("if all {{ {} }} else {{ {} }}", map(&whole), map(&pages))
        } else {
            map(&whole)
        };
        out.push_str(&format!("    execute({}, {call});\n", quote(action)));
    }
    out.push_str("}\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(key: &str, params: &[(&str, &str)]) -> Step {
        Step {
            entry: key.into(),
            description: String::new(),
            params: params
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    #[test]
    fn steps_survive_the_scheme_values() {
        let v = vec![
            step("output.print", &[("NUMBER", "2")]),
            step("output.backup", &[]),
        ];
        assert_eq!(steps(&values(&v)).unwrap(), v);
        assert!(steps(&BTreeMap::new()).unwrap().is_empty());
    }

    #[test]
    fn the_context_holds_fixed_scope_and_offered_parameters() {
        let s = step(
            "output.pdf",
            &[("EXPORTFILE", "a.pdf"), ("LANGUAGE", ""), ("TYPE", "X")],
        );
        let (action, whole) = s.context(true).unwrap();
        assert_eq!(action, "export");
        // An empty value and a parameter the entry does not offer are left out.
        assert_eq!(
            whole,
            [
                ("TYPE".to_string(), "PDFPROJECTSCHEME".to_string()),
                ("EXPORTFILE".into(), "a.pdf".into())
            ]
        );
        assert_eq!(s.context(false).unwrap().1[0].1, "PDFPAGESSCHEME");
        assert!(step("nope", &[]).context(true).is_err());
    }

    #[test]
    fn the_script_lists_the_steps_in_order() {
        // AUTO-003 acceptance: print then backup, backup moved up: backup comes first.
        let mut v = vec![
            step("output.print", &[]),
            step("output.backup", &[("COMMENT", "say \"hi\"")]),
        ];
        v.swap(0, 1);
        v[0].description = "nightly\nrun".into();
        let s = script("Release", &v).unwrap();
        let backup = s.find("execute(\"backup\"").unwrap();
        let print = s.find("execute(\"print\"").unwrap();
        assert!(backup < print, "{s}");
        assert!(s.contains("// 1. Back up data: nightly run\n"), "{s}");
        assert!(s.contains(r#""COMMENT": "say \"hi\"""#), "{s}");
        assert!(
            s.contains(r#"if all { #{"TYPE": "PROJECT"} } else { #{"TYPE": "PAGES"} }"#),
            "{s}"
        );
    }

    #[test]
    fn catalogue_keys_are_unique() {
        for (i, e) in CATALOGUE.iter().enumerate() {
            assert!(CATALOGUE[..i].iter().all(|o| o.key != e.key), "{}", e.key);
            assert!(
                e.offered
                    .iter()
                    .all(|p| e.fixed.iter().all(|(k, _)| k != p)
                        && e.scope.is_none_or(|s| s.key != *p)),
                "{} offers a parameter it sets",
                e.key
            );
        }
    }

    #[test]
    fn script_names_are_file_names() {
        assert_eq!(script_file_name("A: b?"), "A_ b_.rhai");
    }
}
