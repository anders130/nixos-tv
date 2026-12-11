//! Downloaded pictures on disk (`$XDG_CACHE_HOME/tv-launcher/wallpapers`):
//! one image plus a `.json` with its [`Picture`] per entry, least recently
//! used evicted beyond the size cap. Also the offline fallback.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use super::Picture;

const META: &str = "json";
const PARTIAL: &str = ".part";
/// A `.part` file this old is a download that died with the daemon.
const STALE: Duration = Duration::from_secs(600);
pub const SUFFIXES: [&str; 4] = ["jpg", "jpeg", "png", "webp"];

pub fn default_root() -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME").map_or_else(
        || PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".cache"),
        PathBuf::from,
    );
    base.join("tv-launcher").join("wallpapers")
}

/// FNV-1a: stable across Rust releases, so cache names survive upgrades.
fn stem(key: &str) -> String {
    let hash = key.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}")
}

fn suffix(location: &str) -> &'static str {
    let path = location.split('?').next().unwrap_or_default();
    let ext = Path::new(path)
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .unwrap_or_default();
    SUFFIXES.into_iter().find(|s| *s == ext).unwrap_or("img")
}

fn is_image(path: &Path) -> bool {
    path.is_file()
        && path.extension().is_some_and(|e| e != META)
        && !path.to_string_lossy().ends_with(PARTIAL)
}

#[derive(Clone, Debug)]
pub struct Cache {
    pub root: PathBuf,
    pub max_bytes: u64,
}

impl Cache {
    pub fn path(&self, picture: &Picture) -> PathBuf {
        self.root.join(format!(
            "{}.{}",
            stem(&picture.key),
            suffix(&picture.location)
        ))
    }

    /// The cached file, marked as used.
    pub fn get(&self, picture: &Picture) -> Option<PathBuf> {
        let path = self.path(picture);
        if !path.is_file() {
            return None;
        }
        if let Ok(file) = fs::File::options().append(true).open(&path) {
            let _ = file.set_modified(SystemTime::now());
        }
        Some(path)
    }

