//! Live reload: the config file's identity (the resolved path, so a switch to
//! a new generation's `/etc/static` counts, plus mtime and size) is compared
//! every tick.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub type Stamp = Option<(PathBuf, SystemTime, u64)>;

pub fn stamp(path: &Path) -> Stamp {
    let real = std::fs::canonicalize(path).ok()?;
    let meta = std::fs::metadata(&real).ok()?;
    Some((real, meta.modified().ok()?, meta.len()))
}

pub struct Watch {
    path: PathBuf,
    seen: Stamp,
}

impl Watch {
    pub fn new(path: PathBuf) -> Self {
        let seen = stamp(&path);
        Self { path, seen }
    }

    /// True once per change.
    pub fn changed(&mut self) -> bool {
        let now = stamp(&self.path);
        if now == self.seen {
            return false;
        }
        self.seen = now;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sees_a_rewrite_a_relink_and_a_removal_once_each() {
        let dir = tempfile::tempdir().unwrap();
        let first = dir.path().join("first.json");
        let second = dir.path().join("second.json");
        let link = dir.path().join("launcher.json");
        std::fs::write(&first, "{}").unwrap();
        std::fs::write(&second, "{}").unwrap();
        std::os::unix::fs::symlink(&first, &link).unwrap();
        let mut watch = Watch::new(link.clone());
        assert!(!watch.changed());
        std::fs::write(&first, "{\"a\":1}").unwrap();
        assert!(watch.changed());
        assert!(!watch.changed());
        std::fs::remove_file(&link).unwrap();
        std::os::unix::fs::symlink(&second, &link).unwrap();
        assert!(watch.changed());
        std::fs::remove_file(&link).unwrap();
        assert!(watch.changed());
        assert!(!watch.changed());
    }
}
