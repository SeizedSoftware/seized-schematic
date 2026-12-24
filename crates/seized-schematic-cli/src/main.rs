//! `seized-schematic-cli`: Seized Schematic without a window (T1.27, ADR-0006). For scripts and batch runs
//! that need no user interface: create a project, print what a project holds, export it as
//! JSON, reorganize a project that no longer opens (PRJ-012), and run an action or a
//! script on a project through the engine (AUTO-008, ADR-0101).
//!
//! The desktop application takes its own command line (AUTO-008, API-010); this tool is the
//! headless counterpart and never opens a window.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use seized_core::action::ActionContext;
use seized_core::object::Document;
use seized_core::page::{self, PageStructure};
use seized_core::settings::{Settings, SettingsRegistry};
use seized_core::value::{DisplayFormat, Lang};
use seized_schematic::engine::Engine;
use seized_store::basic_project::{self, CreateOptions};
use seized_store::project_data;
use seized_store::project_file::{self, Environment, OpenMode, SystemEnv};
use seized_store::{ProjectDb, settings_store};

const USAGE: &str = "\
usage: seized-schematic-cli <command> [arguments]

commands:
  new <folder> <name> [--from <basic project or backup>] [--creator <name>]
        create a project and print its file
  info <project>
        print the project's properties and pages
  export-json <project> [--out <file>]
        write every object of the project as JSON (to the terminal without --out)
  run --project <project> [--mode default|exclusive|readonly] [--config <folder>]
      (--action <action> | --script <file>) [/name:value ...]
        open the project, run one action (or a script's @start function, its
        parameters /Param1:… in order) without a window, print its result and close
        the project (AUTO-008, AUTO-018); --config keeps the settings in that folder
        instead of the user's
  library import <library.spdb> <data file> [--header <file>] [--type <keyword>]
      [--separator <char>] [--ignore <char>] [--existing overwrite|keep|delete]
        import harness library parts from a text or CSV file (HLIB-013); prints how
        many were created, changed, kept and deleted and each rejected row
  harness new <folder> <name> --from <schematic project or exchange file>
      [--config <folder>]
        create a harness project with one variant and its workspace, the
        schematic's harness data loaded into its integration hub (HWS-047);
        prints the project folder
  harness report <project> <report> --out <file> [--translation <file>]
        write harness report <report> of the harness project to <file> as txt,
        csv, xml (its style sheet beside), xls or xlsx, by the file's extension (HDOC-058);
        with a translation file, in the report's translation language (HDOC-049)
  generate --store <library store> --library <name> --project <project file>
      (--configuration <file.xml> | --import <file.xml or .xlsx>) [--version <n>]
      [--template <basic project or backup>] [--overwrite 1|0] [--config <folder>]
        generate the configurator the file names from a generator library into the
        project (BLD-025): an existing project unless --overwrite 1 makes it afresh
        from the template, a new one from the template; the configuration file wins
        over the import file; prints the messages of the run
  generate … --project <name> --storage <folder/sub-folder> --server <url>
        the same into a project of the organization's data management; the token
        comes from --token or $SEIZED_TOKEN
  generate-shared <library.zip> <project backup> --answers <file.json>
      --name <project> --messages <file.json> [--version <n>]
      [--project <project backup> | --template <basic project>] [--config <folder>]
        generate from a library shared on the server (ADR-0309) into a copy of the
        project, or into a new one, and write it as a backup; the server generates
        what people answer in the browser with this
  viewer-form <project backup> <file.json> [--config <folder>]
        draw the project for the web viewer into the file, as the server takes it
        (ADR-0304); the server publishes stored projects with this
  macro-form <file.json> <macro> ... [--config <folder>]
        draw window, symbol and 3D macros into the file, for the parts catalog portal
        (ADR-0151)
  config run <model> <command> [values ...] [--config <folder>]
        run configurator command <command> (a config.* action) on model file
        <model>, the values filling its parameters in order, a component by its
        absolute name; the model is saved when the command succeeded (ADR-0176)
  job run <definition> [--file <incoming file>] [--config <folder>]
        run job definition <definition> (.jmx) on its model, its actions in
        order, filing its data into its output or failed folder (ADR-0178);
        exits 1 when the job failed
  job watch <folder> --success <folder> --failed <folder> [--once]
      [--config <folder>]
        scan a folder of job definitions every two seconds (once with --once):
        each runs per ready file of its incoming folder, oldest first; one
        without a file trigger runs once and is filed into --success or --failed
  job submit <definition file name> --server <url> [--file <trigger file>]
  job list --server <url>
        queue a job of a definition a worker reports, or list the jobs, on a job
        server (ADR-0199); the token comes from --token or $SEIZED_TOKEN
  worker --server <url> --jobs <folder> --success <folder> --failed <folder>
      [--alias <name>] [--slots 1-99] [--config <folder>] [--token <token>]
      [--repository <folder>]
        run a job server's worker: register with the definitions of --jobs, take
        jobs while a slot is free and run each on an engine of its own, until
        stopped (ECA-011); the alias defaults to this computer's name; the
        repository folder is the base of the definitions' relative paths
  job-server --data <folder> [--addr 127.0.0.1:8686] [--cleanup-days 1-99]
      [--public-alias <url>] [--private-alias <url>] [--expose create,status,admin]
      [--mail-on-success] [--mail-on-failure] [--mail-from <address>]
      [--mail-templates <folder>] [--results [<organization>=]<folder>]...
      [--callback <url>]... [--https-addr <host:port> [--key-store <file.p12>]
      [--key-store-password-file <file>]]
      [--autostart <worker options>]
        run the job server and, with --autostart, a worker in the same process
        (ECA-012); the worker connects to --private-alias, else to the server's
        own address; finished jobs are removed after the clean-up days (30);
        results are offered for download and removed only below --success,
        --failed and the --results folders (ADR-0311); a finished job's status
        is sent only to the --callback addresses, http(s)://host[:port] (ADR-0294);
        --https-addr answers over HTTPS too (ECA-013), with the certificate of the
        PKCS#12 key store, its password in $SEIZED_KEY_STORE_PASSWORD or the file;
        without --key-store both come from the settings of --config
  plugin check <file.wasm>
        check a plug-in against the conformance checklist (ECT-004): file name,
        imports (only the host's), required exports, API version, manifest and
        native method registrations; prints each item, exits 1 when one fails
  admin backup <folder> <archive> [--resources] [--since <earlier archive>]
  admin restore <archive> [<archives made since> ...] <folder> [--resources]
      [--replace] [--paths relative|full|none]
        save a configuration folder (every user's, station's and company's settings,
        the rights database, the drop-ins) as one archive, and bring it back: into a
        new installation's folder, or, with --replace, over a shared one that a
        wrongly started client changed (ECA-052, ECA-053, ECA-070, ADR-0200); with
        --resources, a discipline's resource folder, restored below <folder>, into
        the folder it was saved from (full) or flat (none) (ECA-067, ADR-0187); with
        --since, only what changed after the earlier archive is saved: after the full
        one (differential) or after the last one (incremental); restore takes the full
        archive first and then those that build on it, in order (ECA-066)
  admin defaults [--import <settings file>] [--language de|en]
      [--set <setting>=<value> ...] [--file <defaults file>] [--clear]
        change the settings every user of this installation starts from, and
        returns to by resetting (ADR-0226): from an exported settings file, whose
        language is left out, and single settings, which win over it; --clear
        starts from the program's own defaults; prints the defaults set. They are
        kept beside the program
  admin demo-model <file>
        write the demo model (the tutorial's feeder libraries and a project with
        one feeder) to <file>, to check a new installation (ECA-001)
  seats report --server <name:port> [--password-file <file>] --definition <file>
      --last-full-days <n> | --last-days <n> | --last-hours <n>
      | --from <DD.MM.YYYY HH:MM:SS> --to <DD.MM.YYYY HH:MM:SS>
      [--time-zone UTC|Computer] [--language <language>] [--read-directly <folder>]
      [--silent]
        write a usage report of a seat server from its reporting service, or, with
        --read-directly, from a folder with the daily files (SYS-034); the names of
        the options are case-sensitive; the password comes from the file or
        $SEIZED_SEATS_PASSWORD
  seats monitor --server <name:port> [--password-file <file>] [--by bundle|user]
        print who uses which modules now; without a password only the numbers
  reorganize <project> [--advanced]
        check and compact the project database; --advanced also removes objects whose
        parent no longer exists. Works on projects that no longer open.
  help
        show this text
";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = seized_schematic::use_network_settings(&Default::default()) {
        eprintln!("seized-schematic-cli: network settings: {e}");
    }
    let mut out = std::io::stdout().lock();
    match run(&args, &mut out, &SystemEnv) {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Usage(e)) => {
            eprintln!("seized-schematic-cli: {e}\n\n{USAGE}");
            ExitCode::from(2)
        }
        Err(Failure::Failed(e)) => {
            eprintln!("seized-schematic-cli: {e}");
            ExitCode::FAILURE
        }
    }
}

#[derive(Debug, PartialEq)]
enum Failure {
    /// The command line is wrong (exit code 2).
    Usage(String),
    /// The command ran and failed (exit code 1).
    Failed(String),
}

