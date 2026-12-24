//! The configurator's tutorial (ECT-009): starter models, import files, job definitions and
//! the finished libraries, written into a folder. The five job scenarios of ECT-038 are tests
//! over exactly these files.

use std::path::{Path, PathBuf};

use seized_core::command::Change;
use seized_core::config_component::Datum;
use seized_core::config_examples::{self as ex, disciplines as exd};
use seized_core::config_exchange::Exchange;
use seized_core::config_formula::literal_formula;
use seized_core::object::Document;
use seized_store::config_model_store::ModelDb;

use crate::state::AppState;

/// The files that are the same in every tutorial, by their path in it.
const FILES: [(&str, &str); 3] = [
    ("README.md", include_str!("../tutorial/README.md")),
    (
        "import/feeder.imx",
        include_str!("../tutorial/import/feeder.imx"),
    ),
    (
        "import/feeder-inspect.imx",
        include_str!("../tutorial/import/feeder-inspect.imx"),
    ),
];

/// The job definitions, which name folders of the tutorial as `{import}` and `{export}`.
const JOBS: [(&str, &str); 4] = [
    (
        "1-import.jmx",
        include_str!("../tutorial/jobs/1-import.jmx"),
    ),
    (
        "2-export.jmx",
        include_str!("../tutorial/jobs/2-export.jmx"),
    ),
    ("4-web.jmx", include_str!("../tutorial/jobs/4-web.jmx")),
    ("5-map.jmx", include_str!("../tutorial/jobs/5-map.jmx")),
];

/// What brings a model from one state of the tutorial to the next.
type Step = fn(&Document) -> Result<Vec<Change>, String>;

/// Folder `dir` as a text of a formula inside XML, ending with a separator.
fn folder_literal(dir: &Path) -> String {
    let text = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
    let formula = literal_formula(&Datum::Str(text)).expect("a text has a literal");
    seized_io::list_file::xml_escape(formula.trim_start_matches('='))
}

/// Writes the tutorial into `folder`, which must be new or empty; its absolute path.
pub fn write(folder: &Path) -> Result<PathBuf, String> {
    let io = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    let folder = std::path::absolute(folder).map_err(|e| io(folder, e))?;
    if folder.exists()
        && std::fs::read_dir(&folder)
            .map_err(|e| io(&folder, e))?
            .next()
            .is_some()
    {
        return Err(format!("{} is not empty", folder.display()));
    }
    let put = |path: &str, text: &str| -> Result<(), String> {
        let p = folder.join(path);
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).map_err(|e| io(d, e))?;
        }
        std::fs::write(&p, text).map_err(|e| io(&p, e))
    };
    for d in ["input/1", "input/2", "output/export", "error"] {
        let d = folder.join(d);
        std::fs::create_dir_all(&d).map_err(|e| io(&d, e))?;
    }
    for (path, text) in FILES {
        put(path, text)?;
    }
    for (path, text) in ex::LIST_TEXTS.into_iter().chain(exd::PROGRAM_TEXTS) {
        put(&format!("models/{path}"), text)?;
    }
    let import = folder_literal(&folder.join("import"));
    let export = folder_literal(&folder.join("output").join("export"));
    for (name, text) in JOBS {
        let text = text
            .replace("{import}", &import)
            .replace("{export}", &export);
        put(&format!("jobs/{name}"), &text)?;
    }
    put(
        "import/Parts.xml",
        &seized_store::parts_xml::to_xml(&exd::parts_package()?),
    )?;
    crate::config_tutorial_macros::write(&folder.join("models"))?;
    // A starter model, made by `steps`; what it holds.
    let model = |name: &str, steps: &[Step]| -> Result<Document, String> {
        let failed = |e: seized_store::StoreError| e.to_string();
        let mut m = ModelDb::create(&folder.join("models").join(name)).map_err(failed)?;
        for step in steps {
            let cs = step(&m.session.doc)?;
            m.session
                .commit("Tutorial", cs)
                .map_err(|e| e.to_string())?;
        }
        m.save().map_err(failed)?;
        Ok(m.session.doc.clone())
    };
    let start = model("start.sscm", &[ex::feeder])?;
    let mut solution = model("upgraded.sscm", &[ex::feeder, ex::upgraded])?;
    let generation = model("generation.sscm", &[ex::feeder, exd::disciplines])?;
    // The finished libraries; the command's is in no starter model.
    let cs = ex::action(&solution)?;
    seized_core::command::apply_raw(&mut solution, cs);
    for (doc, name, file) in [
        (&start, ex::MECHATRONIC, "Chapter1"),
        (&solution, ex::ARCHITECTURE, ex::ARCHITECTURE),
        (&solution, ex::MECHATRONIC, ex::MECHATRONIC),
        (&solution, ex::COMPONENT_LIST, ex::COMPONENT_LIST),
        (&solution, ex::ACTIONS, ex::ACTIONS),
        (&generation, ex::ARCHITECTURE, "Generation_Architecture"),
        (&generation, ex::MECHATRONIC, "Generation_Mechatronic"),
        (&generation, exd::SCHEMATIC, exd::SCHEMATIC),
        (&generation, exd::PANEL, exd::PANEL),
        (&generation, exd::PROGRAM, exd::PROGRAM),
    ] {
        let x = Exchange::of(doc, &[name.to_string()])?;
        put(&format!("reference/{file}.sscmx"), &x.to_text())?;
    }
    Ok(folder)
}

