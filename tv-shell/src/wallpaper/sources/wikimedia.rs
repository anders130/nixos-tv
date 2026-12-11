//! Wikimedia Commons through its API: categories (the newest `limit` files
//! of each, one request per category, taken in turn so they mix) or the
//! Picture of the Day for today and the `days - 1` before. Only files that
//! pass the [filter] are kept. Thumbnails at the largest standard width not
//! wider than the screen.

mod filter;

use std::collections::HashSet;
use std::path::PathBuf;

use chrono::{Duration, NaiveDate};
use serde_json::{Map, Value};

use crate::wallpaper::Picture;
use crate::wallpaper::settings::{Kind, MAX_PER_QUERY, Wikimedia};
use crate::wallpaper::source::{Context, Source};
use crate::wallpaper::text;

const API: &str = "https://commons.wikimedia.org/w/api.php";
/// Commons serves these thumbnail widths and rounds other requests up.
const THUMB_WIDTHS: [u32; 4] = [960, 1280, 1920, 3840];
const METADATA: &str = "ObjectName|Artist|LicenseShortName|Categories";

pub fn thumb_width(screen: u32) -> u32 {
    THUMB_WIDTHS
        .into_iter()
        .filter(|w| *w <= screen)
        .max()
        .unwrap_or(THUMB_WIDTHS[0])
}

pub struct WikimediaSource {
    options: Wikimedia,
}