fn failed(e: impl std::fmt::Display) -> Failure {
    Failure::Failed(e.to_string())
}

/// Positional arguments and `--name value` / `--flag` options of one command.
struct Args<'a> {
    positional: Vec<&'a str>,
    options: Vec<(&'a str, Option<&'a str>)>,
}

impl<'a> Args<'a> {
    /// Splits `args`; `valued` names the options that take a value.
    fn parse(args: &'a [String], valued: &[&str], flags: &[&str]) -> Result<Self, Failure> {
        let mut out = Args {
            positional: Vec::new(),
            options: Vec::new(),
        };
        let mut it = args.iter();
        while let Some(a) = it.next() {
            match a.strip_prefix("--") {
                Some(name) if valued.contains(&name) => {
                    let value = it
                        .next()
                        .ok_or_else(|| Failure::Usage(format!("--{name} needs a value")))?;
                    out.options.push((name, Some(value)));
                }
                Some(name) if flags.contains(&name) => out.options.push((name, None)),
                Some(name) => return Err(Failure::Usage(format!("unknown option --{name}"))),
                None => out.positional.push(a),
            }
        }
        Ok(out)
    }

    fn value(&self, name: &str) -> Option<&'a str> {
        self.options
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, v)| *v)
    }

    /// The values of every use of an option.
    fn values(&self, name: &str) -> impl Iterator<Item = &'a str> {
        self.options
            .iter()
            .filter(move |(n, _)| *n == name)
            .filter_map(|(_, v)| *v)
    }

    fn flag(&self, name: &str) -> bool {
        self.options.iter().any(|(n, _)| *n == name)
    }

    /// Exactly `n` positional arguments.
    fn exactly(&self, n: usize, what: &str) -> Result<&[&'a str], Failure> {
        if self.positional.len() == n {
            Ok(&self.positional)
        } else {
            Err(Failure::Usage(format!("expected {what}")))
        }
    }
}

/// The administrator's password for the seat server: the first line of `file`, else from the
/// environment, never from the command line, which everybody on the computer sees.
fn seat_password(file: Option<&Path>) -> Result<Option<String>, Failure> {
    let Some(f) = file else {
        return Ok(std::env::var("SEIZED_SEATS_PASSWORD").ok());
    };
    let t = std::fs::read_to_string(f).map_err(|e| failed(format!("{}: {e}", f.display())))?;
    Ok(Some(t.lines().next().unwrap_or_default().to_string()))
}

/// `seats report` and `seats monitor` (SYS-034, SYS-027).
fn seats(rest: &[String], out: &mut dyn Write, env: &dyn Environment) -> Result<(), Failure> {
    use seized_cloud::seats::{Client, reported};
    match rest.first().map(String::as_str) {
        Some("report") => {
            let a =
                seized_store::seat_report::Arguments::parse(&rest[1..]).map_err(Failure::Usage)?;
            if a.logs.is_none() && a.server.is_empty() {
                return Err(Failure::Usage(
                    "a report needs --server or --read-directly".into(),
                ));
            }
            let password = seat_password(a.password.as_deref())?.unwrap_or_default();
            let (file, rows) = a
                .make(env.user(), env.now(), |from, to| {
                    Ok(reported(&a.server, &password, from, to)?)
                })
                .map_err(failed)?;
            if !a.silent {
                writeln!(out, "{} ({rows} lines)", file.display()).map_err(failed)?;
            }
            Ok(())
        }
        Some("monitor") => {
            let a = Args::parse(&rest[1..], &["server", "password-file", "by"], &[])?;
            let server = a
                .value("server")
                .ok_or_else(|| Failure::Usage("seats monitor needs --server".into()))?;
            let by_user = match a.value("by") {
                None | Some("bundle") => false,
                Some("user") => true,
                Some(o) => {
                    return Err(Failure::Usage(format!("--by is bundle or user, not {o}")));
                }
            };
            let c = Client::new(server).map_err(failed)?;
            let o = match seat_password(a.value("password-file").map(Path::new))? {
                Some(p) => {
                    let admin = c.sign_in(&p).map_err(failed)?;
                    let o = admin.overview();
                    admin.sign_out();
                    o
                }
                None => c.overview(""),
            }
            .map_err(failed)?;
            print_seats(&o, by_user, out).map_err(failed)
        }
        _ => Err(Failure::Usage(
            "expected seats report or seats monitor".into(),
        )),
    }
}

/// What the monitor shows, as columns between tabs.
fn print_seats(
    o: &seized_core::seats::Overview,
    by_user: bool,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    let serving = if o.serving { "serving" } else { "not serving" };
    writeln!(out, "{}\t{}\t{serving}", o.name, o.role.label())?;
    if by_user {
        let Some(sessions) = &o.sessions else {
            return writeln!(
                out,
                "names are shown with the administrator's password only"
            );
        };
        writeln!(out, "user\tcomputer\tversion\tmodules")?;
        for s in sessions {
            let modules: Vec<&str> = s.modules.iter().map(String::as_str).collect();
            let modules = modules.join(", ");
            writeln!(out, "{}\t{}\t{}\t{modules}", s.user, s.computer, s.version)?;
        }
        for l in o.loans.iter().flatten() {
            let modules: Vec<&str> = l.modules.iter().map(String::as_str).collect();
            let modules = modules.join(", ");
            writeln!(out, "{}\t{}\tborrowed\t{modules}", l.user, l.computer)?;
        }
        return Ok(());
    }
    writeln!(out, "bundle\tmodule\tused\tborrowed\tfree\tby")?;
    for r in &o.rows {
        let free = r.counts.free.map_or("-".into(), |n| n.to_string());
        let (used, borrowed) = (r.counts.used, r.counts.borrowed);
        let by = r.holders.join(", ");
        writeln!(
            out,
            "{}\t{}\t{used}\t{borrowed}\t{free}\t{by}",
            r.bundle, r.module
        )?;
    }
    Ok(())
}

/// `library import` (HLIB-013): the settings from the options, the import, the report.
fn library_import(library: &str, data: &str, a: &Args, out: &mut dyn Write) -> Result<(), Failure> {
    use seized_core::harness_import::{self as hi, Existing, Settings};
    let ch = |name: &str| -> Result<Option<char>, Failure> {
        match a.value(name) {
            None => Ok(None),
            Some(v) => {
                let mut cs = v.chars();
                match (cs.next(), cs.next()) {
                    (Some(c), None) => Ok(Some(c)),
                    _ => Err(Failure::Usage(format!("--{name} takes one character"))),
                }
            }
        }
    };
    let mut settings = Settings::default();
    if let Some(c) = ch("separator")? {
        settings.separator = c;
    }
    if let Some(c) = ch("ignore")? {
        settings.ignore = Some(c);
    }
    if let Some(t) = a.value("type") {
        settings.item_type = Some(
            hi::item_type_keyword(t)
                .ok_or_else(|| Failure::Usage(format!("'{t}' is not a component type keyword")))?,
        );
    }
    settings.existing = match a.value("existing") {
        None | Some("overwrite") => Existing::Overwrite,
        Some("keep") => Existing::DoNotChange,
        Some("delete") => Existing::DeleteExisting,
        Some(o) => return Err(Failure::Usage(format!("--existing: unknown policy '{o}'"))),
    };
    let mut db =
        seized_store::parts_store::PartsDb::open(Path::new(library), false).map_err(failed)?;
    let r = seized_store::harness_library::import_file(
        &mut db,
        Path::new(data),
        a.value("header").map(Path::new),
        &settings,
    )
    .map_err(failed)?;
    let c = r.counts;
    writeln!(
        out,
        "created {}, changed {}, kept {}, deleted {}",
        c.created, c.changed, c.unchanged, c.deleted
    )
    .map_err(failed)?;
    for (line, why) in &r.rejected {
        writeln!(out, "rejected row {line}: {why}").map_err(failed)?;
    }
    Ok(())
}

/// The options of a worker (ECA-063), for `worker` and `job-server --autostart`.
const WORKER_OPTIONS: &[&str] = &[
    "server",
    "token",
    "alias",
    "slots",
    "jobs",
    "success",
    "failed",
    "config",
    "repository",
];

/// The job server's token: `--token`, else `$SEIZED_TOKEN` (kept out of the process list).
fn token(a: &Args) -> Result<String, Failure> {
    a.value("token")
        .map(str::to_string)
        .or_else(|| std::env::var("SEIZED_TOKEN").ok())
        .filter(|t| !t.trim().is_empty())
        .ok_or_else(|| Failure::Usage("a token is needed: --token or $SEIZED_TOKEN".into()))
}

/// A client of the job server `--server` names.
fn job_client(a: &Args) -> Result<seized_cloud::Client, Failure> {
    let url = a
        .value("server")
        .ok_or_else(|| Failure::Usage("--server is needed".into()))?;
    Ok(seized_cloud::Client::new(url, &token(a)?))
}

