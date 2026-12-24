//! Symbol library folders on disk (T3.2; spec DEV-017; ADR-0018): `<Name>.sschsym/` with
//! `library.toml` and one `<number>.toml` per symbol. Saving a symbol writes only its own
//! file, so people editing different symbols of one library do not overwrite each other.

use seized_core::symbol::{
    LIBRARY_EXTENSION, LIBRARY_FILE, LibraryInfo, Scaling, Symbol, SymbolError, SymbolLibrary,
};
use seized_core::symbol_starter::catalogue;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// The folder of library `name` in `symbols_dir`.
pub fn library_dir(symbols_dir: &Path, name: &str) -> PathBuf {
    symbols_dir.join(format!("{name}.{LIBRARY_EXTENSION}"))
}

/// The names of the libraries in `symbols_dir`, sorted; none when it does not exist.
pub fn list(symbols_dir: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(symbols_dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.extension().is_some_and(|x| x == LIBRARY_EXTENSION))
        .filter_map(|p| p.file_stem().map(|s| s.to_string_lossy().into_owned()))
        .collect();
    names.sort();
    names
}

/// The libraries that can be chosen: those in `symbols_dir`, then the delivered ones it does
/// not hold (ADR-0232).
pub fn available(symbols_dir: &Path) -> Vec<String> {
    let mut names = list(symbols_dir);
    let mut delivered = catalogue::names();
    delivered.retain(|n| !names.contains(n));
    delivered.sort();
    names.extend(delivered);
    names
}

/// Library `name`: from its folder in `symbols_dir`, else as delivered (ADR-0232).
pub fn load_named(symbols_dir: &Path, name: &str) -> Result<SymbolLibrary, String> {
    let dir = library_dir(symbols_dir, name);
    if !dir.exists()
        && let Some(lib) = catalogue::named(name)
    {
        return Ok(lib);
    }
    load(&dir)
}

/// Library folders nothing is written into for now, once for each [`Lock`] on them.
static LOCKED: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

fn locked() -> MutexGuard<'static, Vec<PathBuf>> {
    LOCKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Keeps library folders from being edited while they are moved to or from the cloud
/// (MD-004). They are free again when it is dropped.
#[derive(Debug)]
pub struct Lock(Vec<PathBuf>);

/// Locks the library folders `dirs`.
pub fn lock(dirs: impl IntoIterator<Item = PathBuf>) -> Lock {
    let dirs: Vec<PathBuf> = dirs.into_iter().collect();
    locked().extend(dirs.iter().cloned());
    Lock(dirs)
}

impl Drop for Lock {
    fn drop(&mut self) {
        let mut all = locked();
        for d in &self.0 {
            if let Some(n) = all.iter().position(|x| x == d) {
                all.swap_remove(n);
            }
        }
    }
}

fn check_free(dir: &Path) -> Result<(), String> {
    if locked().iter().any(|d| d == dir) {
        return Err(format!(
            "{} is being transferred to or from the cloud: wait until that is done",
            dir.display()
        ));
    }
    Ok(())
}

/// The folder of library `name` to write into; a delivered library gets its folder now.
pub fn folder_for_writing(symbols_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let dir = library_dir(symbols_dir, name);
    if !dir.exists()
        && let Some(lib) = catalogue::named(name)
    {
        return write(symbols_dir, &lib);
    }
    check_free(&dir)?;
    Ok(dir)
}

fn io(path: &Path, e: std::io::Error) -> String {
    format!("{}: {e}", path.display())
}

/// Read a library folder: its `library.toml` and every `<number>.toml`. A file whose name
/// is not its symbol's number, or a number taken twice, is an error.
pub fn load(dir: &Path) -> Result<SymbolLibrary, String> {
    let name = dir
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .ok_or_else(|| format!("{}: not a symbol library", dir.display()))?;
    let info_path = dir.join(LIBRARY_FILE);
    let info_text = fs::read_to_string(&info_path).map_err(|e| io(&info_path, e))?;
    let info: LibraryInfo =
        toml::from_str(&info_text).map_err(|e| format!("{}: {e}", info_path.display()))?;
    let mut lib = SymbolLibrary {
        name,
        info,
        ..SymbolLibrary::default()
    };
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .map_err(|e| io(dir, e))?
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "toml"))
        .filter(|p| p.file_name().is_some_and(|n| n != LIBRARY_FILE))
        .collect();
    files.sort();
    for path in files {
        let text = fs::read_to_string(&path).map_err(|e| io(&path, e))?;
        let symbol = Symbol::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        if path.file_stem().and_then(|s| s.to_str()) != Some(&symbol.number.to_string()) {
            return Err(format!(
                "{}: holds symbol {}",
                path.display(),
                symbol.number
            ));
        }
        lib.insert(symbol)
            .map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(lib)
}

