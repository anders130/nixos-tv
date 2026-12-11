//! The rotation, on its own thread: every `interval` the next picture is
//! picked from all sources together, fetched (network and disk work never
//! reach the shell's thread) and announced. A failing source falls back to
//! the cache, then to the picture already shown, then to none.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use chrono::Local;

use super::Picture;
use super::album::{Album, LIST_TTL};
use super::cache::{Cache, default_root};
use super::http::{Curl, Http};
use super::rng::Rng;
use super::selector::Selector;
use super::settings::Settings;
use super::source::{Context, create};
use crate::hub::Hub;
use crate::protocol::Wallpaper;

const IDLE: Duration = Duration::from_secs(3600);

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub picture: Picture,
    pub path: PathBuf,
}

/// A cached picture other than `current` (or `current` itself when it is
/// the only one).
pub fn cached(cache: &Cache, current: Option<&str>, rng: &mut Rng) -> Option<Shown> {
    let entries = cache.entries();
    let others: Vec<_> = entries
        .iter()
        .filter(|(p, _)| Some(p.key.as_str()) != current)
        .collect();
    let pool = if others.is_empty() {
        entries.iter().collect()
    } else {
        others
    };
    let (picture, path) = pool.get(rng.below(pool.len().max(1)))?;
    Some(Shown {
        picture: picture.clone(),
        path: path.clone(),
    })
}

/// The next picture: from the sources, else from the cache.
pub fn next(
    albums: &mut [Album],
    selector: &mut Selector,
    context: &Context,
    rng: &mut Rng,
) -> Option<Shown> {
    let mut pool: Vec<(usize, Picture)> = Vec::new();
    for (index, album) in albums.iter_mut().enumerate() {
        match album.pictures(context) {
            Ok(pictures) => pool.extend(pictures.iter().cloned().map(|p| (index, p))),
            Err(e) => eprintln!("wallpaper: source unreachable ({e})"),
        }
    }
    let pictures: Vec<Picture> = pool.iter().map(|(_, p)| p.clone()).collect();
    if let Some(picture) = selector.pick(&pictures, context.today) {
        let (index, _) = pool.iter().find(|(_, p)| p.key == picture.key)?;
        match albums[*index].source.fetch(picture, context) {
            Ok(path) => {
                return Some(Shown {
                    picture: picture.clone(),
                    path,
                });
            }
            Err(e) => eprintln!(
                "wallpaper: fetching {} failed ({e}), falling back to the cache",
                picture.key
            ),
        }
    } else if !albums.is_empty() {
        eprintln!("wallpaper: no pictures from the sources, falling back to the cache");
    }
    cached(&context.cache, selector.current.as_deref(), rng)
}

/// At most this many pictures go to the screensaver.
const MAX_SLIDES: usize = 100;

fn wallpaper(picture: &Picture, path: &std::path::Path, attribution: bool) -> Wallpaper {
    Wallpaper {
        path: path.to_string_lossy().into_owned(),
        key: picture.key.clone(),
        attribution: if attribution {
            picture.attribution()
        } else {
            String::new()
        },
    }
}

/// What the screensaver may show: the sources' local pictures, then every
/// cached one (the rotation never downloads for the screensaver).
pub fn slides(albums: &[Album], cache: &Cache, attribution: bool) -> Vec<Wallpaper> {
    let mut all: Vec<Wallpaper> = albums
        .iter()
        .flat_map(Album::known)
        .filter(|p| std::path::Path::new(&p.location).is_file())
        .map(|p| wallpaper(p, std::path::Path::new(&p.location), attribution))
        .collect();
    for (picture, path) in cache.entries() {
        if all.len() >= MAX_SLIDES {
            break;
        }
        if !all.iter().any(|w| w.key == picture.key) {
            all.push(wallpaper(&picture, &path, attribution));
        }
    }
    all.truncate(MAX_SLIDES);
    all
}

/// The rotation for one set of settings.
struct Rotation {
    settings: Settings,
    albums: Vec<Album>,
    selector: Selector,
    context: Context,
}

