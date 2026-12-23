//! The master data pool on disk (T5.33, ADR-0085; spec MD-001, MD-009, PRJ-039): the user's
//! symbol libraries, forms and plot frames read as master data items dated by their files,
//! and items written back with the date they carry, so that a copy taken over either way
//! compares as identical and its age survives.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use seized_core::master_data::{Category, Data, Item, same};

use crate::{forms_store, plot_frames_store, symbol_store};

/// The pool folders of the categories.
#[derive(Debug, Clone, PartialEq)]
pub struct Folders {
    pub symbols: PathBuf,
    pub forms: PathBuf,
    pub plot_frames: PathBuf,
}

/// A file's modification date, seconds since 1970.
fn mtime(path: &Path) -> Option<i64> {
    let t = fs::metadata(path).ok()?.modified().ok()?;
    t.duration_since(UNIX_EPOCH)
        .ok()
        .map(|d| d.as_secs() as i64)
}

/// A library's date: its newest file.
fn library_mtime(dir: &Path) -> Option<i64> {
    fs::read_dir(dir)
        .ok()?
        .flatten()
        .filter_map(|e| mtime(&e.path()))
        .max()
}

fn set_mtime(path: &Path, secs: i64) -> Result<(), String> {
    let t = UNIX_EPOCH + Duration::from_secs(secs.max(0) as u64);
    fs::File::options()
        .write(true)
        .open(path)
        .and_then(|f| f.set_modified(t))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// The form or plot frame of file `path`, from any folder, dated as the file (MD-025:
/// files dropped onto the project); none for a file of another kind.
pub fn read_file(path: &Path) -> Result<Option<Item>, String> {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    let text = || fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()));
    let err = |e: String| format!("{}: {e}", path.display());
    let data = if ext == seized_core::form::EXTENSION {
        Data::Form(Box::new(
            seized_core::form::Form::from_toml(&text()?).map_err(err)?,
        ))
    } else if ext == seized_core::plot_frame::EXTENSION {
        Data::PlotFrame(Box::new(
            seized_core::plot_frame::PlotFrame::from_toml(&text()?).map_err(err)?,
        ))
    } else {
        return Ok(None);
    };
    Ok(Some(Item {
        data,
        modified: mtime(path),
    }))
}

impl Folders {
    /// The names of the category's items in the pool.
    pub fn names(&self, c: Category) -> Vec<String> {
        match c {
            Category::SymbolLibrary => symbol_store::list(&self.symbols),
            Category::Form => forms_store::list(&self.forms),
            Category::PlotFrame => plot_frames_store::list(&self.plot_frames),
        }
    }

    /// Pool item `name` of category `c`, its name compared case-insensitively (MD-002).
    pub fn load(&self, c: Category, name: &str) -> Result<Option<Item>, String> {
        let Some(name) = self.names(c).into_iter().find(|n| same(n, name)) else {
            // A delivered library is of the pool before it has a folder (ADR-0232).
            let delivered = (c == Category::SymbolLibrary)
                .then(|| seized_core::symbol_starter::catalogue::named(name))
                .flatten();
            return Ok(delivered.map(|lib| Item {
                data: Data::Library(lib),
                modified: Some(seized_core::master_data::SHIPPED_DATE),
            }));
        };
        let item = match c {
            Category::SymbolLibrary => {
                let dir = symbol_store::library_dir(&self.symbols, &name);
                Item {
                    data: Data::Library(symbol_store::load(&dir)?),
                    modified: library_mtime(&dir),
                }
            }
            Category::Form => Item {
                data: Data::Form(Box::new(forms_store::load(&self.forms, &name)?)),
                modified: mtime(&forms_store::file(&self.forms, &name)),
            },
            Category::PlotFrame => Item {
                data: Data::PlotFrame(Box::new(plot_frames_store::load(&self.plot_frames, &name)?)),
                modified: mtime(&plot_frames_store::file(&self.plot_frames, &name)),
            },
        };
        Ok(Some(item))
    }

    /// Every pool item; the ones that cannot be read are named in the errors.
    pub fn items(&self) -> (Vec<Item>, Vec<String>) {
        let mut items = Vec::new();
        let mut errors = Vec::new();
        for c in Category::ALL {
            for n in self.names(c) {
                match self.load(c, &n) {
                    Ok(Some(i)) => items.push(i),
                    Ok(None) => {}
                    Err(e) => errors.push(e),
                }
            }
        }
        (items, errors)
    }

    /// Writes `item` into the pool (PRJ-039: adopting a project item into the system master
    /// data), over the file of its name in any case, dated as the item.
    pub fn write(&self, item: &Item) -> Result<(), String> {
        let c = item.data.category();
        // The pool's spelling of the name stays.
        let name = self
            .names(c)
            .into_iter()
            .find(|n| same(n, item.data.name()))
            .unwrap_or_else(|| item.data.name().to_string());
        let written: Vec<PathBuf> = match &item.data {
            Data::Library(lib) => {
                let dir = symbol_store::library_dir(&self.symbols, &name);
                // The pool library's own description and version stay.
                let mut lib = lib.clone();
                lib.name = name.clone();
                if let Ok(existing) = symbol_store::load(&dir) {
                    lib.info = existing.info;
                }
                symbol_store::write(&self.symbols, &lib)?;
                fs::read_dir(&dir)
                    .map_err(|e| format!("{}: {e}", dir.display()))?
                    .flatten()
                    .map(|e| e.path())
                    .collect()
            }
            Data::Form(f) => {
                let mut f = f.clone();
                f.name = name;
                vec![forms_store::save(&self.forms, &f)?]
            }
            Data::PlotFrame(f) => {
                let mut f = f.clone();
                f.name = name;
                vec![plot_frames_store::save(&self.plot_frames, &f)?]
            }
        };
        if let Some(t) = item.modified {
            for p in written.iter().filter(|p| p.is_file()) {
                set_mtime(p, t)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use seized_core::form::Form;

    #[test]
    fn pool_items_are_dated_by_their_files_and_written_with_their_date() {
        let tmp = tempfile::tempdir().unwrap();
        let f = Folders {
            symbols: tmp.path().join("symbols"),
            forms: tmp.path().join("forms"),
            plot_frames: tmp.path().join("frames"),
        };
        assert!(f.items().0.is_empty());
        let item = Item {
            data: Data::Form(Box::new(Form::new("Parts", "parts_list"))),
            modified: Some(1_000_000),
        };
        f.write(&item).unwrap();
        let back = f.load(Category::Form, "PARTS").unwrap().unwrap();
        assert_eq!(back.modified, Some(1_000_000));
        assert_eq!(back.data, item.data);
        // Written again under another case: the file keeps its name.
        let mut other = item.clone();
        if let Data::Form(x) = &mut other.data {
            x.name = "PARTS".into();
        }
        f.write(&other).unwrap();
        assert_eq!(f.names(Category::Form), ["Parts"]);
        // A library with its symbols.
        let lib = seized_core::symbol::SymbolLibrary::new("Lib", "");
        f.write(&Item {
            data: Data::Library(lib),
            modified: Some(2_000_000),
        })
        .unwrap();
        let (items, errors) = f.items();
        assert!(errors.is_empty(), "{errors:?}");
        assert_eq!(items.len(), 2);
        assert_eq!(
            f.load(Category::SymbolLibrary, "lib")
                .unwrap()
                .unwrap()
                .modified,
            Some(2_000_000)
        );
    }
}
