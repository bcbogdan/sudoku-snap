use std::{
    ffi::OsString,
    fs::{self, File, TryLockError},
    io::{self, BufWriter, Write},
    path::{Path, PathBuf},
};

use super::{BackupFailure, Result};

/// A file that gets its real name only once it is complete and on the disk. Until then, an
/// older backup under that name stays as it is.
pub struct PartialFile {
    output: BufWriter<File>,
    path: PathBuf,
    destination: PathBuf,
    written: u64,
    finished: bool,
}

impl PartialFile {
    /// The unfinished name is always the same, so the next backup replaces what a killed one
    /// left behind. The lock keeps two running ones apart.
    pub fn create(destination: &Path) -> Result<Self> {
        let name = destination
            .file_name()
            .ok_or_else(|| BackupFailure::Write(io::Error::from(io::ErrorKind::InvalidFilename)))?;
        let mut hidden = OsString::from(".");
        hidden.push(name);
        hidden.push(".part");
        let path = destination.with_file_name(hidden);
        let file = File::options()
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(BackupFailure::Write)?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => return Err(BackupFailure::InUse),
            // Some network folders have no locks. A backup without one is better than none.
            Err(TryLockError::Error(_)) => {}
        }
        file.set_len(0).map_err(BackupFailure::Write)?;
        Ok(Self {
            output: BufWriter::with_capacity(256 * 1024, file),
            path,
            destination: destination.into(),
            written: 0,
            finished: false,
        })
    }

    pub fn append(&mut self, bytes: &[u8]) -> Result<()> {
        self.output.write_all(bytes).map_err(BackupFailure::Write)?;
        self.written += bytes.len() as u64;
        Ok(())
    }

    /// Returns the size of the file.
    pub fn finish(mut self) -> Result<u64> {
        self.publish().map_err(BackupFailure::Write)?;
        self.finished = true;
        Ok(self.written)
    }

    fn publish(&mut self) -> io::Result<()> {
        self.output.flush()?;
        self.output.get_ref().sync_all()?;
        fs::rename(&self.path, &self.destination)?;
        // Without this a power cut could undo the rename. The file itself is safe either way,
        // so a file system that cannot do it is no reason to report a failure.
        if let Some(folder) = self.destination.parent()
            && let Ok(folder) = File::open(folder)
        {
            let _ = folder.sync_all();
        }
        Ok(())
    }
}

impl Drop for PartialFile {
    fn drop(&mut self) {
        if !self.finished {
            let _ = fs::remove_file(&self.path);
        }
    }
}
