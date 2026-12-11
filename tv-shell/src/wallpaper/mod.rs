//! Wallpapers: sources list pictures (Wikimedia Commons, a local directory),
//! a selector picks the next one by mode, the rotator fetches it (through the
//! disk cache) on its own thread and tells the shell which file to show.
//! Offline it falls back to cached pictures, then to the current one, then
//! to none (the shell's plain backdrop).

pub mod album;
pub mod cache;
pub mod http;
pub mod picture;
pub mod rng;
pub mod rotator;
pub mod selector;
pub mod settings;
pub mod source;
pub mod sources;
pub mod text;

pub use picture::Picture;
