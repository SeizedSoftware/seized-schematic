//! `seized-server`: sets up a data directory and serves the online services (ADR-0146).
//!
//! ```text
//! seized-server init  --data DIR --org NAME --admin EMAIL [--name NAME]
//! seized-server serve --data DIR [--addr 127.0.0.1:8650] [--cleanup-days 1-99]
//!                     [--expose create,status,admin] [--mail-on-success] [--mail-on-failure]
//!                     [--mail-from ADDRESS] [--mail-templates DIR] [--results [ORG=]DIR]...
//!                     [--callback URL]... [--url https://ADDRESS] [--registration open|invited]
//!                     [--contact ADDRESS] [--mail-relay "COMMAND ARGS"]
//!                     [--proxy ADDRESS]... [--free-storage MB] [--assistant URL]... [--program FILE|none]
//!                     [--https-addr ADDR --key-store FILE [--key-store-password-file FILE]]
//! seized-server company  --data DIR --org NAME --customer NUMBER
//! seized-server company  --data DIR --org NAME --rename NAME | --delete
//! seized-server company  --data DIR --org NAME --main-administrator EMAIL
//! seized-server company  --data DIR --org NAME --disconnect-directory
//! seized-server provider --data DIR --key KEY --kind entra|google|openid --name NAME
//!                        --client ID --secret-file FILE [--issuer URL] [--directory URL]
//! seized-server provider --data DIR --remove KEY
//! seized-server service install --data DIR [--name NAME] [--user USER] [serve options]
//! seized-server service uninstall [--name NAME]
//! seized-server synchronizer run --config DIR
//! seized-server synchronizer install --config DIR [--name NAME] [--user USER]
//! seized-server synchronizer uninstall --config DIR [--name NAME]
//! seized-server catalog --data DIR --package FILE [--extras FILE] [--program FILE|none]
//! seized-server catalog --data DIR --selectors FILE | --manufacturer NAME --contact ADDRESS
//! seized-server catalog --data DIR --messages | --request ID --status TEXT
//! seized-server downloads --data DIR --from FOLDER
//! seized-server tier --data DIR --org NAME demo|free
//! seized-server mails --data DIR [--relay "COMMAND ARGS" [--from ADDRESS]]
//! seized-server seats init|serve|reports|password|upgrade|report|install|uninstall --data DIR
//! ```
//!
//! `catalog` loads a parts package into the parts catalog portal (ADR-0151); the extras, a JSON
//! list, name each part's macro and DXF files, graphics flags, data sheet and conformance.
//!
//! `downloads` loads the downloads area (ADR-0228) from a folder with a `releases.json` and the
//! files it names.
//!
//! `company` provides an organization for a customer number and shows its serial number: who
//! registers with both first becomes its main administrator (ADR-0301). `provider` registers a
//! sign-in provider (ADR-0302). `serve` needs `--url`, the address people reach it at, for
//! links in mails and the way back from providers, and `--mail-relay` to send the mails. A
//! reverse proxy on another computer is named with `--proxy`, so that its word about whom it
//! speaks for counts in the limits against guessing. `--assistant` names an AI service that
//! organizations may use for the assistant with a key of their own (ADR-0323). `--program` is
//! the command line program that draws and generates projects (ADR-0304): the one beside the
//! server unless another is named, or none.
//!
//! `serve` is also the job server (ADR-0199): its workers (`seized-schematic-cli worker`)
//! connect to it, and finished jobs are removed after the clean-up days (30 by default). Only
//! below the `--results` folders are job results offered for download and cleaned up
//! (ADR-0311), and only to the `--callback` addresses does it send a finished job's status
//! (ADR-0294).
//!
//! `synchronizer` keeps harness libraries in step with their master data (ADR-0286), for the
//! libraries and with the interval that the synchronizer's controller stored in configuration
//! directory DIR. Its account has to read that directory and to write the libraries and their
//! master data.
//!
//! `seats` is the optional seat server (ADR-0307), a service of its own with a data directory of
//! its own; `docs/seat-server.md` describes it.
//!
//! The server speaks plain HTTP on `--addr`, and HTTPS on `--https-addr` with the certificate of
//! a PKCS#12 key store (ECA-013). Whenever it is reached from other machines, open only the
//! second to them, or put a TLS-terminating reverse proxy in front of it.

use std::path::PathBuf;

