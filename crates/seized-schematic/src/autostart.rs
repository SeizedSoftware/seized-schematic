//! Starting this program when the user signs in (HLIB-025: the library synchronizer and its
//! controller): an entry of the user's own, needing no administrator, in the place each
//! operating system looks at.

use std::path::Path;

/// The program and its arguments of entry `name`.
#[derive(Debug, Clone, Copy)]
pub struct Entry<'a> {
    pub name: &'a str,
    /// What the desktop shows for it.
    pub title: &'a str,
    pub program: &'a Path,
    pub args: &'a [&'a str],
}

/// The desktop entry of `e` (freedesktop autostart).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
fn desktop_entry(e: &Entry) -> String {
    // The command is quoted twice: for the command line, then as a value of the file.
    let word = |w: &str| {
        let mut out = String::from("\"");
        for c in w.chars() {
            match c {
                '"' | '`' | '$' | '\\' => {
                    out.push('\\');
                    out.push(c);
                }
                '%' => out.push_str("%%"),
                c => out.push(c),
            }
        }
        out.push('"');
        out.replace('\\', "\\\\")
    };
    let command: Vec<String> = std::iter::once(word(&e.program.display().to_string()))
        .chain(e.args.iter().map(|a| word(a)))
        .collect();
    format!(
        "[Desktop Entry]\nType=Application\nName={}\nExec={}\nTerminal=false\n",
        e.title,
        command.join(" ")
    )
}

/// The launch agent of `e` (launchd runs it when the user signs in).
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn launch_agent(e: &Entry) -> String {
    let xml = |t: &str| {
        t.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    };
    let words: String = std::iter::once(e.program.display().to_string())
        .chain(e.args.iter().map(|a| (*a).to_string()))
        .map(|w| format!("    <string>{}</string>\n", xml(&w)))
        .collect();
    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n<dict>\n\
         \x20 <key>Label</key><string>{}</string>\n\
         \x20 <key>ProgramArguments</key>\n  <array>\n{words}  </array>\n\
         \x20 <key>RunAtLoad</key><true/>\n\
         </dict>\n</plist>\n",
        xml(e.name)
    )
}

/// Writes or removes `file` with `text`.
#[cfg_attr(windows, allow(dead_code))]
fn put(file: &Path, text: &str, on: bool) -> Result<(), String> {
    let done = if on {
        std::fs::create_dir_all(file.parent().expect("a file in a folder"))
            .and_then(|()| std::fs::write(file, text))
    } else {
        match std::fs::remove_file(file) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            done => done,
        }
    };
    done.map_err(|e| format!("{}: {e}", file.display()))
}

/// Has `e` started when the user signs in, or no longer.
#[cfg(target_os = "linux")]
pub fn set(e: &Entry, on: bool) -> Result<(), String> {
    let dirs = directories::BaseDirs::new().ok_or("There is no home folder")?;
    let file = dirs
        .config_dir()
        .join("autostart")
        .join(format!("{}.desktop", e.name));
    put(&file, &desktop_entry(e), on)
}

#[cfg(target_os = "macos")]
pub fn set(e: &Entry, on: bool) -> Result<(), String> {
    let dirs = directories::BaseDirs::new().ok_or("There is no home folder")?;
    let file = dirs
        .home_dir()
        .join("Library/LaunchAgents")
        .join(format!("{}.plist", e.name));
    put(&file, &launch_agent(e), on)
}

#[cfg(windows)]
pub fn set(e: &Entry, on: bool) -> Result<(), String> {
    const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
    let reg = |args: &[&str]| -> Result<bool, String> {
        std::process::Command::new("reg")
            .args(args)
            .output()
            .map(|o| o.status.success())
            .map_err(|e| format!("reg: {e}"))
    };
    if on {
        // No file name or argument here holds a quotation mark: Windows allows none in names.
        let command = std::iter::once(e.program.display().to_string())
            .chain(e.args.iter().map(|a| (*a).to_string()))
            .map(|w| format!("\"{w}\""))
            .collect::<Vec<_>>()
            .join(" ");
        let args = [
            "add", RUN, "/v", e.name, "/t", "REG_SZ", "/d", &command, "/f",
        ];
        return if reg(&args)? {
            Ok(())
        } else {
            Err("Windows did not take the entry to start with the sign-in".into())
        };
    }
    // Nothing to remove is as good.
    if reg(&["query", RUN, "/v", e.name])? && !reg(&["delete", RUN, "/v", e.name, "/f"])? {
        return Err("Windows did not remove the entry to start with the sign-in".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ARGS: &[&str] = &["--synchronizer", "/home/a b/50% & <x>"];

    fn entry() -> Entry<'static> {
        Entry {
            name: "seized-test",
            title: "Test",
            program: Path::new("/opt/seized schematic/seized-schematic"),
            args: ARGS,
        }
    }

    #[test]
    fn the_entries_quote_what_their_systems_replace() {
        let d = desktop_entry(&entry());
        assert!(
            d.contains(
                "Exec=\"/opt/seized schematic/seized-schematic\" \"--synchronizer\" \
                 \"/home/a b/50%% & <x>\"\n"
            ),
            "{d}"
        );
        let l = launch_agent(&entry());
        assert!(
            l.contains("<string>/home/a b/50% &amp; &lt;x&gt;</string>"),
            "{l}"
        );
    }

    #[test]
    fn an_entry_is_written_and_removed_even_when_it_is_gone() {
        let tmp = tempfile::tempdir().unwrap();
        let file = tmp.path().join("autostart/x.desktop");
        put(&file, "x", true).unwrap();
        assert!(file.is_file());
        for _ in 0..2 {
            put(&file, "x", false).unwrap();
        }
        assert!(!file.exists());
    }
}
