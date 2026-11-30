//! Private scratch space for a download or rebuild. Stage next to a destination
//! when the result needs to be renamed into place on the same filesystem.

use std::ffi::{CString, OsString};
use std::fs;
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use lxask_core::Error;

pub(crate) struct StagingDir(PathBuf);

impl StagingDir {
    pub(crate) fn new(parent: &Path) -> io::Result<Self> {
        let template = parent.join(".lxask-stage.XXXXXX");
        let mut buf = CString::new(template.as_os_str().as_bytes())?.into_bytes_with_nul();
        // SAFETY: mkdtemp replaces the final six Xs in this writable, NUL-terminated
        // template and atomically creates a directory accessible only to this user.
        if unsafe { libc::mkdtemp(buf.as_mut_ptr().cast()) }.is_null() {
            return Err(io::Error::last_os_error());
        }
        buf.pop(); // trailing NUL
        Ok(Self(OsString::from_vec(buf).into()))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for StagingDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Publish only a complete file. Concurrent readers see the old or the new
/// contents; errors leave the destination alone and clean up partial output.
pub(crate) fn replace_file<T>(dest: &Path, write: impl FnOnce(&Path) -> Result<T, Error>) -> Result<T, Error> {
    let parent = dest.parent().ok_or("destination must name a file")?;
    fs::create_dir_all(parent)?;
    let stage = StagingDir::new(parent)?;
    let tmp = stage.path().join("new");
    let result = write(&tmp)?;
    fs::rename(tmp, dest)?;
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn staging_directories_are_private_independent_and_cleaned_up() {
        let root = StagingDir::new(&std::env::temp_dir()).unwrap();
        let a = StagingDir::new(root.path()).unwrap();
        let b = StagingDir::new(root.path()).unwrap();
        assert_ne!(a.path(), b.path());
        assert_eq!(fs::metadata(a.path()).unwrap().permissions().mode() & 0o077, 0);
        fs::write(a.path().join("partial"), b"unfinished").unwrap();
        let path = a.path().to_owned();
        drop(a);
        assert!(!path.exists());
        assert!(b.path().is_dir());
    }

    #[test]
    fn failed_write_preserves_the_previous_file() {
        let root = StagingDir::new(&std::env::temp_dir()).unwrap();
        let dest = root.path().join("index");
        fs::write(&dest, b"working").unwrap();
        let failed: Result<(), Error> = replace_file(&dest, |tmp| {
            fs::write(tmp, b"partial")?;
            Err("interrupted".into())
        });
        assert!(failed.is_err());
        assert_eq!(fs::read(&dest).unwrap(), b"working");
        assert_eq!(fs::read_dir(root.path()).unwrap().count(), 1);
        replace_file(&dest, |tmp| {
            fs::write(tmp, b"complete")?;
            assert_eq!(fs::read(&dest)?, b"working");
            Ok(())
        }).unwrap();
        assert_eq!(fs::read(&dest).unwrap(), b"complete");
    }
}
