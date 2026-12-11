//! Where the daemon finds its config, socket and launch lock.

use std::env;
use std::path::PathBuf;

const CONFIG: &str = "/etc/tv/launcher.json";

pub fn config() -> PathBuf {
    env::var_os("TV_LAUNCHER_CONFIG").map_or_else(|| PathBuf::from(CONFIG), PathBuf::from)
}

pub fn socket() -> PathBuf {
    env::var_os("TV_LAUNCHERD_SOCKET")
        .map_or_else(|| runtime_dir().join("tv-launcherd.sock"), PathBuf::from)
}

pub fn launch_lock() -> PathBuf {
    runtime_dir().join("tv-launch.lock")
}

fn runtime_dir() -> PathBuf {
    env::var_os("XDG_RUNTIME_DIR").map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}

/// The shell's QML tree, watched for live reload (`TV_LAUNCHER_QML`).
pub fn shell() -> Option<PathBuf> {
    env::var_os("TV_LAUNCHER_QML").map(PathBuf::from)
}
