//! Databases reached through a Java driver (ADR-0183; spec ECM-025): Oracle, Java DB and
//! everything else that has one, and the HSQLDB inside an office suite's database document. A
//! small Java program (`DataSource.java`) runs beside this one with the driver the user has, and
//! answers its queries: neither the drivers nor Java are ours to deliver.

use std::io::{BufRead as _, BufReader, Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use seized_core::config_source::Table;

const PROGRAM: &str = include_str!("DataSource.java");

/// How a database is reached through Java.
#[derive(Debug, Clone, Default)]
pub struct Java {
    /// The Java program; `java` of the search path when empty.
    pub java: String,
    /// The driver's jar files.
    pub drivers: Vec<PathBuf>,
}

/// A connection: the Java program that holds it. It ends with this value.
pub struct JavaConnection {
    child: Child,
    stdin: Option<ChildStdin>,
    stdout: BufReader<ChildStdout>,
    /// The program's text, its error output, and an office document's unpacked database.
    dir: tempfile::TempDir,
}

impl Drop for JavaConnection {
    fn drop(&mut self) {
        // The end of its input ends the program; one that hangs in its driver is stopped.
        self.stdin = None;
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl JavaConnection {
    /// Connects to `url` as `user`.
    pub fn open(java: &Java, url: &str, user: &str, password: &str) -> Result<Self, String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        Self::open_in(java, dir, url, user, password)
    }

    /// Connects to the HSQLDB inside database document `file`. It is unpacked to a folder of its
    /// own, so nothing is written into the document and the office suite may have it open.
    pub fn open_office(java: &Java, file: &Path) -> Result<Self, String> {
        let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
        unpack(file, dir.path())?;
        let java = if java.drivers.is_empty() {
            let own = office_driver().ok_or(
                "The office suite's database driver hsqldb.jar was not found: name it as the \
                 data source's Java driver",
            )?;
            Java {
                java: java.java.clone(),
                drivers: vec![own],
            }
        } else {
            java.clone()
        };
        let url = format!("jdbc:hsqldb:file:{}", dir.path().join("db").display());
        Self::open_in(&java, dir, &url, "SA", "")
    }

    fn open_in(
        java: &Java,
        dir: tempfile::TempDir,
        url: &str,
        user: &str,
        password: &str,
    ) -> Result<Self, String> {
        if java.drivers.is_empty() {
            return Err("Name the jar file of the Java driver".into());
        }
        if let Some(gone) = java.drivers.iter().find(|d| !d.is_file()) {
            return Err(format!("There is no Java driver {}", gone.display()));
        }
        let program = dir.path().join("DataSource.java");
        std::fs::write(&program, PROGRAM).map_err(|e| e.to_string())?;
        let errors = std::fs::File::create(dir.path().join("errors")).map_err(|e| e.to_string())?;
        let name = match java.java.trim() {
            "" => "java",
            j => j,
        };
        let mut command = Command::new(name);
        command
            .arg("-cp")
            .arg(std::env::join_paths(&java.drivers).map_err(|e| e.to_string())?)
            .arg(&program)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(errors);
        #[cfg(windows)]
        {
            // No console window beside ours.
            use std::os::windows::process::CommandExt as _;
            command.creation_flags(0x0800_0000);
        }
        let mut child = command.spawn().map_err(|e| {
            format!("{name}: {e}. A Java development kit (version 11 or later) is needed")
        })?;
        let stdin = child.stdin.take();
        let stdout = BufReader::new(child.stdout.take().expect("piped"));
        let mut c = JavaConnection {
            child,
            stdin,
            stdout,
            dir,
        };
        for line in [url, user, password] {
            // A program that ended at once says why in its error output, read below.
            let _ = c.send(line);
        }
        c.answer()?;
        Ok(c)
    }

    /// The rows query `sql` gives; none for a statement without any.
    pub fn query(&mut self, sql: &str) -> Result<Table, String> {
        self.send(sql)?;
        self.answer()?;
        let columns = self
            .cells()?
            .unwrap_or_default()
            .into_iter()
            .map(Option::unwrap_or_default)
            .collect::<Vec<_>>();
        let mut rows = Vec::new();
        if columns.is_empty() {
            // The empty line after a statement without rows.
            self.line()?;
        } else {
            while let Some(row) = self.cells()? {
                rows.push(row);
            }
        }
        Ok(Table { columns, rows })
    }

    fn send(&mut self, text: &str) -> Result<(), String> {
        let stdin = self.stdin.as_mut().expect("open until dropped");
        writeln!(stdin, "{}", BASE64.encode(text))
            .and_then(|()| stdin.flush())
            .map_err(|e| format!("Java has ended: {e}"))
    }

    fn line(&mut self) -> Result<String, String> {
        let mut l = String::new();
        match self.stdout.read_line(&mut l) {
            Ok(n) if n > 0 => Ok(l.trim_end().to_string()),
            _ => Err(self.last_words()),
        }
    }

    /// Whether the program could do it.
    fn answer(&mut self) -> Result<(), String> {
        let l = self.line()?;
        match l.strip_prefix("- ") {
            Some(e) => Err(decode(e)?.unwrap_or_default()),
            None if l == "+" => Ok(()),
            None => Err(format!("Java answered {l}")),
        }
    }

    /// A line of values; none for the empty line that ends a table.
    fn cells(&mut self) -> Result<Option<Vec<Option<String>>>, String> {
        let l = self.line()?;
        if l.is_empty() {
            return Ok(None);
        }
        l.split(' ').map(decode).collect::<Result<_, _>>().map(Some)
    }

    /// Why the program ended, from its error output.
    fn last_words(&self) -> String {
        let mut text = String::new();
        if let Ok(f) = std::fs::File::open(self.dir.path().join("errors")) {
            let _ = f.take(20_000).read_to_string(&mut text);
        }
        // Java says which options the environment gave it before it says anything else.
        let said: Vec<&str> = text
            .lines()
            .filter(|l| !l.starts_with("Picked up ") && !l.trim().is_empty())
            .take(3)
            .collect();
        format!(
            "Java could not run the driver: {}. A Java development kit (version 11 or later) is \
             needed",
            said.join(" ")
        )
    }
}

fn decode(cell: &str) -> Result<Option<String>, String> {
    match cell {
        "~" => Ok(None),
        "=" => Ok(Some(String::new())),
        c => BASE64
            .decode(c)
            .map(|b| Some(String::from_utf8_lossy(&b).into_owned()))
            .map_err(|e| format!("Java answered {cell}: {e}")),
    }
}

/// The parts of the embedded database in document `file`, written to `dir` as database `db`.
fn unpack(file: &Path, dir: &Path) -> Result<(), String> {
    let fail = |e: String| format!("{}: {e}", file.display());
    let f = std::fs::File::open(file).map_err(|e| fail(e.to_string()))?;
    let mut z = zip::ZipArchive::new(f).map_err(|e| fail(e.to_string()))?;
    if z.by_name("database/script").is_err() {
        return Err(fail(if z.by_name("database/firebird.fbk").is_ok() {
            "its embedded database is Firebird; only an embedded HSQLDB is read".into()
        } else {
            "it has no embedded HSQLDB. For a document connected to another database, make a \
             data source of that database"
                .into()
        }));
    }
    for part in ["script", "properties", "data", "backup"] {
        let Ok(mut entry) = z.by_name(&format!("database/{part}")) else {
            continue;
        };
        let mut out = std::fs::File::create(dir.join(format!("db.{part}")))
            .map_err(|e| fail(e.to_string()))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| fail(e.to_string()))?;
    }
    Ok(())
}

/// The driver an installed office suite brings for its own documents.
fn office_driver() -> Option<PathBuf> {
    let mut places: Vec<PathBuf> = [
        "/usr/lib/libreoffice",
        "/usr/lib64/libreoffice",
        "/opt/libreoffice",
        "/Applications/LibreOffice.app/Contents/Resources",
        "/Applications/OpenOffice.app/Contents",
    ]
    .iter()
    .map(PathBuf::from)
    .collect();
    for v in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = std::env::var_os(v) {
            places.push(Path::new(&p).join("LibreOffice"));
            places.push(Path::new(&p).join("OpenOffice 4"));
        }
    }
    // Debian keeps it with the other Java libraries.
    let shared = ["/usr/share/java/hsqldb1.8.0.jar"].map(PathBuf::from);
    places
        .iter()
        .flat_map(|p| {
            [
                p.join("program/classes/hsqldb.jar"),
                p.join("java/hsqldb.jar"),
            ]
        })
        .chain(shared)
        .find(|p| p.is_file())
}