mod seats_command;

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
    let addr = arg(args, "--addr").unwrap_or_else(|| seized_server::DEFAULT_ADDR.into());
    let url = match arg(args, "--url") {
        None => match arg(args, "--https-addr") {
            Some(secure) => format!("https://{secure}"),
            None => format!("http://{addr}"),
        },
        Some(u) if u.starts_with("https://") || u.starts_with("http://") => u,
        Some(u) => return Err(format!("--url {u} is no address")),
    };
    let open = match arg(args, "--registration").as_deref() {
        None | Some("invited") => false,
        Some("open") => true,
        Some(o) => return Err(format!("--registration is open or invited, not {o}")),
    };
    let relay = arg(args, "--mail-relay").map(|command| seized_server::Relay {
        command: command.split_whitespace().map(str::to_string).collect(),
        from: arg(args, "--mail-from").unwrap_or_else(|| "seized-server@localhost".into()),
    });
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
        results: values(args, "--results")
            .map(seized_server::Results::parse)
            .collect(),
        callbacks: values(args, "--callback")
            .map(seized_server::Origin::parse)
            .collect::<Result<_, _>>()?,
        https: seized_server::Https::from_options(
            arg(args, "--https-addr").as_deref(),
            arg(args, "--key-store")
                .as_deref()
                .map(std::path::Path::new),
            arg(args, "--key-store-password-file")
                .as_deref()
                .map(std::path::Path::new),
        )?,
        url,
        open,
        contact: arg(args, "--contact").unwrap_or_default(),
        relay,
        proxies: values(args, "--proxy")
            .map(|p| {
                p.parse()
                    .map_err(|_| format!("--proxy {p} is no network address"))
            })
            .collect::<Result<_, _>>()?,
        free_storage: match arg(args, "--free-storage") {
            None => seized_server::FREE_STORAGE,
            Some(m) => m
                .parse::<u64>()
                .map(|m| m.saturating_mul(1 << 20))
                .map_err(|_| format!("--free-storage {m} is no number of megabytes"))?,
        },
        assistants: values(args, "--assistant")
            .map(seized_server::assistant_service)
            .collect::<Result<_, _>>()?,
        program: program(args)?,
        ..Default::default()
    };
    Ok((addr, options))
}

/// The command line program that draws and generates projects (ADR-0304): the one `--program`
/// names, none for `none`, else the one beside the server.
fn program(args: &[String]) -> Result<Option<std::path::PathBuf>, String> {
    match arg(args, "--program").as_deref() {
        Some("none") => Ok(None),
        Some(file) if std::path::Path::new(file).is_file() => std::path::absolute(file)
            .map(Some)
            .map_err(|e| format!("{file}: {e}")),
        Some(file) => Err(format!("--program {file} is no file")),
        None => Ok(seized_server::beside()),
    }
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
                if serve[k - 1] == "--results" {
                    let mut r = seized_server::Results::parse(&serve[k]);
                    r.folder = std::path::absolute(&r.folder).map_err(|e| e.to_string())?;
                    let owner = r.organization.map(|o| o + "=").unwrap_or_default();
                    serve[k] = format!("{owner}{}", r.folder.display());
                } else if matches!(
                    serve[k - 1].as_str(),
                    "--mail-templates" | "--key-store" | "--key-store-password-file"
                ) {
                    let dir = std::path::absolute(&serve[k]).map_err(|e| e.to_string())?;
                    serve[k] = dir.display().to_string();
                }
            }
            serve.extend(["--data".to_string(), data.display().to_string()]);
            // The Windows service manager wants a program that speaks to it.
            let words: &[&str] = if cfg!(windows) {
                &["service", "run", "--name", &name]
            } else {
                &["serve"]
            };
            let mut arguments: Vec<String> = words.iter().map(|w| w.to_string()).collect();
            arguments.extend(serve);
            if !data.is_dir() {
                return Err(format!(
                    "{} is no folder: set it up with seized-server init",
                    data.display()
                ));
            }
            service::install(&service::Service {
                name: name.clone(),
                title: "Seized Schematic server".into(),
                confined: true,
                program: std::env::current_exe().map_err(|e| e.to_string())?,
                data,
                arguments,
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
                let running = seized_server::start_with(&dir, &addr, options)?;
                Ok(Box::new(running) as service::Work)
            })
        }
        _ => Err("expected service install --data DIR or service uninstall".into()),
    }
}

