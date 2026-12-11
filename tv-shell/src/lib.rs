//! The TV launcher daemon: owns the app list from `/etc/tv/launcher.json`,
//! runs each app as its own transient user unit `tv-app-<id>` (kept frozen in
//! the background when the launcher comes back) and tells the Quickshell
//! launcher what to show over a JSON-lines Unix socket.

pub mod cec_keys;
pub mod client;
pub mod clock;
pub mod config;
#[cfg(test)]
mod fake;
pub mod guard;
pub mod hub;
pub mod launch;
pub mod lock;
pub mod paths;
pub mod prefs;
pub mod process;
pub mod protocol;
pub mod server;
pub mod settings;
pub mod starting;
pub mod sway;
pub mod units;
pub mod wallpaper;
pub mod watch;
