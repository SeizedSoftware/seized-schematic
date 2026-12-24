//! Feature modules in the window (T11.61, ADR-0200; spec ECC-047, ECA-002, ECA-016): a module
//! switched off in the installation's company settings takes its commands off the ribbon, the
//! menus and the keys, and its pages out of the editors. Scripts, the command line and job
//! definitions still run its commands: the switch shapes the window, it is no entitlement.

use seized_core::features;

use crate::state::AppState;

impl AppState {
    /// Whether feature module `key` is on.
    pub fn feature_on(&self, key: &str) -> bool {
        features::feature(key).is_some_and(|f| self.settings.bool(f.setting))
    }

    /// Whether the window offers command `id`: registered, its feature module, if any,
    /// on, its right not revoked, and the modules it needs among those available (ADR-0307).
    pub fn offers(&self, id: &str) -> bool {
        self.knows_action(id)
            && !self.is_revoked(id)
            && features::owner(id).is_none_or(|f| self.settings.bool(f.setting))
            && self.permits_command(id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::actions::tests::test_state;
    use seized_core::action::ActionContext;
    use seized_core::ribbon::Item;
    use seized_core::value::Value;

    /// The command ids the window shows on the ribbon.
    fn shown(s: &AppState) -> Vec<String> {
        let mut ids = Vec::new();
        for t in &s.ribbon.layout().tabs {
            for g in crate::ribbon_ui::commands_where(t, |id| s.offers(id)).groups {
                for item in g.items {
                    match item {
                        Item::Button(e) => ids.push(e.command.id),
                        Item::Split { main, more } => {
                            ids.push(main.command.id);
                            ids.extend(more.into_iter().map(|e| e.command.id));
                        }
                        Item::Dropdown { items, .. } => {
                            ids.extend(items.into_iter().map(|e| e.command.id));
                        }
                    }
                }
            }
        }
        ids
    }

    #[test]
    fn enabling_the_job_server_offers_it_and_a_disabled_module_hides_its_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        // ECA-002 AC: a stand-alone install has no job server until the feature is on.
        assert!(!s.feature_on(features::JOB_SERVER));
        assert!(!shown(&s).iter().any(|id| id == "JobServerOpen"));
        assert!(!s.action_enabled("JobServerOpen"), "nor by its key");
        s.set_setting("company.features.job_server", Value::Bool(true))
            .unwrap();
        assert!(shown(&s).iter().any(|id| id == "JobServerOpen"));
        assert!(shown(&s).iter().any(|id| id == "JobWorkerStart"));
        // A working job server: its view and its page in the browser open.
        s.settings
            .set(
                "user.jobserver.server",
                Value::Text("http://jobs:8686".into()),
            )
            .unwrap();
        let mut c = ActionContext::new();
        s.run_action(None, "JobServerOpen", &mut c).unwrap();
        assert!(crate::dock::contains(
            &s.dock,
            crate::dock::Tab::ConfigJobServer
        ));
        s.run_action(None, "JobServerBrowser", &mut c).unwrap();
        assert_eq!(s.launch.as_deref(), Some("http://jobs:8686/jobs/admin"));
        // ECC-047 AC: a disabled module hides its menu entries.
        assert!(s.offers("ExecuteScript"));
        s.set_setting("company.features.scripting", Value::Bool(false))
            .unwrap();
        assert!(!s.offers("ExecuteScript"));
        assert!(
            !shown(&s)
                .iter()
                .any(|id| features::owner(id).is_some_and(|f| f.key == features::SCRIPTING))
        );
        // The core configurator is no module: always offered.
        assert!(s.offers("configurator.workbench"));
    }
}

#[cfg(test)]
mod deployment_tests {
    use seized_core::settings::SettingType;