/// `seized-server company`: what the operator does with company organizations (CLD-016).
fn company(args: &[String], dir: &std::path::Path) -> Result<(), String> {
    use seized_server::CompanyCommand;
    let org = arg(args, "--org").ok_or("seized-server company needs --org")?;
    let command = if let Some(customer) = arg(args, "--customer") {
        CompanyCommand::Provide { customer }
    } else if let Some(name) = arg(args, "--rename") {
        CompanyCommand::Rename(name)
    } else if let Some(email) = arg(args, "--main-administrator") {
        CompanyCommand::HandOver(email)
    } else if args.iter().any(|a| a == "--disconnect-directory") {
        CompanyCommand::Disconnect
    } else if args.iter().any(|a| a == "--delete") {
        CompanyCommand::Delete
    } else {
        return Err("seized-server company needs --customer, --rename, --main-administrator, --disconnect-directory or --delete".into());
    };
    seized_server::company_command(dir, &org, &command).map(|said| println!("{said}"))
}

/// `seized-server provider`: a sign-in provider registered or removed (ADR-0302). The client
/// secret comes from a file: a command line is seen by everyone on the computer.
fn provider(args: &[String], dir: &std::path::Path) -> Result<(), String> {
    use seized_core::cloud_accounts::ProviderKind;
    if let Some(key) = arg(args, "--remove") {
        return seized_server::remove_provider(dir, &key)
            .map(|()| println!("Provider {key} is removed"));
    }
    let need = |name: &str| arg(args, name).ok_or(format!("seized-server provider needs {name}"));
    let kind = need("--kind")?;
    let file = need("--secret-file")?;
    let r = seized_server::Registration {
        key: need("--key")?,
        name: need("--name")?,
        kind: ProviderKind::from_key(&kind)
            .ok_or(format!("{kind} is not entra, google or openid"))?,
        issuer: arg(args, "--issuer").unwrap_or_default(),
        client: need("--client")?,
        secret: std::fs::read_to_string(&file)
            .map_err(|e| format!("{file}: {e}"))?
            .trim()
            .to_string(),
        directory: arg(args, "--directory").unwrap_or_default(),
    };
    seized_server::register_provider(dir, &r).map(|()| {
        println!("Provider {} is registered", r.name);
        println!("Its way back: <the address of --url>/api/v1/identity/external/callback");
    })
}

