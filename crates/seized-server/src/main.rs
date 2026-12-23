//! `seized-server`: sets up a data directory and serves the online services (ADR-0146).
//!
//! ```text
//! seized-server init  --data DIR --org NAME --admin EMAIL [--name NAME]
//! seized-server serve --data DIR [--addr 127.0.0.1:8650] [--cleanup-days 1-99]
//!                     [--expose create,status,admin] [--mail-on-success] [--mail-on-failure]
//!                     [--mail-from ADDRESS] [--mail-templates DIR] [--results DIR]...
//!                     [--callback URL]...
//! seized-server service install --data DIR [--name NAME] [--user USER] [serve options]
//! seized-server service uninstall [--name NAME]
//! seized-server catalog --data DIR --package FILE [--extras FILE]
//! seized-server downloads --data DIR --from FOLDER
//! seized-server tier --data DIR --org NAME demo|free
//! seized-server mails --data DIR [--relay "COMMAND ARGS" [--from ADDRESS]]
//! ```
//!
//! `catalog` loads a parts package into the parts catalog portal (ADR-0151); the extras, a JSON
//! list, name each part's macro and DXF files, graphics flags, data sheet and conformance.
//!
//! `downloads` loads the downloads area (ADR-0228) from a folder with a `releases.json` and the
//! files it names.
//!
//! `serve` is also the job server (ADR-0199): its workers (`seized-schematic-cli worker`)
//! connect to it, and finished jobs are removed after the clean-up days (30 by default). Only
//! below the `--results` folders are job results offered for download and cleaned up
//! (ADR-0311), and only to the `--callback` addresses does it send a finished job's status
//! (ADR-0294).
//!
//! The server speaks plain HTTP; put a TLS-terminating reverse proxy in front of it whenever it
//! is reached from other machines.

use std::path::PathBuf;

fn arg(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|k| args.get(k + 1))
        .cloned()
}

/// Every value of option `name`, which may be given more than once.
fn values<'a>(args: &'a [String], name: &str) -> impl Iterator<Item = &'a str> {
    args.windows(2)
        .filter(move |w| w[0] == name)
        .map(|w| w[1].as_str())
}

/// The address and the options `serve` is given in `args`.
fn serve_options(args: &[String]) -> Result<(String, seized_server::Options), String> {
    let addr = arg(args, "--addr").unwrap_or_else(|| "127.0.0.1:8650".into());
    let options = seized_server::Options {
        cleanup_days: seized_core::config_job::cleanup_days(arg(args, "--cleanup-days").as_deref()),
        exposed: match arg(args, "--expose") {
            None => seized_server::Exposed::ALL,
            Some(e) => seized_server::Exposed::parse(&e)?,
        },
        mail: seized_server::JobMails::from_options(
            args.iter().any(|a| a == "--mail-on-success"),
            args.iter().any(|a| a == "--mail-on-failure"),
            arg(args, "--mail-from").as_deref(),
            arg(args, "--mail-templates")
                .as_deref()
                .map(std::path::Path::new),
        )?,
        results: values(args, "--results").map(PathBuf::from).collect(),
        callbacks: values(args, "--callback")
            .map(seized_server::Origin::parse)
            .collect::<Result<_, _>>()?,
        ..Default::default()
    };
    Ok((addr, options))
}

/// `args` without option `name` and its value.
fn without(args: &[String], name: &str) -> Vec<String> {
    let mut out = args.to_vec();
    if let Some(k) = out.iter().position(|a| a == name) {
        out.drain(k..(k + 2).min(out.len()));
    }
    out
}

