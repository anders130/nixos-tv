use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, ExitCode};

use serde_json::Value;

use tv_launcherd::prefs::{self, Commands, Defaults, Prefs, effective, idle_args};
use tv_launcherd::settings::Host;
use tv_launcherd::settings::display;
use tv_launcherd::{config, paths};

const USAGE: &str = "usage: tv-settings idle | display";

/// The config's `settings` section (null when the config is unreadable:
/// then only the built-in defaults apply).
fn section() -> Value {
    match config::load(&paths::config()) {
        Ok(loaded) => loaded.config.settings,
        Err(e) => {
            eprintln!("tv-settings: {e}");
            Value::Null
        }
    }
}

/// `tv-settings idle` (the user unit `tv-idle`): swayidle with the
/// screensaver and standby timeouts that apply now, the runtime choices
/// over the NixOS options. Restarted when they change.
fn idle() -> ExitCode {
    let defaults = Defaults::from_config(&section());
    let now = effective(&defaults, &Prefs::load(&prefs::path()));
    let here = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(PathBuf::from))
        .unwrap_or_default();
    let commands = Commands {
        launch: here.join("tv-launch").to_string_lossy().into_owned(),
        power: std::env::var("TV_POWER").ok().filter(|p| !p.is_empty()),
    };
    let saver = if now.screensaver_first() {
        format!("screensaver after {} s", now.screensaver_delay)
    } else {
        "no screensaver".into()
    };
    let standby = match (now.idle_standby, &commands.power) {
        (0, _) | (_, None) => "no standby".into(),
        (m, Some(_)) => format!("standby after {m} min"),
    };
    eprintln!("idle: {saver}, {standby}");
    let Some(args) = idle_args(&now, &commands) else {
        // Nothing to wait for; stay up so a restart picks up new choices.
        loop {
            std::thread::park();
        }
    };
    let swayidle = std::env::var("TV_SWAYIDLE").unwrap_or_else(|_| "swayidle".into());
    let error = Command::new(&swayidle).args(&args).exec();
    eprintln!("tv-settings: {swayidle}: {error}");
    ExitCode::FAILURE
}

/// `tv-settings display` (sway's `exec_always`): the saved resolution.
fn display() -> ExitCode {
    match display::apply_from_env(&Host::from_env(), &section()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("tv-settings: display: {e}");
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["idle"] => idle(),
        ["display"] => display(),
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