type Params = Vec<(&'static str, String)>;

fn potd_template(day: NaiveDate) -> String {
    format!("Template:Potd/{}", day.format("%Y-%m-%d"))
}

fn pages(response: &Value) -> Vec<Value> {
    response["query"]["pages"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

fn meta(info: &Value, name: &str) -> String {
    info["extmetadata"][name]["value"]
        .as_str()
        .map(text::plain)
        .unwrap_or_default()
}

fn without_extension(file: &str) -> &str {
    match file.rsplit_once('.') {
        Some((stem, ext))
            if (2..=5).contains(&ext.len()) && ext.chars().all(|c| c.is_ascii_alphanumeric()) =>
        {
            stem
        }
        _ => file,
    }
}

fn picture(page: &Value) -> Option<Picture> {
    let info = page["imageinfo"].get(0)?;
    if !info["mime"]
        .as_str()
        .unwrap_or_default()
        .starts_with("image/")
    {
        return None;
    }
    let location = info["thumburl"].as_str()?.to_owned();
    if !location.starts_with("https://") {
        eprintln!("wallpaper: ignoring a non-https thumbnail {location:?}");
        return None;
    }
    let file = page["title"].as_str()?;
    let title = Some(meta(info, "ObjectName"))
        .filter(|t| !t.is_empty())
        .unwrap_or_else(|| without_extension(file.trim_start_matches("File:")).to_owned());
    Some(Picture {
        key: format!("wikimedia:{file}"),
        location,
        title,
        author: meta(info, "Artist"),
        licence: meta(info, "LicenseShortName"),
        page: info["descriptionurl"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
    })
}

/// The pictures of the files in `pages` that make a wallpaper.
pub fn pictures(options: &Wikimedia, pages: &[Value]) -> Vec<Picture> {
    pages
        .iter()
        .filter(|page| filter::rejection(options, page).is_none())
        .filter_map(picture)
        .collect()
}

/// One from each list in turn, each picture once.
pub fn interleave(lists: Vec<Vec<Picture>>) -> Vec<Picture> {
    let mut seen = HashSet::new();
    let mut lists: Vec<_> = lists.into_iter().map(Vec::into_iter).collect();
    let mut mixed = Vec::new();
    loop {
        let mut any = false;
        for list in &mut lists {
            if let Some(picture) = list.next() {
                any = true;
                if seen.insert(picture.key.clone()) {
                    mixed.push(picture);
                }
            }
        }
        if !any {
            return mixed;
        }
    }
}

/// The POTD file names of `days`, in that order (days without one skipped).
pub fn potd_files(response: &Value, days: &[NaiveDate]) -> Vec<String> {
    let files: Map<String, Value> = pages(response)
        .into_iter()
        .filter_map(|page| {
            let file = page["images"][0]["title"].as_str()?.to_owned();
            Some((page["title"].as_str()?.to_owned(), Value::String(file)))
        })
        .collect();
    days.iter()
        .filter_map(|day| files.get(&potd_template(*day))?.as_str().map(str::to_owned))
        .collect()
}

impl WikimediaSource {
    pub fn new(options: Wikimedia) -> Self {
        Self { options }
    }

    fn query(context: &Context, params: Params) -> Result<Value, String> {
        let mut all: Params = vec![
            ("action", "query".into()),
            ("format", "json".into()),
            ("formatversion", "2".into()),
        ];
        all.extend(params);
        let body = context.http.get(&format!("{API}?{}", text::query(&all)))?;
        serde_json::from_slice(&body).map_err(|e| format!("commons: {e}"))
    }

    fn imageinfo(context: &Context) -> Params {
        vec![
            ("prop", "imageinfo".into()),
            ("iiprop", "url|size|mime|extmetadata".into()),
            ("iiurlwidth", thumb_width(context.screen_width).to_string()),
            ("iiextmetadatafilter", METADATA.into()),
        ]
    }

    /// The pictures of every category, mixed; a category that fails is left
    /// out (an error only when all fail).
    fn categories(&self, context: &Context) -> Result<Vec<Picture>, String> {
        let mut lists = Vec::new();
        let mut errors = Vec::new();
        for category in &self.options.categories {
            match self.category(context, category) {
                Ok(pages) => {
                    let pictures = pictures(&self.options, &pages);
                    eprintln!(
                        "wallpaper: wikimedia {category}: {} of {} files make a wallpaper",
                        pictures.len(),
                        pages.len()
                    );
                    lists.push(pictures);
                }
                Err(e) => errors.push(format!("{category}: {e}")),
            }
        }
        if lists.is_empty() && !errors.is_empty() {
            return Err(errors.join("; "));
        }
        for error in errors {
            eprintln!("wallpaper: wikimedia {error}");
        }
        Ok(interleave(lists))
    }

    fn category(&self, context: &Context, category: &str) -> Result<Vec<Value>, String> {
        let limit = self.options.limit as usize;
        let mut found: Vec<Value> = Vec::new();
        let mut cont: Params = Vec::new();
        while found.len() < limit {
            let batch = (limit - found.len()).min(MAX_PER_QUERY as usize);
            let mut params: Params = vec![
                ("generator", "categorymembers".into()),
                ("gcmtitle", format!("Category:{category}")),
                ("gcmtype", "file".into()),
                ("gcmsort", "timestamp".into()),
                ("gcmdir", "desc".into()),
                ("gcmlimit", batch.to_string()),
            ];
            params.extend(Self::imageinfo(context));
            params.append(&mut cont);
            let response = Self::query(context, params)?;
            found.extend(pages(&response));
            let Some(next) = response["continue"].as_object() else {
                break;
            };
            for (key, value) in next {
                if let (Some(name), Some(value)) = (continuation_key(key), value.as_str()) {
                    cont.push((name, value.to_owned()));
                }
            }
        }
        found.truncate(limit);
        Ok(found)
    }

    fn potd(&self, context: &Context) -> Result<Vec<Value>, String> {
        let days: Vec<NaiveDate> = (0..i64::from(self.options.days))
            .map(|n| context.today - Duration::days(n))
            .collect();
        let titles = days
            .iter()
            .map(|d| potd_template(*d))
            .collect::<Vec<_>>()
            .join("|");
        let files = potd_files(
            &Self::query(context, vec![("prop", "images".into()), ("titles", titles)])?,
            &days,
        );
        if files.is_empty() {
            return Ok(Vec::new());
        }
        let mut params: Params = vec![("titles", files.join("|"))];
        params.extend(Self::imageinfo(context));
        let found = pages(&Self::query(context, params)?);
        Ok(files
            .iter()
            .filter_map(|file| {
                found
                    .iter()
                    .find(|p| p["title"].as_str() == Some(file))
                    .cloned()
            })
            .collect())
    }
}

/// The continuation parameters Commons may send back (the names must be
/// `'static` for the query list).
fn continuation_key(key: &str) -> Option<&'static str> {
    ["continue", "gcmcontinue", "iistart", "imcontinue"]
        .into_iter()
        .find(|k| *k == key)
}

impl Source for WikimediaSource {
    fn name(&self) -> String {
        match self.options.kind {
            Kind::Category => format!(
                "wikimedia categories {}",
                self.options.categories.join(", ")
            ),
            Kind::Potd => format!("wikimedia picture of the day ({} days)", self.options.days),
        }
    }

    fn list(&self, context: &Context) -> Result<Vec<Picture>, String> {
        match self.options.kind {
            Kind::Category => self.categories(context),
            Kind::Potd => Ok(pictures(&self.options, &self.potd(context)?)),
        }
    }

    fn fetch(&self, picture: &Picture, context: &Context) -> Result<PathBuf, String> {
        if let Some(path) = context.cache.get(picture) {
            return Ok(path);
        }
        context
            .cache
            .store(picture, |to| context.http.download(&picture.location, to))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::Path;
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::wallpaper::cache::Cache;
    use crate::wallpaper::http::Http;

    fn fixture(name: &str) -> Vec<u8> {
        std::fs::read(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("tests/fixtures")
                .join(name),
        )
        .unwrap()
    }

    fn decode(text: &str) -> String {
        let bytes = text.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'%' {
                out.push(u8::from_str_radix(&text[i + 1..i + 3], 16).unwrap());
                i += 3;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        String::from_utf8(out).unwrap()
    }

    fn params(url: &str) -> HashMap<String, String> {
        url.split_once('?')
            .map(|(_, q)| q)
            .unwrap_or_default()
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .map(|(k, v)| (decode(k), decode(v)))
            .collect()
    }

    type Route = Box<dyn Fn(&HashMap<String, String>, &str) -> Option<Vec<u8>> + Send + Sync>;

    #[derive(Default)]
    struct FakeHttp {
        routes: Mutex<Vec<Route>>,
        urls: Mutex<Vec<String>>,
    }

    impl FakeHttp {
        fn route(self, route: Route) -> Self {
            self.routes.lock().unwrap().push(route);
            self
        }

        fn urls(&self) -> Vec<String> {
            self.urls.lock().unwrap().clone()
        }
    }

    impl Http for FakeHttp {
        fn get(&self, url: &str) -> Result<Vec<u8>, String> {
            self.urls.lock().unwrap().push(url.to_owned());
            let query = params(url);
            self.routes
                .lock()
                .unwrap()
                .iter()
                .find_map(|route| route(&query, url))
                .ok_or_else(|| format!("unexpected request {url}"))
        }

        fn download(&self, url: &str, to: &Path) -> Result<(), String> {
            let body = self.get(url)?;
            std::fs::write(to, body).map_err(|e| e.to_string())
        }
    }

    fn category_http() -> FakeHttp {
        FakeHttp::default().route(Box::new(|q, _| {
            (q.get("generator").map(String::as_str) == Some("categorymembers"))
                .then(|| fixture("wikimedia-category.json"))
        }))
    }

    /// Any landscape picture, as before the filters.
    fn options(kind: Kind, days: u32, limit: u32) -> Wikimedia {
        Wikimedia {
            kind,
            categories: vec!["Featured pictures on Wikimedia Commons".into()],
            days,
            limit,
            min_width: 0,
            min_aspect: 1.01,
            exclude: Vec::new(),
        }
    }

    fn nature() -> Wikimedia {
        Wikimedia {
            categories: vec![
                "Featured pictures of lakes".into(),
                "Featured pictures of mountains".into(),
            ],
            min_width: 1920,
            min_aspect: 1.45,
            exclude: ["painting", "drawing", "illustration", "map"]
                .map(str::to_owned)
                .to_vec(),
            ..options(Kind::Category, 30, 50)
        }
    }

    fn filter_http() -> FakeHttp {
        FakeHttp::default().route(Box::new(|q, _| {
            (q.get("generator").map(String::as_str) == Some("categorymembers"))
                .then(|| fixture("wikimedia-filter.json"))
        }))
    }

    #[test]
    fn only_wide_large_photos_make_a_wallpaper() {
        let dir = tempfile::tempdir().unwrap();
        let http = Arc::new(filter_http());
        let pictures = WikimediaSource::new(nature())
            .list(&context(dir.path(), http.clone()))
            .unwrap();
        let titles: Vec<&str> = pictures.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Lac de Cap-de-Long (1)",
                "Red clouds over Mekong banks with dwellings and pirogues at sunrise in Don Det Laos",
            ],
            "portrait, too small, a painting and an SVG map are left out"
        );
        let urls = http.urls();
        assert_eq!(urls.len(), 2, "one request per category");
        assert_eq!(
            params(&urls[1])["gcmtitle"],
            "Category:Featured pictures of mountains"
        );
        assert!(params(&urls[0])["iiextmetadatafilter"].contains("Categories"));
    }

    #[test]
    fn each_rejection_has_its_reason() {
        let pages = pages(&serde_json::from_slice(&fixture("wikimedia-filter.json")).unwrap());
        let reasons: Vec<Option<String>> = pages
            .iter()
            .map(|page| filter::rejection(&nature(), page))
            .collect();
        assert_eq!(reasons[..2], [None, None]);
        assert_eq!(reasons[2].as_deref(), Some("4000x6000"));
        assert_eq!(reasons[3].as_deref(), Some("1500 px wide"));
        assert!(reasons[4].as_deref().unwrap().contains("painting"));
        assert_eq!(reasons[5].as_deref(), Some("format \"image/svg+xml\""));
    }

    #[test]
    fn categories_take_turns_and_a_failing_one_is_left_out() {
        let dir = tempfile::tempdir().unwrap();
        let http = Arc::new(FakeHttp::default().route(Box::new(|q, _| {
            let file = match q.get("gcmtitle").map(String::as_str) {
                Some("Category:Featured pictures of lakes") => "wikimedia-category.json",
                Some("Category:Featured pictures of mountains") => "wikimedia-filter.json",
                _ => return None,
            };
            Some(fixture(file))
        })));
        let source = WikimediaSource::new(Wikimedia {
            categories: [
                "Featured pictures of lakes",
                "Featured pictures of mountains",
                "Gone",
            ]
            .map(str::to_owned)
            .to_vec(),
            ..options(Kind::Category, 30, 3)
        });
        let pictures = source.list(&context(dir.path(), http)).unwrap();
        let keys: Vec<&str> = pictures.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(
            keys[0],
            "wikimedia:File:Aurachtal Freileitung-20211024-RM-111013.jpg"
        );
        assert_eq!(keys[1], "wikimedia:File:Lac de Cap-de-Long (1).jpg");

        let none = WikimediaSource::new(Wikimedia {
            categories: vec!["Gone".into()],
            ..options(Kind::Category, 30, 3)
        });
        let dir = tempfile::tempdir().unwrap();
        assert!(
            none.list(&context(dir.path(), Arc::new(FakeHttp::default())))
                .is_err()
        );
    }

    #[test]
    fn interleaving_keeps_each_picture_once() {
        let picture = |key: &str| Picture {
            key: key.into(),
            ..Picture::default()
        };
        let mixed = interleave(vec![
            vec![picture("a"), picture("b"), picture("c")],
            vec![picture("x"), picture("a")],
            vec![],
        ]);
        let keys: Vec<&str> = mixed.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["a", "x", "b", "c"]);
    }

    fn context(dir: &Path, http: Arc<FakeHttp>) -> Context {
        Context {
            screen_width: 2560,
            cache: Cache {
                root: dir.to_owned(),
                max_bytes: 1_000_000,
            },
            http,
            today: NaiveDate::from_ymd_opt(2026, 12, 8).unwrap(),
        }
    }

    #[test]
    fn category_pictures_carry_metadata_and_skip_square_ones() {
        let dir = tempfile::tempdir().unwrap();
        let http = Arc::new(category_http());
        let source = WikimediaSource::new(options(Kind::Category, 30, 5));
        let pictures = source.list(&context(dir.path(), http)).unwrap();
        let titles: Vec<&str> = pictures.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Aurachtal Freileitung-20211024-RM-111013",
                "IBM Model M Spanish Keyboard",
                "Drottningsholms slott March 2026 03",
                "Großvenediger von Osten",
            ]
        );
        let first = &pictures[0];
        assert_eq!(
            first.key,
            "wikimedia:File:Aurachtal Freileitung-20211024-RM-111013.jpg"
        );
        assert_eq!(
            (first.author.as_str(), first.licence.as_str()),
            ("Ermell", "CC BY-SA 4.0")
        );
        assert!(
            first.location.starts_with("https://thumb.wikimedia.org/")
                && first.location.contains("3840px")
        );
        assert_eq!(pictures[1].author, "Wilfredo Rodríguez (Wilfredor)");
    }

    #[test]
    fn category_query() {
        let dir = tempfile::tempdir().unwrap();
        let http = Arc::new(category_http());
        WikimediaSource::new(options(Kind::Category, 30, 5))
            .list(&context(dir.path(), http.clone()))
            .unwrap();
        let query = params(&http.urls()[0]);
        assert_eq!(
            query["gcmtitle"],
            "Category:Featured pictures on Wikimedia Commons"
        );
        assert_eq!(query["iiurlwidth"], "1920");
        assert_eq!(query["gcmlimit"], "5");
        assert!(query["iiprop"].contains("extmetadata"));
    }

    #[test]
    fn category_follows_continuation_until_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let http = Arc::new(category_http());
        let pictures = WikimediaSource::new(options(Kind::Category, 30, 7))
            .list(&context(dir.path(), http.clone()))
            .unwrap();
        let urls = http.urls();
        assert_eq!(urls.len(), 2);
        assert_eq!(params(&urls[1])["gcmcontinue"], "20261206185219|203866381");
        assert!(pictures.len() <= 7);
    }

    #[test]
    fn potd_keeps_date_order() {
        let dir = tempfile::tempdir().unwrap();
        let http = Arc::new(
            FakeHttp::default()
                .route(Box::new(|q, _| {
                    (q.get("prop").map(String::as_str) == Some("images"))
                        .then(|| fixture("wikimedia-potd-images.json"))
                }))
                .route(Box::new(|q, _| {
                    (q.get("prop").map(String::as_str) == Some("imageinfo"))
                        .then(|| fixture("wikimedia-potd-info.json"))
                })),
        );
        let pictures = WikimediaSource::new(options(Kind::Potd, 3, 100))
            .list(&context(dir.path(), http.clone()))
            .unwrap();
        assert_eq!(
            params(&http.urls()[0])["titles"],
            "Template:Potd/2026-12-08|Template:Potd/2026-12-07|Template:Potd/2026-12-06"
        );
        let titles: Vec<&str> = pictures.iter().map(|p| p.title.as_str()).collect();
        assert_eq!(
            titles,
            [
                "Panixersee (Lag da Pigniu) boven Andiast. 26-09-2025. (d.j.b.) 09",
                "Painted Francolin in Bhigwan August 2025 by Tisha Mukherjee 02",
            ]
        );
    }

    #[test]
    fn fetch_downloads_once_into_the_cache() {
        let dir = tempfile::tempdir().unwrap();
        let http = Arc::new(category_http().route(Box::new(|_, url| {
            url.contains("3840px").then(|| b"jpeg-bytes".to_vec())
        })));
        let context = context(dir.path(), http.clone());
        let source = WikimediaSource::new(options(Kind::Category, 30, 5));
        let picture = source.list(&context).unwrap().remove(0);
        let path = source.fetch(&picture, &context).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"jpeg-bytes");
        assert_eq!(source.fetch(&picture, &context).unwrap(), path);
        assert_eq!(
            http.urls()
                .iter()
                .filter(|u| **u == picture.location)
                .count(),
            1
        );
        assert_eq!(context.cache.entries()[0].0, picture);
    }

    #[test]
    fn thumbnail_width_is_the_largest_bucket_not_above_the_screen() {
        for (screen, thumb) in [
            (3840, 3840),
            (2560, 1920),
            (1920, 1920),
            (1366, 1280),
            (800, 960),
        ] {
            assert_eq!(thumb_width(screen), thumb, "{screen}");
        }
    }

    #[test]
    fn only_https_thumbnails_are_taken() {
        let page = |url: &str| serde_json::json!({"title": "File:X.jpg", "imageinfo": [{"mime": "image/jpeg", "thumburl": url, "width": 2, "height": 1}]});
        assert!(picture(&page("https://upload.wikimedia.org/x.jpg")).is_some());
        for bad in [
            "http://upload.wikimedia.org/x.jpg",
            "file:///etc/passwd",
            "-o/tmp/x",
            "HTTPS://x",
        ] {
            assert!(picture(&page(bad)).is_none(), "{bad}");
        }
    }

    #[test]
    fn titles_fall_back_to_the_file_name() {
        assert_eq!(without_extension("A b.c.JPEG"), "A b.c");
        assert_eq!(without_extension("No extension"), "No extension");
    }
}
