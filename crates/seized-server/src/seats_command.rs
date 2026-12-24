//! `seized-server seats …`: the seat server of T14.32 (ADR-0307, ADR-0308) from the command
//! line. `docs/seat-server.md` describes it.

use std::path::{Path, PathBuf};

use seized_core::seats::Role;
use seized_server::seats::{self, Options, Running};
use seized_server::{Https, service};
use seized_store::seat_report::Arguments;

use super::{arg, without};

pub const USAGE: &str = "\
usage: seized-server seats init --data DIR [--standby]
       seized-server seats serve --data DIR [--addr ADDR] [--standby-addr ADDR] [--key-store FILE [--key-store-password-file FILE]]
       seized-server seats reports --data DIR [--addr ADDR] [--key-store FILE [--key-store-password-file FILE]]
       seized-server seats password --data DIR
       seized-server seats upgrade --data DIR
       seized-server seats report --data DIR --definition FILE --last-full-days N|--last-days N|--last-hours N|--from TIME --to TIME [--time-zone UTC|Computer] [--language LANGUAGE] [--read-directly DIR] [--silent]
       seized-server seats install --data DIR [--reports] [--name NAME] [--user USER] [options of serve or reports]
       seized-server seats uninstall [--reports] [--name NAME]";

/// The options `serve` and, with `reports`, `reports` are given.
fn options(args: &[String], reports: bool) -> Result<Options, String> {
    let default = if reports {
        seats::REPORT_ADDR
    } else {
        seats::CLIENT_ADDR
    };
    let addr = arg(args, "--addr").unwrap_or_else(|| default.into());
    let file = |name: &str| arg(args, name).map(PathBuf::from);
    let key_store = match file("--key-store") {
        None => None,
        Some(f) => Https::from_options(
            Some(&addr),
            Some(&f),
            file("--key-store-password-file").as_deref(),
        )?
        .map(|h| (h.key_store, h.password)),
    };
    Ok(Options {
        key_store,
        pair_addr: arg(args, "--standby-addr").unwrap_or_else(|| seats::PAIR_ADDR.into()),
        addr,
        ..Default::default()
    })
}

fn start(args: &[String], dir: &Path, reports: bool) -> Result<Running, String> {
    let o = options(args, reports)?;
    if reports {
        seats::start_reports(dir, o)
    } else {
        seats::start(dir, o)
    }
}

/// Serves until the process is asked to end. The seat server's log then says when it stopped.
fn serve(args: &[String], dir: &Path, reports: bool) -> Result<(), String> {
    let running = start(args, dir, reports)?;
    match running.pair_addr {
        Some(p) => println!("Serving on {}, for the primary server on {p}", running.addr),
        None => println!("Serving on {}", running.addr),
    }
    seats::until_asked_to_end()
}

/// The service's arguments, in which no path depends on the folder it is installed from.
fn install(args: &[String], dir: &Path, reports: bool, name: &str) -> Result<(), String> {
    let whole = |p: &str| std::path::absolute(p).map_err(|e| e.to_string());
    let data = std::path::absolute(dir).map_err(|e| e.to_string())?;
    // Nobody reads a service's complaint about a wrong option.
    options(args, reports)?;
    seats::check(&data)?;
    let mut rest: Vec<String> = args[2..].to_vec();
    rest.retain(|a| a != "--reports");
    for name in ["--name", "--user", "--data"] {
        rest = without(&rest, name);
    }
    for k in 1..rest.len() {
        if matches!(
            rest[k - 1].as_str(),
            "--key-store" | "--key-store-password-file"
        ) {
            rest[k] = whole(&rest[k])?.display().to_string();
        }
    }
    let command = if reports { "reports" } else { "serve" };
    // The Windows service manager wants a program that speaks to it.
    let words: &[&str] = if cfg!(windows) {
        &["seats", "run", command, "--name", name]
    } else {
        &["seats", command]
    };
    let mut arguments: Vec<String> = words.iter().map(|w| w.to_string()).collect();
    arguments.extend(rest);
    arguments.extend(["--data".to_string(), data.display().to_string()]);
    service::install(&service::Service {
        name: name.to_string(),
        title: if reports {
            "Seized Schematic seat reports".into()
        } else {
            "Seized Schematic seat server".into()
        },
        program: std::env::current_exe().map_err(|e| e.to_string())?,
        // The usage log may be kept in a folder of the administrator's choice.
        confined: false,
        data,
        arguments,
        user: arg(args, "--user"),
    })?;
    println!("Service {name} is installed");
    Ok(())
}