/// A worker's options from the command line (ECA-063).
fn worker_options(
    a: &Args,
    env: &dyn Environment,
) -> Result<seized_schematic::job_worker::WorkerOptions, Failure> {
    let need = |n: &str| {
        a.value(n)
            .map(PathBuf::from)
            .ok_or_else(|| Failure::Usage(format!("--{n} is needed")))
    };
    let slots = match a.value("slots") {
        None => 1,
        Some(t) => t
            .parse::<u32>()
            .ok()
            .filter(|n| (1..=99).contains(n))
            .ok_or_else(|| Failure::Usage(format!("--slots takes 1 to 99, not {t}")))?,
    };
    Ok(seized_schematic::job_worker::WorkerOptions {
        alias: a.value("alias").map_or_else(|| env.host(), str::to_string),
        slots,
        definitions: need("jobs")?,
        folders: seized_schematic::config_jobs::ServerFolders {
            success: need("success")?,
            failed: need("failed")?,
        },
        config: a.value("config").map(PathBuf::from),
        poll: std::time::Duration::from_secs(1),
        repository: a.value("repository").map(PathBuf::from),
    })
}

/// `admin defaults` (ADR-0226, HLIB-001): writes the installation's defaults file, every value
/// checked, and prints it. A setting refused leaves the file as it was.
fn installation_defaults(a: &Args, out: &mut dyn Write) -> Result<(), Failure> {
    use settings_store as ss;
    let file = match a.value("file") {
        Some(f) => PathBuf::from(f),
        None => ss::installation_defaults_file(&std::env::current_exe().map_err(failed)?),
    };
    let mut settings = Settings::new(SettingsRegistry::standard());
    let mut values = if a.flag("clear") {
        Default::default()
    } else {
        ss::read_layer_file(&file).map_err(failed)?
    };
    if let Some(import) = a.value("import") {
        // A missing file is an empty layer to the reader, but not one somebody named.
        std::fs::metadata(import).map_err(|e| failed(format!("{import}: {e}")))?;
        let mut imported = ss::read_layer_file(Path::new(import)).map_err(failed)?;
        imported.remove(ss::LANGUAGE);
        values.extend(imported);
    }
    let language = a.value("language").map(|l| (ss::LANGUAGE, l));
    let single = a.values("set").map(|s| {
        s.split_once('=')
            .ok_or_else(|| Failure::Usage(format!("--set takes <setting>=<value>, not '{s}'")))
    });
    for pair in language.map(Ok).into_iter().chain(single) {
        let (path, text) = pair?;
        let def = settings
            .registry
            .get(path)
            .ok_or_else(|| failed(format!("there is no setting {path}")))?;
        values.insert(path.into(), def.parse_text(text).map_err(failed)?);
    }
    for (path, value) in &values {
        settings
            .set_default(path, value.clone())
            .map_err(|e| failed(format!("{path}: {e}")))?;
    }
    let changes = ["import", "language", "set", "clear"];
    if a.options.iter().any(|(n, _)| changes.contains(n)) {
        ss::write_layer_file(&file, &values).map_err(failed)?;
    }
    write!(out, "{}", ss::layer_to_toml(&values)).map_err(failed)
}

/// Writes the demo model to `file` (ECA-001): the tutorial's feeder libraries with the
/// feeder's initial form, and project `Demo` with one feeder, `Demo.Feeder1`, so a new
/// installation, and the web configurator, can show it opens and computes a model.
fn demo_model(file: &Path) -> Result<(), String> {
    use seized_core::config_component as cc;
    use seized_core::config_examples as ex;
    use seized_core::config_model::{self as cm, AssemblyKind};
    use seized_store::config_model_store::ModelDb;
    if file.exists() {
        return Err(format!("{}: exists already", file.display()));
    }
    let mut m = ModelDb::create(file).map_err(|e| e.to_string())?;
    let commit = |m: &mut ModelDb, cs| {
        m.session
            .commit("Demo model", cs)
            .map_err(|e| e.to_string())
    };
    let cs = ex::feeder(&m.session.doc)?;
    commit(&mut m, cs)?;
    let (p, cs) = cm::add_assembly(
        &m.session.doc,
        AssemblyKind::Project,
        "Demo",
        &[ex::ARCHITECTURE.into(), ex::MECHATRONIC.into()],
    )?;
    commit(&mut m, cs)?;
    let root = cm::mechatronic_root_of(&m.session.doc, p).ok_or("The demo project has no root")?;
    let class = ex::class_name(&m.session.doc, "Feeder").ok_or("There is no feeder class")?;
    let (_, cs) = cc::instantiate(&m.session.doc, root, &class, "Feeder1", None)?;
    commit(&mut m, cs)?;
    m.save().map_err(|e| e.to_string())
}