/// Open a library to edit its symbols: special libraries refuse (DEV-017).
pub fn open_for_editing(symbols_dir: &Path, name: &str) -> Result<SymbolLibrary, String> {
    let lib = load_named(symbols_dir, name)?;
    if lib.info.read_only {
        return Err(SymbolError::ReadOnly(lib.name).to_string());
    }
    check_free(&library_dir(symbols_dir, name))?;
    Ok(lib)
}

pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, text).map_err(|e| io(&tmp, e))?;
    fs::rename(&tmp, path).map_err(|e| io(path, e))
}

/// Write a whole library as folder `symbols_dir/<name>.sschsym`.
pub fn write(symbols_dir: &Path, lib: &SymbolLibrary) -> Result<PathBuf, String> {
    let dir = library_dir(symbols_dir, &lib.name);
    check_free(&dir)?;
    fs::create_dir_all(&dir).map_err(|e| io(&dir, e))?;
    let info = toml::to_string(&lib.info).map_err(|e| e.to_string())?;
    write_atomic(&dir.join(LIBRARY_FILE), &info)?;
    for s in lib.symbols.values() {
        write_atomic(&dir.join(format!("{}.toml", s.number)), &s.to_toml())?;
    }
    Ok(dir)
}

/// Save one symbol into its library folder, touching no other file (DEV-017).
pub fn save_symbol(dir: &Path, symbol: &Symbol) -> Result<(), String> {
    symbol.validate().map_err(|e| e.to_string())?;
    check_free(dir)?;
    let info_path = dir.join(LIBRARY_FILE);
    let info: LibraryInfo =
        toml::from_str(&fs::read_to_string(&info_path).map_err(|e| io(&info_path, e))?)
            .map_err(|e| format!("{}: {e}", info_path.display()))?;
    if info.read_only {
        let name = dir.file_stem().unwrap_or_default().to_string_lossy();
        return Err(SymbolError::ReadOnly(name.into_owned()).to_string());
    }
    write_atomic(
        &dir.join(format!("{}.toml", symbol.number)),
        &symbol.to_toml(),
    )
}

/// A library name: not empty, and nothing that would leave or nest in `symbols_dir`.
fn check_name(name: &str) -> Result<(), String> {
    let bad = name.trim().is_empty()
        || name != name.trim()
        || name.contains(['/', '\\', ':'])
        || name.starts_with('.');
    if bad {
        return Err(format!("\"{name}\" cannot name a symbol library"));
    }
    Ok(())
}

/// Writes new library `lib` into `symbols_dir` (MD-015); refuses a name that exists.
pub fn create(symbols_dir: &Path, lib: &SymbolLibrary) -> Result<PathBuf, String> {
    check_name(&lib.name)?;
    if available(symbols_dir).contains(&lib.name) {
        return Err(format!("A symbol library {} exists already", lib.name));
    }
    write(symbols_dir, lib)
}

/// Replaces the properties of the library in `dir` (MD-016), touching no symbol.
pub fn write_info(dir: &Path, info: &LibraryInfo) -> Result<(), String> {
    check_free(dir)?;
    let text = toml::to_string(info).map_err(|e| e.to_string())?;
    write_atomic(&dir.join(LIBRARY_FILE), &text)
}

/// Writes library `name` as exchange file `file` (MD-016, ADR-0029).
pub fn export_library(symbols_dir: &Path, name: &str, file: &Path) -> Result<(), String> {
    let lib = load_named(symbols_dir, name)?;
    fs::write(file, lib.to_exchange()).map_err(|e| io(file, e))
}

/// Reads exchange file `file` into new library `name` in `symbols_dir` (MD-016).
pub fn import_library(file: &Path, symbols_dir: &Path, name: &str) -> Result<PathBuf, String> {
    let text = fs::read_to_string(file).map_err(|e| io(file, e))?;
    let mut lib =
        SymbolLibrary::from_exchange(&text).map_err(|e| format!("{}: {e}", file.display()))?;
    lib.name = name.to_string();
    create(symbols_dir, &lib)
}

/// The exchange file name of symbol `number` of `library` (ADR-0029).
pub fn symbol_file_name(library: &str, number: u32) -> String {
    format!("{library}_{number}.{LIBRARY_EXTENSION}.toml")
}

