//! Wire fabrication export in the application (T8.10, ADR-0122; spec RTE-033, RTE-034,
//! RTE-035, API-052, AUTO-035~): the export run from the wiring manager and the
//! `exportProductionWiring` action, its files written and its export state committed.

use std::path::PathBuf;

use seized_core::action::{ActionContext, ActionError, Param};
use seized_core::object::ObjectId;
use seized_core::scheme::SchemeSet;
use seized_core::wirefab::{self as wf, Machine, Scheme};

use crate::state::AppState;

/// One export run's request (RTE-034, API-052).
#[derive(Debug, Clone, PartialEq)]
pub struct WireExport {
    pub machine: Machine,
    /// The machine scheme by name; the shipped one when empty.
    pub scheme: String,
    /// Overrides the scheme's folder.
    pub directory: Option<PathBuf>,
    /// Overrides the scheme's file name (ignored for fixed names).
    pub file_name: Option<String>,
    /// Export manufactured wirings again (RTE-034).
    pub reexport: bool,
    /// The connections to export; every routed one when none.
    pub only: Option<Vec<ObjectId>>,
}

/// What an export run did (RTE-033: the result dialog's content).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub machine: String,
    pub scheme: String,
    pub files: Vec<PathBuf>,
    pub exported: usize,
    pub not_exported: Vec<(String, String)>,
}

impl AppState {
    /// The machine's scheme set: shipped default and the user's (ADR-0122).
    pub fn wire_fabrication_schemes(&self, machine: Machine) -> SchemeSet {
        let mut set = SchemeSet::new(&machine.group(), Scheme::shipped(machine).to_values());
        let user = self.env.user();
        let _ = seized_store::scheme_store::load(&mut set, &self.config, &user, None);
        set
    }

    /// The machine's scheme in use: the shipped one unless the set says otherwise.
    pub fn wire_fabrication_scheme(&self, machine: Machine) -> Scheme {
        self.wire_fabrication_schemes(machine)
            .get(seized_core::scheme::DEFAULT_SCHEME)
            .and_then(|s| Scheme::from_values(&s.values))
            .unwrap_or_else(|| Scheme::shipped(machine))
    }

    /// Wire fabrication export (RTE-033, RTE-034): the files written, the exported wires
    /// recorded so they are not repeated without re-export.
    pub fn export_wire_fabrication(&mut self, req: &WireExport) -> Result<Report, String> {
        let set = self.wire_fabrication_schemes(req.machine);
        let name = if req.scheme.trim().is_empty() {
            seized_core::scheme::DEFAULT_SCHEME
        } else {
            req.scheme.trim()
        };
        let mut scheme = set
            .get(name)
            .and_then(|s| Scheme::from_values(&s.values))
            .ok_or_else(|| format!("There is no wire fabrication scheme {name}"))?;
        if let Some(f) = req.file_name.as_ref().filter(|f| !f.trim().is_empty()) {
            scheme.file_name = f.trim().to_string();
        }
        let p = self.project.as_ref().ok_or("no project is open")?;
        let doc = &p.session.doc;
        let c = self.completion();
        let wires = wf::wires(doc, req.only.as_deref(), self.dual_sleeves(), &c);
        let out = wf::export(doc, &wires, &scheme, req.reexport);
        let base = match &req.directory {
            Some(d) => d.clone(),
            None => PathBuf::from(self.project_path_vars().expand_reference(&scheme.path)),
        };
        // Komax: one file per subdirectory from properties (RTE-035); others one file.
        let mut groups: std::collections::BTreeMap<String, Vec<wf::Wire>> = Default::default();
        let root = doc.get(p.root);
        for w in &out.rows {
            let sub = if scheme.machine == Machine::KomaxZeta && !scheme.subdirectories.is_empty() {
                scheme.subdirectory(w.space.and_then(|id| doc.get(id)), root)
            } else {
                String::new()
            };
            groups.entry(sub).or_default().push(w.clone());
        }
        let mut files = Vec::new();
        for (sub, rows) in &groups {
            let dir = if sub.is_empty() {
                base.clone()
            } else {
                base.join(sub)
            };
            std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            let file = dir.join(scheme.full_file_name());
            let bytes = if scheme.machine == Machine::Generic {
                seized_io::wirefab::generic_list(rows, scheme.charset)
            } else {
                seized_io::wirefab::machine_file(&scheme, rows)
            };
            std::fs::write(&file, bytes).map_err(|e| format!("{}: {e}", file.display()))?;
            files.push(file);
        }
        let report = Report {
            machine: scheme.machine.label().to_string(),
            scheme: name.to_string(),
            files,
            exported: out.rows.len(),
            not_exported: out
                .not_exported
                .iter()
                .map(|(w, why)| {
                    (
                        format!(
                            "{}:{} - {}:{}",
                            w.source, w.source_point, w.target, w.target_point
                        ),
                        why.clone(),
                    )
                })
                .collect(),
        };
        let label = self.i18n.tr("Wire fabrication").to_string();
        self.project
            .as_mut()
            .ok_or("no project is open")?
            .session
            .commit_system(&label, out.state)
            .map_err(|e| e.to_string())?;
        Ok(report)
    }

