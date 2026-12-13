use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use tv_launcherd::config::{self, Config};
use tv_launcherd::hub::Hub;
use tv_launcherd::launch::Limits;
use tv_launcherd::server::Daemon;
use tv_launcherd::settings::{Settings, display};
use tv_launcherd::sway::Sway;
use tv_launcherd::units::Systemd;
use tv_launcherd::watch::Watch;
use tv_launcherd::{clock, guard, paths, starting, wallpaper};

const RELOAD_POLL: Duration = Duration::from_secs(2);

fn load(path: &Path) -> Option<Config> {
    match config::load(path) {
        Ok(loaded) => {
            for warning in &loaded.warnings {
                eprintln!("config: skipped {warning}");
            }
            eprintln!(
                "config: loaded {} apps from {}",
                loaded.config.apps.len(),
                path.display()
            );
            Some(loaded.config)
        }
        Err(e) => {
            eprintln!("config: {e}");
            None
        }
    }
}

/// Live reload: the config goes to the hub, a new QML tree to the shells.
fn reload(hub: &Hub, settings: &Settings, path: &Path, shell: Option<PathBuf>) -> ! {
    let mut config = Watch::new(path.to_owned());
    let mut qml = shell.map(Watch::new);
    loop {
        thread::sleep(RELOAD_POLL);
        if config.changed() {
            match load(path) {
                Some(config) => {
                    let idle = hub.config().settings != config.settings;
                    hub.set_config(config);
                    // tv-idle reads the defaults when it starts.
                    if idle {
                        settings.restart_idle();
                    }
                }
                None => eprintln!("config: keeping the previous one"),
            }
        }
        if qml.as_mut().is_some_and(Watch::changed) {
            eprintln!("shell: QML changed, asking the shell to reload");
            hub.reload_shell();
        }
    }
}

fn main() -> std::io::Result<()> {
    let path = paths::config();
    let hub = Hub::new(load(&path).unwrap_or_default());
    let settings = Settings::from_env(hub.clone());
    {
        let hub = hub.clone();
        let settings = settings.clone();
        thread::spawn(move || reload(&hub, &settings, &path, paths::shell()));
    }
    {
        let hub = hub.clone();
        thread::spawn(move || starting::watch(&hub, &Systemd::from_env(), &Sway::from_env()));
    }
    thread::spawn(|| guard::run(&Sway::from_env()));
    {
        let settings = settings.clone();
        thread::spawn(move || display::watch(&Sway::from_env(), &settings));
    }
    {
        let hub = hub.clone();
        thread::spawn(move || clock::run(&hub));
    }
    {
        let hub = hub.clone();
        thread::spawn(move || wallpaper::rotator::run(&hub));
    }
    Daemon {
        hub,
        units: Systemd::from_env(),
        windows: Sway::from_env(),
        lock: paths::launch_lock(),
        limits: Limits::default(),
        power: std::env::var("TV_LAUNCHERD_POWER").unwrap_or_else(|_| "tv-power".into()),
        settings,
    }
    .listen(&paths::socket())
}
