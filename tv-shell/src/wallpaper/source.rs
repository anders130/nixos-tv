//! The source port: list the pictures, fetch one as a local file. New
//! sources (Immich, ...) implement [`Source`] and get a line in [`create`].

use std::path::PathBuf;
use std::sync::Arc;

use chrono::NaiveDate;

use super::Picture;
use super::cache::Cache;
use super::http::Http;
use super::settings::SourceSpec;
use super::sources::{local::LocalSource, wikimedia::WikimediaSource};

/// What a source may use.
#[derive(Clone)]
pub struct Context {
    pub screen_width: u32,
    pub cache: Cache,
    pub http: Arc<dyn Http>,
    pub today: NaiveDate,
}

pub trait Source: Send {
    /// A name for the logs.
    fn name(&self) -> String;
    fn list(&self, context: &Context) -> Result<Vec<Picture>, String>;
    /// The picture as a file (downloaded into the cache when remote).
    fn fetch(&self, picture: &Picture, context: &Context) -> Result<PathBuf, String>;
}

pub fn create(spec: &SourceSpec) -> Box<dyn Source> {
    match spec {
        SourceSpec::Wikimedia(options) => Box::new(WikimediaSource::new(options.clone())),
        SourceSpec::Local(options) => Box::new(LocalSource::new(options.path.clone())),
    }
}
