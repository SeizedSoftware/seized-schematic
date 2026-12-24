//! The system's printers and print spooler (T2.25; spec PAGE-053, PAGE-054; ADR-0016),
//! behind a trait so tests never print.

use std::collections::BTreeMap;
use std::path::Path;
use std::process::Command;

#[cfg(windows)]
#[path = "spool_windows.rs"]
mod windows;

/// An installed printer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printer {
    pub name: String,
    /// What the system says about it (status, location).
    pub status: String,
}

/// One option of a printer's driver (PAGE-054 Properties): `PageSize`, named "Media Size",
/// with its choices and the driver's default.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverOption {
    pub key: String,
    pub label: String,
    pub choices: Vec<String>,
    pub default: String,
}

/// Driver option values chosen for a job, by key.
pub type DriverChoices = BTreeMap<String, String>;

/// The paper of a print job, as a driver is set to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SheetPaper {
    /// Its short and its long side (mm).
    pub size: (f64, f64),
    pub landscape: bool,
}

impl SheetPaper {
    /// The paper of print frame `f`.
    pub fn of(f: &seized_core::harness_board_print::PrintFrame) -> SheetPaper {
        let (w, h) = f.paper;
        SheetPaper {
            size: (w.min(h), w.max(h)),
            landscape: f.landscape,
        }
    }

    /// Why `printer` cannot print on it.
    pub fn refused_by(&self, printer: &str) -> String {
        let (w, h) = self.size;
        format!(
            "The printer {printer} has no paper of {w} x {h} mm; add it in the printer's own settings"
        )
    }
}

/// What came of asking for the system's own dialog of a printer's properties.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub enum SystemDialog {
    /// There is none: the program shows the driver's options itself.
    None,
    Cancelled,
    Chosen {
        options: DriverChoices,
        /// The paper chosen there, if the driver tells.
        paper: Option<SheetPaper>,
    },
}

pub trait Spooler {
    /// The installed printers, the default first.
    fn printers(&self) -> Vec<Printer>;
    /// Sends `file` (a PDF, or any file the system can print) to `printer`, with the driver
    /// options `options` chosen in Properties.
    fn print(
        &self,
        printer: &str,
        file: &Path,
        copies: u32,
        collate: bool,
        options: &DriverChoices,
    ) -> Result<(), String>;
    /// The options of `printer`'s driver, where the system lists them (CUPS).
    fn options(&self, _printer: &str) -> Vec<DriverOption> {
        Vec::new()
    }
    /// Shows the system's own properties dialog of `printer` where there is one (Windows),
    /// set to `options` and `paper`, and waits for what is chosen there.
    fn system_dialog(
        &self,
        _printer: &str,
        _options: &DriverChoices,
        _paper: Option<SheetPaper>,
    ) -> Result<SystemDialog, String> {
        Ok(SystemDialog::None)
    }
    /// `options` with `printer`'s driver set to `paper`, where only the driver can do that
    /// (Windows; elsewhere the paper is one of [`Self::options`]); none if it has no such
    /// paper.
    fn with_paper(
        &self,
        _printer: &str,
        options: &DriverChoices,
        _paper: SheetPaper,
    ) -> Result<Option<DriverChoices>, String> {
        Ok(Some(options.clone()))
    }
}

/// The driver options `lpoptions -l` lists (CUPS): one per line, `Key/Label: a *b c`, the
/// default starred.
pub fn parse_lpoptions(text: &str) -> Vec<DriverOption> {
    text.lines()
        .filter_map(|l| {
            let (head, values) = l.split_once(':')?;
            let (key, label) = head.split_once('/').unwrap_or((head, head));
            let mut default = String::new();
            let choices: Vec<String> = values
                .split_whitespace()
                .map(|v| match v.strip_prefix('*') {
                    Some(d) => {
                        default = d.to_string();
                        d.to_string()
                    }
                    None => v.to_string(),
                })
                .collect();
            let key = key.trim();
            (!key.is_empty() && !choices.is_empty()).then(|| DriverOption {
                key: key.to_string(),
                label: label.trim().to_string(),
                choices,
                default,
            })
        })
        .collect()
}

/// No printers (until the system's spooler is installed at startup).
pub struct NoPrinters;

impl Spooler for NoPrinters {
    fn printers(&self) -> Vec<Printer> {
        Vec::new()
    }

    fn print(&self, _: &str, _: &Path, _: u32, _: bool, _: &DriverChoices) -> Result<(), String> {
        Err("no printer is installed".into())
    }
}

/// The operating system's spooler: CUPS on Linux and macOS, PowerShell on Windows.
pub struct SystemSpooler;

fn run(cmd: &mut Command) -> Result<String, String> {
    let out = cmd.output().map_err(|e| e.to_string())?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_string())
    }
}

