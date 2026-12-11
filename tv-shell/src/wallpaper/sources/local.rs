//! A directory of images in file name order; `<image>.json` next to an image
//! may set `title`, `author` and `licence` (else the title is the file name).

use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::wallpaper::Picture;
use crate::wallpaper::cache::SUFFIXES;
use crate::wallpaper::source::{Context, Source};

pub struct LocalSource {
    directory: PathBuf,
}

impl LocalSource {
    pub fn new(directory: PathBuf) -> Self {
        Self { directory }
    }
}

fn picture(image: &Path) -> Picture {
    let mut raw = Map::new();
    let title = image
        .file_stem()
        .map(|s| s.to_string_lossy().replace('_', " "))
        .unwrap_or_default();
    raw.insert("title".into(), Value::String(title));
    let sidecar = image.with_extension("json");
    if let Ok(text) = fs::read_to_string(&sidecar) {
        match serde_json::from_str::<Map<String, Value>>(&text) {
            Ok(fields) => raw.extend(fields.into_iter().filter(|(_, v)| v.is_string())),
            Err(e) => eprintln!("wallpaper: ignoring {}: {e}", sidecar.display()),
        }
    }
    let location = image.to_string_lossy().into_owned();
    raw.insert("key".into(), Value::String(format!("local:{location}")));
    raw.insert("location".into(), Value::String(location));
    serde_json::from_value(Value::Object(raw)).unwrap_or_default()
}

fn is_image(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| SUFFIXES.contains(&e.to_ascii_lowercase().as_str()))
}

impl Source for LocalSource {
    fn name(&self) -> String {
        format!("local:{}", self.directory.display())
    }

    fn list(&self, _: &Context) -> Result<Vec<Picture>, String> {
        let entries = fs::read_dir(&self.directory)
            .map_err(|e| format!("{}: {e}", self.directory.display()))?;
        let mut images: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| is_image(p) && p.is_file())
            .collect();
        images.sort();
        Ok(images.iter().map(|image| picture(image)).collect())
    }

    fn fetch(&self, picture: &Picture, _: &Context) -> Result<PathBuf, String> {
        Ok(PathBuf::from(&picture.location))
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use chrono::NaiveDate;

    use super::*;
    use crate::wallpaper::cache::Cache;
    use crate::wallpaper::http::Http;

    struct NoHttp;

    impl Http for NoHttp {
        fn get(&self, _: &str) -> Result<Vec<u8>, String> {
            Err("offline".into())
        }
        fn download(&self, _: &str, _: &Path) -> Result<(), String> {
            Err("offline".into())
        }
    }

    fn context(dir: &Path) -> Context {
        Context {
            screen_width: 1920,
            cache: Cache {
                root: dir.join("cache"),
                max_bytes: 1,
            },
            http: Arc::new(NoHttp),
            today: NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
        }
    }

    #[test]
    fn lists_images_in_name_order_with_sidecars() {
        let dir = tempfile::tempdir().unwrap();
        for name in ["2-b.JPG", "1-a_lake.png", "notes.txt", "3-c.webp"] {
            fs::write(dir.path().join(name), b"x").unwrap();
        }
        fs::write(
            dir.path().join("2-b.json"),
            r#"{"title": "Bled", "author": "P", "licence": "CC BY-SA 4.0", "n": 1}"#,
        )
        .unwrap();
        fs::write(dir.path().join("3-c.json"), "{broken").unwrap();
        let source = LocalSource::new(dir.path().to_owned());
        let pictures = source.list(&context(dir.path())).unwrap();
        let titles: Vec<&str> = pictures.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(titles, ["1-a lake", "Bled", "3-c"]);
        assert_eq!(pictures[1].attribution(), "Bled · P · CC BY-SA 4.0");
        assert_eq!(
            pictures[0].key,
            format!("local:{}", dir.path().join("1-a_lake.png").display())
        );
        let file = source.fetch(&pictures[0], &context(dir.path())).unwrap();
        assert_eq!(file, dir.path().join("1-a_lake.png"));
    }

    #[test]
    fn a_missing_directory_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let source = LocalSource::new(dir.path().join("gone"));
        assert!(source.list(&context(dir.path())).is_err());
    }
}