    #[test]
    fn a_start_with_workspace_and_configuration_writes_only_there() {
        // ECA-018 AC: an install where only workspace and configuration are writable starts.
        // The checks run as the CI's user, who may write anywhere, so the test shows what the
        // start wrote and where every folder of the settings lies.
        let tmp = tempfile::tempdir().unwrap();
        let (config, workspace) = (
            tmp.path().join("configuration"),
            tmp.path().join("workspace"),
        );
        let startup = seized_core::startup::Startup::of(
            &seized_core::startup::parse(&format!(
                "-configuration\n{}\n-data\n{}\n",
                config.display(),
                workspace.display()
            )),
            |_| None,
        )
        .unwrap();
        let cmd = crate::cmdline::CommandLine {
            startup,
            user: Some("reader".into()),
            station: Some("client".into()),
            ..Default::default()
        };
        let (app, _) = crate::app::SeizedSchematicApp::boot(&cmd);
        let s = &app.state;
        for e in walk(tmp.path()) {
            assert!(
                e.starts_with(&config) || e.starts_with(&workspace),
                "{}",
                e.display()
            );
        }
        // The station's first start installs its rights database into the configuration.
        assert!(config.join("station").exists(), "{:?}", walk(tmp.path()));
        let vars = s.project_path_vars();
        let outside: Vec<String> = s
            .settings
            .registry
            .iter()
            .filter(|d| d.kind == SettingType::Path && !d.indexed)
            .filter_map(|d| {
                let p = s.settings.expanded(d.path, 0, &vars).ok()?;
                let p = std::path::PathBuf::from(p.trim());
                (p.is_absolute() && !p.starts_with(&config) && !p.starts_with(&workspace))
                    .then(|| format!("{} = {}", d.path, p.display()))
            })
            .collect();
        assert!(outside.is_empty(), "{outside:#?}");
    }

    #[test]
    fn two_clients_edit_one_shared_model_each_in_its_own_workspace() {
        // ECA-004 AC: two clients open the same shared model read-write, each with its own
        // local workspace (and configuration).
        use seized_core::config_model::AssemblyKind;
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let share = tmp.path().join("share");
        std::fs::create_dir_all(&share).unwrap();
        let model = share.join("model.sscm");
        let client = |name: &str| {
            let dir = tmp.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let mut s = crate::actions::tests::test_state(&dir);
            s.settings
                .set(
                    crate::config_workbench_ui::CONNECTION_SETTING,
                    Value::Text(format!("{};mode=read-write", model.display())),
                )
                .unwrap();
            s
        };
        // The administrator's first client makes the model on the share.
        let mut a = client("a");
        a.settings
            .set(
                crate::config_workbench_ui::CONNECTION_SETTING,
                Value::Text("empty".into()),
            )
            .unwrap();
        a.open_configurator().unwrap();
        a.switch_model(&model, false).unwrap();
        a.new_config_assembly(AssemblyKind::Library, "FromA", &[])
            .unwrap();
        a.save_model().unwrap();
        let mut b = client("b");
        b.open_configurator().unwrap();
        assert!(
            a.config_doc().is_some() && b.config_doc().is_some(),
            "both open"
        );
        b.new_config_assembly(AssemblyKind::Library, "FromB", &[])
            .unwrap();
        b.save_model().unwrap();
        a.new_config_assembly(AssemblyKind::Library, "AgainA", &[])
            .unwrap();
        a.save_model().unwrap();
        assert_ne!(a.projects_dir, b.projects_dir, "own workspaces");
        assert_ne!(a.config.root, b.config.root, "own configurations");
        // Every client's saved work is in the shared model.
        let mut c = client("c");
        c.open_configurator().unwrap();
        let names: Vec<String> =
            seized_core::config_model::assemblies(c.config_doc().unwrap(), AssemblyKind::Library)
                .iter()
                .map(|l| seized_core::config_model::name(l).to_string())
                .collect();
        for n in ["FromA", "FromB", "AgainA"] {
            assert!(names.contains(&n.to_string()), "{n}: {names:?}");
        }
    }

    #[test]
    fn user_settings_reappear_after_a_version_change() {
        // ECA-052 AC (and ECA-070 for every user of a shared install): back up the old
        // configuration, install anew, restore it: the user's settings reappear.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let start = |config: &std::path::Path| {
            let startup = seized_core::startup::Startup::of(
                &seized_core::startup::parse(&format!("-configuration\n{}\n", config.display())),
                |_| None,
            )
            .unwrap();
            let cmd = crate::cmdline::CommandLine {
                startup,
                user: Some("ada".into()),
                station: Some("box".into()),
                ..Default::default()
            };
            crate::app::SeizedSchematicApp::boot(&cmd).0
        };
        let old = tmp.path().join("old");
        let mut app = start(&old);
        app.state
            .set_setting("user.gui.language", Value::Text("de".into()))
            .unwrap();
        drop(app);
        use seized_io::folder_archive::{self as fa, Kind, Paths};
        let archive = fa::backup(&old, Kind::Configuration, "old", None).unwrap();
        let new = tmp.path().join("new");
        assert_eq!(start(&new).state.settings.text("user.gui.language"), "en");
        fa::restore(&[archive], Kind::Configuration, &new, Paths::Relative, true).unwrap();
        assert_eq!(start(&new).state.settings.text("user.gui.language"), "de");
    }