/// Writes symbols `numbers` of library `name` into `target`, one exchange file each
/// with all variants (MD-022); the files written.
pub fn export_symbols(
    symbols_dir: &Path,
    name: &str,
    numbers: &[u32],
    target: &Path,
) -> Result<Vec<PathBuf>, String> {
    let lib = load_named(symbols_dir, name)?;
    numbers
        .iter()
        .map(|n| {
            let s = lib
                .symbols
                .get(n)
                .ok_or_else(|| format!("{} has no symbol {n}", lib.name))?;
            let path = target.join(symbol_file_name(&lib.name, *n));
            fs::write(&path, s.to_toml()).map_err(|e| io(&path, e))?;
            Ok(path)
        })
        .collect()
}

/// Reads a symbol exchange file (MD-022).
pub fn read_symbol_file(file: &Path) -> Result<Symbol, String> {
    let text = fs::read_to_string(file).map_err(|e| io(file, e))?;
    Symbol::from_toml(&text).map_err(|e| format!("{}: {e}", file.display()))
}

/// Writes library `source` of `symbols_dir` scaled as new library `target` (MD-016).
pub fn copy_scaled(
    symbols_dir: &Path,
    source: &str,
    target: &str,
    scaling: &Scaling,
    created: i64,
) -> Result<PathBuf, String> {
    let lib = load_named(symbols_dir, source)?;
    let mut scaled = lib.scaled(target, scaling)?;
    scaled.info.created = created;
    create(symbols_dir, &scaled)
}