/// `seized-server service install|uninstall` (ADR-0227) and, on Windows, `service run`, which
/// the service manager starts.
fn service(args: &[String], data: Option<PathBuf>) -> Result<(), String> {
    use seized_server::service;
    let name = arg(args, "--name").unwrap_or_else(|| "seized-server".into());
    match (args.get(1).map(String::as_str), data) {
        (Some("install"), Some(data)) => {
            // A service has no working directory to resolve a relative path in, and nobody
            // reads its complaint about a wrong option.
            let data = std::path::absolute(&data).map_err(|e| e.to_string())?;
            let (addr, _) = serve_options(args)?;
            let mut serve = without(&without(&args[2..], "--name"), "--user");
            serve = without(&serve, "--data");
            for k in 1..serve.len() {
                if matches!(serve[k - 1].as_str(), "--results" | "--mail-templates") {
                    let dir = std::path::absolute(&serve[k]).map_err(|e| e.to_string())?;
                    serve[k] = dir.display().to_string();
                }
            }
            serve.extend(["--data".to_string(), data.display().to_string()]);
            service::install(&service::Service {
                name: name.clone(),
                program: std::env::current_exe().map_err(|e| e.to_string())?,
                data,
                serve,
                user: arg(args, "--user"),
            })?;
            println!("Service {name} is installed and serves on http://{addr}");
            Ok(())
        }
        (Some("uninstall"), _) => {
            service::uninstall(&name)?;
            println!("Service {name} is removed; its data directory stays");
            Ok(())
        }
        #[cfg(windows)]
        (Some("run"), Some(data)) => {
            let (addr, options) = serve_options(args)?;
            let dir = data.clone();
            service::run(&name, &data, move || {
                seized_server::start_with(&dir, &addr, options)
            })
        }
        _ => Err("expected service install --data DIR or service uninstall".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = arg(&args, "--data").map(PathBuf::from);
    let result = match (args.first().map(String::as_str), data) {
        (Some("service"), data) => service(&args, data),
        (Some("init"), Some(dir)) => {
            let (Some(org), Some(admin)) = (arg(&args, "--org"), arg(&args, "--admin")) else {
                eprintln!("seized-server init needs --org and --admin");
                std::process::exit(2);
            };
            let name = arg(&args, "--name").unwrap_or_else(|| admin.clone());
            seized_server::init(&dir, &org, &admin, &name).map(|t| {
                println!("Administrator token (shown once): {}", t.secret);
            })
        }
        (Some("serve"), Some(dir)) => {
            let (addr, options) = serve_options(&args).unwrap_or_else(|e| {
                eprintln!("seized-server: {e}");
                std::process::exit(2);
            });
            let days = options.cleanup_days;
            seized_server::start_with(&dir, &addr, options).map(|running| {
                println!(
                    "Serving on http://{} (finished jobs kept {days} days)",
                    running.addr
                );
                // Runs until the process is stopped.
                loop {
                    std::thread::park();
                }
            })
        }
        (Some("catalog"), Some(dir)) => {
            let Some(package) = arg(&args, "--package") else {
                eprintln!("seized-server catalog needs --package");
                std::process::exit(2);
            };
            let extras = match arg(&args, "--extras") {
                None => Ok(Vec::new()),
                Some(f) => std::fs::read_to_string(&f)
                    .map_err(|e| format!("{f}: {e}"))
                    .and_then(|t| {
                        serde_json::from_str::<Vec<seized_server::CatalogExtra>>(&t)
                            .map_err(|e| format!("{f}: {e}"))
                    }),
            };
            extras
                .and_then(|extras| {
                    let text =
                        std::fs::read_to_string(&package).map_err(|e| format!("{package}: {e}"))?;
                    seized_server::load_catalog(&dir, &text, &extras)
                })
                .map(|n| println!("{n} catalog part(s) loaded"))
        }
        (Some("downloads"), Some(dir)) => {
            let Some(from) = arg(&args, "--from") else {
                eprintln!("seized-server downloads needs --from");
                std::process::exit(2);
            };
            seized_server::load_downloads(&dir, std::path::Path::new(&from))
                .map(|n| println!("{n} file(s) in the downloads area"))
        }
        // ADR-0152 amendment: with --relay, each mail goes to the operator's relay command.
        (Some("mails"), Some(dir)) if arg(&args, "--relay").is_some() => {
            let command: Vec<String> = arg(&args, "--relay")
                .unwrap_or_default()
                .split_whitespace()
                .map(str::to_string)
                .collect();
            let from = arg(&args, "--from").unwrap_or_else(|| "jobs@localhost".into());
            seized_server::relay_mails(&dir, &command, &from).and_then(|(sent, errors)| {
                println!("{sent} mail(s) relayed");
                for e in &errors {
                    eprintln!("seized-server: {e}");
                }
                if errors.is_empty() {
                    Ok(())
                } else {
                    Err(format!("{} mail(s) not relayed", errors.len()))
                }
            })
        }
        (Some("mails"), Some(dir)) => seized_server::take_mails(&dir).and_then(|mails| {
            // One JSON object a line, for the operator's mail relay (ADR-0152).
            for m in mails {
                println!("{}", serde_json::to_string(&m).map_err(|e| e.to_string())?);
            }
            Ok(())
        }),
        (Some("tier"), Some(dir)) => {
            let org = arg(&args, "--org");
            let tier = args.last().and_then(|t| seized_core::viewer::Tier::of(t));
            match (org, tier) {
                (Some(org), Some(tier)) => seized_server::set_tier(&dir, &org, tier)
                    .map(|()| println!("{org}: viewer tier {}", tier.label())),
                _ => {
                    eprintln!("seized-server tier needs --org NAME and demo or free");
                    std::process::exit(2);
                }
            }
        }
        _ => {
            eprintln!(
                "usage: seized-server init --data DIR --org NAME --admin EMAIL [--name NAME]\n       seized-server serve --data DIR [--addr ADDR] [--cleanup-days 1-99] [--expose GROUPS] [--results DIR]... [--callback URL]...\n       seized-server service install --data DIR [--name NAME] [--user USER] [serve options]\n       seized-server service uninstall [--name NAME]\n       seized-server catalog --data DIR --package FILE [--extras FILE]\n       seized-server downloads --data DIR --from FOLDER\n       seized-server tier --data DIR --org NAME demo|free\n       seized-server mails --data DIR [--relay COMMAND [--from ADDRESS]]"
            );
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("seized-server: {e}");
        std::process::exit(1);
    }
}
