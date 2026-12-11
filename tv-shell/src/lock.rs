//! The launch lock (`$XDG_RUNTIME_DIR/tv-launch.lock`, flock): one launch at a
//! time, also against anything else on the system that takes it.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(100);

/// The lock, held until the returned file is dropped; `Ok(None)` when it
/// stayed taken for `limit`.
pub fn acquire(path: &Path, limit: Duration) -> std::io::Result<Option<File>> {
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)?;
    let start = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(Some(file)),
            Err(TryLockError::WouldBlock) if start.elapsed() >= limit => return Ok(None),
            Err(TryLockError::WouldBlock) => thread::sleep(POLL),
            Err(TryLockError::Error(e)) => return Err(e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_holder_at_a_time() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("lock");
        let held = acquire(&path, Duration::ZERO).unwrap().expect("free");
        assert!(
            acquire(&path, Duration::from_millis(250))
                .unwrap()
                .is_none()
        );
        drop(held);
        assert!(acquire(&path, Duration::ZERO).unwrap().is_some());
    }
}