pub fn run(args: &[String], data: Option<PathBuf>) -> Result<(), String> {
    let reports = args.iter().any(|a| a == "--reports");
    let name = arg(args, "--name").unwrap_or_else(|| {
        if reports {
            "seized-seat-reports".into()
        } else {
            "seized-seats".into()
        }
    });
    let command = args.get(1).map(String::as_str);
    if command == Some("uninstall") {
        service::uninstall(&name)?;
        println!("Service {name} is removed; its data directory stays");
        return Ok(());
    }
    let dir = data.ok_or(USAGE)?;
    match command {
        Some("init") => {
            let role = if args.iter().any(|a| a == "--standby") {
                Role::Standby
            } else {
                Role::Primary
            };
            seats::init(&dir, role).map(|p| println!("{}{p}", seats::INITIAL))
        }
        Some("serve") => serve(args, &dir, false),
        Some("reports") => serve(args, &dir, true),
        Some("password") => seats::reset_password(&dir).map(|p| println!("{}{p}", seats::INITIAL)),
        Some("upgrade") => {
            seats::upgrade(&dir)?;
            println!(
                "{} is of version {}",
                dir.display(),
                env!("CARGO_PKG_VERSION")
            );
            Ok(())
        }
        Some("report") => {
            // SYS-034: the server is this one, whatever the command line names.
            let a = Arguments::parse(&without(&args[2..], "--data"))?;
            let user = seized_core::parts::login_name();
            let (file, rows) = a.make(user, seized_server::now(), |from, to| {
                seats::local_log(&dir, from, to)
            })?;
            if !a.silent {
                println!("{} ({rows} lines)", file.display());
            }
            Ok(())
        }
        Some("install") => install(args, &dir, reports, &name),
        #[cfg(windows)]
        Some("run") => {
            let reports = args.get(2).is_some_and(|c| c == "reports");
            let (args, at) = (args.to_vec(), dir.clone());
            service::run(&name, &dir, move || {
                Ok(Box::new(start(&args, &at, reports)?) as service::Work)
            })
        }
        _ => Err(USAGE.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run_words(words: &[&str], dir: &Path) -> Result<(), String> {
        let args: Vec<String> = words.iter().map(|w| w.to_string()).collect();
        run(&args, Some(dir.to_path_buf()))
    }

    #[test]
    fn a_server_is_set_up_and_reports_on_itself_without_running() {
        // SYS-034 AC: a scheduled command makes yesterday's file, whatever server it names.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("seats");
        run_words(&["seats", "init", "--standby"], &dir).unwrap();
        assert!(run_words(&["seats", "init"], &dir).is_err());
        run_words(&["seats", "password"], &dir).unwrap();
        run_words(&["seats", "upgrade"], &dir).unwrap();
        let definition = tmp.path().join("usage.xml");
        std::fs::write(&definition, seized_store::seat_report::SAMPLE).unwrap();
        let file = definition.display().to_string();
        let report = [
            "seats",
            "report",
            "--data",
            "ignored here",
            "--definition",
            &file,
            "--server",
            "elsewhere:1",
            "--last-full-days",
            "1",
            "--silent",
        ];
        run_words(&report, &dir).unwrap();
        let made = std::fs::read_dir(tmp.path()).unwrap().count();
        assert_eq!(made, 3, "the data directory, the definition and the report");
        assert_eq!(run_words(&["seats", "nonsense"], &dir), Err(USAGE.into()));
    }
}
