//! Which Commons files make a wallpaper: a photo format (no SVG, TIFF or
//! GIF), at least `minWidth` wide and `minAspect` wide over high, and no
//! `exclude` word (painting, map, ...) in the title or the categories. All of
//! it comes with the listing (`imageinfo` with the `Categories` metadata), so
//! filtering costs no request.

use serde_json::Value;

use crate::wallpaper::settings::Wikimedia;

const FORMATS: [&str; 3] = ["image/jpeg", "image/png", "image/webp"];

/// Why the file of `page` is no wallpaper, `None` when it is one.
pub fn rejection(options: &Wikimedia, page: &Value) -> Option<String> {
    let Some(info) = page["imageinfo"].get(0) else {
        return Some("no image info".into());
    };
    let format = info["mime"].as_str().unwrap_or_default();
    if !FORMATS.contains(&format) {
        return Some(format!("format {format:?}"));
    }
    let size = |key: &str| info[key].as_f64().unwrap_or(0.0);
    let (width, height) = (size("width"), size("height"));
    if width < f64::from(options.min_width) {
        return Some(format!("{width} px wide"));
    }
    if height <= 0.0 || width < options.min_aspect * height {
        return Some(format!("{width}x{height}"));
    }
    let described = format!(
        "{} {}",
        page["title"].as_str().unwrap_or_default(),
        info["extmetadata"]["Categories"]["value"]
            .as_str()
            .unwrap_or_default()
    )
    .to_lowercase();
    described
        .split(|c: char| !c.is_alphanumeric())
        .find(|word| {
            options
                .exclude
                .iter()
                .any(|e| word == e || word.strip_suffix('s') == Some(e.as_str()))
        })
        .map(|word| format!("{word:?} in its title or categories"))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::wallpaper::settings::Kind;

    fn options() -> Wikimedia {
        Wikimedia {
            kind: Kind::Category,
            categories: vec!["Featured pictures of landscapes".into()],
            days: 30,
            limit: 50,
            min_width: 1920,
            min_aspect: 1.45,
            exclude: vec!["painting".into(), "map".into()],
        }
    }

    fn page(title: &str, mime: &str, width: u32, height: u32, categories: &str) -> Value {
        json!({"title": title, "imageinfo": [{
            "mime": mime, "width": width, "height": height,
            "extmetadata": {"Categories": {"value": categories}}
        }]})
    }

    #[test]
    fn words_not_parts_of_words() {
        let tone_mapped = page(
            "File:Red clouds.jpg",
            "image/jpeg",
            6000,
            4000,
            "Tone-mapped HDR images|Clouds",
        );
        assert_eq!(rejection(&options(), &tone_mapped), None);
        let maps = page(
            "File:X.jpg",
            "image/jpeg",
            6000,
            4000,
            "Old maps of Iceland",
        );
        assert!(rejection(&options(), &maps).is_some());
        let painting = page("File:Landscape painting.JPG", "image/jpeg", 6000, 4000, "");
        assert!(rejection(&options(), &painting).is_some());
    }

    #[test]
    fn size_shape_and_format() {
        let reasons: Vec<Option<String>> = [
            page("File:A.jpg", "image/jpeg", 6000, 4000, ""),
            page("File:A.webp", "image/webp", 1920, 1080, ""),
            page("File:A.jpg", "image/jpeg", 1919, 1080, ""),
            page("File:A.jpg", "image/jpeg", 4000, 3000, ""),
            page("File:A.tif", "image/tiff", 6000, 4000, ""),
            page("File:A.jpg", "image/jpeg", 6000, 0, ""),
        ]
        .iter()
        .map(|p| rejection(&options(), p))
        .collect();
        assert_eq!(reasons[..2], [None, None]);
        assert!(reasons[2..].iter().all(Option::is_some), "{reasons:?}");
        assert!(rejection(&options(), &json!({"title": "File:A.jpg"})).is_some());
    }
}