fn run(args: &[String], out: &mut dyn Write, env: &dyn Environment) -> Result<(), Failure> {
    let Some((command, rest)) = args.split_first() else {
        return Err(Failure::Usage("no command given".into()));
    };
    match command.as_str() {
        "new" => {
            let a = Args::parse(rest, &["from", "creator"], &[])?;
            let [dir, name] = a.exactly(2, "<folder> <name>")? else {
                unreachable!("two checked")
            };
            let options = CreateOptions {
                creator: a.value("creator").map(str::to_string),
                created_at: None,
            };
            let project = match a.value("from") {
                Some(basic) => basic_project::create_project(
                    Path::new(dir),
                    name,
                    Path::new(basic),
                    &options,
                    env,
                ),
                None => {
                    let creator = options.creator.unwrap_or_else(|| env.user());
                    project_file::create_as(Path::new(dir), name, &creator, env)
                }
            }
            .map_err(failed)?;
            writeln!(out, "{}", project.path.display()).map_err(failed)
        }
        "library" => {
            let a = Args::parse(
                rest,
                &["header", "type", "separator", "ignore", "existing"],
                &[],
            )?;
            let [sub, library, data] = a.exactly(3, "import <library.spdb> <data file>")? else {
                unreachable!("three checked")
            };
            if *sub != "import" {
                return Err(Failure::Usage(format!("unknown library command '{sub}'")));
            }
            library_import(library, data, &a, out)
        }
        "config" => {
            let a = Args::parse(rest, &["config"], &[])?;
            let [sub, model, command, values @ ..] = a.positional.as_slice() else {
                return Err(Failure::Usage("expected run <model> <command>".into()));
            };
            if *sub != "run" {
                return Err(Failure::Usage(format!("unknown config command '{sub}'")));
            }
            let values: Vec<String> = values.iter().map(|v| (*v).to_string()).collect();
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let result = engine.run_config(Path::new(model), command, &values);
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            result.map_err(failed)
        }
        "plugin" => {
            let a = Args::parse(rest, &[], &[])?;
            let ["check", file] = a.positional.as_slice() else {
                return Err(Failure::Usage("expected plugin check <file.wasm>".into()));
            };
            let checks = seized_schematic::check_plugin_file(Path::new(file));
            for c in &checks {
                match &c.problem {
                    None => writeln!(out, "ok    {}", c.item),
                    Some(p) => writeln!(out, "FAIL  {}: {p}", c.item),
                }
                .map_err(failed)?;
            }
            let failures = checks.iter().filter(|c| c.problem.is_some()).count();
            if failures == 0 {
                Ok(())
            } else {
                Err(Failure::Failed(format!(
                    "{file} does not conform ({failures} item(s) failed)"
                )))
            }
        }
        "job" if matches!(rest.first().map(String::as_str), Some("submit" | "list")) => {
            let a = Args::parse(rest, &["server", "token", "file"], &[])?;
            let client = job_client(&a)?;
            match a.positional.as_slice() {
                ["submit", definition] => {
                    let j = client
                        .submit_job(&seized_core::cloud::NewJob {
                            definition: (*definition).to_string(),
                            file: a.value("file").map(str::to_string),
                        })
                        .map_err(failed)?;
                    writeln!(out, "{} {}", j.id, j.name).map_err(failed)
                }
                ["list"] => {
                    for j in client.jobs().map_err(failed)? {
                        writeln!(out, "{} {:?} {} {}", j.id, j.state, j.priority, j.name)
                            .map_err(failed)?;
                    }
                    Ok(())
                }
                _ => Err(Failure::Usage(
                    "expected job submit <definition> or job list".into(),
                )),
            }
        }
        "worker" => {
            let a = Args::parse(rest, WORKER_OPTIONS, &[])?;
            let client = job_client(&a)?;
            let options = worker_options(&a, env)?;
            seized_schematic::job_worker::run(client, options, Default::default()).map_err(failed)
        }
        "job-server" => {
            let mut valued = vec![
                "data",
                "addr",
                "cleanup-days",
                "public-alias",
                "private-alias",
                "expose",
                "mail-from",
                "mail-templates",
                "results",
                "callback",
                "https-addr",
                "key-store",
                "key-store-password-file",
            ];
            valued.extend_from_slice(WORKER_OPTIONS);
            let a = Args::parse(
                rest,
                &valued,
                &["autostart", "mail-on-success", "mail-on-failure"],
            )?;
            let data = a
                .value("data")
                .ok_or_else(|| Failure::Usage("--data is needed".into()))?;
            let addr = a.value("addr").unwrap_or("127.0.0.1:8686");
            // Checked before anything starts.
            let worker = if a.flag("autostart") {
                Some((worker_options(&a, env)?, token(&a)?))
            } else {
                None
            };
            let https = match (a.value("https-addr"), a.value("key-store")) {
                // The settings name the key store (ECA-013).
                (Some(addr), None) => {
                    let engine = match a.value("config") {
                        Some(dir) => Engine::init_in(Path::new(dir)),
                        None => Engine::init("").map_err(failed)?,
                    };
                    let (key_store, password) = engine.job_server_key_store().map_err(failed)?;
                    Some(seized_server::Https {
                        addr: addr.to_string(),
                        key_store,
                        password,
                    })
                }
                (addr, store) => seized_server::Https::from_options(
                    addr,
                    store.map(Path::new),
                    a.value("key-store-password-file").map(Path::new),
                )
                .map_err(Failure::Usage)?,
            };
            let options = seized_server::Options {
                cleanup_days: seized_core::config_job::cleanup_days(a.value("cleanup-days")),
                exposed: match a.value("expose") {
                    None => seized_server::Exposed::ALL,
                    Some(e) => seized_server::Exposed::parse(e).map_err(Failure::Usage)?,
                },
                mail: seized_server::JobMails::from_options(
                    a.flag("mail-on-success"),
                    a.flag("mail-on-failure"),
                    a.value("mail-from"),
                    a.value("mail-templates").map(Path::new),
                )
                .map_err(Failure::Usage)?,
                // ADR-0311: the joint worker files its jobs there.
                results: ["results", "success", "failed"]
                    .into_iter()
                    .flat_map(|o| a.values(o))
                    .map(seized_server::Results::parse)
                    .collect(),
                callbacks: a
                    .values("callback")
                    .map(seized_server::Origin::parse)
                    .collect::<Result<_, _>>()
                    .map_err(Failure::Usage)?,
                https,
                ..Default::default()
            };
            let days = options.cleanup_days;
            let running =
                seized_server::start_with(Path::new(data), addr, options).map_err(failed)?;
            let own = format!("http://{}", running.addr);
            let secure = running.https.map(|h| format!("https://{h}"));
            writeln!(
                out,
                "Job server on {} (clean-up after {days} days)",
                a.value("public-alias")
                    .or(secure.as_deref())
                    .unwrap_or(&own),
            )
            .map_err(failed)?;
            match worker {
                Some((o, t)) => {
                    let url = a.value("private-alias").unwrap_or(&own);
                    let client = seized_cloud::Client::new(url, &t);
                    seized_schematic::job_worker::run(client, o, Default::default()).map_err(failed)
                }
                // Runs until the process is stopped.
                None => loop {
                    std::thread::park();
                },
            }
        }
        "job" => {
            let a = Args::parse(rest, &["file", "config", "success", "failed"], &["once"])?;
            let need = |n: &str| {
                a.value(n)
                    .map(PathBuf::from)
                    .ok_or_else(|| Failure::Usage(format!("--{n} is needed")))
            };
            // The command line is checked before the engine reads any settings.
            let server = match a.positional.as_slice() {
                ["run", _] => None,
                ["watch", _] => Some(seized_schematic::config_jobs::ServerFolders {
                    success: need("success")?,
                    failed: need("failed")?,
                }),
                _ => {
                    return Err(Failure::Usage(
                        "expected job run <definition> or job watch <folder>".into(),
                    ));
                }
            };
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let print = |r: &seized_schematic::config_jobs::JobReport, out: &mut dyn Write| {
                let folder = r
                    .folder
                    .as_ref()
                    .map_or(String::new(), |f| format!(" -> {}", f.display()));
                writeln!(
                    out,
                    "{}: {}{folder}",
                    r.name,
                    if r.ok { "succeeded" } else { "failed" }
                )
            };
            let result = match a.positional.as_slice() {
                ["run", definition] => engine
                    .run_job(Path::new(definition), a.value("file").map(Path::new))
                    .map_err(failed)
                    .and_then(|r| {
                        print(&r, out).map_err(failed)?;
                        if r.ok {
                            Ok(())
                        } else {
                            Err(failed(r.log.join("; ")))
                        }
                    }),
                ["watch", folder] => {
                    let server = server.expect("checked above");
                    loop {
                        for r in engine.scan_jobs(Path::new(folder), &server) {
                            match r {
                                Ok(r) => print(&r, out).map_err(failed)?,
                                Err(e) => eprintln!("seized-schematic-cli: {e}"),
                            }
                        }
                        if a.flag("once") {
                            break Ok(());
                        }
                        std::thread::sleep(std::time::Duration::from_secs(2));
                    }
                }
                _ => unreachable!("checked above"),
            };
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            result
        }
        "harness" => {
            let a = Args::parse(rest, &["from", "config", "out", "translation"], &[])?;
            if a.positional.first() == Some(&"report") {
                let [_, project, report] = a.exactly(3, "report <project> <report>")? else {
                    unreachable!("three checked")
                };
                let out_file = a
                    .value("out")
                    .ok_or_else(|| Failure::Usage("--out is needed".into()))?;
                // Write-protected: a report reads the project only.
                let p = project_file::open(Path::new(project), OpenMode::ReadOnly, env)
                    .map_err(failed)?;
                let o = seized_core::harness_reports::find(&p.session.doc, report)
                    .ok_or_else(|| failed(format!("the project has no report '{report}'")))?;
                // HDOC-049: headers in the report's language from the translation file.
                let tr = match a.value("translation") {
                    Some(f) => Some(
                        std::fs::read_to_string(f)
                            .map_err(|e| format!("{f}: {e}"))
                            .and_then(|t| seized_core::harness_translation::Translations::parse(&t))
                            .map_err(failed)?,
                    ),
                    None => None,
                };
                // HDOC-072: the project's own style sheet for the report's type.
                let settings = project_settings(&p)?;
                let own = seized_core::harness_reports::report_type(o)
                    .map(|t| {
                        settings.text(seized_core::harness_project_prefs::style_sheet_setting(t))
                    })
                    .filter(|f| !f.trim().is_empty())
                    .map(|f| {
                        let mut vars = seized_core::settings::PathVars::new();
                        if let Some(dir) = Path::new(project).parent() {
                            vars.set("PROJECT", dir.display().to_string());
                        }
                        vars.expand(f.trim())
                    })
                    .transpose()
                    .map_err(failed)?;
                let doc = &p.session.doc;
                let style = own.as_ref().map(Path::new);
                seized_io::harness_report::write(doc, o, Path::new(out_file), tr.as_ref(), style)
                    .map_err(failed)?;
                // The file has the rows of the last update; a script may still want them.
                if seized_core::harness_report_content::outdated(doc, o) {
                    eprintln!("seized-schematic-cli: report '{report}' is out of date");
                }
                return Ok(());
            }
            let [sub, dir, name] = a.exactly(3, "new <folder> <name>")? else {
                unreachable!("three checked")
            };
            if *sub != "new" {
                return Err(Failure::Usage(format!("unknown harness command '{sub}'")));
            }
            let from = a
                .value("from")
                .ok_or_else(|| Failure::Usage("--from is needed".into()))?;
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let mut context = ActionContext::new();
            context.set("Location", *dir);
            context.set("Name", *name);
            context.set("From", from);
            let result = engine.execute("harness.project_from_schematic", &mut context);
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            result.map_err(failed)?;
            if let Some(r) = context.get(seized_core::action::RESULT) {
                writeln!(out, "{r}").map_err(failed)?;
            }
            Ok(())
        }
        "seats" => seats(rest, out, env),
        "admin" => {
            use seized_io::folder_archive::{self as fa, Kind, Paths};
            let a = Args::parse(
                rest,
                &["paths", "since", "import", "language", "set", "file"],
                &["replace", "resources", "clear"],
            )?;
            let kind = if a.flag("resources") {
                Kind::Resources
            } else {
                Kind::Configuration
            };
            match a.positional.as_slice() {
                ["backup", dir, archive] => {
                    let since = a
                        .value("since")
                        .map(|f| std::fs::read(f).map_err(|e| failed(format!("{f}: {e}"))))
                        .transpose()?;
                    let bytes = fa::backup(
                        Path::new(dir),
                        kind,
                        seized_core::APP_VERSION,
                        since.as_deref(),
                    )
                    .map_err(failed)?;
                    std::fs::write(archive, bytes).map_err(|e| failed(format!("{archive}: {e}")))
                }
                ["restore", archives @ .., dir] if !archives.is_empty() => {
                    let paths = Paths::of(a.value("paths").unwrap_or("relative"))
                        .map_err(Failure::Usage)?;
                    let archives = archives
                        .iter()
                        .map(|f| std::fs::read(f).map_err(|e| failed(format!("{f}: {e}"))))
                        .collect::<Result<Vec<_>, _>>()?;
                    let n = fa::restore(&archives, kind, Path::new(dir), paths, a.flag("replace"))
                        .map_err(failed)?;
                    writeln!(out, "{n} files restored").map_err(failed)
                }
                ["defaults"] => installation_defaults(&a, out),
                ["demo-model", file] => demo_model(Path::new(file)).map_err(failed),
                _ => Err(Failure::Usage(
                    "expected admin backup <folder> <archive>, admin restore <archive> <folder>, \
                     admin defaults or admin demo-model <file>"
                        .into(),
                )),
            }
        }
        "info" => {
            let a = Args::parse(rest, &[], &[])?;
            let [path] = a.exactly(1, "<project>")? else {
                unreachable!("one checked")
            };
            info(Path::new(path), out, env)
        }
        "export-json" => {
            let a = Args::parse(rest, &["out"], &[])?;
            let [path] = a.exactly(1, "<project>")? else {
                unreachable!("one checked")
            };
            let p = project_file::open(Path::new(path), OpenMode::ReadOnly, env).map_err(failed)?;
            let json = export_json(&p.name(), &p.session.doc);
            match a.value("out") {
                Some(file) => std::fs::write(PathBuf::from(file), json + "\n").map_err(failed),
                None => writeln!(out, "{json}").map_err(failed),
            }
        }
        "run" => {
            let a = Args::parse(
                rest,
                &["project", "mode", "action", "script", "config"],
                &[],
            )?;
            let project = a
                .value("project")
                .ok_or_else(|| Failure::Usage("--project is needed".into()))?;
            let mode = match a.value("mode") {
                Some(m) => OpenMode::from_key(m)
                    .ok_or_else(|| Failure::Usage(format!("unknown open mode '{m}'")))?,
                None => OpenMode::Default,
            };
            let mut context = ActionContext::new();
            for p in &a.positional {
                let (name, value) = seized_core::action::parameter(p)
                    .ok_or_else(|| Failure::Usage(format!("'{p}' is no /name:value parameter")))?;
                context.set(name, value.unwrap_or(""));
            }
            let id = match (a.value("action"), a.value("script")) {
                (Some(id), None) => id.to_string(),
                (None, Some(file)) => {
                    context.set("ScriptFile", file);
                    "ExecuteScript".to_string()
                }
                _ => return Err(Failure::Usage("give --action or --script".into())),
            };
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let result = engine
                .open_project_as(Path::new(project), mode)
                .and_then(|_| engine.execute(&id, &mut context));
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            result.map_err(failed)?;
            if let Some(r) = context.get(seized_core::action::RESULT) {
                writeln!(out, "{r}").map_err(failed)?;
            }
            Ok(())
        }
        "generate" => {
            let a = Args::parse(
                rest,
                &[
                    "store",
                    "library",
                    "version",
                    "project",
                    "template",
                    "overwrite",
                    "configuration",
                    "import",
                    "storage",
                    "server",
                    "token",
                    "config",
                ],
                &[],
            )?;
            let need = |k: &str| {
                a.value(k)
                    .ok_or_else(|| Failure::Usage(format!("--{k} is needed")))
            };
            // BLD-025: the configuration file wins over the import file.
            let file = a
                .value("configuration")
                .or(a.value("import"))
                .ok_or_else(|| Failure::Usage("give --configuration or --import".into()))?;
            let overwrite = match a.value("overwrite").unwrap_or("0") {
                "1" => true,
                "0" => false,
                o => return Err(Failure::Usage(format!("--overwrite is 1 or 0, not '{o}'"))),
            };
            let (store, library, project) = (need("store")?, need("library")?, need("project")?);
            let storage = match a.value("storage") {
                None => None,
                Some(folder) => {
                    let c = seized_schematic::engine::Connection {
                        url: need("server")?.to_string(),
                        token: token(&a)?,
                    };
                    Some((folder, c))
                }
            };
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let generation = seized_schematic::engine::Generation {
                store: Path::new(store),
                library,
                version: a.value("version").unwrap_or(""),
                project: Path::new(project),
                template: a.value("template").map(Path::new),
                overwrite,
                file: Path::new(file),
            };
            let result = match &storage {
                Some((folder, c)) => engine.generate_in_storage(&generation, c, folder, project),
                None => engine.generate(&generation),
            };
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            for m in result.map_err(failed)? {
                writeln!(out, "{m}").map_err(failed)?;
            }
            Ok(())
        }
        "generate-shared" => {
            let options = [
                "answers", "name", "messages", "version", "project", "template", "config",
            ];
            let a = Args::parse(rest, &options, &[])?;
            let [package, backup] = a.exactly(2, "<library.zip> <backup>")? else {
                unreachable!("two checked")
            };
            let need = |k: &str| {
                a.value(k)
                    .ok_or_else(|| Failure::Usage(format!("--{k} is needed")))
            };
            let version = a
                .value("version")
                .map(str::parse)
                .transpose()
                .map_err(|_| Failure::Usage("--version is a number".into()))?;
            let g = seized_schematic::engine::SharedGeneration {
                package: Path::new(package),
                version,
                answers: Path::new(need("answers")?),
                project: a.value("project").map(Path::new),
                template: a.value("template").map(Path::new),
                name: need("name")?,
            };
            let messages = Path::new(need("messages")?);
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let result = engine
                .generate_shared(&g, Path::new(backup))
                .and_then(|said| serde_json::to_vec(&said).map_err(|e| e.to_string()))
                .and_then(|said| std::fs::write(messages, said).map_err(|e| e.to_string()));
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            result.map_err(failed)
        }
        "viewer-form" => {
            let a = Args::parse(rest, &["config"], &[])?;
            let [backup, file] = a.exactly(2, "<backup> <file>")? else {
                unreachable!("two checked")
            };
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let result = engine.viewer_form(Path::new(backup), Path::new(file));
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            result.map_err(failed)
        }
        "macro-form" => {
            let a = Args::parse(rest, &["config"], &[])?;
            let Some((file, macros)) = a.positional.split_first().filter(|(_, m)| !m.is_empty())
            else {
                return Err(Failure::Usage("macro-form <file.json> <macro> ...".into()));
            };
            let macros: Vec<PathBuf> = macros.iter().map(PathBuf::from).collect();
            let mut engine = match a.value("config") {
                Some(dir) => Engine::init_in(Path::new(dir)),
                None => Engine::init("").map_err(failed)?,
            };
            let result = engine.macro_form(&macros, Path::new(file));
            for m in engine.messages() {
                eprintln!("seized-schematic-cli: {m}");
            }
            engine.exit();
            result.map_err(failed)
        }
        "reorganize" => {
            let a = Args::parse(rest, &[], &["advanced"])?;
            let [path] = a.exactly(1, "<project>")? else {
                unreachable!("one checked")
            };
            let r =
                project_data::reorganize(Path::new(path), a.flag("advanced")).map_err(failed)?;
            writeln!(
                out,
                "{} bytes before, {} after, {} orphaned objects removed",
                r.before, r.after, r.orphans
            )
            .map_err(failed)
        }
        "help" | "--help" | "-h" => out.write_all(USAGE.as_bytes()).map_err(failed),
        other => Err(Failure::Usage(format!("unknown command '{other}'"))),
    }
}