    #[test]
    fn a_full_backup_cycle_restores_model_preferences_and_resources() {
        // ECA-066 AC: a full backup cycle restores. ECA-068 AC: imported preferences equal
        // the exported ones. ECA-067 AC: the restored resource folder reproduces the tree.
        use seized_core::action::ActionContext;
        use seized_core::config_model::AssemblyKind;
        use seized_core::settings::Layer;
        use seized_core::value::Value;
        use seized_io::folder_archive::{self as fa, Kind, Paths};
        let tmp = tempfile::tempdir().unwrap();
        let backup = tmp.path().join("backup");
        std::fs::create_dir_all(&backup).unwrap();
        let install = |name: &str| {
            let dir = tmp.path().join(name);
            std::fs::create_dir_all(&dir).unwrap();
            let mut s = crate::actions::tests::test_state(&dir);
            s.settings
                .set(
                    crate::config_workbench_ui::CONNECTION_SETTING,
                    Value::Text("empty".into()),
                )
                .unwrap();
            s.open_configurator().unwrap();
            s.switch_model(&dir.join("model.sscm"), false).unwrap();
            (s, dir)
        };
        // The old installation: preferences, a model and a resource folder.
        let (mut old, old_dir) = install("old");
        old.set_setting("user.gui.language", Value::Text("de".into()))
            .unwrap();
        old.set_setting("user.configurator.preferred_column_width", Value::Int(120))
            .unwrap();
        old.new_config_assembly(AssemblyKind::Library, "Motors", &[])
            .unwrap();
        old.save_model().unwrap();
        let resources = old_dir.join("resources");
        std::fs::create_dir_all(resources.join("ECAD/Page")).unwrap();
        std::fs::write(resources.join("ECAD/Page/start.sschpm"), "page").unwrap();
        std::fs::write(resources.join("notes.txt"), "notes").unwrap();
        // Backup: preferences, model and resources, each into its file.
        let prefs = backup.join("preferences.xml");
        let mut c = ActionContext::from([("XMLFile", prefs.to_str().unwrap())]);
        old.run_action(None, "ExportSettings", &mut c).unwrap();
        let model = backup.join("model.sscmx");
        old.export_config_model(&model, &[], &[]).unwrap();
        std::fs::write(
            backup.join("resources.zip"),
            fa::backup(&resources, Kind::Resources, "old", None).unwrap(),
        )
        .unwrap();
        // A new installation with its defaults, restored from the backup.
        let (mut new, new_dir) = install("new");
        assert_ne!(new.settings.text("user.gui.language"), "de");
        let mut c = ActionContext::from([("XMLFile", prefs.to_str().unwrap())]);
        new.run_action(None, "ImportSettings", &mut c).unwrap();
        assert_eq!(
            new.settings.layer_values(Layer::User),
            old.settings.layer_values(Layer::User),
            "imported preferences equal the exported"
        );
        new.run_config_command(
            "config.import_model",
            &[seized_core::config_component::Datum::Str(
                model.display().to_string(),
            )],
        )
        .unwrap();
        let libraries: Vec<String> =
            seized_core::config_model::assemblies(new.config_doc().unwrap(), AssemblyKind::Library)
                .iter()
                .map(|l| seized_core::config_model::name(l).to_string())
                .collect();
        assert!(libraries.contains(&"Motors".to_string()), "{libraries:?}");
        let restored = new_dir.join("resources");
        fa::restore(
            &[std::fs::read(backup.join("resources.zip")).unwrap()],
            Kind::Resources,
            &restored,
            Paths::Relative,
            true,
        )
        .unwrap();
        let tree = |d: &std::path::Path| -> Vec<std::path::PathBuf> {
            let mut v: Vec<_> = walk(d)
                .into_iter()
                .map(|p| p.strip_prefix(d).unwrap().to_path_buf())
                .collect();
            v.sort();
            v
        };
        assert_eq!(tree(&restored), tree(&resources));
    }

    fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
        let mut out = Vec::new();
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() {
                out.extend(walk(&p));
            } else {
                out.push(p);
            }
        }
        out
    }
}
