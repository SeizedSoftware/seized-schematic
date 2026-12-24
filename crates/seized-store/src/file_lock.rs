//! Locks on files that tell sessions of each other: open projects, libraries, running programs.

use std::fs::{File, TryLockError};

/// An operating-system lock on a file, held until this is dropped or the process ends.
///
/// It is given back explicitly. Closing the file is not enough on Unix: the lock belongs to the
/// open file, and a program started at that moment (a printer query, a browser) has a copy of it
/// until it runs, so the file would look held for up to some milliseconds after it was closed.
#[derive(Debug)]
pub struct FileLock(File);

impl FileLock {
    /// Holds `file` alone; refused at once while anyone else holds it.
    pub fn exclusive(file: File) -> Result<Self, TryLockError> {
        file.try_lock()?;
        Ok(Self(file))
    }

    /// Holds `file` together with others who share it; refused at once while someone holds it
    /// alone.
    pub fn shared(file: File) -> Result<Self, TryLockError> {
        file.try_lock_shared()?;
        Ok(Self(file))
    }
}

impl Drop for FileLock {
    fn drop(&mut self) {
        // Closing gives it back as well, only later.
        let _ = self.0.unlock();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_lock_is_free_while_a_copy_of_the_file_is_open() {
        let tmp = tempfile::tempdir().unwrap();
        let open = || File::create(tmp.path().join("lock")).unwrap();
        let file = open();
        // What a program being started has of it.
        let copy = file.try_clone().unwrap();
        let held = FileLock::exclusive(file).unwrap();
        assert!(FileLock::exclusive(open()).is_err());
        assert!(FileLock::shared(open()).is_err());
        drop(held);
        let first = FileLock::shared(open()).unwrap();
        assert!(FileLock::shared(open()).is_ok());
        assert!(FileLock::exclusive(open()).is_err());
        drop((first, copy));
    }
}