/// The settings with those project `p` brings.
fn project_settings(p: &project_file::OpenProject) -> Result<Settings, Failure> {
    let mut settings = Settings::new(SettingsRegistry::standard());
    let db = ProjectDb::open(&p.db_path(), true).map_err(failed)?;
    for rejected in settings_store::load_project_layer(&mut settings, &db) {
        eprintln!("seized-schematic-cli: project setting ignored: {rejected}");
    }
    Ok(settings)
}

/// The project's properties, then one line per page in page order: full name, type,
/// description.
fn info(path: &Path, out: &mut dyn Write, env: &dyn Environment) -> Result<(), Failure> {
    // Write-protected: takes no lock, so it works while others edit the project.
    let p = project_file::open(path, OpenMode::ReadOnly, env).map_err(failed)?;
    let settings = project_settings(&p)?;
    let st = PageStructure::from_settings(&settings).map_err(failed)?;
    let fmt = DisplayFormat::from_settings(&settings, Lang::new("en"));
    let w = |out: &mut dyn Write, line: String| writeln!(out, "{line}").map_err(failed);
    w(out, format!("Project: {}", p.path.display()))?;
    if let Some(root) = p.session.doc.get(p.root) {
        for (key, _, value) in root.props.iter().filter(|(_, slot, _)| *slot == 0) {
            w(out, format!("  {key}: {}", value.display(&fmt)))?;
        }
    }
    let pages = page::pages(&p.session.doc, &st);
    w(out, format!("Pages: {}", pages.len()))?;
    for page in pages {
        let description = page.description(&fmt.lang, &fmt.source);
        let mut line = format!("  {}  [{}]", page.full_name(&st), page.page_type().label());
        if !description.is_empty() {
            line.push_str("  ");
            line.push_str(description);
        }
        w(out, line)?;
    }
    Ok(())
}