/// `seized-server synchronizer run|install|uninstall` (ADR-0286).
fn synchronizer(args: &[String]) -> Result<(), String> {
    use seized_server::service;
    use seized_store::library_sync as sync;
    let config = arg(args, "--config")
        .map(PathBuf::from)
        .ok_or("seized-server synchronizer needs --config: the directory with the settings of the synchronizer's controller")?;
    let config = std::path::absolute(&config).map_err(|e| e.to_string())?;
    let name = arg(args, "--name").unwrap_or_else(|| "seized-synchronizer".into());
    // The controller has to know that a service does the work, and which.
    let note = |service: &str| -> Result<(), String> {
        let mut s = sync::Settings::load(&config)?;
        s.service = service.to_string();
        s.save(&config)
    };
    match args.get(1).map(String::as_str) {
        Some("run") => sync::run_background(&config, &|w| eprintln!("seized-server: {w}")),
        Some("install") => {
            if !sync::settings_file(&config).is_file() {
                return Err(format!(
                    "There is no {}: list the libraries in the synchronizer's controller first",
                    sync::settings_file(&config).display()
                ));
            }
            let dir = config.display().to_string();
            let words: &[&str] = if cfg!(windows) {
                &["synchronizer", "service", "--name", &name, "--config", &dir]
            } else {
                &["synchronizer", "run", "--config", &dir]
            };
            service::install(&service::Service {
                name: name.clone(),
                title: "Seized Schematic library synchronizer".into(),
                program: std::env::current_exe().map_err(|e| e.to_string())?,
                data: config.join("harness"),
                arguments: words.iter().map(|w| w.to_string()).collect(),
                confined: false,
                user: arg(args, "--user"),
            })?;
            note(&name)?;
            println!("Service {name} is installed and synchronizes");
            Ok(())
        }
        Some("uninstall") => {
            service::uninstall(&name)?;
            note("")?;
            println!("Service {name} is removed; the synchronizer's settings stay");
            Ok(())
        }
        #[cfg(windows)]
        Some("service") => {
            let data = config.join("harness");
            service::run(&name, &data, move || {
                let running = sync::start_background(&config, &|_| {})?;
                Ok(Box::new(running) as service::Work)
            })
        }
        _ => Err("expected synchronizer run, install or uninstall".into()),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let data = arg(&args, "--data").map(PathBuf::from);
    let result = match (args.first().map(String::as_str), data) {
        (Some("service"), data) => service(&args, data),
        (Some("seats"), data) => seats_command::run(&args, data),
        (Some("company"), Some(dir)) => company(&args, &dir),
        (Some("provider"), Some(dir)) => provider(&args, &dir),
        (Some("synchronizer"), _) => synchronizer(&args),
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
                let secure = running
                    .https
                    .map_or(String::new(), |a| format!(" and https://{a}"));
                println!(
                    "Serving on http://{}{secure} (finished jobs kept {days} days)",
                    running.addr
                );
                // Runs until the process is stopped.
                loop {
                    std::thread::park();
                }
            })
        }
        (Some("catalog"), Some(dir)) if arg(&args, "--selectors").is_some() => {
            let f = arg(&args, "--selectors").unwrap_or_default();
            std::fs::read_to_string(&f)
                .map_err(|e| format!("{f}: {e}"))
                .and_then(|t| serde_json::from_str(&t).map_err(|e| format!("{f}: {e}")))
                .and_then(|list: Vec<_>| seized_server::load_selectors(&dir, &list))
                .map(|n| println!("{n} selector(s) loaded"))
        }
        (Some("catalog"), Some(dir)) if arg(&args, "--contact").is_some() => {
            let Some(name) = arg(&args, "--manufacturer") else {
                eprintln!("seized-server catalog --contact needs --manufacturer");
                std::process::exit(2);
            };
            let contact = arg(&args, "--contact").unwrap_or_default();
            seized_server::set_catalog_contact(&dir, &name, &contact)
        }
        (Some("catalog"), Some(dir)) if arg(&args, "--request").is_some() => {
            let id = arg(&args, "--request").unwrap_or_default();
            let status = arg(&args, "--status").unwrap_or_default();
            seized_server::set_request_status(&dir, &id, &status)
        }
        (Some("catalog"), Some(dir)) if args.iter().any(|a| a == "--messages") => {
            seized_server::catalog_messages(&dir).map(|lines| {
                for l in lines {
                    println!("{l}");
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
            let program = match program(&args) {
                Ok(p) => p.map(seized_server::process),
                Err(e) => {
                    eprintln!("seized-server: {e}");
                    std::process::exit(2);
                }
            };
            extras
                .and_then(|extras| {
                    let text =
                        std::fs::read_to_string(&package).map_err(|e| format!("{package}: {e}"))?;
                    seized_server::load_catalog(&dir, &text, &extras, program.as_ref())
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
        (Some("usage"), Some(dir)) => {
            // One JSON object a line (CLD-006).
            seized_server::usage_reports(&dir).map(|r| r.iter().for_each(|r| println!("{r}")))
        }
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
                "usage: seized-server init --data DIR --org NAME --admin EMAIL [--name NAME]\n       seized-server serve --data DIR [--addr ADDR] [--cleanup-days 1-99] [--expose GROUPS] [--results [ORG=]DIR]... [--callback URL]... [--url URL] [--registration open|invited] [--contact ADDRESS] [--mail-relay COMMAND] [--proxy ADDRESS]... [--free-storage MB] [--assistant URL]... [--program FILE|none] [--https-addr ADDR --key-store FILE [--key-store-password-file FILE]]\n       seized-server company --data DIR --org NAME --customer NUMBER | --rename NAME | --main-administrator EMAIL | --disconnect-directory | --delete\n       seized-server provider --data DIR --key KEY --kind entra|google|openid --name NAME --client ID --secret-file FILE [--issuer URL] [--directory URL] | --remove KEY\n       seized-server service install --data DIR [--name NAME] [--user USER] [serve options]\n       seized-server service uninstall [--name NAME]\n       seized-server synchronizer run|install|uninstall --config DIR [--name NAME] [--user USER]\n       seized-server catalog --data DIR --package FILE [--extras FILE] [--program FILE|none] | --selectors FILE | --manufacturer NAME --contact ADDRESS | --messages | --request ID --status TEXT\n       seized-server downloads --data DIR --from FOLDER\n       seized-server tier --data DIR --org NAME demo|free\n       seized-server usage --data DIR\n       seized-server mails --data DIR [--relay COMMAND [--from ADDRESS]]\n{}",
                seats_command::USAGE.replacen("usage:", "      ", 1)
            );
            std::process::exit(2);
        }
    };
    if let Err(e) = result {
        eprintln!("seized-server: {e}");
        std::process::exit(1);
    }
}