pub fn register(r: &mut seized_core::action::ActionRegistry<AppState>) {
    use seized_core::action::{ActionDef, ActionError, Channels, Param};
    const FOLDER: &[Param] = &[Param::required("Folder", "A new or empty folder")];
    r.register(
        ActionDef::new(
            "config.write_tutorial",
            "Write the tutorial files",
            "Write the configurator's tutorial into a folder: models, import files, job definitions and finished libraries (ECT-009)",
        )
        .params(FOLDER)
        // A button of the configurator asks for the folder.
        .channels(Channels::new(true, true, false)),
        |s: &mut AppState, ctx| {
            let folder = ctx.get("Folder").unwrap_or_default().trim().to_string();
            if folder.is_empty() {
                return Err(ActionError::InvalidArgument("A folder is missing".into()));
            }
            let at = write(Path::new(&folder)).map_err(ActionError::Failed)?;
            s.status = format!("{}: {}", s.i18n.tr("The tutorial is in"), at.display());
            Ok(())
        },
    );
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use seized_core::cloud::{JobInfo, JobState, Transport};
    use seized_core::config_component as cc;
    use seized_core::config_model as cm;
    use seized_core::object::ObjectId;

    use super::*;
    use crate::actions::tests::{Checked, test_state};
    use crate::config_jobs::ServerFolders;
    use crate::job_worker::tests::finished;
    use crate::job_worker::{Background, WorkerOptions};

    /// The tutorial in a folder whose name needs care in a formula and in XML.
    struct Tutorial {
        _tmp: tempfile::TempDir,
        at: PathBuf,
        client: seized_cloud::Client,
    }

    fn tutorial() -> Tutorial {
        let tmp = tempfile::tempdir().unwrap();
        let at = write(&tmp.path().join("Ada's R&D")).unwrap();
        let data = tmp.path().join("server");
        let token = seized_server::init(&data, "Acme", "a@example.com", "Ada")
            .unwrap()
            .secret;
        let server: Arc<dyn Transport> = Arc::new(seized_server::InProcess::new(&data).unwrap());
        Tutorial {
            client: seized_cloud::Client::with(server, &token),
            at,
            _tmp: tmp,
        }
    }

    impl Tutorial {
        fn worker(&self) -> Background {
            let w = Background::start(
                self.client.clone(),
                WorkerOptions {
                    alias: "local".into(),
                    // The tutorial's setting: one job at a time.
                    slots: 1,
                    definitions: self.at.join("jobs"),
                    folders: ServerFolders {
                        success: self.at.join("output"),
                        failed: self.at.join("error"),
                    },
                    config: Some(self.at.join("config")),
                    poll: Duration::from_millis(50),
                    repository: None,
                },
            );
            while self.client.workers().unwrap().is_empty() {
                std::thread::sleep(Duration::from_millis(20));
            }
            w
        }

        /// Drops import file `file` into incoming folder `into`; the job it starts, finished.
        fn drop_file(&self, file: &str, into: &str) -> JobInfo {
            let before: Vec<String> = self.jobs();
            // Written elsewhere and renamed, so the worker never sees half a file.
            let part = self.at.join("input").join("part");
            std::fs::copy(self.at.join("import").join(file), &part).unwrap();
            std::fs::rename(&part, self.at.join("input").join(into).join(file)).unwrap();
            for _ in 0..1200 {
                if let Some(id) = self.jobs().into_iter().find(|j| !before.contains(j)) {
                    let j = finished(&self.client, &id);
                    assert_eq!(j.state, JobState::Succeeded, "{:?}", j.log);
                    return j;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            panic!("no job came for {file}");
        }

        fn jobs(&self) -> Vec<String> {
            let jobs = self.client.jobs().unwrap();
            jobs.into_iter().map(|j| j.id).collect()
        }

        fn request(&self, definition: &str, params: &[(&str, &str)]) -> JobInfo {
            let params: serde_json::Map<String, serde_json::Value> = params
                .iter()
                .map(|(k, v)| ((*k).to_string(), serde_json::json!(v)))
                .collect();
            let j = self
                .client
                .request_job(definition, &serde_json::json!({ "params": params }))
                .unwrap();
            finished(&self.client, &j.id)
        }

        /// The model a finished job offers for download.
        fn result(&self, j: &JobInfo) -> Document {
            assert_eq!(j.state, JobState::Succeeded, "{:?}", j.log);
            assert_eq!(j.downloads.len(), 1);
            let folder = PathBuf::from(j.folder.clone().unwrap());
            let below = folder.canonicalize().unwrap();
            assert!(
                below.starts_with(self.at.join("output").canonicalize().unwrap()),
                "{folder:?}"
            );
            exported(&folder.join("results").join("Feeder.sscmx"))
        }
    }

    /// Exported file `file` opened in an empty model.
    fn exported(file: &Path) -> Document {
        let tmp = tempfile::tempdir().unwrap();
        let s = imported(tmp.path(), &[file]);
        s.config_doc().unwrap().clone()
    }

    fn imported(dir: &Path, files: &[&Path]) -> Checked {
        let mut s = test_state(dir);
        ModelDb::create(&dir.join("m.sscm"))
            .unwrap()
            .save()
            .unwrap();
        s.open_config_model(&dir.join("m.sscm")).unwrap();
        for f in files {
            s.run_config_command(
                "config.import_model",
                &[Datum::Str(f.display().to_string())],
            )
            .unwrap();
        }
        s
    }

    fn named(doc: &Document, name: &str) -> Option<ObjectId> {
        seized_core::config_action::named(doc, name).map(|o| o.id)
    }

    /// Whether component `name` (an update numbers what it places) below the feeder is there, and enabled.
    fn active(doc: &Document, name: &str) -> bool {
        named(doc, &format!("Feeder.Feeder.{name}")).is_some_and(|i| cc::is_enabled(doc, i).0)
    }

    #[test]
    fn job_scenarios_one_to_three_run_on_dropped_files() {
        // ECT-038, tests 1 to 3, over the tutorial's own definitions.
        let t = tutorial();
        let model = t.at.join("models/upgraded.sscm");
        let names = |doc: &Document| -> Vec<String> {
            cm::assemblies(doc, cm::AssemblyKind::Project)
                .into_iter()
                .map(|p| cm::name(p).to_string())
                .collect()
        };
        let before = ModelDb::open(&model, true).unwrap().session.doc.clone();
        let export = t.at.join("output/export/Feeder.sscmx");
        let worker = t.worker();
        // 1: the import happens in the job's model and leaves nothing outside it.
        let j = t.drop_file("feeder.imx", "1");
        assert!(
            j.log.iter().any(|l| l.contains("ok config.import_imx")),
            "{:?}",
            j.log
        );
        let after = ModelDb::open(&model, true).unwrap().session.doc.clone();
        assert_eq!(names(&after), Vec::<String>::new());
        assert!(seized_core::config_exchange::same_model(&before, &after));
        assert!(!export.exists());
        // 2: with an export, the project is in a file of the fixed folder, its placeholder
        // empty.
        t.drop_file("feeder.imx", "2");
        let doc = exported(&export);
        assert_eq!(names(&doc), ["Feeder"]);
        for n in ["Insert", "Move", "Store"] {
            assert!(active(&doc, n), "{n}");
        }
        assert!(!active(&doc, "Inspect") && !active(&doc, "Discard"));
        let feeder = named(&doc, "Feeder.Feeder").unwrap();
        assert!(cc::held(&doc, feeder, "Inspect").is_empty());
        // 3: the same definition with only the imported file changed: the inspection, its
        // orientation inspector and the optical sensor are placed.
        let definition = std::fs::read(t.at.join("jobs/2-export.jmx")).unwrap();
        t.drop_file("feeder-inspect.imx", "2");
        drop(worker);
        assert_eq!(
            definition,
            std::fs::read(t.at.join("jobs/2-export.jmx")).unwrap()
        );
        let doc = exported(&export);
        assert_eq!(names(&doc), ["Feeder"]);
        for n in [
            "Inspect",
            "Inspect.OrientationInspector1",
            "Inspect.OrientationInspector1.PositionSensorOptical1",
            "Discard",
        ] {
            assert!(active(&doc, n), "{n}");
        }
    }

    #[test]
    fn job_scenarios_four_and_five_run_on_web_requests() {
        // ECT-038 AC, tests 4 and 5: a download by URL, and the five pairs of a request in
        // the feeder's map, written by a command of the model.
        let t = tutorial();
        let worker = t.worker();
        let j = t.request("4-web.jmx", &[("file", "feeder-inspect")]);
        let doc = t.result(&j);
        assert!(active(&doc, "Inspect.OrientationInspector1"));
        // A request cannot reach a file outside the import folder.
        let j = t.request("4-web.jmx", &[("file", "../import/feeder")]);
        assert_eq!(j.state, JobState::Failed, "{:?}", j.log);
        let first = PathBuf::from(
            t.request("4-web.jmx", &[("file", "feeder")])
                .folder
                .unwrap(),
        )
        .join("results/Feeder.sscmx");
        // As the README says: the result and the command's library in a model of their own.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = imported(
            tmp.path(),
            &[&first, &t.at.join("reference/T_Actions.sscmx")],
        );
        s.save_model().unwrap();
        drop(s);
        std::fs::copy(tmp.path().join("m.sscm"), t.at.join("models/result.sscm")).unwrap();
        let pairs = [
            ("EAN", "4006381333931"),
            ("Weight", "12.5"),
            ("MaxSpeed", "0.8"),
            ("MaxFunctiongroups", "5"),
            ("Option", "Inspection"),
        ];
        let j = t.request("5-map.jmx", &pairs);
        drop(worker);
        let doc = t.result(&j);
        let feeder = named(&doc, "Feeder.Feeder").unwrap();
        let Datum::Map(_, got) = cc::value(&doc, feeder, ex::MAP_PARAMETER).unwrap() else {
            panic!("a map");
        };
        assert_eq!(got.len(), pairs.len());
        for (k, v) in pairs {
            assert!(
                got.contains(&(Datum::Str(k.into()), Datum::Str(v.into()))),
                "{k}: {got:?}"
            );
        }
    }

    #[test]
    fn chapters_compare_equal_to_their_finished_libraries() {
        // ECT-009 AC over the packaged files, and a second run into the same folder is
        // refused.
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let at = tmp.path().join("tutorial");
        let mut ctx = seized_core::action::ActionContext::new();
        ctx.set("Folder", at.display().to_string());
        s.run_action(None, "config.write_tutorial", &mut ctx)
            .unwrap();
        assert!(write(&at).unwrap_err().contains("not empty"));
        let differences = |s: &mut Checked, reference: &str| -> Vec<String> {
            let file = at.join("reference").join(reference).display().to_string();
            let mut c = seized_core::action::ActionContext::from([("File", file.as_str())]);
            s.run_action(None, "config.compare_reference", &mut c)
                .unwrap();
            let log = &s.config_workbench.as_ref().unwrap().log;
            let last = log.actions.last().unwrap();
            last.children.iter().map(|e| e.text.clone()).collect()
        };
        s.open_config_model(&at.join("models/start.sscm")).unwrap();
        assert_eq!(differences(&mut s, "Chapter1.sscmx"), ["No differences"]);
        let missing = differences(&mut s, "T_Mechatronic.sscmx");
        assert!(missing.iter().any(|l| l.starts_with("+ ")), "{missing:?}");
        s.open_config_model(&at.join("models/upgraded.sscm"))
            .unwrap();
        for l in ["T_Architecture", "T_Mechatronic", "T_ComponentList"] {
            assert_eq!(
                differences(&mut s, &format!("{l}.sscmx")),
                ["No differences"],
                "{l}"
            );
        }
        s.open_config_model(&at.join("models/generation.sscm"))
            .unwrap();
        for l in [
            "Generation_Architecture",
            "Generation_Mechatronic",
            exd::SCHEMATIC,
            exd::PANEL,
            exd::PROGRAM,
        ] {
            assert_eq!(
                differences(&mut s, &format!("{l}.sscmx")),
                ["No differences"],
                "{l}"
            );
        }
    }

    /// The generation chapters' model with project `Plant` holding a feeder, as their first
    /// step says; the project and the feeder.
    fn plant(s: &mut Checked, at: &Path) -> (ObjectId, ObjectId) {
        s.open_config_model(&at.join("models/generation.sscm"))
            .unwrap();
        let p = s
            .new_config_assembly(
                cm::AssemblyKind::Project,
                "Plant",
                &[ex::ARCHITECTURE.into(), ex::MECHATRONIC.into()],
            )
            .unwrap();
        let doc = s.config_doc().unwrap();
        let root = cm::mechatronic_root_of(doc, p).unwrap();
        let of = ex::class_name(doc, "Feeder").unwrap();
        let feeder = s.drop_config_class(root, &of).unwrap();
        (p, feeder)
    }

    #[test]
    fn the_generation_chapters_give_pages_a_panel_and_a_program() {
        // ECT-025 AC, ECT-030 AC, ECC-015 AC over the tutorial's own files.
        use seized_core::{function, placement3d as p3, text};
        let tmp = tempfile::tempdir().unwrap();
        let mut s = test_state(tmp.path());
        let at = write(&tmp.path().join("Ada's R&D")).unwrap();
        let (p, feeder) = plant(&mut s, &at);
        s.create_parts_database(&tmp.path().join("Parts")).unwrap();
        s.parts_database().unwrap();
        let behaviour = seized_core::parts_exchange::Behaviour::AddNew;
        s.import_parts(
            &[at.join("import/Parts.xml")],
            None,
            behaviour,
            "",
            "",
            false,
        )
        .unwrap();
        for (inspect, pages, sensors, devices) in [
            // Two devices and the input cards, four end brackets, three supply terminals and
            // those of the sensors.
            (true, 2, 10, 2 + 7 + 4 + 3 + 29),
            (false, 1, 7, 2 + 5 + 4 + 3 + 20),
        ] {
            s.set_config_value(feeder, ex::INSPECT_OPTION, &inspect.to_string())
                .unwrap();
            let g = s
                .generate_schematic_project(p, None, crate::config_generate_ui::Reuse::Fresh)
                .unwrap();
            assert!(g.messages.is_empty(), "{:?}", g.messages);
            let warnings: Vec<String> = {
                use seized_core::config_log::Severity;
                let log = &s.config_workbench.as_ref().unwrap().log;
                let entries = log.actions.iter().flat_map(|a| &a.children);
                entries
                    .filter(|e| matches!(e.severity, Severity::Warning | Severity::Error))
                    .map(|e| e.text.clone())
                    .collect()
            };
            assert!(warnings.is_empty(), "{warnings:?}");
            let order = s.page_order();
            assert_eq!(order.len(), pages);
            let doc = s.project_doc().unwrap();
            let lang = seized_core::value::Lang::new("en");
            assert!(
                !doc.of_class(seized_core::props::class::TEXT)
                    .any(|t| text::content_of(t, &lang).contains('<')),
                "every variable and anchor is gone"
            );
            let tags: std::collections::BTreeSet<String> = doc
                .of_class(function::CLASS)
                .map(|f| {
                    f.text(seized_core::identifier::Block::Device.key())
                        .to_string()
                })
                .filter(|t| t.starts_with('S'))
                .collect();
            let wanted: std::collections::BTreeSet<String> =
                (1..=sensors).map(|n| format!("S{n}")).collect();
            assert_eq!(tags, wanted);
            // The cabinet: its panel, five ducts and two rails beside the devices.
            let space = doc
                .of_class(seized_core::layout_space::CLASS)
                .next()
                .unwrap()
                .id;
            let names: Vec<&str> = p3::items_in(doc, space)
                .iter()
                .map(|o| o.text(p3::NAME_KEY))
                .collect();
            let is_device = |n: &&&str| {
                ["X1", "Input", "EndBracket", "Terminal"]
                    .iter()
                    .any(|p| n.starts_with(p))
                    || (n.starts_with(['T', 'Q']) && n[1..].parse::<u32>().is_ok())
            };
            assert_eq!(names.iter().filter(is_device).count(), devices, "{names:?}");
            for (kind, n) in [("Duct_", 5), ("Rail_", 2)] {
                let found = names.iter().filter(|x| x.starts_with(kind)).count();
                assert_eq!(found, n, "{names:?}");
            }
            let files = s
                .generate_text_code("Plant", exd::PROGRAM_DISCIPLINE)
                .unwrap();
            assert_eq!(files.len(), 2, "{files:?}");
            let program = files.iter().find(|f| f.ends_with("Program.scl")).unwrap();
            let calls = std::fs::read_to_string(program).unwrap();
            assert_eq!(calls.matches("CALL ").count(), if inspect { 6 } else { 5 });
        }
    }
}