/// Every object as JSON: id, class, parent and properties (`key`, or `key[slot]` for slots
/// above 0), in the document's order.
fn export_json(name: &str, doc: &Document) -> String {
    let objects: Vec<serde_json::Value> = doc
        .iter()
        .map(|o| {
            let props: serde_json::Map<String, serde_json::Value> = o
                .props
                .iter()
                .map(|(k, slot, v)| {
                    let key = if slot == 0 {
                        k.to_string()
                    } else {
                        format!("{k}[{slot}]")
                    };
                    (key, serde_json::to_value(v).expect("values serialize"))
                })
                .collect();
            serde_json::json!({
                "id": o.id.0.to_string(),
                "class": o.class,
                "parent": o.parent.map(|p| p.0.to_string()),
                "properties": props,
            })
        })
        .collect();
    serde_json::to_string_pretty(&serde_json::json!({
        "format": "seized-schematic-project",
        "version": 1,
        "project": name,
        "objects": objects,
    }))
    .expect("JSON serializes")
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::PageType;
    use seized_core::page::NewPage;
    use seized_store::project_file::FixedEnv;

    fn env() -> FixedEnv {
        FixedEnv {
            user: "cli".into(),
            host: "h".into(),
        }
    }

    fn run_ok(args: &[&str]) -> String {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        let mut out = Vec::new();
        run(&args, &mut out, &env()).unwrap();
        String::from_utf8(out).unwrap()
    }

    fn run_err(args: &[&str]) -> Failure {
        let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
        run(&args, &mut Vec::new(), &env()).unwrap_err()
    }

    #[test]
    fn a_usage_report_is_made_from_the_daily_files() {
        // SYS-034: without the service, from a folder.
        let tmp = tempfile::tempdir().unwrap();
        let s = |name: &str| tmp.path().join(name).to_str().unwrap().to_string();
        std::fs::create_dir(s("logs")).unwrap();
        std::fs::write(s("d.xml"), seized_store::seat_report::SAMPLE).unwrap();
        let (definition, logs) = (s("d.xml"), s("logs"));
        let mut args = vec!["seats", "report", "--definition", &definition];
        args.extend(["--last-full-days", "1"]);
        assert!(matches!(run_err(&args), Failure::Usage(e) if e.contains("--server")));
        args.extend(["--read-directly", &logs]);
        assert!(run_ok(&args).ends_with("(0 lines)\n"));
        args.push("--silent");
        assert_eq!(run_ok(&args), "");
        assert!(matches!(run_err(&["seats"]), Failure::Usage(_)));
        assert!(matches!(run_err(&["seats", "monitor"]), Failure::Usage(_)));
    }

    #[test]
    fn admin_backs_up_restores_and_writes_the_demo_model() {
        let tmp = tempfile::tempdir().unwrap();
        let config = tmp.path().join("configuration");
        std::fs::create_dir_all(config.join("user")).unwrap();
        std::fs::write(config.join("user/ada.toml"), "x = 1\n").unwrap();
        let archive = tmp.path().join("configuration.zip");
        let s = |p: &Path| p.to_str().unwrap().to_string();
        run_ok(&["admin", "backup", &s(&config), &s(&archive)]);
        let new = tmp.path().join("new");
        assert_eq!(
            run_ok(&["admin", "restore", &s(&archive), &s(&new)]),
            "1 files restored\n"
        );
        assert!(new.join("user/ada.toml").exists());
        std::fs::write(new.join("stray.txt"), "x").unwrap();
        run_ok(&["admin", "restore", &s(&archive), &s(&new), "--replace"]);
        assert!(!new.join("stray.txt").exists());
        // ECA-066: what changed since, on top of it.
        std::fs::write(config.join("user/bob.toml"), "y = 2\n").unwrap();
        let later = s(&tmp.path().join("later.zip"));
        run_ok(&[
            "admin",
            "backup",
            &s(&config),
            &later,
            "--since",
            &s(&archive),
        ]);
        assert_eq!(
            run_ok(&["admin", "restore", &s(&archive), &later, &s(&new)]),
            "2 files restored\n"
        );
        assert!(matches!(run_err(&["admin", "nonsense"]), Failure::Usage(_)));
        // A resource folder, restored flat; a configuration archive is not one.
        let res = tmp.path().join("res");
        std::fs::create_dir_all(res.join("Page")).unwrap();
        std::fs::write(res.join("Page/m.sschpm"), "m").unwrap();
        let rarch = tmp.path().join("res.zip");
        run_ok(&["admin", "backup", &s(&res), &s(&rarch), "--resources"]);
        let flat = tmp.path().join("flat");
        run_ok(&[
            "admin",
            "restore",
            &s(&rarch),
            &s(&flat),
            "--resources",
            "--paths",
            "none",
        ]);
        assert!(flat.join("m.sschpm").exists());
        assert!(matches!(
            run_err(&["admin", "restore", &s(&archive), &s(&flat), "--resources"]),
            Failure::Failed(_)
        ));
        // ECA-001: the demo model opens and holds the feeder project.
        let demo = tmp.path().join("demo.sscm");
        run_ok(&["admin", "demo-model", &s(&demo)]);
        let m = seized_store::config_model_store::ModelDb::open(&demo, true).unwrap();
        let projects = seized_core::config_model::assemblies(
            &m.session.doc,
            seized_core::config_model::AssemblyKind::Project,
        );
        assert_eq!(seized_core::config_model::name(projects[0]), "Demo");
        assert!(matches!(
            run_err(&["admin", "demo-model", &s(&demo)]),
            Failure::Failed(_)
        ));
    }

    #[test]
    fn installation_defaults_are_what_every_user_starts_from_and_resets_to() {
        // HLIB-001: imported settings are new defaults, leave the language out, and lose
        // against a setting given by itself.
        use seized_core::value::Value;
        let tmp = tempfile::tempdir().unwrap();
        let s = |p: &Path| p.to_str().unwrap().to_string();
        let (file, import) = (tmp.path().join("d.toml"), tmp.path().join("export.toml"));
        std::fs::write(
            &import,
            "[settings]\n\"user.gui.language\" = \"de\"\n\"user.projects_dir\" = \"/a\"\n\
             \"user.templates_dir\" = \"/t\"\n",
        )
        .unwrap();
        let target = s(&file);
        let all = |more: &[&str]| -> Vec<String> {
            ["admin", "defaults", "--file", &target]
                .iter()
                .chain(more)
                .map(|a| a.to_string())
                .collect()
        };
        let ok = |more: &[&str]| {
            run(&all(more), &mut Vec::new(), &env()).unwrap();
        };
        let err = |more: &[&str]| run(&all(more), &mut Vec::new(), &env()).unwrap_err();
        ok(&["--import", &s(&import), "--set", "user.projects_dir=/b"]);
        let load = || {
            let mut st = Settings::new(SettingsRegistry::standard());
            assert!(settings_store::load_installation_defaults(&mut st, &file).is_empty());
            st
        };
        let mut st = load();
        assert_eq!(st.text("user.projects_dir"), "/b");
        assert_eq!(st.text("user.templates_dir"), "/t");
        assert_eq!(st.text("user.gui.language"), "en", "not imported");
        st.set("user.projects_dir", Value::Text("/mine".into()))
            .unwrap();
        assert_eq!(st.text("user.projects_dir"), "/mine");
        st.reset("user.projects_dir");
        assert_eq!(
            st.text("user.projects_dir"),
            "/b",
            "the installation's default"
        );
        // An update adds to what is there; a refused setting changes nothing.
        ok(&["--language", "de"]);
        assert_eq!(load().text("user.gui.language"), "de");
        assert_eq!(load().text("user.projects_dir"), "/b");
        let before = std::fs::read_to_string(&file).unwrap();
        for bad in ["user.nothing=1", "user.gui.language=xx"] {
            assert!(matches!(err(&["--set", bad]), Failure::Failed(_)), "{bad}");
        }
        assert!(matches!(err(&["--set", "x"]), Failure::Usage(_)));
        assert!(matches!(
            err(&["--import", "/no/such/file"]),
            Failure::Failed(_)
        ));
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);
        ok(&["--clear"]);
        assert_eq!(
            load().text("user.projects_dir"),
            Settings::new(SettingsRegistry::standard()).text("user.projects_dir")
        );
    }

    #[test]
    fn plugin_check_prints_the_checklist_and_fails_a_non_conforming_file() {
        // ECT-004: each item printed; a file that is no module fails with exit code 1.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("notes.wasm");
        std::fs::write(&file, b"not a module").unwrap();
        let args: Vec<String> = ["plugin", "check", file.to_str().unwrap()]
            .iter()
            .map(|a| a.to_string())
            .collect();
        let mut out = Vec::new();
        let r = run(&args, &mut out, &env());
        assert!(matches!(r, Err(Failure::Failed(_))));
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("FAIL  File name"), "{text}");
        assert!(text.contains("FAIL  WebAssembly module"), "{text}");
    }

    /// A model file with class L.Motor (parameter A) and instance P.M1; the instance.
    fn model_file(file: &Path) -> seized_core::object::ObjectId {
        use seized_core::config_component as cc;
        use seized_core::config_model::{self as cm, AssemblyKind};
        use seized_store::config_model_store::ModelDb;
        let mut m = ModelDb::create(file).unwrap();
        let commit = |m: &mut ModelDb, cs| {
            m.session.commit("t", cs).unwrap();
        };
        let (l, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Library, "L", &["Base".into()]).unwrap();
        commit(&mut m, cs);
        let (motor, c) = cc::add_class(&m.session.doc, l, "Motor", cc::MECHATRONIC, &[]).unwrap();
        commit(&mut m, vec![c]);
        let mut cs = cc::set_levels(motor, &[], true);
        cs.push(
            cc::add_parameter(&m.session.doc, motor, "A", "Integer", "", "0")
                .unwrap()
                .1,
        );
        commit(&mut m, cs);
        let (p, cs) =
            cm::add_assembly(&m.session.doc, AssemblyKind::Project, "P", &["L".into()]).unwrap();
        commit(&mut m, cs);
        let root = cm::mechatronic_root_of(&m.session.doc, p).unwrap();
        let (m1, cs) = cc::instantiate(&m.session.doc, root, "L.Motor", "M1", None).unwrap();
        commit(&mut m, cs);
        m.save().unwrap();
        m1
    }

    #[test]
    fn config_run_sets_a_value_in_a_model_file_and_saves_it() {
        // ECU-047 AC (command line): the same command and values as a sequence action or a
        // formula gives; a failing command leaves the file as it was.
        use seized_core::config_component::{self as cc, Datum};
        use seized_store::config_model_store::ModelDb;
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("m.sscm");
        let m1 = model_file(&file);
        let config = tmp.path().join("config");
        let (model, config) = (file.to_str().unwrap(), config.to_str().unwrap());
        run_ok(&[
            "config",
            "run",
            model,
            "config.set_value",
            "P.M1",
            "A",
            "7",
            "--config",
            config,
        ]);
        let a = |file: &Path| {
            let m = ModelDb::open(file, true).unwrap();
            cc::value(&m.session.doc, m1, "A").unwrap()
        };
        assert_eq!(a(&file), Datum::Int(7));
        assert!(matches!(
            run_err(&[
                "config",
                "run",
                model,
                "config.set_value",
                "P.M1",
                "Nope",
                "1",
                "--config",
                config
            ]),
            Failure::Failed(_)
        ));
        assert!(matches!(
            run_err(&["config", "run", model, "page.new", "--config", config]),
            Failure::Failed(_)
        ));
        assert!(matches!(
            run_err(&["config", "go", model, "x"]),
            Failure::Usage(_)
        ));
        assert_eq!(a(&file), Datum::Int(7));
    }

    #[test]
    fn project_changes_export_and_create_a_project_from_the_command_line() {
        // ECU-067, ECU-068 and ECM-032 AC through the command line: a value edited in the
        // exported file is the new project's.
        use seized_core::config_component::{self as cc, Datum};
        use seized_store::config_model_store::ModelDb;
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("m.sscm");
        model_file(&file);
        let config = tmp.path().join("config");
        let out = tmp.path().join("p.csv");
        let (model, config, csv) = (
            file.to_str().unwrap(),
            config.to_str().unwrap(),
            out.to_str().unwrap(),
        );
        let run = |args: &[&str]| {
            let mut a = vec!["config", "run", model];
            a.extend_from_slice(args);
            a.extend_from_slice(&["--config", config]);
            run_ok(&a);
        };
        run(&["config.set_value", "P.M1", "A", "7"]);
        run(&["config.export_project_changes", "P", csv, "true"]);
        let text = std::fs::read_to_string(&out).unwrap();
        assert!(text.contains("value;P;M1;A;7"), "{text}");
        std::fs::write(&out, text.replace("value;P;M1;A;7", "value;P;M1;A;9")).unwrap();
        run(&["config.create_project_from_changes", csv, "P2"]);
        let m = ModelDb::open(&file, true).unwrap();
        let p2 = seized_core::config_action::named(&m.session.doc, "P2.M1")
            .unwrap()
            .id;
        assert_eq!(cc::value(&m.session.doc, p2, "A").unwrap(), Datum::Int(9));
    }

    #[test]
    fn jobs_run_and_watch_from_the_command_line() {
        // ECA-010 AC through the command line: a dropped definition runs and is filed.
        use seized_core::config_component::{self as cc, Datum};
        use seized_store::config_model_store::ModelDb;
        let tmp = tempfile::tempdir().unwrap();
        let m1 = model_file(&tmp.path().join("m.sscm"));
        let defs = tmp.path().join("defs");
        std::fs::create_dir_all(&defs).unwrap();
        let job = |value: &str| {
            format!(
                "<?xml version=\"1.0\"?>\n<jobdefinition name=\"Set\" model=\"../m.sscm\"><actions>\
                 <action name=\"config.set_value\" arguments=\"'P.M1', 'A', '{value}'\"/>\
                 <action name=\"config.save\" arguments=\"\"/></actions></jobdefinition>"
            )
        };
        std::fs::write(defs.join("set.jmx"), job("4")).unwrap();
        let p = |p: &Path| p.to_str().unwrap().to_string();
        let (success, failed, config) = (
            p(&tmp.path().join("ok")),
            p(&tmp.path().join("bad")),
            p(&tmp.path().join("config")),
        );
        let printed = run_ok(&[
            "job",
            "watch",
            &p(&defs),
            "--success",
            &success,
            "--failed",
            &failed,
            "--once",
            "--config",
            &config,
        ]);
        // ECS-036: the job's name is the definition's with its start time.
        let (name, rest) = printed.split_once(": ").unwrap();
        assert!(name.starts_with("Set_") && name.len() == "Set_yyMMdd_HHmm_ssSSS".len());
        assert!(rest.starts_with("succeeded -> "), "{printed}");
        assert!(tmp.path().join("ok").join(name).join("set.jmx").is_file());
        let a = || {
            let m = ModelDb::open(&tmp.path().join("m.sscm"), true).unwrap();
            cc::value(&m.session.doc, m1, "A").unwrap()
        };
        assert_eq!(a(), Datum::Int(4));
        // `job run` on a definition elsewhere: it stays, and a failure exits 1.
        std::fs::write(defs.join("bad.jmx"), job("x")).unwrap();
        assert!(matches!(
            run_err(&["job", "run", &p(&defs.join("bad.jmx")), "--config", &config]),
            Failure::Failed(_)
        ));
        assert!(defs.join("bad.jmx").is_file());
        assert_eq!(a(), Datum::Int(4));
        assert!(matches!(
            run_err(&["job", "watch", &p(&defs)]),
            Failure::Usage(_)
        ));
    }

    #[test]
    fn harness_new_from_an_exchange_file() {
        // T10.10 AC: the command line creates the harness project with its hub loaded.
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("h1.json");
        let f = seized_core::harness_exchange::File {
            functions: vec![seized_core::harness_exchange::FileFunction {
                dt: "-X1".into(),
                wire_harness_name: "H1".into(),
                ..Default::default()
            }],
            ..Default::default()
        };
        std::fs::write(&file, f.write()).unwrap();
        let config = tmp.path().join("config");
        let args: Vec<String> = [
            "harness",
            "new",
            tmp.path().to_str().unwrap(),
            "Car",
            "--from",
            file.to_str().unwrap(),
            "--config",
            config.to_str().unwrap(),
        ]
        .iter()
        .map(|a| a.to_string())
        .collect();
        let mut out = Vec::new();
        run(&args, &mut out, &env()).unwrap();
        let folder = tmp.path().join("Car");
        assert_eq!(
            String::from_utf8(out).unwrap().trim(),
            folder.display().to_string()
        );
        // The project stores the hub's source.
        let link = std::fs::read_dir(&folder)
            .unwrap()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .find(|p| {
                p.extension()
                    .is_some_and(|e| e == project_file::PROJECT_EXT)
            })
            .unwrap();
        let p = project_file::open(&link, OpenMode::ReadOnly, &env()).unwrap();
        let root = p.session.doc.get(p.root).unwrap();
        assert_eq!(
            root.text(seized_core::harness_hub::SOURCE_KEY),
            file.display().to_string()
        );
        // T10.13 AC: a report made headless, written by the command line as the core
        // writes it.
        let mut engine = Engine::init_in(&config);
        let mut ctx = ActionContext::new();
        ctx.set("Name", "Wires");
        engine
            .open_project(&link)
            .and_then(|_| engine.execute("harness.report_new", &mut ctx))
            .unwrap();
        engine.exit();
        let csv = tmp.path().join("wires.csv");
        let args: Vec<String> = [
            "harness",
            "report",
            link.to_str().unwrap(),
            "Wires",
            "--out",
            csv.to_str().unwrap(),
        ]
        .iter()
        .map(|a| a.to_string())
        .collect();
        run(&args, &mut Vec::new(), &env()).unwrap();
        let p = project_file::open(&link, OpenMode::ReadOnly, &env()).unwrap();
        let o = seized_core::harness_reports::find(&p.session.doc, "Wires").unwrap();
        assert_eq!(
            std::fs::read_to_string(&csv).unwrap(),
            seized_core::harness_reports::to_csv(&p.session.doc, o, None)
        );
        drop(p);
        let args: Vec<String> = [
            "harness",
            "report",
            link.to_str().unwrap(),
            "None",
            "--out",
            "x.csv",
        ]
        .iter()
        .map(|a| a.to_string())
        .collect();
        assert!(matches!(
            run(&args, &mut Vec::new(), &env()),
            Err(Failure::Failed(_))
        ));
        // Without --from it is a usage error.
        let args: Vec<String> = ["harness", "new", "a", "b"]
            .iter()
            .map(|a| a.to_string())
            .collect();
        assert!(matches!(
            run(&args, &mut Vec::new(), &env()),
            Err(Failure::Usage(_))
        ));
    }

    #[test]
    fn new_info_and_export_json() {
        // ROADMAP P1.12 acceptance: the CLI prints the page list of a project.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_str().unwrap();
        let created = run_ok(&["new", dir, "Plant", "--creator", "Ada"]);
        let path = tmp.path().join("Plant.ssch");
        assert_eq!(created.trim(), path.display().to_string());
        {
            let mut p = project_file::open(&path, OpenMode::Default, &env()).unwrap();
            let st = PageStructure::default();
            for (name, fd) in [("2", "A1"), ("1", "A1"), ("1", "A2")] {
                let spec = NewPage {
                    name: name.into(),
                    page_type: PageType::SchematicMultiLine,
                    description: Some((Lang::new("en"), format!("Motor {fd}/{name}"))),
                    structure: vec![(
                        seized_core::identifier::Block::FunctionDesignation,
                        fd.into(),
                    )],
                    grid_mm: None,
                    plot_frame: None,
                    document: None,
                    creator: "Ada".into(),
                    now: 0,
                };
                let (_, ch) = page::create_page(&p.session.doc, p.root, &spec, &st).unwrap();
                p.session.commit("page", ch).unwrap();
            }
        }
        let info = run_ok(&["info", path.to_str().unwrap()]);
        assert!(info.contains("creator: Ada"), "{info}");
        let pages: Vec<&str> = info
            .lines()
            .skip_while(|l| !l.starts_with("Pages:"))
            .collect();
        assert_eq!(pages[0], "Pages: 3");
        assert!(pages[1].starts_with("  =A1/1  ["), "page order: {info}");
        assert!(pages[2].starts_with("  =A1/2  ["));
        assert!(pages[3].starts_with("  =A2/1  ["));
        assert!(pages[3].ends_with("Motor A2/1"));

        let out = tmp.path().join("plant.json");
        run_ok(&[
            "export-json",
            path.to_str().unwrap(),
            "--out",
            out.to_str().unwrap(),
        ]);
        let json: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&out).unwrap()).unwrap();
        assert_eq!(json["project"], "Plant");
        let objects = json["objects"].as_array().unwrap();
        assert_eq!(objects.iter().filter(|o| o["class"] == "page").count(), 3);
        assert!(
            objects
                .iter()
                .any(|o| o["properties"]["page_name"].to_string().contains("\"2\"")),
            "{objects:?}"
        );
    }

    #[test]
    fn generate_checks_its_arguments() {
        // BLD-025: the full run is the engine's test; here the command line's own checks.
        let base = [
            "generate",
            "--store",
            "s.sbld",
            "--library",
            "L",
            "--project",
            "p.ssch",
        ];
        assert!(
            matches!(run_err(&base), Failure::Usage(_)),
            "no configuration file"
        );
        let mut bad = base.to_vec();
        bad.extend(["--import", "c.xlsx", "--overwrite", "yes"]);
        assert!(matches!(run_err(&bad), Failure::Usage(_)));
        // A project of the data management needs the server it is on.
        let mut stored = base.to_vec();
        stored.extend(["--import", "c.xlsx", "--storage", "Plants"]);
        assert!(matches!(run_err(&stored), Failure::Usage(_)));
        assert!(matches!(
            run_err(&["generate", "--configuration", "c.xml"]),
            Failure::Usage(_)
        ));
    }

    #[test]
    fn new_from_a_basic_project_and_reorganize() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_str().unwrap();
        run_ok(&["new", dir, "T"]);
        let t = project_file::open(&tmp.path().join("T.ssch"), OpenMode::Default, &env()).unwrap();
        let basic = tmp.path().join("T.sschb");
        basic_project::save(&t, &basic, &Default::default()).unwrap();
        drop(t);
        run_ok(&["new", dir, "FromT", "--from", basic.to_str().unwrap()]);
        let r = run_ok(&[
            "reorganize",
            tmp.path().join("FromT.ssch").to_str().unwrap(),
            "--advanced",
        ]);
        assert!(r.contains("0 orphaned objects removed"), "{r}");
    }

    #[test]
    fn run_executes_an_action_or_a_script_headless() {
        // T6.28 acceptance: a headless report update; a script exports the pages to PDF;
        // the project is closed afterwards. The settings stay in the test's folder.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().to_str().unwrap();
        run_ok(&["new", dir, "Plant"]);
        let path = tmp.path().join("Plant.ssch");
        {
            let mut p = project_file::open(&path, OpenMode::Default, &env()).unwrap();
            let spec = NewPage {
                name: "1".into(),
                page_type: PageType::SchematicMultiLine,
                description: None,
                structure: Vec::new(),
                grid_mm: None,
                plot_frame: None,
                document: None,
                creator: "Ada".into(),
                now: 0,
            };
            let (_, ch) =
                page::create_page(&p.session.doc, p.root, &spec, &PageStructure::default())
                    .unwrap();
            p.session.commit("page", ch).unwrap();
        }
        let config = tmp.path().join("config");
        let base = [
            "run",
            "--project",
            path.to_str().unwrap(),
            "--config",
            config.to_str().unwrap(),
        ];
        let with = |more: &[&str]| -> Vec<String> {
            base.iter()
                .chain(more)
                .map(|a| a.to_string())
                .collect::<Vec<_>>()
        };
        let args = with(&["--action", "tools.project_reports"]);
        run(&args, &mut Vec::new(), &env()).unwrap();
        let script = tmp.path().join("export.rhai");
        std::fs::write(
            &script,
            "/// @start\nfn main(file) { execute(\"project.export_pdf\", #{ file: file, entire: \"1\" }); }",
        )
        .unwrap();
        let pdf = tmp.path().join("all.pdf");
        let param = format!("/Param1:{}", pdf.display());
        let args = with(&["--script", script.to_str().unwrap(), &param]);
        run(&args, &mut Vec::new(), &env()).unwrap();
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF"));
        // The project was closed: opening it exclusively works.
        drop(project_file::open(&path, OpenMode::Exclusive, &env()).unwrap());
        // An action that needs a dialog, or one not offered to the command line, fails.
        let args = with(&["--action", "project.print"]);
        assert!(matches!(
            run(&args, &mut Vec::new(), &env()),
            Err(Failure::Failed(_))
        ));
        let args = with(&["--action", "selectionset", "/TYPE:PROJECT"]);
        assert!(matches!(
            run(&args, &mut Vec::new(), &env()),
            Err(Failure::Failed(_))
        ));
        let args = with(&["--action", "x", "--script", "y"]);
        assert!(matches!(
            run(&args, &mut Vec::new(), &env()),
            Err(Failure::Usage(_))
        ));
    }

    #[test]
    fn wrong_command_lines_are_usage_errors() {
        assert!(matches!(run_err(&["plugin"]), Failure::Usage(_)));
        // The job server's commands check their command line before anything starts.
        assert!(matches!(run_err(&["job-server"]), Failure::Usage(_)));
        assert!(matches!(
            run_err(&["job-server", "--data", "d", "--autostart", "--token", "t"]),
            Failure::Usage(m) if m.contains("--jobs")
        ));
        assert!(matches!(
            run_err(&["job-server", "--data", "d", "--callback", "https://x/hook"]),
            Failure::Usage(m) if m.contains("https://x/hook")
        ));
        assert!(matches!(
            run_err(&[
                "worker", "--server", "http://x", "--token", "t", "--jobs", "j", "--success",
                "s", "--failed", "f", "--slots", "0"
            ]),
            Failure::Usage(m) if m.contains("1 to 99")
        ));
        assert!(
            matches!(run_err(&["job", "list", "--token", "t"]), Failure::Usage(m) if m.contains("--server"))
        );
        assert!(matches!(run_err(&[]), Failure::Usage(_)));
        assert!(matches!(run_err(&["paint"]), Failure::Usage(_)));
        assert!(matches!(run_err(&["new", "only-one"]), Failure::Usage(_)));
        assert!(matches!(
            run_err(&["info", "x.ssch", "--bogus"]),
            Failure::Usage(_)
        ));
        assert!(matches!(
            run_err(&["export-json", "x.ssch", "--out"]),
            Failure::Usage(_)
        ));
        assert!(matches!(
            run_err(&["info", "/nonexistent/x.ssch"]),
            Failure::Failed(_)
        ));
        assert!(run_ok(&["help"]).contains("export-json"));
    }

    #[test]
    fn library_import_reads_a_csv_into_a_library() {
        // T10.4 AC: the command line imports the same file the wizard does.
        let tmp = tempfile::tempdir().unwrap();
        let lib = tmp.path().join("Lib.spdb");
        drop(seized_store::parts_store::PartsDb::create(&lib, "Lib").unwrap());
        let data = tmp.path().join("plugs.csv");
        std::fs::write(
            &data,
            "[head]\nConnector\n[columns]\nPN = PartNumber\nCat = Category\nCavity /mm/ = CavitySize\n[data]\n#PN;Cat;Cavity\nC-1;Plugs;2.5\n;Plugs;1\n",
        )
        .unwrap();
        let args: Vec<String> = [
            "library",
            "import",
            lib.to_str().unwrap(),
            data.to_str().unwrap(),
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let mut out = Vec::new();
        run(&args, &mut out, &SystemEnv).unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(text.starts_with("created 1, changed 0"), "{text}");
        assert!(
            text.contains("rejected row 3: The part number is missing"),
            "{text}"
        );
        let db = seized_store::parts_store::PartsDb::open(&lib, true).unwrap();
        assert!(seized_core::parts::find(&db.session.doc, "C-1", "").is_some());
        let bad: Vec<String> = ["library", "export", "a", "b"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert!(matches!(
            run(&bad, &mut Vec::new(), &SystemEnv),
            Err(Failure::Usage(_))
        ));
    }
}