    /// Stores what `write` puts into the given temporary file.
    pub fn store(
        &self,
        picture: &Picture,
        write: impl FnOnce(&Path) -> Result<(), String>,
    ) -> Result<PathBuf, String> {
        fs::create_dir_all(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        let path = self.path(picture);
        let partial = PathBuf::from(format!("{}{PARTIAL}", path.display()));
        let result = write(&partial).and_then(|()| {
            let meta = serde_json::to_string(picture).map_err(|e| e.to_string())?;
            fs::write(path.with_extension(META), meta).map_err(|e| e.to_string())?;
            fs::rename(&partial, &path).map_err(|e| e.to_string())
        });
        if result.is_err() {
            let _ = fs::remove_file(&partial);
            if !path.is_file() {
                let _ = fs::remove_file(path.with_extension(META));
            }
        }
        result?;
        self.prune(Some(&path));
        Ok(path)
    }

    fn images(&self) -> Vec<PathBuf> {
        fs::read_dir(&self.root)
            .map(|dir| {
                dir.flatten()
                    .map(|e| e.path())
                    .filter(|p| is_image(p))
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Every cached picture with its file, in name order.
    pub fn entries(&self) -> Vec<(Picture, PathBuf)> {
        let mut images = self.images();
        images.sort();
        images
            .into_iter()
            .filter_map(|image| {
                let meta = fs::read_to_string(image.with_extension(META)).ok()?;
                Some((serde_json::from_str(&meta).ok()?, image))
            })
            .collect()
    }

    /// Deletes downloads left half-done for longer than [`STALE`]; the size of
    /// the others (still being written).
    fn sweep_partials(&self) -> u64 {
        let Ok(dir) = fs::read_dir(&self.root) else {
            return 0;
        };
        let mut pending = 0;
        for path in dir.flatten().map(|e| e.path()) {
            if !path.to_string_lossy().ends_with(PARTIAL) {
                continue;
            }
            let Ok(meta) = fs::metadata(&path) else {
                continue;
            };
            let age = meta
                .modified()
                .ok()
                .and_then(|m| m.elapsed().ok())
                .unwrap_or_default();
            if age >= STALE {
                eprintln!(
                    "wallpaper cache: removing the stale download {}",
                    path.display()
                );
                let _ = fs::remove_file(&path);
            } else {
                pending += meta.len();
            }
        }
        pending
    }

    /// Removes the least recently used images beyond the cap (never `keep`);
    /// downloads in progress count towards it.
    pub fn prune(&self, keep: Option<&Path>) {
        let pending = self.sweep_partials();
        let mut images: Vec<(bool, SystemTime, u64, PathBuf)> = self
            .images()
            .into_iter()
            .filter_map(|p| {
                let meta = fs::metadata(&p).ok()?;
                Some((
                    Some(p.as_path()) == keep,
                    meta.modified().ok()?,
                    meta.len(),
                    p,
                ))
            })
            .collect();
        images.sort_by_key(|image| std::cmp::Reverse((image.0, image.1)));
        let mut kept = pending;
        for (is_kept, _, size, image) in images {
            if is_kept || kept + size <= self.max_bytes {
                kept += size;
                continue;
            }
            eprintln!("wallpaper cache: evicting {}", image.display());
            let _ = fs::remove_file(&image);
            let _ = fs::remove_file(image.with_extension(META));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    fn picture(key: &str) -> Picture {
        Picture {
            key: key.into(),
            location: format!("https://example.org/{key}.JPG?utm=x"),
            title: key.to_uppercase(),
            ..Picture::default()
        }
    }

    fn put(cache: &Cache, key: &str, bytes: usize) -> PathBuf {
        cache
            .store(&picture(key), |p| {
                fs::write(p, vec![0u8; bytes]).map_err(|e| e.to_string())
            })
            .unwrap()
    }

    #[test]
    fn stores_reads_back_and_lists() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache {
            root: dir.path().join("w"),
            max_bytes: 1000,
        };
        assert!(cache.get(&picture("a")).is_none());
        let path = put(&cache, "a", 10);
        assert_eq!(path.extension().unwrap(), "jpg");
        assert_eq!(cache.get(&picture("a")), Some(path.clone()));
        assert_eq!(cache.entries(), [(picture("a"), path)]);
    }

    #[test]
    fn evicts_least_recently_used_beyond_the_cap() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache {
            root: dir.path().to_owned(),
            max_bytes: 250,
        };
        put(&cache, "old", 100);
        std::thread::sleep(Duration::from_millis(20));
        put(&cache, "used", 100);
        std::thread::sleep(Duration::from_millis(20));
        cache.get(&picture("old"));
        std::thread::sleep(Duration::from_millis(20));
        put(&cache, "new", 100);
        let keys: Vec<String> = cache.entries().into_iter().map(|(p, _)| p.key).collect();
        assert!(
            keys.contains(&"old".into()) && keys.contains(&"new".into()),
            "{keys:?}"
        );
        assert!(!keys.contains(&"used".into()), "{keys:?}");
    }

    #[test]
    fn a_picture_larger_than_the_cap_is_still_kept() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache {
            root: dir.path().to_owned(),
            max_bytes: 10,
        };
        let path = put(&cache, "big", 100);
        assert!(path.is_file());
    }

    #[test]
    fn a_failed_download_leaves_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache {
            root: dir.path().to_owned(),
            max_bytes: 1000,
        };
        let result = cache.store(&picture("x"), |p| {
            fs::write(p, b"half").unwrap();
            Err("offline".into())
        });
        assert!(result.is_err());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }

    #[test]
    fn a_failed_rename_leaves_no_orphan_metadata() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache {
            root: dir.path().to_owned(),
            max_bytes: 1000,
        };
        fs::create_dir(cache.path(&picture("x"))).unwrap();
        let result = cache.store(&picture("x"), |p| {
            fs::write(p, b"jpg").map_err(|e| e.to_string())
        });
        assert!(result.is_err());
        let left: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        assert_eq!(
            left,
            [cache.path(&picture("x"))],
            "only the blocking directory"
        );
    }

    #[test]
    fn stale_downloads_are_swept_and_fresh_ones_count() {
        let dir = tempfile::tempdir().unwrap();
        let cache = Cache {
            root: dir.path().to_owned(),
            max_bytes: 150,
        };
        let stale = dir.path().join("dead.jpg.part");
        fs::write(&stale, vec![0u8; 500]).unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        fs::File::options()
            .append(true)
            .open(&stale)
            .unwrap()
            .set_modified(old)
            .unwrap();
        let fresh = dir.path().join("busy.jpg.part");
        fs::write(&fresh, vec![0u8; 100]).unwrap();
        put(&cache, "a", 40);
        std::thread::sleep(Duration::from_millis(20));
        put(&cache, "b", 40);
        assert!(!stale.exists());
        assert!(fresh.exists());
        let keys: Vec<String> = cache.entries().into_iter().map(|(p, _)| p.key).collect();
        assert_eq!(keys, ["b"], "100 in progress + 40 + 40 is over 150");
    }

    #[test]
    fn names_are_stable() {
        assert_eq!(stem("wikimedia:File:X.jpg"), stem("wikimedia:File:X.jpg"));
        assert_ne!(stem("a"), stem("b"));
        assert_eq!(suffix("https://x/y.webp?z"), "webp");
        assert_eq!(suffix("https://x/y"), "img");
    }
}