    /// `exportProductionWiring` (AUTO-035~, API-052).
    fn export_production_wiring_action(&mut self, c: &ActionContext) -> Result<(), ActionError> {
        let fail = crate::actions::fail;
        let kind = c.get("MACHINETYPE").unwrap_or_default();
        let machine = Machine::ALL
            .into_iter()
            .find(|m| {
                m.key().eq_ignore_ascii_case(kind)
                    || m.label().eq_ignore_ascii_case(kind)
                    || m.shipped_name().eq_ignore_ascii_case(kind)
            })
            .ok_or_else(|| fail(format!("Unknown machine type {kind}")))?;
        let req = WireExport {
            machine,
            scheme: c.get("MACHINENAME").unwrap_or_default().to_string(),
            directory: c
                .get("TARGETDIRECTORY")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from),
            file_name: c.get("FILENAME").map(str::to_string),
            reexport: c.get("MULTIPLECONNECTIONS") == Some("1"),
            only: None,
        };
        let report = self.export_wire_fabrication(&req).map_err(fail)?;
        self.status = format!(
            "{}: {} {}",
            report.machine,
            report.exported,
            self.i18n.tr("connections exported")
        );
        Ok(())
    }
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::ActionDef;
    const PARAMS: &[Param] = &[
        Param::required(
            "MACHINETYPE",
            "generic, rittal_wt, steinhauer_pwa, cadcabel, metzner_triathlon or komax_zeta",
        ),
        Param::optional(
            "MACHINENAME",
            "The machine scheme; the shipped one when empty",
            "",
        ),
        Param::optional("TARGETDIRECTORY", "Overrides the scheme's folder", ""),
        Param::optional("FILENAME", "Overrides the scheme's file name", ""),
        Param::optional(
            "MULTIPLECONNECTIONS",
            "1 exports wires already exported again; 0 (default) only new ones",
            "0",
        )
        .one_of(&["0", "1"]),
    ];
    r.register(
        ActionDef::new(
            "exportProductionWiring",
            "Wire fabrication",
            "Export the routed wires for wire fabrication: the generic wires parts list or a machine's file",
        )
        .params(PARAMS)
        .channels(crate::actions::NOT_ON_RIBBON),
        |s: &mut AppState, c| s.export_production_wiring_action(c),
    );
    r.enabled_when("exportProductionWiring", AppState::has_project);
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::action::Channel;

    #[test]
    fn the_action_exports_once_and_again_only_on_request() {
        // API-052 AC: two runs with MultipleConnections 0 export nothing new the second time.
        let tmp = tempfile::tempdir().unwrap();
        let (mut s, _, _) = crate::routing3d_ui::routing_tests::wired(tmp.path());
        s.route_3d(None).unwrap();
        let out = tmp.path().join("out");
        let run = |s: &mut crate::actions::tests::Checked, again: &str| -> usize {
            let mut c = ActionContext::from([
                ("MACHINETYPE", "generic"),
                ("TARGETDIRECTORY", out.to_str().unwrap()),
                ("MULTIPLECONNECTIONS", again),
            ]);
            s.run_action(Some(Channel::CommandLine), "exportProductionWiring", &mut c)
                .unwrap();
            let text = std::fs::read(out.join("Wires.txt")).unwrap_or_default();
            // ANSI, but the test's values are ASCII.
            let text = String::from_utf8_lossy(&text).into_owned();
            let rows = text.lines().count().saturating_sub(1);
            let _ = std::fs::remove_file(out.join("Wires.txt"));
            rows
        };
        assert_eq!(run(&mut s, "0"), 1);
        assert_eq!(run(&mut s, "0"), 0, "nothing new: no file");
        assert_eq!(run(&mut s, "1"), 1);
        // A Komax scheme with folders from the layout space name.
        let mut komax = Scheme::shipped(Machine::KomaxZeta);
        komax.subdirectories = vec![
            wf::DirPart::Text("Cabinet ".into()),
            wf::DirPart::Property(seized_core::layout_space::NAME_KEY.into()),
            wf::DirPart::Separator,
            wf::DirPart::Text("Wires".into()),
        ];
        let mut set = s.wire_fabrication_schemes(Machine::KomaxZeta);
        set.create(
            "Line 1",
            "",
            seized_core::scheme::SchemeOrigin::User,
            komax.to_values(),
        )
        .unwrap();
        s.save_scheme_set(&set).unwrap();
        let report = s
            .export_wire_fabrication(&WireExport {
                machine: Machine::KomaxZeta,
                scheme: "Line 1".into(),
                directory: Some(out.clone()),
                file_name: None,
                reexport: false,
                only: None,
            })
            .unwrap();
        assert_eq!(report.exported, 1);
        assert_eq!(
            report.files,
            [out.join("Cabinet 1").join("Wires").join("Wires.csv")]
        );
        assert!(report.files[0].is_file());
    }
}
