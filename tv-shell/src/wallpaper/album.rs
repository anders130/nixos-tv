//! A source with its last listing: listed again after an hour (or when the
//! thumbnail width changes); a failed listing keeps the pictures known.

use std::time::{Duration, Instant};

use super::Picture;
use super::source::{Context, Source};

pub const LIST_TTL: Duration = Duration::from_secs(3600);

pub struct Album {
    pub source: Box<dyn Source>,
    ttl: Duration,
    pictures: Vec<Picture>,
    listed: Option<(Instant, u32)>,
}

impl Album {
    pub fn new(source: Box<dyn Source>, ttl: Duration) -> Self {
        Self {
            source,
            ttl,
            pictures: Vec::new(),
            listed: None,
        }
    }

    /// The pictures of the last listing, without listing again.
    pub fn known(&self) -> &[Picture] {
        &self.pictures
    }

    pub fn pictures(&mut self, context: &Context) -> Result<&[Picture], String> {
        let fresh = self
            .listed
            .is_some_and(|(at, width)| at.elapsed() < self.ttl && width == context.screen_width);
        if !fresh {
            match self.source.list(context) {
                Ok(pictures) => self.pictures = pictures,
                Err(e) if self.pictures.is_empty() => {
                    self.listed = None;
                    return Err(format!("{}: {e}", self.source.name()));
                }
                Err(e) => eprintln!(
                    "wallpaper: listing {} failed ({e}), keeping {} known pictures",
                    self.source.name(),
                    self.pictures.len()
                ),
            }
            self.listed = Some((Instant::now(), context.screen_width));
        }
        Ok(&self.pictures)
    }
}
