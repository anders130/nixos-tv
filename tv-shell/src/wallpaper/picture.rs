//! One wallpaper as a source describes it.

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    /// Unique across sources, e.g. `wikimedia:File:X.jpg` or `local:/path`.
    pub key: String,
    /// Where the image is: a URL or a file.
    pub location: String,
    pub title: String,
    pub author: String,
    pub licence: String,
    pub page: String,
}

impl Picture {
    /// `title · author · licence`, empty parts left out.
    pub fn attribution(&self) -> String {
        [&self.title, &self.author, &self.licence]
            .into_iter()
            .filter(|part| !part.is_empty())
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(" · ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attribution_skips_empty_parts() {
        let picture = Picture {
            title: "Bled".into(),
            licence: "CC BY-SA 4.0".into(),
            ..Picture::default()
        };
        assert_eq!(picture.attribution(), "Bled · CC BY-SA 4.0");
        assert_eq!(Picture::default().attribution(), "");
    }
}