impl Rotation {
    fn new(settings: Settings, shown: Option<&str>, screen_width: u32) -> Self {
        let mut selector = Selector::new(settings.mode, Rng::from_time());
        selector.current = shown.map(str::to_owned);
        let http: Arc<dyn Http> = Arc::new(Curl {
            user_agent: settings.user_agent.clone(),
        });
        Self {
            albums: settings
                .sources
                .iter()
                .map(|spec| Album::new(create(spec), LIST_TTL))
                .collect(),
            selector,
            context: Context {
                screen_width,
                cache: Cache {
                    root: default_root(),
                    max_bytes: settings.cache_bytes,
                },
                http,
                today: Local::now().date_naive(),
            },
            settings,
        }
    }
}

fn settings(hub: &Hub) -> Option<Settings> {
    match Settings::parse(&hub.config().wallpaper) {
        Ok((settings, warnings)) => {
            for warning in warnings {
                eprintln!("wallpaper: skipped {warning}");
            }
            Some(settings)
        }
        Err(e) => {
            eprintln!("wallpaper: {e}; no wallpaper");
            None
        }
    }
}

pub fn run(hub: &Hub) -> ! {
    let mut rng = Rng::from_time();
    let mut rotation: Option<Rotation> = None;
    let mut shown: Option<Shown> = None;
    let mut due = Instant::now();
    loop {
        let wanted = settings(hub).filter(|s| s.enable);
        let same_pictures = rotation
            .as_ref()
            .map(|r| (&r.settings.sources, r.settings.mode))
            == wanted.as_ref().map(|s| (&s.sources, s.mode));
        if rotation.as_ref().map(|r| &r.settings) != wanted.as_ref() {
            if let Some(s) = &wanted {
                eprintln!(
                    "wallpaper: settings mode {:?}, every {} s, {} sources",
                    s.mode,
                    s.interval.as_secs(),
                    s.sources.len()
                );
            }
            let key = shown.as_ref().map(|s| s.picture.key.clone());
            rotation = wanted.map(|s| Rotation::new(s, key.as_deref(), hub.screen_width()));
            if !same_pictures || shown.is_none() {
                due = Instant::now();
            }
        }
        let Some(current) = rotation.as_mut() else {
            shown = None;
            hub.set_wallpaper(None);
            hub.set_slides(Vec::new());
            hub.wait_config(IDLE);
            continue;
        };
        if Instant::now() >= due {
            current.context.today = Local::now().date_naive();
            current.context.screen_width = hub.screen_width();
            let next = next(
                &mut current.albums,
                &mut current.selector,
                &current.context,
                &mut rng,
            );
            if let Some(next) =
                next.filter(|n| shown.as_ref().map(|s| &s.picture.key) != Some(&n.picture.key))
            {
                eprintln!("wallpaper: showing {}", next.picture.key);
                current.selector.current = Some(next.picture.key.clone());
                shown = Some(next);
            }
            due = Instant::now() + current.settings.interval;
            hub.set_slides(slides(
                &current.albums,
                &current.context.cache,
                current.settings.attribution,
            ));
        }
        let attribution = current.settings.attribution;
        hub.set_wallpaper(
            shown
                .as_ref()
                .map(|s| wallpaper(&s.picture, &s.path, attribution)),
        );
        hub.wait_config(due.saturating_duration_since(Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use chrono::NaiveDate;

    use super::*;
    use crate::wallpaper::selector::Mode;
    use crate::wallpaper::source::Source;

    struct Failing;

    impl Http for Failing {
        fn get(&self, _: &str) -> Result<Vec<u8>, String> {
            Err("offline".into())
        }
        fn download(&self, _: &str, _: &Path) -> Result<(), String> {
            Err("offline".into())
        }
    }

    struct Fixed(Vec<Picture>, bool);

    impl Source for Fixed {
        fn name(&self) -> String {
            "fixed".into()
        }
        fn list(&self, _: &Context) -> Result<Vec<Picture>, String> {
            if self.1 {
                Err("down".into())
            } else {
                Ok(self.0.clone())
            }
        }
        fn fetch(&self, picture: &Picture, _: &Context) -> Result<PathBuf, String> {
            Ok(PathBuf::from(&picture.location))
        }
    }

    fn picture(key: &str) -> Picture {
        Picture {
            key: key.into(),
            location: format!("/pictures/{key}.jpg"),
            ..Picture::default()
        }
    }

    fn context(dir: &Path) -> Context {
        Context {
            screen_width: 1920,
            cache: Cache {
                root: dir.to_owned(),
                max_bytes: 1_000_000,
            },
            http: Arc::new(Failing),
            today: NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
        }
    }

    fn album(keys: &[&str], down: bool) -> Album {
        Album::new(
            Box::new(Fixed(keys.iter().map(|k| picture(k)).collect(), down)),
            LIST_TTL,
        )
    }

    #[test]
    fn sources_are_mixed_in_one_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let mut albums = vec![album(&["a"], false), album(&["b", "c"], false)];
        let mut selector = Selector::new(Mode::Sequential, Rng::seeded(1));
        let mut rng = Rng::seeded(1);
        let keys: Vec<String> = (0..4)
            .map(|_| {
                next(&mut albums, &mut selector, &context(dir.path()), &mut rng)
                    .unwrap()
                    .picture
                    .key
            })
            .collect();
        assert_eq!(keys, ["a", "b", "c", "a"]);
    }

    #[test]
    fn offline_falls_back_to_the_cache_then_to_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path());
        let mut albums = vec![album(&["a"], true)];
        let mut selector = Selector::new(Mode::Random, Rng::seeded(1));
        let mut rng = Rng::seeded(1);
        assert_eq!(next(&mut albums, &mut selector, &context, &mut rng), None);
        let seeded = Picture {
            key: "wikimedia:File:Seeded.jpg".into(),
            location: "https://x/Seeded.jpg".into(),
            ..Picture::default()
        };
        let path = context
            .cache
            .store(&seeded, |p| fs::write(p, b"jpg").map_err(|e| e.to_string()))
            .unwrap();
        let shown = next(&mut albums, &mut selector, &context, &mut rng).unwrap();
        assert_eq!((shown.picture, shown.path), (seeded, path));
    }

    #[test]
    fn a_failed_listing_keeps_the_known_pictures() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path());
        let mut album = Album::new(Box::new(Fixed(vec![picture("a")], false)), Duration::ZERO);
        assert_eq!(album.pictures(&context).unwrap().len(), 1);
        album.source = Box::new(Fixed(vec![], true));
        assert_eq!(album.pictures(&context).unwrap().len(), 1);
    }

    #[test]
    fn slides_are_local_pictures_then_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let context = context(dir.path());
        let local = dir.path().join("local.jpg");
        fs::write(&local, b"jpg").unwrap();
        let on_disk = Picture {
            key: "local:a".into(),
            location: local.to_string_lossy().into_owned(),
            title: "Lake".into(),
            ..Picture::default()
        };
        let mut albums = vec![Album::new(
            Box::new(Fixed(vec![on_disk, picture("remote")], false)),
            LIST_TTL,
        )];
        albums[0].pictures(&context).unwrap();
        context
            .cache
            .store(&picture("cached"), |p| {
                fs::write(p, b"x").map_err(|e| e.to_string())
            })
            .unwrap();
        let all = slides(&albums, &context.cache, true);
        let keys: Vec<_> = all.iter().map(|w| w.key.as_str()).collect();
        assert_eq!(keys, ["local:a", "cached"]);
        assert_eq!(all[0].attribution, "Lake");
        assert!(
            slides(&albums, &context.cache, false)[0]
                .attribution
                .is_empty()
        );
    }

    #[test]
    fn the_cache_prefers_another_picture() {
        let dir = tempfile::tempdir().unwrap();
        let cache = context(dir.path()).cache;
        for key in ["a", "b"] {
            cache
                .store(&picture(key), |p| {
                    fs::write(p, b"x").map_err(|e| e.to_string())
                })
                .unwrap();
        }
        let mut rng = Rng::seeded(3);
        for _ in 0..10 {
            assert_eq!(
                cached(&cache, Some("a"), &mut rng).unwrap().picture.key,
                "b"
            );
        }
    }
}
