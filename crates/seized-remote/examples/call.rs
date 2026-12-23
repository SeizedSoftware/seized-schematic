//! Runs an action in a running Seized Schematic:
//! `cargo run -p seized-remote --example call -- selectionset TYPE=PROJECT`
//!
//! Without an action it lists what is installed and what is running; `--start` before the
//! action starts the first installation, runs the action and ends it again.

use std::time::Duration;

fn main() -> Result<(), seized_remote::Error> {
    let mut args = std::env::args().skip(1).peekable();
    let start = args.next_if_eq("--start").is_some();
    let Some(action) = args.next() else {
        for i in seized_remote::installations() {
            println!(
                "installed: {} {} {}",
                i.variant,
                i.version,
                i.path.display()
            );
        }
        for s in seized_remote::servers() {
            println!("running: {} {} {}", s.variant, s.version, s.url);
        }
        return Ok(());
    };
    let (instance, client) = if start {
        let i = seized_remote::installations();
        let i = i.first().expect("start the program once by hand first");
        let (child, client) = seized_remote::start(i, &Default::default())?;
        (Some(child), client)
    } else {
        let servers = seized_remote::servers();
        let s = servers.first().expect("no running instance takes calls");
        (None, s.connect(Duration::from_secs(600))?)
    };
    let parameters = args.filter_map(|a| {
        a.split_once('=')
            .map(|(k, v)| (k.to_string(), v.to_string()))
    });
    let answer = client.execute(&action, parameters);
    if let Some(mut child) = instance {
        client.execute("app.exit", seized_remote::Params::new())?;
        let _ = child.wait();
    }
    for (name, value) in answer? {
        println!("{name}={value}");
    }
    Ok(())
}