impl Spooler for SystemSpooler {
    fn printers(&self) -> Vec<Printer> {
        if cfg!(windows) {
            let names = run(Command::new("powershell").args([
                "-NoProfile",
                "-Command",
                "Get-Printer | ForEach-Object { $_.Name + \"`t\" + $_.PrinterStatus }",
            ]))
            .unwrap_or_default();
            return names
                .lines()
                .filter_map(|l| {
                    let (name, status) = l.split_once('\t')?;
                    Some(Printer {
                        name: name.trim().to_string(),
                        status: status.trim().to_string(),
                    })
                })
                .collect();
        }
        // "printer NAME is idle.  enabled since ..." per printer; the default named apart.
        let default = run(Command::new("lpstat").arg("-d"))
            .ok()
            .and_then(|s| s.split(':').nth(1).map(|n| n.trim().to_string()));
        let mut printers: Vec<Printer> = run(Command::new("lpstat").arg("-p"))
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let rest = l.strip_prefix("printer ")?;
                let (name, status) = rest.split_once(' ')?;
                Some(Printer {
                    name: name.to_string(),
                    status: status.trim().to_string(),
                })
            })
            .collect();
        if let Some(d) = default {
            printers.sort_by_key(|p| p.name != d);
        }
        printers
    }

    fn options(&self, printer: &str) -> Vec<DriverOption> {
        if cfg!(windows) {
            return Vec::new();
        }
        run(Command::new("lpoptions").args(["-p", printer, "-l"]))
            .map(|t| parse_lpoptions(&t))
            .unwrap_or_default()
    }

    #[cfg(windows)]
    fn system_dialog(
        &self,
        printer: &str,
        options: &DriverChoices,
        paper: Option<SheetPaper>,
    ) -> Result<SystemDialog, String> {
        windows::dialog(printer, options, paper)
    }

    #[cfg(windows)]
    fn with_paper(
        &self,
        printer: &str,
        options: &DriverChoices,
        paper: SheetPaper,
    ) -> Result<Option<DriverChoices>, String> {
        windows::with_paper(printer, options, paper)
    }

    fn print(
        &self,
        printer: &str,
        file: &Path,
        copies: u32,
        collate: bool,
        options: &DriverChoices,
    ) -> Result<(), String> {
        #[cfg(windows)]
        {
            // The shell's print verb, once per copy: needs a program registered for the file.
            let _ = collate;
            let script = format!(
                "Start-Process -FilePath '{}' -Verb PrintTo -ArgumentList '\"{}\"' -Wait",
                file.display().to_string().replace('\'', "''"),
                printer.replace('\'', "''")
            );
            windows::printing_with(printer, options, || {
                for _ in 0..copies.max(1) {
                    run(Command::new("powershell").args(["-NoProfile", "-Command", &script]))?;
                }
                Ok(())
            })
        }
        #[cfg(not(windows))]
        {
            let mut cmd = Command::new("lp");
            cmd.args(["-d", printer, "-n", &copies.max(1).to_string()]);
            if collate && copies > 1 {
                cmd.args(["-o", "collate=true"]);
            }
            for (k, v) in options {
                cmd.args(["-o", &format!("{k}={v}")]);
            }
            cmd.arg(file);
            run(&mut cmd).map(drop)
        }
    }
}

#[cfg(test)]
pub mod testing {
    use std::cell::RefCell;
    use std::path::PathBuf;

    use super::*;

    /// One printer; remembers every job: printer, file, copies, collate and driver options.
    #[derive(Default)]
    pub struct Recording {
        pub jobs: RefCell<Vec<(String, PathBuf, u32, bool)>>,
        pub options: RefCell<Vec<DriverChoices>>,
    }

    impl Spooler for Recording {
        fn printers(&self) -> Vec<Printer> {
            vec![Printer {
                name: "Office".into(),
                status: "idle".into(),
            }]
        }

        fn print(
            &self,
            printer: &str,
            file: &Path,
            copies: u32,
            collate: bool,
            options: &DriverChoices,
        ) -> Result<(), String> {
            self.jobs
                .borrow_mut()
                .push((printer.into(), file.to_path_buf(), copies, collate));
            self.options.borrow_mut().push(options.clone());
            Ok(())
        }

        fn options(&self, _: &str) -> Vec<DriverOption> {
            parse_lpoptions("PageSize/Media Size: Letter *A4 Legal\n")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lpoptions_lines_become_driver_options() {
        let o = parse_lpoptions(
            "PageSize/Media Size: Letter *A4 Legal\nDuplex/2-Sided Printing: *None DuplexNoTumble\nbroken line\n",
        );
        assert_eq!(o.len(), 2);
        assert_eq!(o[0].key, "PageSize");
        assert_eq!(o[0].label, "Media Size");
        assert_eq!(o[0].choices, ["Letter", "A4", "Legal"]);
        assert_eq!(o[0].default, "A4");
        assert_eq!(o[1].default, "None");
    }
}