/// Put the starter libraries of new projects and of the change of standard into `symbols_dir`
/// unless a library of that name is there already (it may have been edited). The other
/// delivered libraries get a folder when something is written into them
/// ([`folder_for_writing`]): together they are thousands of files.
pub fn install_delivered(symbols_dir: &Path) -> Result<(), String> {
    // The NFPA library is the IEC-to-NFPA scheme's target (TRN-036, ADR-0115).
    for lib in [
        seized_core::symbol_starter::library(),
        seized_core::symbol_starter::nfpa_library(),
    ] {
        if !library_dir(symbols_dir, &lib.name).exists() {
            write(symbols_dir, &lib)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_library_being_transferred_is_not_edited() {
        // MD-004: the libraries being transferred are locked meanwhile, the others are not.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        for name in ["Mine", "Other"] {
            create(dir, &SymbolLibrary::new(name, "test")).unwrap();
        }
        let lock = lock([library_dir(dir, "Mine")]);
        assert!(open_for_editing(dir, "Mine").is_err());
        assert!(folder_for_writing(dir, "Mine").is_err());
        assert!(load_named(dir, "Mine").is_ok(), "it can be read");
        assert!(open_for_editing(dir, "Other").is_ok());
        drop(lock);
        assert!(open_for_editing(dir, "Mine").is_ok());
    }

    #[test]
    fn libraries_are_created_exported_imported_and_scaled() {
        // MD-015, MD-016, MD-022: create refuses an existing name; a library round trips
        // through its exchange file under a new name; symbols export one file each and
        // read back; copy-and-scale writes a new library on the target grid.
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        install_delivered(dir).unwrap();
        let mut lib = SymbolLibrary::new("Mine", "test");
        lib.info.creator = "me".into();
        create(dir, &lib).unwrap();
        assert!(create(dir, &lib).is_err(), "exists");
        for bad in ["", "a/b", "..", " x"] {
            assert!(
                create(dir, &SymbolLibrary::new(bad, "")).is_err(),
                "{bad:?}"
            );
        }
        let mine = library_dir(dir, "Mine");
        let mut info = load(&mine).unwrap().info;
        assert_eq!(info.creator, "me");
        info.version = "2".into();
        write_info(&mine, &info).unwrap();
        assert_eq!(load(&mine).unwrap().info.version, "2");
        let iec = library_dir(dir, "IEC_Symbol");
        let file = dir.join("iec.sschsymx");
        export_library(dir, "IEC_Symbol", &file).unwrap();
        import_library(&file, dir, "Copy").unwrap();
        let copy = load(&library_dir(dir, "Copy")).unwrap();
        assert_eq!(copy.symbols, load(&iec).unwrap().symbols);
        assert!(import_library(&file, dir, "Copy").is_err(), "exists");
        let out = tempfile::tempdir().unwrap();
        let files = export_symbols(dir, "IEC_Symbol", &[1, 4], out.path()).unwrap();
        assert_eq!(
            files[0].file_name().unwrap().to_string_lossy(),
            "IEC_Symbol_1.sschsym.toml"
        );
        assert_eq!(read_symbol_file(&files[1]).unwrap(), copy.symbols[&4]);
        let scaling = Scaling {
            grid_mm: 2.0,
            text_factor: 1,
            round_to: None,
        };
        copy_scaled(dir, "IEC_Symbol", "Small", &scaling, 5).unwrap();
        let small = load(&library_dir(dir, "Small")).unwrap();
        assert_eq!((small.info.grid_mm, small.info.created), (2.0, 5));
        assert_eq!(small.symbols.len(), copy.symbols.len());
        assert!(copy_scaled(dir, "IEC_Symbol", "Small", &scaling, 5).is_err());
    }

    #[test]
    fn a_delivered_library_gets_its_folder_when_it_is_written_into() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        let names = available(dir);
        for n in ["IEC_switching", "GB_PLC", "Fluid_Symbol", "PID_Symbol"] {
            assert!(names.iter().any(|x| x == n), "{n}");
        }
        let lib = load_named(dir, "IEC_PLC").unwrap();
        assert!(list(dir).is_empty(), "reading writes nothing");
        assert!(create(dir, &lib).is_err(), "the name is taken");
        let folder = folder_for_writing(dir, "IEC_PLC").unwrap();
        assert_eq!(load(&folder).unwrap(), lib);
        let mut s = lib.symbols.values().next().unwrap().clone();
        s.description = "Mine".into();
        save_symbol(&folder, &s).unwrap();
        let mine = load_named(dir, "IEC_PLC").unwrap();
        assert_eq!(mine.symbols[&s.number].description, "Mine");
        assert_eq!(folder_for_writing(dir, "IEC_PLC").unwrap(), folder);
        assert_eq!(available(dir).len(), names.len());
        assert!(load_named(dir, "Missing").is_err());
    }

    #[test]
    fn libraries_round_trip_through_their_folders() {
        let tmp = tempfile::tempdir().unwrap();
        install_delivered(tmp.path()).unwrap();
        assert_eq!(list(tmp.path()), ["IEC_Symbol", "NFPA_Symbol"]);
        let dir = library_dir(tmp.path(), "IEC_Symbol");
        let lib = load(&dir).unwrap();
        assert_eq!(lib, seized_core::symbol_starter::library());
        // Installing again keeps what is there.
        fs::remove_file(dir.join("36.toml")).unwrap();
        install_delivered(tmp.path()).unwrap();
        assert_eq!(load(&dir).unwrap().symbols.len(), lib.symbols.len() - 1);
    }

    #[test]
    fn saving_a_symbol_writes_only_its_file() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = write(tmp.path(), &seized_core::symbol_starter::library()).unwrap();
        let before = fs::read_to_string(dir.join("1.toml")).unwrap();
        // Another user's change to symbol 1, saved after this one loaded the library.
        let changed = before.replace("description = \"Coil\"", "description = \"Relay\"");
        fs::write(dir.join("1.toml"), &changed).unwrap();
        let mut lib = load(&dir).unwrap();
        let mut s = lib.symbols.remove(&4).unwrap();
        s.description = "Make contact".into();
        save_symbol(&dir, &s).unwrap();
        let after = load(&dir).unwrap();
        assert_eq!(after.symbols[&4].description, "Make contact");
        assert_eq!(after.symbols[&1].description, "Relay");
    }

    #[test]
    fn a_special_library_does_not_open_for_editing() {
        // DEV-017 acceptance: a locked special library shows a message and nothing opens.
        let tmp = tempfile::tempdir().unwrap();
        let mut lib = SymbolLibrary::new("SPECIAL", "Device boxes");
        lib.info.read_only = true;
        let dir = write(tmp.path(), &lib).unwrap();
        let err = open_for_editing(tmp.path(), "SPECIAL").unwrap_err();
        assert!(err.contains("special library"), "{err}");
        assert!(load(&dir).is_ok(), "it still loads into projects");
        let s = seized_core::symbol_starter::library().symbols[&1].clone();
        assert!(save_symbol(&dir, &s).is_err());
    }

    #[test]
    fn a_file_must_hold_its_own_number() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = write(tmp.path(), &seized_core::symbol_starter::library()).unwrap();
        fs::copy(dir.join("1.toml"), dir.join("100.toml")).unwrap();
        let err = load(&dir).unwrap_err();
        assert!(err.contains("holds symbol 1"), "{err}");
    }
}
